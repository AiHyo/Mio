use std::sync::atomic::{AtomicU8, Ordering};

use crate::card::{Card, Kind};
use crate::database::Settings;
use crate::day::{Day, Moment, Zone, minute};
use crate::money;
use crate::reminders::{Total, upcoming_total};
use crate::subscription::{Charge, Cycle, Status, Subscription, Unit};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    ZhHans,
    ZhHant,
    EnUs,
    EnGb,
    Ja,
}
use Lang::{EnGb, EnUs, Ja, ZhHans, ZhHant};

type Table = &'static [(&'static str, &'static str)];
static HANT: Table = include!(concat!(env!("OUT_DIR"), "/zh-Hant.rs"));
static US: Table = include!(concat!(env!("OUT_DIR"), "/en-US.rs"));
static GB: Table = include!(concat!(env!("OUT_DIR"), "/en-GB.rs"));
static JA: Table = include!(concat!(env!("OUT_DIR"), "/ja.rs"));

static NOW: AtomicU8 = AtomicU8::new(0);

impl Lang {
    pub const ALL: [Self; 5] = [ZhHans, ZhHant, EnUs, EnGb, Ja];

    pub fn key(self) -> &'static str { ["zh-Hans", "zh-Hant", "en-US", "en-GB", "ja"][self as usize] }
    pub fn title(self) -> &'static str { ["简体中文", "繁體中文", "English (US)", "English (UK)", "日本語"][self as usize] }
    pub fn now() -> Self { Self::ALL[NOW.load(Ordering::Relaxed) as usize] }

    /// 选好的语言；不认得的（“system”）跟着系统的顺序找第一个会的
    pub fn choose(choice: &str, system: &[String]) -> Self {
        Self::ALL.into_iter().find(|l| l.key() == choice).or_else(|| system.iter().find_map(|id| Self::of(id))).unwrap_or(ZhHans)
    }
    pub fn apply(self) { NOW.store(self as u8, Ordering::Relaxed); }

    fn of(id: &str) -> Option<Self> {
        let starts = |list: &[&str]| list.iter().any(|p| id.starts_with(p));
        if starts(&["zh-Hant", "zh-TW", "zh-HK", "zh-MO"]) {
            Some(ZhHant)
        } else if starts(&["zh"]) {
            Some(ZhHans)
        } else if starts(&["ja"]) {
            Some(Ja)
        } else if starts(&["en-GB", "en-AU", "en-NZ", "en-IE"]) {
            Some(EnGb)
        } else if starts(&["en"]) {
            Some(EnUs)
        } else {
            None
        }
    }

    pub fn look(self, key: &str) -> Option<&'static str> {
        let find = |t: Table| t.binary_search_by(|(k, _)| (*k).cmp(key)).ok().map(|i| t[i].1);
        match self {
            ZhHans => None,
            ZhHant => find(HANT),
            EnUs => find(US),
            // 英式英语只写和美式不同的
            EnGb => find(GB).or_else(|| find(US)),
            Ja => find(JA),
        }
    }
}

/// 界面文字。简体中文原文就是键，没翻译的显示中文
pub fn t(key: &'static str) -> &'static str { Lang::now().look(key).unwrap_or(key) }

pub enum Arg<'a> {
    Text(&'a str),
    Count(i64),
}
impl<'a> From<&'a str> for Arg<'a> {
    fn from(s: &'a str) -> Self { Self::Text(s) }
}
impl<'a> From<&'a String> for Arg<'a> {
    fn from(s: &'a String) -> Self { Self::Text(s) }
}
impl From<i64> for Arg<'_> {
    fn from(n: i64) -> Self { Self::Count(n) }
}
impl From<usize> for Arg<'_> {
    fn from(n: usize) -> Self { Self::Count(n as i64) }
}

