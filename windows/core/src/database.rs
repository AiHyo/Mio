use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value, json};

use crate::card::{self, Card, Kind};
use crate::day::{Day, read_stamp, stamp};
use crate::id::Id;
use crate::money::Amount;
use crate::subscription::{Cycle, Snooze, Subscription, Told, Unit};

/// 这一版能读写的格式，和 Mac 版同一个号。以后改了格式就加一
pub const VERSION: i64 = 2;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// 更新版本的 Mio 写的
    Newer,
    Broken(String),
}

macro_rules! choices {
    ($(#[$note:meta])* $name:ident { $($case:ident = $key:literal),* }) => {
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name { $($case),* }
        impl $name {
            pub const ALL: &[Self] = &[$(Self::$case),*];
            pub fn key(self) -> &'static str { match self { $(Self::$case => $key),* } }
            pub fn read(key: &str) -> Option<Self> { match key { $($key => Some(Self::$case),)* _ => None } }
        }
    };
}
choices!(NoteStyle { Cat = "cat", System = "system" });
choices!(
    /// 花色：小灰耳、奶油、杏色虎斑、蓝灰
    Coat { Patch = "patch", Cream = "cream", Apricot = "apricot", Grey = "grey" }
);
choices!(Theme { Light = "light", Dark = "dark", Auto = "auto" });

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    /// 新建订阅时默认提前几天提醒
    pub leads: BTreeMap<String, Vec<i64>>,
    /// 每天几点提醒，从零点起的分钟数
    pub remind_at: i64,
    pub quiet: bool,
    pub note_style: NoteStyle,
    pub coat: Coat,
    pub show_cat: bool,
    pub theme: Theme,
    pub show_count: bool,
    /// 新邮件通知里写发件人、标题和摘要；关掉只说有新邮件
    pub mail_details: bool,
    pub primary_only: bool,
    /// 点开信就自动取网上的图。默认不取：一取，对方就知道有人在看，还看得到网络地址
    pub auto_pictures: bool,
    pub muted: Vec<String>,
    /// Gmail 地址。密码只在凭据管理器里。
    pub mail_account: Option<String>,
    /// 界面语言，例如 zh-Hans、en-US；“system” 是跟随系统
    pub language: String,
    /// Windows 上打开面板、识别账单的全局快捷键，存成“修饰键-按键”，空的表示不要
    pub hotkey: Option<String>,
    pub scan_key: String,
    /// Mac 版的快捷键，编号不通用，只替它保管：备份拿回 Mac 上还在
    pub mac_hotkey: Option<String>,
    pub mac_scan_key: Option<String>,
    /// 首页那张“让提醒更可靠”已经关掉了
    pub setup_seen: bool,
    /// 每天看一次有没有新版
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let leads: [(&str, &[i64]); 5] = [("month", &[3, 1]), ("quarter", &[7, 1]), ("half", &[7, 1]), ("year", &[14, 3, 1]), ("trial", &[3, 1])];
        Self {
            leads: leads.into_iter().map(|(k, v)| (k.to_owned(), v.to_vec())).collect(),
            remind_at: 9 * 60,
            quiet: true,
            note_style: NoteStyle::Cat,
            coat: Coat::Patch,
            show_cat: true,
            theme: Theme::Auto,
            show_count: false,
            mail_details: true,
            primary_only: true,
            auto_pictures: false,
            muted: vec![],
            mail_account: None,
            language: "zh-Hans".into(),
            hotkey: None,
            scan_key: String::new(),
            mac_hotkey: None,
            mac_scan_key: None,
            setup_seen: false,
            auto_update: true,
        }
    }
}

impl Settings {
    pub fn default_leads(&self, cycle: Cycle, trial: bool) -> Vec<i64> {
        let days = cycle.shortest_days();
        let fallback: &[i64] = if days > 100 {
            &[7, 1]
        } else if days > 7 {
            &[3, 1]
        } else {
            &[1]
        };
        let list = self.leads.get(if trial { "trial" } else { cycle.key() }).map_or(fallback, Vec::as_slice);
        let mut out: Vec<_> = list.iter().copied().filter(|l| (0..days).contains(l)).collect();
        out.sort_unstable_by(|a, b| b.cmp(a));
        out
    }

