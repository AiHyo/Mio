//! 请取图小进程办的事，和它交回来的东西。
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
