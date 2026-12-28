//! 出随机题目，并写出 Windows 版的答案；Mac 版的答案由 compare/main.swift 写。用法见 scripts/compare.sh
mod bills;
mod mail;

use std::fmt::Display;
use std::io::{self, BufRead, BufWriter, Write};

use mio_core::card::{self, Card};
use mio_core::database::{Database, Problem};
use mio_core::day::{Day, Moment, Zone, minute};
use mio_core::icu::{Pattern, plain};
use mio_core::quick::QuickLine;
use mio_core::reminders::{self, Later, Plan, Reminder, Shown, Total};
use mio_core::subscription::{Charge, Cycle, Snooze, Status, Subscription, Told, Unit};
use mio_core::{brands, money};

struct Table(Vec<(Moment, i64)>);
impl Zone for Table {
    fn offset(&self, at: Moment) -> i64 { self.0[self.0.partition_point(|(t, _)| *t <= at).max(1) - 1].1 }
}

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn to(&mut self, n: i64) -> i64 { (self.next() % n as u64) as i64 }
    fn one_in(&mut self, n: i64) -> bool { self.to(n) == 0 }
    fn pick<T: Copy>(&mut self, list: &[T]) -> T { list[self.to(list.len() as i64) as usize] }
    fn say(&mut self, words: &[&str], most: i64, gaps: &[&str]) -> String {
        let n = 1 + self.to(most);
        (0..n).map(|i| format!("{}{}", if i == 0 { "" } else { self.pick(gaps) }, self.pick(words))).collect()
    }
}

const CYCLES: [Cycle; 7] = [Cycle::WEEKLY, Cycle::MONTHLY, Cycle::QUARTERLY, Cycle::HALF_YEARLY, Cycle::YEARLY, Cycle { count: 2, unit: Unit::Week }, Cycle { count: 5, unit: Unit::Month }];
const CARDS: &[&str] = &[
    "招行", "Visa", "VISA", "visa", "万事达", "萬事達卡", "MasterCard", "master card", "Amex", "American Express", "运通", "銀聯", "银联卡", "UnionPay", "JCB", "Discover", "信用卡", "信用", "借记卡", "デビットカード", "クレジット", "credit card",
    "Debit", "virtual", "虚拟卡", "预付卡", "尾号", "尾號", "末四位", "ending in", "1234", "5678", "2028", "2031", "0007", "12/28", "12/2028", "••", "****", "xxxx", "xx", "…", "·", "＊＊＊＊", "(", "）", "（", "[", "-", "/", ",", "：", "4111 1111 1111 1234",
    "4111-1111-1111-1234", "4111111111111111", "6222021234567890123", "3782 822463 11234", "6225****1234", "6222 02** **** 1234", "138****5678", "13800005678", "138 0000 5678", "１２３４", "٣٤٥٦", "💳", "C++", "PayPal", "支付宝", "exp", "有效期", "期限", "年", "月",
    "到期", "公司", "Chase Sapphire", "Revisable", "12", "5", "2 号", "老婆的卡", "\u{202F}", "\u{3000}", "\u{200B}", "–", "№", "#",
];
const QUICK: &[&str] = &[
    "健身房", "Claude", "claude pro", "1Password", "YouTube Music", "YouTube", "Netflix", "GitHub Copilot", "Dollar Shave Club", "Piano lessons", "ジム", "新聞", "倉庫", "牛乳", "Marvel", "房租", "B站大会员", "淘宝88VIP", "Apple Music", "某服务", "300元", "300 元", "¥25", "￥25",
    "$20", "$20.00/mo", "$ 9.99", "20美元", "美元 20", "12美金", "HK$38", "NT$300", "900台幣", "270臺幣", "A$12", "CA$12", "€120", "9,99", "1,490円", "3000円", "45 dollars", "5 bucks", "£8", "8 pounds", "100 TL", "₺79.99", "80里拉", "12加元", "30块", "30塊", "7 yuan", "500 yen", "20",
    "35.88", "1,234.5", "0", "000", "12.345", "３０００円", "٣", "۵", "每季", "每年", "每月", "每周", "每半年", "半年", "季付", "年付", "月付", "monthly", "weekly", "yearly", "annual", "quarterly", "a month", "per year", "every 2 weeks", "every 6 months", "every 3 years", "每3個月", "每 2 周", "3か月ごと",
    "2週間ごと", "毎月", "毎年", "月額", "年額", "/ year", "/mo", "/月", "／年", "每0个月", "every 99 weeks", "1月19日", "12月26日", "2月31日", "2026年2月31日", "2027-03-05", "2027/3/5", "2031.12.1", "2099-1-1", "19号", "31号", "每月31号", "每月15日", "1/8", "1/15", "25/12", "3/3", "13/13", "明天", "後天",
    "后天", "今天", "明日", "明後日", "あさって", "10天后", "3日後", "٣天后", "in 10 days", "tomorrow", "starting tomorrow", "today", "Jan 19", "19 Jan", "January 6, 2027", "6th of March", "on the 3rd", "the 31st", "Feb 30", "Sept 5", "31 Dec 2028", "Next payment", "renews on", "下次扣款日期", "扣款", "续费", "次回の請求日", "，", ",",
    "：", ":", "。", "|", "、", "Pro", "Max 20x", "家庭版", "2TB", "№5", "A", "x", "é", "Ñandú",
];
const WORDS: &[&str] = &[
    "Notion", "my", "Promotion", "PROMOTION", "工具", "YouTube", "Premium", "GitHub", "账号", "愛奇藝", "爱奇艺", "大會員", "會", "體驗", "臺灣", "Ｃｌａｕｄｅ", "ﬁne", "Straße", "İstanbul", "ışık", "Ødegård", "naïve", "Å", "ﾌｧﾐﾘｰ", "１２３", "²", "…", "—", "–", "−", "’", "\u{A0}", "\u{202F}", "\u{3000}", "ǅ", "ΑΣ", "ς", "한국어", "가",
    "e\u{301}", "№", "㍿", "℃", "Å", "Dž", "後", "后", "裡", "里", "麵", "髮", "發", "乾", "隻", "只",
];
const DIGITS: &[&str] = &["0", "1", "2", "5", "9", "12", "300", "4500", "999999999999", ".", ".", ",", "，", "．", "３", "０", " ", "-", "+", "a", "¥", "00", ".5", ".99", ".995", "1e5", "　", "\u{A0}", "٣"];