    /// 每一项都可以缺，缺了、写坏了用默认值
    fn read(value: &Value) -> Result<Self, Problem> {
        let m = Fields::of(value, "settings")?;
        let mut s = Self::default();
        let (yes, word) = (|k: &str, fallback: bool| m.value(k).and_then(Value::as_bool).unwrap_or(fallback), |k: &str| m.value(k).and_then(Value::as_str));
        if let Some(given) = m.value("leads").and_then(Value::as_object).and_then(|o| o.iter().map(|(k, v)| Some((k.clone(), whole_list(v)?))).collect::<Option<Vec<_>>>()) { s.leads.extend(given); }
        s.remind_at = m.value("remindAt").and_then(whole).unwrap_or(s.remind_at).clamp(0, 24 * 60 - 1);
        s.quiet = yes("quiet", s.quiet);
        s.note_style = word("noteStyle").and_then(NoteStyle::read).unwrap_or(s.note_style);
        s.coat = word("coat").and_then(Coat::read).unwrap_or(s.coat);
        s.show_cat = yes("showCat", s.show_cat);
        s.theme = word("theme").and_then(Theme::read).unwrap_or(s.theme);
        s.show_count = yes("showCount", s.show_count);
        s.mail_details = yes("mailDetails", s.mail_details);
        s.primary_only = yes("primaryOnly", s.primary_only);
        s.auto_pictures = yes("autoPictures", s.auto_pictures);
        s.muted = m.value("muted").and_then(Value::as_array).and_then(|a| a.iter().map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
        s.mail_account = word("mailAccount").map(str::to_owned);
        s.language = word("language").map_or(s.language, str::to_owned);
        s.hotkey = word("winHotkey").map(str::to_owned);
        s.scan_key = word("winScanKey").map_or(s.scan_key, str::to_owned);
        s.mac_hotkey = word("hotkey").map(str::to_owned);
        s.mac_scan_key = word("scanKey").map(str::to_owned);
        s.setup_seen = yes("setupSeen", s.setup_seen);
        s.auto_update = yes("autoUpdate", s.auto_update);
        Ok(s)
    }

    fn write(&self) -> Value {
        let mut out = json!({
            "leads": self.leads, "remindAt": self.remind_at, "quiet": self.quiet, "noteStyle": self.note_style.key(), "coat": self.coat.key(), "showCat": self.show_cat,
            "theme": self.theme.key(), "showCount": self.show_count, "mailDetails": self.mail_details, "primaryOnly": self.primary_only, "autoPictures": self.auto_pictures,
            "muted": self.muted, "language": self.language, "setupSeen": self.setup_seen, "autoUpdate": self.auto_update, "winScanKey": self.scan_key,
        });
        let optional = [("mailAccount", &self.mail_account), ("winHotkey", &self.hotkey), ("hotkey", &self.mac_hotkey), ("scanKey", &self.mac_scan_key)];
        for (k, v) in optional { if let Some(v) = v { out[k] = json!(v); } }
        out
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Database {
    pub subscriptions: Vec<Subscription>,
    pub cards: Vec<Card>,
    pub settings: Settings,
}

impl Database {
    /// 同一张已经有了，就用原来那张。好几张都说得通的不猜，另存一张
    pub fn keep(&mut self, card: &Card) -> Id {
        let alike: Vec<_> = (0..self.cards.len()).filter(|i| self.cards[*i].same(card)).collect();
        let exact = alike.iter().copied().find(|i| self.cards[*i].kind == card.kind && self.cards[*i].group() == card.group());
        if let Some(i) = exact.or(if let [only] = alike[..] { Some(only) } else { None }) {
            let kept = &mut self.cards[i];
            if kept.kind.is_none() { kept.kind = card.kind; }
            if kept.group().is_empty() { kept.set_group(card.group()); }
            return kept.id;
        }
        let mut new = card.clone();
        if self.card(new.id).is_some() { new.id = Id::new(); }
        self.cards.push(new);
        self.cards[self.cards.len() - 1].id
    }

    pub fn card(&self, id: Id) -> Option<&Card> { self.cards.iter().find(|c| c.id == id) }
    pub fn sub(&self, id: Id) -> Option<&Subscription> { self.subscriptions.iter().find(|s| s.id == id) }
    pub fn sub_mut(&mut self, id: Id) -> Option<&mut Subscription> { self.subscriptions.iter_mut().find(|s| s.id == id) }

    /// 页面上写着的这张，是存过的哪一张。信用卡还是借记卡对不上的，多半是当初选错了，照样算；真有两张同号的才靠它分，分不出就不猜
    pub fn card_like(&self, c: &Card) -> Option<&Card> {
        let same: Vec<_> = self
            .cards
            .iter()
            .filter(|k| !c.last4().is_empty() && k.last4() == c.last4() && k.network().zip(c.network()).is_none_or(|(a, b)| a == b))
            .collect();
        let exact: Vec<_> = same.iter().copied().filter(|k| k.kind == c.kind).collect();
        match (&same[..], &exact[..]) {
            ([one], _) => Some(one),
            (_, [one]) if c.kind.is_some() => Some(one),
            _ => None,
        }
    }

    /// 尾号一样，有的写了分组、种类，有的没写：全都对得上才合成一张，对不上就各算各的。看的是全部，和先后没关系
    fn adopt(&mut self, card: &Card, among: &[Card]) -> Id {
        let mut c = card.clone();
        let alike: Vec<_> = among.iter().filter(|a| a.alike(card)).collect();
        let kinds: HashSet<_> = alike.iter().filter_map(|a| a.kind).collect();
        let groups: HashSet<_> = alike.iter().map(|a| a.group()).filter(|g| !g.is_empty()).collect();
        if !c.last4().is_empty() && kinds.len() < 2 && groups.len() < 2 {
            c.kind = kinds.into_iter().next();
            c.set_group(groups.into_iter().next().unwrap_or(""));
        }
        if let Some(same) = self.cards.iter().find(|k| k.alike(&c) && k.kind == c.kind && k.group() == c.group()) { return same.id; }
        self.cards.push(c);
        self.cards[self.cards.len() - 1].id
    }

    pub fn encode(&self) -> String {
        let value = json!({
            "version": VERSION, "settings": self.settings.write(),
            "subscriptions": self.subscriptions.iter().map(write_subscription).collect::<Vec<_>>(),
            "cards": self.cards.iter().map(write_card).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&value).unwrap()
    }

    pub fn decode(text: &[u8]) -> Result<Self, Problem> {
        let value = parse(text)?;
        if age(&value)? > VERSION { return Err(Problem::Newer); }
        Self::read(&value)
    }

    /// 不管是哪一版写的，能读多少读多少
    pub(crate) fn peek(text: &[u8]) -> Result<Self, Problem> { Self::read(&parse(text)?) }

    fn read(value: &Value) -> Result<Self, Problem> {
        let m = Fields::of(value, "文件")?;
        let version = m.opt("version", whole)?.unwrap_or(1);
        let raw = m.opt("subscriptions", |v| v.as_array().cloned())?.ok_or_else(|| broken("没有 subscriptions"))?;
        let mut db = Self { settings: m.value("settings").map(Settings::read).transpose()?.unwrap_or_default(), ..Self::default() };
        db.subscriptions = raw.iter().map(read_subscription).collect::<Result<_, _>>()?;
        // 编号撞了的换一个新的，不然删一条会连着删两条
        let mut seen = HashSet::new();
        for s in &mut db.subscriptions { while !seen.insert(s.id) { s.id = Id::new(); } }
        db.cards = m.opt("cards", |v| v.as_array().cloned())?.unwrap_or_default().iter().map(read_card).collect::<Result<_, _>>()?;
        seen.clear();
        for c in &mut db.cards { while !seen.insert(c.id) { c.id = Id::new(); } }
        if version < 2 {
            // 第 1 版的付款卡是随手写的一行字
            let old = raw.iter().map(|r| Ok(Card::read(Fields::of(r, "订阅")?.text("card")?.unwrap_or_default().as_str()))).collect::<Result<Vec<_>, Problem>>()?;
            let all: Vec<_> = old.iter().flatten().cloned().collect();
            for (i, card) in old.iter().enumerate() { db.subscriptions[i].card = card.as_ref().map(|c| db.adopt(c, &all)); }
        }
        let known: HashSet<_> = db.cards.iter().map(|c| c.id).collect();
        for s in &mut db.subscriptions { s.card = s.card.filter(|c| known.contains(c)); }
        Ok(db)
    }
}

fn broken(what: impl Into<String>) -> Problem { Problem::Broken(what.into()) }

fn parse(text: &[u8]) -> Result<Value, Problem> { serde_json::from_slice(text).map_err(|e| broken(e.to_string())) }

pub(crate) fn age_of(text: &[u8]) -> Result<i64, Problem> { age(&parse(text)?) }
fn age(value: &Value) -> Result<i64, Problem> { Ok(Fields::of(value, "文件")?.opt("version", whole)?.unwrap_or(1)) }

fn whole(v: &Value) -> Option<i64> { v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64)) }
fn whole_list(v: &Value) -> Option<Vec<i64>> { v.as_array()?.iter().map(whole).collect() }

/// 一条记录。缺的和 null 是没有，类型不对是坏了
struct Fields<'a>(&'a Map<String, Value>);
impl<'a> Fields<'a> {
    fn of(v: &'a Value, what: &str) -> Result<Self, Problem> { v.as_object().map(Self).ok_or_else(|| broken(format!("{what}不是一条记录"))) }
    fn value(&self, key: &str) -> Option<&'a Value> { self.0.get(key).filter(|v| !v.is_null()) }
    fn opt<T>(&self, key: &str, read: impl Fn(&Value) -> Option<T>) -> Result<Option<T>, Problem> {
        self.value(key).map(|v| read(v).ok_or_else(|| broken(format!("{key} 写得不对：{v}")))).transpose()
    }
    fn text(&self, key: &str) -> Result<Option<String>, Problem> { self.opt(key, |v| v.as_str().map(str::to_owned)) }
    fn day(&self, key: &str) -> Result<Option<Day>, Problem> { self.opt(key, |v| Day::parse(v.as_str()?)) }
    fn need<T>(&self, key: &str, v: Option<T>) -> Result<T, Problem> { v.ok_or_else(|| broken(format!("没有 {key}"))) }
}

fn read_cycle(v: &Value) -> Option<Cycle> {
    let unit = match v.get("unit")?.as_str()? {
        "week" => Unit::Week,
        "month" => Unit::Month,
        "year" => Unit::Year,
        _ => return None,
    };
    Some(Cycle::new(whole(v.get("count")?)?.min(99), unit))
}

fn read_subscription(value: &Value) -> Result<Subscription, Problem> {
    let m = Fields::of(value, "订阅")?;
    let cycle = m.opt("cycle", read_cycle)?.unwrap_or(Cycle::MONTHLY);
    let mut s = Subscription::new(&m.text("name")?.unwrap_or_default(), Amount::ZERO, &m.text("currency")?.unwrap_or_else(|| "USD".into()), cycle, m.need("anchor", m.day("anchor")?)?, vec![]);
    if let Some(id) = m.opt("id", |v| Id::parse(v.as_str()?))? { s.id = id; }
    s.icon = m.text("icon")?;
    s.amount = m.text("amount")?.and_then(|t| Amount::read(&t)).filter(|a| a.is_positive()).unwrap_or_default();
    s.month_day = m.opt("monthDay", whole)?.filter(|d| (1..=31).contains(d));
    s.trial = m.opt("trial", Value::as_bool)?.unwrap_or(false);
    s.leads = m.opt("leads", whole_list)?.unwrap_or_default().into_iter().filter(|l| *l >= 0 && s.allows(*l)).collect();
    s.leads.sort_unstable_by(|a, b| b.cmp(a));
    s.leads.dedup();
    s.card = m.text("card")?.and_then(|t| Id::parse(&t));
    s.group = m.text("group")?.unwrap_or_default();
    (s.handled, s.paid, s.ended) = (m.day("handled")?, m.day("paid")?, m.day("ended")?);
    s.snooze = m.opt("snooze", |v| Some(Snooze { due: Day::parse(v.get("due")?.as_str()?)?, until: read_stamp(v.get("until")?.as_str()?)? }))?;
    s.told = m.opt("told", |v| Some(Told { due: Day::parse(v.get("due")?.as_str()?)?, on: Day::parse(v.get("on")?.as_str()?)? }))?;
    s.since = m.opt("since", |v| read_stamp(v.as_str()?))?;
    Ok(s)
}

fn write_subscription(s: &Subscription) -> Value {
    let unit = match s.cycle.unit {
        Unit::Week => "week",
        Unit::Month => "month",
        Unit::Year => "year",
    };
    let mut out = json!({
        "id": s.id.to_string(), "name": s.name, "amount": s.amount.plain(), "currency": s.currency, "cycle": { "count": s.cycle.count, "unit": unit },
        "anchor": s.anchor.iso(), "trial": s.trial, "leads": s.leads, "group": s.group,
    });
    let days = [("handled", s.handled), ("paid", s.paid), ("ended", s.ended)].map(|(k, d)| (k, d.map(|d| json!(d.iso()))));
    let rest = [
        ("icon", s.icon.as_ref().map(|i| json!(i))),
        ("monthDay", s.month_day.map(|d| json!(d))),
        ("card", s.card.map(|c| json!(c.to_string()))),
        ("snooze", s.snooze.map(|z| json!({ "due": z.due.iso(), "until": stamp(z.until) }))),
        ("told", s.told.map(|t| json!({ "due": t.due.iso(), "on": t.on.iso() }))),
        ("since", s.since.map(|t| json!(stamp(t)))),
    ];
    for (k, v) in days.into_iter().chain(rest) { if let Some(v) = v { out[k] = v; } }
    out
}

/// 手改坏的一格当没写，不影响别的
fn read_card(value: &Value) -> Result<Card, Problem> {
    let m = Fields::of(value, "卡")?;
    let text = |k| m.value(k).and_then(Value::as_str).unwrap_or("");
    let mut c = Card::new(text("brand"), Kind::read(text("kind")), &card::tail(text("last4")), text("group"));
    if let Some(id) = Id::parse(text("id")) { c.id = id; }
    Ok(c)
}

fn write_card(c: &Card) -> Value {
    let mut out = json!({ "id": c.id.to_string(), "brand": c.brand(), "last4": c.last4(), "group": c.group() });
    if let Some(k) = c.kind { out["kind"] = json!(k.key()); }
    out
}