/// 把 %@ 和 %d 依次换成给的内容。键后面加 “|1” 的是数量为 1 时的说法，只有英语用得到
pub fn fill(key: &'static str, args: &[Arg]) -> String {
    let one = matches!(args.iter().find(|a| matches!(a, Arg::Count(_))), Some(Arg::Count(1)));
    let template = one.then(|| Lang::now().look(&format!("{key}|1"))).flatten().unwrap_or_else(|| t(key));
    let (mut out, mut args, mut rest) = (String::with_capacity(template.len() + 16), args.iter(), template);
    while let Some(i) = rest.find('%') {
        out += &rest[..i];
        match rest[i + 1..].chars().next() {
            Some('%') => out.push('%'),
            Some('@' | 'd') => match args.next() {
                Some(Arg::Text(s)) => out += s,
                Some(Arg::Count(n)) => out += &n.to_string(),
                None => {}
            },
            _ => {
                out.push('%');
                rest = &rest[i + 1..];
                continue;
            }
        }
        rest = &rest[i + 2..];
    }
    out + rest
}

/// `T!("%d 天后", n)`：界面上的一句话
#[macro_export]
macro_rules! T {
    ($key:literal) => { $crate::language::t($key) };
    ($key:literal, $($arg:expr),+) => { $crate::language::fill($key, &[$($crate::language::Arg::from($arg)),+]) };
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn english() -> bool { matches!(Lang::now(), EnUs | EnGb) }

pub fn relative(days: i64) -> String {
    match days {
        0 => T!("今天").into(),
        1 => T!("明天").into(),
        2 => T!("后天").into(),
        n => T!("%d 天后", n),
    }
}

/// 列表里名字下面那一行
pub fn line(s: &Subscription, today: Day) -> String {
    let next = s.next(today);
    let (soon, day) = (relative(next.day - today), date(next.day, today));
    match s.status(today) {
        Status::Due(_) if next.trial_end => T!("%@试用到期", &soon),
        Status::Due(_) => T!("%@扣款", &soon),
        Status::Handled(_) if next.trial_end => T!("%@试用到期，不再提醒", &soon),
        Status::Handled(_) => T!("%@扣款，不再提醒", &soon),
        Status::Paid(c, after) => paid(c, after, today),
        Status::Passed(last, _) => T!("%@，已过预计扣款日", &date(last.day, today)),
        Status::Waiting(_) | Status::Ended(_) if next.trial_end => T!("%@试用到期", &day),
        Status::Waiting(_) | Status::Ended(_) => T!("%@，%@", &day, &every(s.cycle)),
    }
}

pub fn paid(c: Charge, next: Charge, today: Day) -> String { T!("%@已付，下次 %@", &date(c.day, today), &date(next.day, today)) }

pub fn date(day: Day, today: Day) -> String {
    let (p, far) = (day.parts(), (day - today).abs() > 300);
    let (y, name, d) = (p.year, MONTHS[p.month as usize - 1], p.day);
    match (Lang::now(), far) {
        (EnUs, false) => format!("{name} {d}"),
        (EnUs, true) => format!("{name} {d}, {y}"),
        (EnGb, false) => format!("{d} {name}"),
        (EnGb, true) => format!("{d} {name} {y}"),
        (_, false) => format!("{}月{d}日", p.month),
        (_, true) => format!("{y}年{}月{d}日", p.month),
    }
}

pub fn weekdays() -> [&'static str; 7] {
    match Lang::now() {
        EnUs | EnGb => ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
        Ja => ["日", "月", "火", "水", "木", "金", "土"],
        ZhHans | ZhHant => ["日", "一", "二", "三", "四", "五", "六"],
    }
}

pub fn date_with_weekday(day: Day, today: Day) -> String {
    let (name, date) = (weekdays()[day.weekday() as usize], date(day, today));
    match Lang::now() {
        EnUs | EnGb => format!("{name}, {date}"),
        Ja => format!("{date}（{name}）"),
        ZhHant => format!("{date} 週{name}"),
        ZhHans => format!("{date} 周{name}"),
    }
}

pub fn month(year: i64, month: i64) -> String { if english() { format!("{} {year}", MONTHS[month as usize - 1]) } else { format!("{year}年{month}月") } }

pub fn every(c: Cycle) -> String {
    let said = match (c.count, c.unit) {
        (1, Unit::Week) => T!("每周"),
        (1, Unit::Month) => T!("每月"),
        (3, Unit::Month) => T!("每季"),
        (6, Unit::Month) => T!("每半年"),
        (1, Unit::Year) => T!("每年"),
        (n, Unit::Week) => return T!("每 %d 周", n),
        (n, Unit::Month) => return T!("每 %d 个月", n),
        (n, Unit::Year) => return T!("每 %d 年", n),
    };
    said.into()
}

/// 某一刻，例如 14:05；美国习惯写 2:05 PM
pub fn clock(at: Moment, zone: &dyn Zone) -> String {
    let m = minute(at, zone);
    if Lang::now() == EnUs { clock_minute(m) } else { format!("{}:{:02}", m / 60, m % 60) }
}

/// 每天的几点，中文带上午、下午
pub fn clock_minute(m: i64) -> String {
    let twelve = format!("{}:{:02}", (m / 60 + 11) % 12 + 1, m % 60);
    match Lang::now() {
        EnUs => format!("{twelve} {}", if m < 720 { "AM" } else { "PM" }),
        EnGb | Ja => format!("{}:{:02}", m / 60, m % 60),
        ZhHans | ZhHant => {
            let part = match m {
                ..360 => "凌晨",
                360..720 => "上午",
                720..780 => "中午",
                780..1080 => "下午",
                _ => "晚上",
            };
            format!("{part} {twelve}")
        }
    }
}

/// 接在名字后面的半句话，英文首字母要小写：“Claude Pro due tomorrow”
pub fn inline(s: &str) -> String {
    let mut c = s.chars();
    match c.next().filter(|_| english()) {
        Some(first) => first.to_lowercase().chain(c).collect(),
        None => s.into(),
    }
}

/// 列表里邮件的时间：今天写钟点，昨天写昨天，更早写日期
pub fn when(at: Moment, today: Day, zone: &dyn Zone) -> String {
    match today - Day::of(at, zone) {
        0 => clock(at, zone),
        1 => T!("昨天").into(),
        _ => date(Day::of(at, zone), today),
    }
}

pub fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Credit => T!("信用卡"),
        Kind::Debit => T!("借记卡"),
        Kind::Virtual => T!("虚拟卡"),
    }
}
pub fn mark(key: &str) -> &str {
    match key {
        "visa" => "Visa",
        "mastercard" => T!("万事达"),
        "unionpay" => T!("银联"),
        "amex" => T!("美国运通"),
        "jcb" => "JCB",
        "discover" => "Discover",
        _ => key,
    }
}

