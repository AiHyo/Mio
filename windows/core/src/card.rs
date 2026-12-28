use std::sync::LazyLock;

use crate::icu::{Match, Pattern, digit, plain, trim, words};
use crate::id::Id;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Credit,
    Debit,
    Virtual,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Credit, Self::Debit, Self::Virtual];
    pub fn key(self) -> &'static str {
        match self {
            Self::Credit => "credit",
            Self::Debit => "debit",
            Self::Virtual => "virtual",
        }
    }
    pub fn read(key: &str) -> Option<Self> { Self::ALL.into_iter().find(|k| k.key() == key) }
}

/// 一张常用的卡。只记种类、末四位和分组。完整卡号写在哪一格都存不进来，只留末四位
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Card {
    pub id: Id,
    /// 内置图标的键，如 visa；自己写的就是原文
    brand: String,
    pub kind: Option<Kind>,
    last4: String,
    group: String,
}

pub(crate) type Marks<K> = Vec<(K, Pattern)>;

/// 整个卡号：连着写的，或者照卡面那样一组一组隔开的。网页上复制来的，隔开的常常不是普通空格
fn full() -> String {
    let gap = r"[\s\p{Pd}\p{Cf}.·]{1,3}";
    r"(?<!\d)(?:\d{13,19}|\d{4}(?:_\d{4}){2}_\d{1,7}(?:_\d{3}(?![\d/]))?|\d{4}_\d{6}_\d{3,5}|\d{6}_\d{7,13})(?!\d)".replace('_', gap)
}
static WHOLE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(&full()));

fn marks<K>(list: impl IntoIterator<Item = (K, &'static str)>) -> Marks<K> {
    list.into_iter().map(|(k, w)| (k, Pattern::new(&format!("(?i)(?<![a-z])(?:{w})(?![a-z])")))).collect()
}
/// 卡上的标志和它在图标表里的键
pub(crate) static MARKS: LazyLock<Marks<&'static str>> = LazyLock::new(|| {
    marks([
        ("visa", "visa"),
        ("mastercard", "master ?card|万事达卡?|萬事達卡?"),
        ("unionpay", "union ?pay|银联卡?|銀聯卡?"),
        ("amex", "american express|amex|(?:美国|美國)?(?:运通|運通)卡?"),
        ("jcb", "jcb"),
        ("discover", "discover"),
    ])
});
pub(crate) static KINDS: LazyLock<Marks<Kind>> = LazyLock::new(|| {
    marks([
        (Kind::Credit, "credit(?: card)?|信用卡?|貸記卡?|贷记卡?|クレジット(?:カード)?"),
        (Kind::Debit, "debit(?: card)?|借[记記]卡?|[储儲]蓄卡?|デビット(?:カード)?"),
        (Kind::Virtual, "virtual(?: card)?|prepaid(?: card)?|[虚虛][拟擬]卡?|[预預]付卡?|バーチャル(?:カード)?"),
    ])
});
/// 第一组是“尾号”或星号，第二组是数字：整个卡号，或者单独的四位。有效期、手机号都不算
static TAILS: LazyLock<Pattern> = LazyLock::new(|| {
    let mask = "[•·*＊#…]";
    let sign = r"(?:ending in|尾[号號]|末四[位码碼])[\s:：]*(?:_|[\sx.-])*|(?<!\d)\d{4}[ -]?(?:\d\d)?[ -]?(?:_|x){2}(?:_|[\sx.-])*|(?<!\d|_|x)(?:_|\.{2}|(?<![a-z])x{2})(?:_|[\sx.-])*".replace('_', mask);
    Pattern::new(&format!(
        r"(?i)(?:({sign})|(?<!\d|(?<!\d)\d{{1,2}}/|{mask})(?<!(?:期限|有效期|到期|exp|expires|valid)[\s:：]{{0,3}}))({}|\d{{4}})(?!\d|/\d{{1,2}}(?!\d)|\s*[年月])",
        full()
    ))
});
static PHONE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"(?<!\d)1\d\d[ -]?(?:\d{4}|[•·*＊xX]{4})[ -]?\d{4}(?!\d)"));
static YEAR: LazyLock<Pattern> = LazyLock::new(|| Pattern::new("^20[2-4][0-9]$"));

fn find<K: Copy>(table: &Marks<K>, s: &str) -> Option<(K, Match)> { table.iter().find_map(|(k, p)| p.first(s).map(|m| (*k, m))) }

/// 提到了哪一种。提到两种的说不准，算没有
pub(crate) fn only<K: Copy>(table: &Marks<K>, s: &str) -> Option<K> {
    let mut all = table.iter().filter(|(_, p)| p.hits(s)).map(|(k, _)| *k);
    all.next().filter(|_| all.next().is_none())
}

