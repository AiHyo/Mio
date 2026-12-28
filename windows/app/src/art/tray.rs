//! 托盘图标：和面板里是同一张脸，五官放大，这么小也看得清。没事时闭眼，有事时睁眼并亮一个小点。
use mio_core::database::Coat;

use super::cat::Xf;
use super::raster::{Canvas, flatten};
use super::shape::{self as cat, Fur, oval};
use super::svg::parse;
use crate::ui::node::Color;

/// 右下角的小点：没有、蓝（新邮件，或者邮箱停着等人处理）、红（快扣款）
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[allow(dead_code, reason = "蓝点等邮件做好才用得上")]
pub enum Dot {
    #[default]
    None,
    Blue,
    Red,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    pub coat: Coat,
    pub dot: Dot,
    /// 小点里写几；0 是不写
    pub count: u32,
    /// 图标有多少个像素宽
    pub size: u32,
}

const DIGITS: [&str; 10] = [
    "M2 .5C.8 .5 .5 1.8 .5 3.500C.5 5.2 .8 6.5 2 6.500C3.2 6.5 3.5 5.2 3.5 3.500C3.5 1.8 3.2 .5 2 .5Z",
    "M.9 1.700L2.3 .5V6.5",
    "M.6 1.900C.7 1 1.3 .5 2 .5C2.9 .5 3.4 1.1 3.4 1.900C3.4 3.3 .6 4.6 .6 6.500H3.5",
    "M.7 1.200C1 .8 1.4 .5 2 .5C2.8 .5 3.3 1 3.3 1.800C3.3 2.7 2.7 3.2 1.8 3.200C2.8 3.2 3.5 3.8 3.5 4.800C3.5 5.8 2.9 6.5 2 6.500C1.3 6.5 .8 6.2 .5 5.7",
    "M2.8 6.500V.5L.4 4.600H3.8",
    "M3.3 .5H1L.7 3.200C1 2.9 1.5 2.7 2 2.700C2.9 2.7 3.5 3.5 3.5 4.600C3.5 5.7 2.9 6.5 2 6.500C1.3 6.5 .8 6.2 .5 5.7",
    "M3.1 .6C1.5 .7 .5 2.4 .5 4.400C.5 5.7 1.1 6.5 2 6.500C2.9 6.5 3.5 5.7 3.5 4.600C3.5 3.5 2.9 2.8 2 2.800C1.2 2.8 .6 3.5 .5 4.4",
    "M.5 .5H3.500L1.7 6.5",
    "M2 3.300C1.2 3.3 .7 2.7 .7 1.900C.7 1.1 1.2 .5 2 .5C2.8 .5 3.3 1.1 3.3 1.900C3.3 2.7 2.8 3.3 2 3.300C1 3.3 .5 4 .5 4.900C.5 5.9 1.1 6.5 2 6.500C2.9 6.5 3.5 5.9 3.5 4.900C3.5 4 3 3.3 2 3.300Z",
    "M.9 6.400C2.5 6.3 3.5 4.6 3.5 2.600C3.5 1.3 2.9 .5 2 .5C1.1 .5 .5 1.3 .5 2.400C.5 3.5 1.1 4.2 2 4.200C2.8 4.2 3.4 3.5 3.5 2.6",
];

pub fn draw(look: Look) -> Canvas {
    let s = look.size as f32;
    let mut c = Canvas::new(look.size as usize, look.size as usize);
    let fur = Fur::new(look.coat);
    let k = s / 98.0;
    // 没有小点时放到正中间；有的时候贴着上边，两只眼睛都露得出来
    let at = Xf { x: s / 2.0, y: if look.dot == Dot::None { s / 2.0 + 5.0 * k } else { 48.0 * k }, ..Xf::sized(k, k) };
    let width = 6.4 * k;
    let path = |d: &str, at: Xf| flatten(&parse(d), at);
    c.fill(&path(cat::SKULL, at), fur.fur);
    if let Some(m) = fur.marks { c.fill(&path(m, at), fur.mark); }
    c.line(&path(cat::SKULL, at), width, fur.line);
    for (flip, color) in [(1.0, fur.fur), (-1.0, if fur.patched { fur.mark } else { fur.fur })] {
        let ear = path(cat::EAR, Xf::sized(flip, 1.0).then(at));
        c.fill(&ear, color);
        c.line(&ear, width, fur.line);
    }
    let big = 1.45;
    for x in [-18.2, 18.2] {
        if look.dot == Dot::None {
            c.line(&path("M-5.4 0Q0 5.6 5.4 0", Xf { x, y: 1.0, ..Xf::sized(big, big) }.then(at)), 2.7 * big * k, fur.line);
        } else {
            c.fill(&path(&oval(x, 4.1, 4.7 * big, 5.3 * big), at), fur.line);
        }
    }
    c.fill(&path(cat::NOSE, Xf { y: 9.0 * (1.0 - big), ..Xf::sized(big, big) }.then(at)), fur.line);

    let color = match look.dot {
        Dot::None => return c,
        Dot::Blue => Color::rgb(0x0F6CBD),
        Dot::Red => Color::rgb(0xC42B1C),
    };
    // 小点周围空出一圈，压在脸上也分得开
    let digits: Vec<usize> = if look.count == 0 { vec![] } else { look.count.min(99).to_string().bytes().map(|b| usize::from(b - b'0')).collect() };
    let (r, unit) = if digits.is_empty() { (s * 0.175, 0.0) } else { (s * 0.3, s * 0.3 * 1.26 / 7.0) };
    let wide = (digits.len() as f32 * 4.6 - 0.6) * unit;
    let (right, bottom) = (s - r, s - r);
    let left = if digits.is_empty() { right } else { (right + r - wide - 0.72 * r).min(right) };
    let pill = vec![vec![(left, bottom), (right, bottom)]];
    c.line(&pill, 2.0 * (r + s * 0.07), Color::CLEAR);
    c.line(&pill, 2.0 * r, color);
    let start = (left + right - wide) / 2.0;
    for (i, d) in digits.iter().enumerate() {
        let spot = Xf { x: start + i as f32 * 4.6 * unit, y: bottom - 3.5 * unit, ..Xf::sized(unit, unit) };
        c.line(&path(DIGITS[*d], spot), 1.05 * unit, Color::rgb(0xFF_FFFF));
    }
    c
}