fn joined(parts: &[&str], with: &str) -> String { parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(with) }

/// 卡的短名字，如“万事达 1234”
pub fn card(c: &Card) -> String { joined(&[if c.brand().is_empty() { c.kind.map_or(T!("付款卡"), kind) } else { mark(c.brand()) }, c.last4()], " ") }
/// 读出来的、搜索时比对的，都是这一句
pub fn spoken(c: &Card) -> String {
    let sort = c.kind.map(kind).map(|k| if c.brand().is_empty() { k.into() } else { inline(k) }).unwrap_or_default();
    let tail = if c.last4().is_empty() { String::new() } else { T!("尾号 %@", c.last4()) };
    joined(&[&joined(&[mark(c.brand()), &sort], " "), &tail, c.group()], T!("，"))
}

pub fn ahead(all: &[Subscription], today: Day) -> String {
    let sum = upcoming_total(all, today, 30);
    if sum.is_empty() { T!("未来 30 天不扣款").into() } else { T!("未来 30 天 %@", &total(&sum)) }
}

pub fn total(list: &[Total]) -> String { list.iter().map(|(c, a)| money::text(*a, c)).collect::<Vec<_>>().join(" + ") }

/// 照设置里选的换语言
pub fn choose(settings: &Settings, system: &[String]) { Lang::choose(&settings.language, system).apply(); }
