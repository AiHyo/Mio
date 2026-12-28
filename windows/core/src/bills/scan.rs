use std::sync::LazyLock;

use super::patterns;
use crate::icu::Pattern;

/// 从截图里认出来的一行字，和它的位置。坐标从左上角数起
#[derive(Clone, Debug)]
pub struct Scrap {
    pub text: String,
    pub area: Area,
}

/// 同一张图认两遍：一遍按中文日文，一遍按拉丁字母。各有认不准的字，合起来看，数字还能互相核对。
/// 对不上的地方放大了再看一眼，放在 close 里
#[derive(Clone, Default, Debug)]
pub struct Scan {
    pub han: Vec<Scrap>,
    pub latin: Vec<Scrap>,
    pub close: Vec<Scrap>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    pub fn right(self) -> f64 { self.x + self.w }
    pub fn bottom(self) -> f64 { self.y + self.h }
    pub fn mid(self) -> f64 { self.y + self.h / 2. }

    pub fn union(self, b: Self) -> Self {
        let (x, y) = (self.x.min(b.x), self.y.min(b.y));
        Self { x, y, w: self.right().max(b.right()) - x, h: self.bottom().max(b.bottom()) - y }
    }
    /// 上下重叠了多少，按矮的那个算
    pub fn row_overlap(self, b: Self) -> f64 { (self.bottom().min(b.bottom()) - self.y.max(b.y)).max(0.) / self.h.min(b.h).max(1.) }
    pub fn column_overlap(self, b: Self) -> f64 { (self.right().min(b.right()) - self.x.max(b.x)).max(0.) / self.w.min(b.w).max(1.) }
}

/// 拉丁字母的字，系统偶尔认成长得一样的俄文字母：ККВОХ 其实是 KKBOX
pub fn latin(s: &str) -> String { s.chars().map(|c| "АВЕКМНОРСТУХаеорсухкі".chars().zip("ABEKMHOPCTYXaeopcyxki".chars()).find(|t| t.0 == c).map_or(c, |t| t.1)).collect() }

patterns! { ANNUAL = r"(?<![a-z])b[ilt1|]{1,4}ed an[nu]*a(?:[li|]|1(?![.,]?\d| \d{3}(?!\d)))(?:[liy|]|1(?![.,]?\d| \d{3}(?!\d)))*(?:a[rt])?(?![a-z])"; }

/// 整理过的一行字里，补回认丢的字母：bled annuall、biled anualy 都是 billed annually。只补这一句，看不懂它会把折算的月价当真。
/// 只认这两个词里本来就有的字母，和长得像 l 的 i、1、|；cloud-based analytics 这样的不能沾边。漏了空格紧跟着金额的，1 是金额的头一位，不能吃掉
pub fn mend(mut s: String) -> String {
    if s.contains("ed an") { for m in ANNUAL.all(&s).iter().rev() { s.replace_range(m.start..m.end, "billed annually"); } }
    s
}