fn numbers(s: &str) -> Vec<char> { s.chars().filter(|c| digit(*c).is_some()).collect() }
fn last_four(s: &str) -> String {
    let n = numbers(s);
    n[n.len().saturating_sub(4)..].iter().collect()
}

/// 只留四位数字。多打一位的不理；把整个卡号粘进来的，只要最后四位
pub fn tail(text: &str) -> String {
    let d: String = plain(text).chars().filter(char::is_ascii_digit).collect();
    if d.len() > 5 { d[d.len() - 4..].into() } else { d[..d.len().min(4)].into() }
}

pub fn safe(text: &str) -> String {
    let mut out = text.to_owned();
    for m in WHOLE.all(text).into_iter().rev() { out.replace_range(m.start..m.end, &last_four(&m.groups[0])); }
    out
}

/// 自己写的“VISA”“万事达”，就是内置的那几种
fn named(text: &str) -> String {
    let s = safe(text);
    let t = trim(&s);
    let key = MARKS.iter().find(|(_, p)| p.first(t).is_some_and(|m| m.start == 0 && m.end == t.len())).map(|(k, _)| (*k).to_owned());
    key.unwrap_or(s)
}

impl Card {
    pub fn new(brand: &str, kind: Option<Kind>, last4: &str, group: &str) -> Self { Self { id: Id::new(), brand: named(brand), kind, last4: tail(last4), group: safe(group) } }

    pub fn brand(&self) -> &str { &self.brand }
    pub fn last4(&self) -> &str { &self.last4 }
    pub fn group(&self) -> &str { &self.group }
    pub fn set_brand(&mut self, text: &str) { self.brand = named(text); }
    pub fn set_last4(&mut self, text: &str) { self.last4 = tail(text); }
    pub fn set_group(&mut self, text: &str) { self.group = safe(text); }

    /// PayPal 这样的没有卡号
    pub fn is_complete(&self) -> bool { if self.last4.is_empty() { !trim(&self.brand).is_empty() } else { self.last4.len() == 4 } }
    /// 指的是同一张卡。种类或分组写得不一样的，宁可算两张
    pub fn same(&self, c: &Self) -> bool {
        self.alike(c) && (self.kind.is_none() || c.kind.is_none() || self.kind == c.kind) && (self.group.is_empty() || c.group.is_empty() || self.group == c.group)
    }
    pub(crate) fn alike(&self, c: &Self) -> bool { self.last4 == c.last4 && self.brand.to_lowercase() == c.brand.to_lowercase() }
    /// 是哪家的网络。自己起的名字里看不出来，就是空的
    pub(crate) fn network(&self) -> Option<&'static str> { find(&MARKS, &self.brand).map(|(k, _)| k) }

    /// 以前随手写的一行字，如“招行 Visa 1234”。拆得准的才拆，拿不准的整句当种类，一个字都不丢
    pub fn read(text: &str) -> Option<Self> {
        let whole = trim(text);
        if whole.is_empty() { return None; }
        // 有好几串四位数的，像年份的不算；还剩两串，就分不清哪个是尾号
        let phones = PHONE.all(whole);
        let mut tails: Vec<_> = TAILS.all(whole).into_iter().filter(|t| !phones.iter().any(|p| p.start < t.end && t.start < p.end)).collect();
        if tails.len() > 1 { tails.retain(|t| !(t.groups[1].is_empty() && YEAR.hits(&plain(&t.groups[2])))); }
        if tails.len() > 1 || MARKS.iter().filter(|(_, p)| p.hits(whole)).count() > 1 { return Some(Self::new(whole, None, "", "")); }
        let mut rest = whole.to_owned();
        let mut card = Self::new("", None, "", "");
        if let Some(m) = tails.first() {
            card.last4 = tail(&last_four(&m.groups[2]));
            rest.replace_range(m.start..m.end, " ");
        }
        if let Some((key, m)) = find(&MARKS, &rest) {
            card.brand = key.into();
            rest.replace_range(m.start..m.end, " ");
        }
        if let Some((k, m)) = find(&KINDS, &rest) {
            card.kind = Some(k);
            rest.replace_range(m.start..m.end, " ");
        }
        let rest = words(&rest).trim_matches(|c: char| c.is_whitespace() || "\u{200B},，、;；:：·•()（）[]【】#＊*-–—_/|.。…".contains(c)).to_owned();
        if card.brand.is_empty() { card.brand = rest.clone() } else { card.group = rest.clone() }
        if card.last4.is_empty() && (card.brand.is_empty() || card.brand == rest && card.kind.is_none()) { return Some(Self::new(whole, None, "", "")); }
        (card.brand, card.group) = (named(&card.brand), safe(&card.group));
        Some(card)
    }
}