fn subscription(d: &mut Dice, now: Moment, zone: &Table) -> Subscription {
    let today = Day::of(now, zone);
    let cycle = if d.one_in(6) { Cycle::new(1 + d.to(14), d.pick(&[Unit::Week, Unit::Month, Unit::Year])) } else { d.pick(&CYCLES) };
    let far = match d.to(4) {
        0 => d.to(60) - 30,
        1 => -d.to(400),
        2 => -d.to(4000),
        _ => d.to(500),
    };
    let mut anchor = today + far;
    if d.one_in(3) {
        let p = anchor.parts();
        anchor = Day::clamped(p.year, p.month, 28 + d.to(4));
    }
    let mut s = Subscription::new(d.pick(&["Claude Pro", "健身房", "iCloud+", "a\"b\\c/d", "é"]), money::parse(d.pick(&["20", "9.99", "35.88", "300", "1490", "0.01", "123456789.99"])).unwrap(), d.pick(&["USD", "USD", "CNY", "JPY", "EUR", "TRY", "XYZ"]), cycle, anchor, vec![]);
    s.leads = [30, 14, 7, 5, 3, 2, 1, 0].into_iter().filter(|_| d.one_in(3)).collect();
    s.leads.retain(|l| *l < cycle.shortest_days());
    if d.one_in(3) { s.leads = vec![3, 1] }
    if d.one_in(4) { s.month_day = Some(28 + d.to(4)); }
    s.trial = d.one_in(4);
    let next = s.next(today);
    let near = |d: &mut Dice| s.charge((next.index + d.pick(&[0, 0, 0, -1, -1, 1])).max(0)).day;
    let (handled, paid, told, snooze) = (near(d), near(d), near(d), near(d));
    if d.one_in(5) { s.handled = Some(handled); }
    if d.one_in(5) { s.paid = Some(paid); }
    if d.one_in(3) { s.told = Some(Told { due: told, on: told - d.pick(&[30, 14, 7, 3, 2, 1, 0]) }); }
    if d.one_in(4) { s.snooze = Some(Snooze { due: snooze, until: now + d.to(200_000) - 100_000 }); }
    if d.one_in(10) { s.ended = Some(today - d.to(50)); }
    let ago = d.pick(&[900_000, 90_000_000]);
    if d.one_in(2) { s.since = Some(now - d.to(ago)); }
    s
}

