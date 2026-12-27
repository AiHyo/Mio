use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg};

use crate::icu::trim;

/// 钱数，精确到小数点后十位的定点数。不用浮点，加多少笔都不走样
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Amount(i128);

const PLACES: u32 = 10;
const ONE: i128 = 10_i128.pow(PLACES);

impl Amount {
    pub const ZERO: Self = Self(0);

    pub fn is_positive(self) -> bool { self.0 > 0 }

    /// 乘再除，除不尽的截到第十位小数
    pub fn scaled(self, times: i64, over: i64) -> Self { Self(self.0 * i128::from(times) / i128::from(over)) }

    /// 读文件里的数。后面跟着别的字就到那里为止，读不出来是空的
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim_start();
        let (negative, t) = match text.strip_prefix('-') {
            Some(t) => (true, t),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
        let tail = t[end..].strip_prefix('.').map_or("", |r| &r[..r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len())]);
        if end == 0 && tail.is_empty() || end > 24 { return None; }
        let whole: i128 = if end == 0 { 0 } else { t[..end].parse().ok()? };
        let part: i128 = format!("{tail:0<10}")[..PLACES as usize].parse().ok()?;
        let value = whole * ONE + part;
        Some(Self(if negative { -value } else { value }))
    }

    /// 存进文件的写法：没有多余的零
    pub fn plain(self) -> String {
        let (whole, part) = (self.0.abs() / ONE, self.0.abs() % ONE);
        let tail = format!("{part:010}");
        let tail = tail.trim_end_matches('0');
        format!("{}{whole}{}{tail}", if self.0 < 0 { "-" } else { "" }, if tail.is_empty() { "" } else { "." })
    }

    /// 四舍五入到几位小数
    pub fn number(self, digits: u32, grouping: bool) -> String {
        let unit = 10_i128.pow(PLACES - digits);
        let rounded = (self.0.abs() + unit / 2) / unit;
        let (whole, part) = (rounded / 10_i128.pow(digits), rounded % 10_i128.pow(digits));
        let mut out = whole.to_string();
        if grouping {
            for i in (1..out.len()).rev().filter(|i| (whole.to_string().len() - i).is_multiple_of(3)) { out.insert(i, ','); }
        }
        if self.0 < 0 && rounded > 0 { out.insert(0, '-'); }
        if digits > 0 { out += &format!(".{part:0width$}", width = digits as usize); }
        out
    }
}

impl From<i64> for Amount {
    fn from(n: i64) -> Self { Self(i128::from(n) * ONE) }
}
impl Add for Amount {
    type Output = Self;
    fn add(self, o: Self) -> Self { Self(self.0 + o.0) }
}
impl AddAssign for Amount {
    fn add_assign(&mut self, o: Self) { self.0 += o.0; }
}
impl Neg for Amount {
    type Output = Self;
    fn neg(self) -> Self { Self(-self.0) }
}
impl Sum for Amount {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self { all.fold(Self::ZERO, Add::add) }
}

/// 直接列在下拉框里的货币
pub const COMMON: [&str; 10] = ["USD", "EUR", "GBP", "JPY", "CNY", "TRY", "HKD", "TWD", "CAD", "AUD"];
pub const OTHERS: &[&str] = &[
    "KRW", "SGD", "INR", "THB", "MYR", "VND", "PHP", "IDR", "CHF", "SEK", "NOK", "DKK",
    "PLN", "CZK", "HUF", "RON", "UAH", "ILS", "AED", "SAR", "BRL", "MXN", "ARS", "CLP",
    "COP", "ZAR", "NZD", "NGN", "EGP", "RUB",
];

/// 容易混淆的加前缀，没有通用符号的直接写代码
pub fn symbol(code: &str) -> String {
    let s = match code {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "JP¥",
        "CNY" => "¥",
        "TRY" => "₺",
        "HKD" => "HK$",
        "TWD" => "NT$",
        "CAD" => "CA$",
        "AUD" => "A$",
        "KRW" => "₩",
        "SGD" => "S$",
        "INR" => "₹",
        "THB" => "฿",
        "VND" => "₫",
        "PHP" => "₱",
        "BRL" => "R$",
        "MXN" => "MX$",
        "NZD" => "NZ$",
        "ILS" => "₪",
        "UAH" => "₴",
        "RUB" => "₽",
        "NGN" => "₦",
        _ => return format!("{code} "),
    };
    s.into()
}

pub fn digits(code: &str) -> u32 { if ["JPY", "KRW", "VND", "CLP"].contains(&code) { 0 } else { 2 } }

pub fn text(amount: Amount, code: &str) -> String { symbol(code) + &amount.number(digits(code), true) }

/// 输入框里用，没有符号和千分位
pub fn plain_text(amount: Amount, code: &str) -> String { if amount.is_positive() { amount.number(digits(code), false) } else { String::new() } }

/// 用户手打的金额。看不懂就是空的，不猜。
pub fn parse(text: &str) -> Option<Amount> {
    // 全角的数字和标点换成半角
    let half: String = text
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap(),
            '\u{3000}' => ' ',
            _ => c,
        })
        .collect();
    let clean = trim(&half).replace(',', "");
    let parts: Vec<&str> = clean.split('.').collect();
    let ok = (1..=2).contains(&parts.len())
        && (1..=12).contains(&parts[0].len())
        && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()))
        && parts.get(1).is_none_or(|p| p.len() <= 2);
    if ok { Amount::read(&clean).filter(|a| a.is_positive()) } else { None }
}
