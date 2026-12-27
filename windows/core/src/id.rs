use std::fmt;
use std::hash::{BuildHasher, RandomState};

/// 编号，写法和 Mac 版一样：大写，带横线
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u128);

impl Id {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let half = || u128::from(RandomState::new().hash_one(std::time::Instant::now()));
        Self((half() << 64 | half()) & !(0xF << 76) & !(0x3 << 62) | 0x4 << 76 | 0x2 << 62)
    }

    pub fn parse(text: &str) -> Option<Self> {
        let shape = text.len() == 36 && text.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
        shape.then(|| u128::from_str_radix(&text.replace('-', ""), 16).ok().map(Self)).flatten()
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let h = format!("{:032X}", self.0);
        write!(f, "{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
    }
}
impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fmt::Display::fmt(self, f) }
}
