//! 程序图标：小灰耳的脸，底是空的。只在测试时编进来，scripts/icon.sh 用它生成 app/mio.ico。
use mio_core::database::Coat;

use super::cat::Xf;
use super::raster::{Canvas, flatten};
use super::shape::{self as cat, Fur, oval};
use super::svg::parse;
use crate::ui::node::Color;

/// 越小的图，五官越大、线越粗，才看得清
fn face(size: usize) -> Canvas {
    let s = size as f32;
    let (big, width) = match size { 0..=24 => (1.45, 6.4), 25..=40 => (1.32, 5.4), 41..=64 => (1.16, 4.4), _ => (1.04, 3.3) };
    let (fur, k, mut c) = (Fur::new(Coat::Patch), s / 98.0, Canvas::new(size, size));
    let at = Xf { x: s / 2.0, y: s / 2.0 + 5.0 * k, ..Xf::sized(k, k) };
    let path = |d: &str, at: Xf| flatten(&parse(d), at);
    // 绕着自己放大，位置不动
    let grown = |x: f32, y: f32| Xf { x: x * (1.0 - big), y: y * (1.0 - big), ..Xf::sized(big, big) }.then(at);
    c.fill(&path(cat::SKULL, at), fur.fur);
    c.fill(&path(fur.marks.unwrap(), at), fur.mark);
    c.line(&path(cat::SKULL, at), width * k, fur.line);
    for (flip, color) in [(1.0, fur.fur), (-1.0, fur.mark)] {
        let ear = path(cat::EAR, Xf::sized(flip, 1.0).then(at));
        c.fill(&ear, color);
        c.line(&ear, width * k, fur.line);
    }
    for x in [-1.0, 1.0] {
        if size > 24 { c.fill(&path(&oval(x * 28.7, 11.9, 5.3, 3.5), grown(x * 28.7, 11.9)), fur.blush); }
        c.fill(&path(&oval(x * 18.2, 4.1, 5.2, 5.8), grown(x * 18.2, 4.1)), fur.line);
        if size > 24 { c.fill(&path(&oval(x * 18.2 - 1.0, 1.8, 1.9, 1.9), grown(x * 18.2, 4.1)), Color::rgb(0xFF_FFFF)); }
    }
    c.fill(&path(cat::NOSE, grown(0.0, 9.0)), fur.line);
    if size > 24 { c.line(&path(cat::CALM, grown(0.0, 9.0)), 1.9 * big * k, fur.line); }
    c
}

#[test]
#[ignore = "要生成图标时才跑"]
fn save() {
    let folder = std::env::var("MIO_ICON").unwrap();
    for size in [16, 20, 24, 32, 40, 48, 64, 256] { std::fs::write(format!("{folder}/{size}"), face(size).bgra()).unwrap(); }
}
