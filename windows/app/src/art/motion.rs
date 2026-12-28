//! 动起来的规则。每个会动的量自己记着从哪来、到哪去、什么时候开始；时间都是秒。
use std::f64::consts::TAU;
use std::sync::OnceLock;
use std::time::Instant;

/// 和 Mac 版同一套弹簧：多久来回一次，收得多快
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spring {
    pub response: f64,
    pub damping: f64,
}
pub const BASE: Spring = Spring::new(0.36, 0.84);
pub const POP: Spring = Spring::new(0.42, 0.56);
pub const SOFT: Spring = Spring::new(0.6, 0.9);
pub const QUICK: Spring = Spring::new(0.22, 1.0);

impl Spring {
    pub const fn new(response: f64, damping: f64) -> Self { Self { response, damping } }

    /// 松手 t 秒之后走了几成
    pub fn at(self, t: f64) -> f64 {
        let w = TAU / self.response;
        if self.damping >= 1.0 { return 1.0 - (-w * t).exp() * (1.0 + w * t); }
        let (fall, ring) = (self.damping * w, w * (1.0 - self.damping * self.damping).sqrt());
        1.0 - (-fall * t).exp() * ((ring * t).cos() + fall / ring * (ring * t).sin())
    }

    /// 多久之后看不出还在动
    pub fn time(self) -> f64 { 6.9 * self.response / (self.damping * TAU) }
}

pub fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

pub trait Blend: Clone + PartialEq {
    fn blend(&self, to: &Self, k: f32) -> Self;
}
impl Blend for f32 {
    fn blend(&self, to: &Self, k: f32) -> Self { self + (to - self) * k }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    Spring(Spring),
    /// 匀速，几秒走完
    Even(f64),
}

#[derive(Clone, Debug)]
pub struct Track<T> {
    from: T,
    pub to: T,
    begin: f64,
    how: Option<How>,
}

impl<T: Blend> Track<T> {
    pub fn new(at: T) -> Self { Self { from: at.clone(), to: at, begin: 0.0, how: None } }

    pub fn now(&self, t: f64) -> T {
        match self.how {
            Some(_) if t < self.begin => self.from.clone(),
            Some(How::Spring(s)) if t < self.begin + s.time() => self.from.blend(&self.to, s.at(t - self.begin) as f32),
            Some(How::Even(d)) if t < self.begin + d => self.from.blend(&self.to, ((t - self.begin) / d) as f32),
            _ => self.to.clone(),
        }
    }

    /// 从这一刻的样子出发，delay 秒之后开始走；没走之前停在原来的样子
    pub fn go(&mut self, to: T, how: Option<How>, t: f64, delay: f64) {
        self.from = self.now(t);
        self.to = to;
        self.begin = t + delay;
        self.how = how.filter(|_| self.from != self.to);
    }

    pub fn end(&self) -> f64 {
        match self.how {
            None => 0.0,
            Some(How::Spring(s)) => self.begin + s.time(),
            Some(How::Even(d)) => self.begin + d,
        }
    }
}

/// 演练时把动画放慢几倍，好一帧帧地看
#[cfg(feature = "rehearse")]
pub fn slow() -> f64 {
    static SLOW: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *SLOW.get_or_init(|| std::env::var("MIO_SLOW").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0))
}
#[cfg(not(feature = "rehearse"))]
pub const fn slow() -> f64 { 1.0 }