/// 手改过、改坏过的文件
fn file(d: &mut Dice) -> String {
    let id = |d: &mut Dice| format!("\"0000000{}-0000-4000-8000-00000000000{}\"", d.to(3), d.to(4));
    let (day, stamp) = (["\"2026-12-25\"", "\"2027-02-28\"", "\"2024-02-29\"", "\"2031-01-31\""], ["\"2026-12-25T01:00:00Z\"", "\"2027-06-01T23:59:59Z\""]);
    let mut subs = vec![];
    for _ in 0..d.to(4) {
        let mut f = vec![];
        if !d.one_in(60) { f.push(format!("\"anchor\":{}", if d.one_in(60) { "\"2026-02-30\"" } else { d.pick(&day) })); }
        f.push(format!("\"id\":{}", id(d)));
        if !d.one_in(4) { f.push(format!("\"name\":{}", d.pick(&["\"A\"", "\"健身房\"", "\"\"", "null", "\"a\\\"b\\\\c/d\\u00e9\""]))); }
        if !d.one_in(4) { f.push(format!("\"amount\":{}", d.pick(&["\"9.99\"", "\"300\"", "\"-5\"", "\"NaN\"", "\"\"", "\"1.50\"", "\"0.333\"", "\"12abc\"", "\"1,000\"", "\" 5\"", "null", "\"+3\"", "\".5\"", "\"5.\""]))); }
        if d.one_in(3) { f.push(format!("\"currency\":{}", d.pick(&["\"USD\"", "\"CNY\"", "\"abc\""]))); }
        if !d.one_in(3) { f.push(format!("\"cycle\":{}", d.pick(&[r#"{"count":1,"unit":"month"}"#, r#"{"count":2,"unit":"week"}"#, r#"{"count":-3,"unit":"month"}"#, r#"{"count":400,"unit":"year"}"#, r#"{"count":3.0,"unit":"month"}"#, r#"{"unit":"month","count":6,"x":1}"#]))); }
        if d.one_in(90) { f.push(d.pick(&[r#""cycle":{"count":1}"#, r#""cycle":{"count":1,"unit":"day"}"#, r#""trial":1"#, r#""leads":["3"]"#, r#""name":5"#, r#""amount":9.99"#, r#""since":"昨天""#, r#""told":{"due":"2026-12-25"}"#]).into()); }
        // 同一个键写两遍，两边取的不一样；没有程序会这样写，不出这种题
        let key = |s: &String| s.split_once(':').map(|(k, _)| k.to_owned());
        if d.one_in(4) { f.push(format!("\"monthDay\":{}", d.pick(&["31", "0", "77", "null", "30"]))); }
        if d.one_in(3) { f.push(format!("\"trial\":{}", d.pick(&["true", "false"]))); }
        if d.one_in(2) { f.push(format!("\"leads\":{}", d.pick(&["[3,1]", "[1,3,3,14]", "[-1,400]", "[]", "[27,28,29]", "[6,7,8]", "[9223372036854775807,0]"]))); }
        if d.one_in(2) { f.push(format!("\"card\":{}", if d.one_in(2) { id(d) } else { d.pick(&["\"Visa 1234\"", "\"招行 Visa 1234\"", "\"visa ••1234\"", "\"\"", "\"工行 信用卡 1234\"", "\"PayPal\"", "\"Visa 信用卡 1234\"", "null"]).into() })); }
        for k in ["handled", "paid", "ended"] { if d.one_in(5) { f.push(format!("\"{k}\":{}", d.pick(&day))); } }
        if d.one_in(5) { f.push(format!("\"snooze\":{{\"due\":{},\"until\":{}}}", d.pick(&day), d.pick(&stamp))); }
        if d.one_in(5) { f.push(format!("\"told\":{{\"due\":{},\"on\":{}}}", d.pick(&day), d.pick(&day))); }
        if d.one_in(3) { f.push(format!("\"since\":{}", d.pick(&stamp))); }
        let mut seen = std::collections::HashSet::new();
        f.retain(|x| seen.insert(key(x)));
        subs.push(format!("{{{}}}", f.join(",")));
    }
    let cards: Vec<_> = (0..d.to(4)).map(|_| format!(r#"{{"id":{},"brand":{},"kind":{},"last4":{},"group":{}}}"#, id(d), d.pick(&["\"visa\"", "\"VISA\"", "\"我的 4111 1111 1111 1234\"", "5", "\"\""]), d.pick(&["\"credit\"", "\"gold\"", "null", "3"]), d.pick(&["\"1234\"", "\"12\"", "1234", "\"4111111111111234\""]), d.pick(&["\"招行\"", "\"\"", "null"]))).collect();
    let mut settings = vec![];
    let options: [(&str, &[&str]); 14] = [
        ("leads", &[r#"{"month":[5]}"#, r#"{"month":"x"}"#, r#"{"other":[2,1],"trial":[]}"#]), ("remindAt", &["600", "-5", "99999", "\"x\"", "600.5"]), ("quiet", &["false", "true", "0"]), ("noteStyle", &["\"system\"", "\"cat\"", "\"dog\""]),
        ("coat", &["\"cream\"", "\"apricot\"", "\"grey\"", "\"calico\""]), ("showCat", &["false"]), ("theme", &["\"dark\"", "\"blue\""]), ("showCount", &["true"]), ("mailDetails", &["false", "null"]), ("autoPictures", &["true"]),
        ("muted", &["[\"a@example.com\"]", "[1]", "[]"]), ("language", &["\"ja\"", "\"system\""]), ("setupSeen", &["true"]), ("autoUpdate", &["false"]),
    ];
    for (k, v) in options { if d.one_in(5) { settings.push(format!("\"{k}\":{}", d.pick(v))); } }
    let version = d.pick(&["\"version\":1,", "\"version\":2,", "\"version\":2,", "", "\"version\":3,", "\"version\":null,"]);
    let cards = if d.one_in(3) { String::new() } else { format!("\"cards\":[{}],", cards.join(",")) };
    let whole = format!("{{{version}{cards}\"subscriptions\":[{}],\"settings\":{{{}}}}}", subs.join(","), settings.join(","));
    match d.to(200) {
        0 => whole[..whole.len() - 1].into(),
        1 => "[]".into(),
        2 => r#"{"version":2}"#.into(),
        3 => r#"{"version":2,"subscriptions":[],"settings":5}"#.into(),
        _ => whole,
    }
}

fn show(c: Option<Charge>) -> String { c.map_or("nil".into(), |c| format!("{}:{}:{}", c.index, c.day.iso(), if c.trial_end { "t" } else { "-" })) }
fn status(s: Status) -> String {
    let c = |c| show(Some(c));
    match s {
        Status::Due(a) => format!("due {}", c(a)),
        Status::Waiting(a) => format!("waiting {}", c(a)),
        Status::Handled(a) => format!("handled {}", c(a)),
        Status::Paid(a, b) => format!("paid {} {}", c(a), c(b)),
        Status::Passed(a, b) => format!("passed {} {}", c(a), c(b)),
        Status::Ended(d) => format!("ended {}", d.iso()),
    }
}
fn or_nil<T: Display>(v: Option<T>) -> String { v.map_or("nil".into(), |v| v.to_string()) }
fn totals(t: &[Total]) -> String { t.iter().map(|(c, a)| money::text(*a, c)).collect::<Vec<_>>().join("+") }
fn encoded(db: &Database) -> serde_json::Value { serde_json::from_str(&db.encode()).unwrap() }
fn one(s: &Subscription) -> String { encoded(&Database { subscriptions: vec![s.clone()], ..Database::default() })["subscriptions"][0].to_string() }

fn subscriptions(f: &[&str], zones: &[Table]) -> String {
    let n = |i: usize| f[i].parse::<i64>().unwrap();
    let (zone, now, seed) = (&zones[n(1) as usize], n(2), n(5));
    let plan = Plan { remind_at: n(3), quiet: f[4] == "1", zone };
    let all = Database::decode(f[6].as_bytes()).unwrap().subscriptions;
    let today = Day::of(now, zone);
    let popped = (seed % 3 == 0).then_some(today);
    let tell = |r: &Reminder| format!("{}/{}/{}/{}", all.iter().position(|s| s.id == r.subscription).unwrap(), show(Some(r.charge)), r.date, or_nil(r.reached.map(Day::iso)));
    let list = |r: &[Reminder], with: &str| r.iter().map(tell).collect::<Vec<_>>().join(with);
    let mut out = vec![today.iso()];
    for s in &all {
        let next = s.next(today);
        out.push(status(s.status(today)));
        out.extend([Some(next), Some(s.coming(today)), s.payable(today, None), s.payable(today, Some(next.day)), s.payable(today, Some(s.charge(next.index + 1).day)), s.settled(today)].map(show));
        out.push(plan.later(next, now).iter().map(|(l, at)| format!("{}@{at}", if *l == Later::TwoHours { "2h" } else { "tomorrow" })).collect::<Vec<_>>().join(" "));
        for k in 0..7 {
            let mut c = s.clone();
            match k {
                0 => c.set_cycle(CYCLES[(seed % 7) as usize], today, now),
                1 => c.set_trial(seed % 2 == 0, today, now),
                2 => c.set_date(today + seed % 40 - 5, now),
                3 => c.revive(now),
                4 => {
                    let done = c.graduate(today, &[3, 1], vec![7, 1]);
                    out.push(done.to_string());
                }
                5 => c.pay(c.coming(today)),
                _ => {
                    if let Some(r) = plan.due(std::slice::from_ref(s), now).first() { plan.tell(&mut c, r, now, popped); }
                }
            }
            out.push(one(&c));
        }
    }
    let due = plan.due(&all, now);
    out.push(list(&due, " "));
    let shown: Vec<_> = due.iter().enumerate().map(|(i, r)| Shown { id: r.subscription, due: r.charge.day, at: r.date - i as i64 % 2 }).collect();
    out.push(list(&plan.covered(&due, &shown), " "));
    out.push(plan.upcoming(&all, now, 400, 8).iter().map(|(at, r)| format!("{at}={}", list(r, ","))).collect::<Vec<_>>().join(" "));
    out.push(totals(&reminders::upcoming_total(&all, today, 30)));
    out.push(totals(&reminders::yearly_total(all.iter().filter(|s| s.ended.is_none()))));
    out.join("|")
}

fn answer(f: &[&str], zones: &[Table]) -> String {
    let n = |i: usize| f[i].parse::<i64>().unwrap();
    match f[0] {
        "D" => {
            let d = Day::new(n(1), n(2), n(3));
            let p = d.parts();
            format!("{} {}-{}-{} {} {} {} {} {}", d.0, p.year, p.month, p.day, d.weekday(), d.iso(), d.adding_months(n(4)).iso(), Day::clamped(p.year, p.month + n(4), 31).iso(), Day::parse(&d.iso()) == Some(d))
        }
        "I" => or_nil(Day::parse(f[1]).map(Day::iso)),
        "Z" => {
            let z = &zones[n(1) as usize];
            let t = Day(n(2)).at(n(3), z);
            format!("{t} {} {} {} {}", Day::of(t, z).iso(), minute(t, z), reminders::is_quiet(t, z), reminders::after_quiet(t, z))
        }
        "M" => or_nil(money::parse(f[2]).map(|a| format!("{}|{}|{}", money::text(a, f[1]), money::plain_text(a, f[1]), a.plain()))),
        "C" => format!("{}|{}|{}", card::tail(f[1]), card::safe(f[1]), or_nil(Card::read(f[1]).map(|c| format!("{}|{}|{}|{}|{}", c.brand(), c.kind.map_or("", |k| k.key()), c.last4(), c.group(), c.is_complete())))),
        "Q" => or_nil(QuickLine::read(f[2], Day::parse(f[1]).unwrap()).map(|q| {
            let unit = ["week", "month", "year"][q.cycle.unit as usize];
            format!("{}|{}|{}|{}|{} {unit}|{}|{}|{}", q.name, or_nil(q.brand), or_nil(q.amount.map(|a| a.plain())), or_nil(q.currency), q.cycle.count, q.says_cycle, or_nil(q.day.map(Day::iso)), q.month_day.unwrap_or(0))
        })),
        "P" => format!("{}|{}", plain(f[1]), or_nil(brands::matching(f[1]).map(|b| b.key))),
        "S" => subscriptions(f, zones),
        "B" => match Database::decode(f[1].as_bytes()) {
            Ok(db) => {
                let mut v = encoded(&db);
                // 只有这一版才有的几项不比
                let own = v["settings"].as_object_mut().unwrap();
                own.retain(|k, _| !k.starts_with("win"));
                let mac = own.get("scanKey").cloned().unwrap_or_else(|| "6144-1".into());
                own.insert("scanKey".into(), mac);
                let mut text = v.to_string();
                for m in Pattern::new("[0-9A-F]{8}(?:-[0-9A-F]{4}){3}-[0-9A-F]{12}").all(&text).into_iter().rev() { if !f[1].contains(&m.groups[0]) { text.replace_range(m.start..m.end, "new"); } }
                text
            }
            Err(Problem::Newer) => "newer".into(),
            Err(Problem::Broken(_)) => "broken".into(),
        },
        "A" => bills::answer(f),
        _ => mail::answer(f),
    }
}

fn cases(count: i64, seed: u64, zones: &[Table], only_bills: bool, out: &mut impl Write) -> io::Result<()> {
    let d = &mut Dice(seed);
    for _ in 0..count {
        if only_bills || d.one_in(20) { writeln!(out, "{}", bills::case(d))?; continue; }
        if d.one_in(2) { writeln!(out, "{}", mail::case(d))?; continue; }
        let zone = d.to(zones.len() as i64);
        // 时间落在 2016 到 2036 年之间
        let now = 1_451_606_400 + d.to(631_152_000);
        match d.to(10) {
            0 => writeln!(out, "D\t{}\t{}\t{}\t{}", 1800 + d.to(500), 1 + d.to(12), 1 + d.to(28), d.to(400) - 200)?,
            1 if d.one_in(4) => writeln!(out, "I\t{}", d.say(&["2026", "2027", "-", "-", "02", "2", "12", "13", "29", "30", "31", "0", "+5", "x", "1", "99999999999999999999"], 6, &["-", "-", "-", ""]))?,
            1 => {
                // 一半落在换时的前后两天
                let z = &zones[zone as usize].0;
                let day = if d.one_in(2) && z.len() > 1 { Day::of(z[d.to(z.len() as i64) as usize].0, &zones[zone as usize]) + d.to(5) - 2 } else { Day::of(now, &zones[zone as usize]) };
                writeln!(out, "Z\t{zone}\t{}\t{}", day.0.max(14_700), d.to(1440))?;
            }
            2 => writeln!(out, "M\t{}\t{}", d.pick(&["USD", "CNY", "JPY", "XYZ", "HKD", "KRW", "RUB"]), d.say(DIGITS, 5, &[""]))?,
            3 => writeln!(out, "C\t{}", d.say(CARDS, 6, &["", " ", " ", " "]))?,
            4 | 5 => writeln!(out, "Q\t{}\t{}", Day::of(now, &zones[0]).iso(), d.say(QUICK, 6, &["", " ", " ", " "]))?,
            6 => writeln!(out, "P\t{}", d.say(WORDS, 6, &["", " ", " "]))?,
            7 => writeln!(out, "B\t{}", file(d))?,
            _ => {
                let mut db = Database::default();
                for _ in 0..1 + d.to(3) { db.subscriptions.push(subscription(d, now, &zones[zone as usize])); }
                let remind = if d.one_in(2) { d.to(1440) } else { d.pick(&[540, 540, 0, 510, 509, 1379, 1380, 1439]) };
                writeln!(out, "S\t{zone}\t{now}\t{remind}\t{}\t{}\t{}", d.to(2), d.to(1000), encoded(&db))?;
            }
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let zones: Vec<_> = std::fs::read_to_string(&args[2])?
        .lines()
        .map(|l| Table(l.split_once('\t').unwrap().1.split(',').map(|p| p.split_once(':').unwrap()).map(|(t, o)| (t.parse().unwrap(), o.parse().unwrap())).collect()))
        .collect();
    let mut out = BufWriter::new(io::stdout().lock());
    if args[1] == "cases" { return cases(args[3].parse().unwrap(), args[4].parse().unwrap(), &zones, args.get(5).is_some_and(|a| a == "bills"), &mut out); }
    for line in io::stdin().lock().lines() { writeln!(out, "{}", answer(&line?.split('\t').collect::<Vec<_>>(), &zones))?; }
    Ok(())
}
