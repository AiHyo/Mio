//! 请取图小进程办的事，和它交回来的东西。
use std::io::{self, Read, Write};

use super::text::cut_prefix;
use super::web::Url;
use crate::icu;

/// 信里的一张图，在哪、画多大
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Order {
    pub id: usize,
    /// https 网址；信里自己带着的，内容另外给
    pub from: String,
    pub size: Size,
    /// 最宽能放几个点；到不了这么宽、又放不进正文的，缩到 inner，和字对齐
    pub room: f64,
    pub inner: f64,
    /// 一个点有几个像素
    pub scale: f64,
}

/// 信里写的宽高和上限，没写就是空。free 是高度不照写的，按图本来的比例
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Size {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub most: Option<f64>,
    pub tallest: Option<f64>,
    pub free: bool,
}

/// 故意写得离谱高的，到这么高为止
pub const TALLEST: f64 = 20_000.0;

impl Order {
    /// 图本来是 w × h 像素，该画成多大。写明了宽高的照写的，只写了一样的按图的比例，都没写就是图本来的大小
    pub fn fit(&self, w: f64, h: f64) -> (f64, f64) {
        let s = self.size;
        let mut across = s.width.or(if s.free { None } else { s.height.map(|t| t * w / h) }).unwrap_or(w);
        let mut down = across * h / w;
        if s.width.is_some() && !s.free && let Some(t) = s.height { down = t; }
        if let Some(t) = s.tallest && t > 0.0 && down > t { across *= t / down; down = t; }
        if let Some(m) = s.most && m > 0.0 && across > m { down *= m / across; across = m; }
        let k = if across >= self.room { self.room / across } else if across > self.inner { self.inner / across } else { 1.0 };
        // 凑成整数个像素：切成几条的图要接得上，也不会发虚
        let whole = |v: f64| ((v * k).min(TALLEST) * self.scale).round().max(1.0) / self.scale;
        (whole(across), whole(down))
    }
}

/// 只认网上的图，一律走 https。写着 IP 地址、本机、局域网名字的不去：那不是给外人看的地方
pub fn site(s: &str) -> Option<Url> {
    let s = icu::trim(s);
    let full = if s.starts_with("//") { format!("https:{s}") } else if let Some(rest) = cut_prefix(s, "http://") { format!("https://{rest}") } else { s.into() };
    let u = Url::web(cut_prefix(&full, "https://").map(|_| full.as_str())?)?;
    if u.has_user || u.port.is_some_and(|p| p != 443) { return None; }
    let host = u.host().to_lowercase();
    let end = host.rsplit('.').next().unwrap_or_default();
    let named = end.chars().count() > 1 && (end.chars().all(char::is_alphabetic) || end.starts_with("xn--"));
    (named && !["local", "localhost", "internal", "lan", "home", "arpa"].contains(&end)).then_some(u)
}

/// 网站说要转去哪儿。照样只认该去的地方
pub fn follow(from: &Url, to: &str) -> Option<Url> {
    let to = icu::trim(to);
    let scheme = to.split_once(':').is_some_and(|(a, _)| !a.is_empty() && a.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b)));
    if scheme || to.starts_with("//") { return site(to); }
    let keep = match to.as_bytes().first() {
        Some(b'/') => "",
        Some(b'?' | b'#') | None => from.path(),
        _ => &from.path()[..from.path().rfind('/').map_or(0, |i| i + 1)],
    };
    site(&format!("https://{}{}{to}", from.host(), if keep.is_empty() && !to.starts_with('/') { "/" } else { keep }))
}

/// 一路传下去的一件：Mio 交给取图的，取图的再交给拆图的
#[derive(Clone, PartialEq, Debug)]
pub struct Parcel {
    pub what: What,
    pub order: Order,
    pub data: Vec<u8>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// 上网去取
    Ask,
    /// 还在路上，先到了开头
    Head,
    Whole,
    /// 没取到
    Lost,
}

impl Parcel {
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        let (o, s) = (&self.order, self.order.size);
        let mut head = vec![self.what as u8, s.free as u8];
        for n in [o.id, o.from.len(), self.data.len()] { head.extend((n as u32).to_le_bytes()); }
        for n in [s.width, s.height, s.most, s.tallest] { head.extend(n.unwrap_or(f64::NAN).to_le_bytes()); }
        for n in [o.room, o.inner, o.scale] { head.extend(n.to_le_bytes()); }
        head.extend(o.from.as_bytes());
        to.write_all(&head)?;
        to.write_all(&self.data)
    }

    pub fn read(from: &mut impl Read) -> io::Result<Self> {
        let mut head = [0; 14 + 7 * 8];
        from.read_exact(&mut head)?;
        let whole = |i: usize| u32::from_le_bytes(head[2 + i * 4..][..4].try_into().unwrap()) as usize;
        let part = |i: usize| f64::from_le_bytes(head[14 + i * 8..][..8].try_into().unwrap());
        let maybe = |i: usize| Some(part(i)).filter(|n| !n.is_nan());
        let what = [What::Ask, What::Head, What::Whole, What::Lost].into_iter().find(|w| *w as u8 == head[0]).ok_or(io::ErrorKind::InvalidData)?;
        let (mut name, mut data) = (vec![0; whole(1)], vec![0; whole(2)]);
        from.read_exact(&mut name)?;
        from.read_exact(&mut data)?;
        let size = Size { width: maybe(0), height: maybe(1), most: maybe(2), tallest: maybe(3), free: head[1] != 0 };
        let order = Order { id: whole(0), from: String::from_utf8(name).map_err(|_| io::ErrorKind::InvalidData)?, size, room: part(4), inner: part(5), scale: part(6) };
        Ok(Self { what, order, data })
    }
}

/// 交回来的一张。先报多大，好把位置留出来；取到了再报一次，后面跟着像素
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Answer {
    pub id: usize,
    /// 画几个点宽、几个点高。都是零，就是没取到
    pub width: f64,
    pub height: f64,
    /// 后面跟着几个像素宽、几个像素高，每个像素四字节。零是只报大小
    pub across: u32,
    pub down: u32,
    /// 透明的图，看得见的部分平均有多亮，0 到 255；不透明的是 -1
    pub tone: i32,
}

impl Answer {
    pub const SIZE: usize = 24;
    pub fn new(id: usize) -> Self { Self { id, width: 0.0, height: 0.0, across: 0, down: 0, tone: -1 } }
    pub fn bytes(&self) -> [u8; Self::SIZE] {
        let mut out = [0; Self::SIZE];
        for (i, n) in [self.id as i32, (self.width * 64.0) as i32, (self.height * 64.0) as i32, self.across as i32, self.down as i32, self.tone].into_iter().enumerate() { out[i * 4..][..4].copy_from_slice(&n.to_le_bytes()); }
        out
    }

    /// 尺寸离谱的不认：小进程要是被坏图片搞乱了，不能照它说的去要内存
    pub fn read(b: &[u8]) -> Option<Self> {
        if b.len() != Self::SIZE { return None; }
        let n: Vec<i64> = b.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap()) as i64).collect();
        let fine = n[0] >= 0 && (0..=64_000).contains(&n[1]) && (0..=TALLEST as i64 * 64).contains(&n[2]) && (0..=16_384).contains(&n[3]) && (0..=16_384).contains(&n[4]) && n[3] * n[4] <= 16_000_000 && (n[3] == 0) == (n[4] == 0);
        fine.then(|| Self { id: n[0] as usize, width: n[1] as f64 / 64.0, height: n[2] as f64 / 64.0, across: n[3] as u32, down: n[4] as u32, tone: n[5] as i32 })
    }
}
