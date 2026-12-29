//! 把猫的每个姿势、动作的每一步和各种大小的托盘图标画成一张图，给人看的。平时不跑：
//! MIO_SHEET=文件夹 cargo test -p mio sheet
use mio_core::database::Coat;

use super::cat::{Cat, Crop, Pen, Pose, SIZE, Xf};
use super::raster::{Canvas, flatten};
use super::shape::Shape;
use super::tray::{self, Dot, Look};
use crate::ui::node::Color;

struct Sheet(Canvas);

impl Pen for Sheet {
    fn draw(&mut self, _: usize, shape: &Shape, at: Xf, fill: Color, ink: Color, width: f32, (from, to): (f32, f32)) {
        let lines = flatten(shape, at);
        if fill.a() > 0.0 { self.0.fill(&lines, fill); }
        if ink.a() == 0.0 { return; }
        let size = (at.a * at.d - at.b * at.c).abs().sqrt();
        let long: f32 = lines.iter().flat_map(|l| l.windows(2)).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
        let mut gone = 0.0;
        let cut: Vec<Vec<_>> = lines
            .iter()
            .map(|l| {
                let mut out = vec![];
                for w in l.windows(2) {
                    let step = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
                    let (a, b) = (((from * long - gone) / step).clamp(0.0, 1.0), ((to * long - gone) / step).clamp(0.0, 1.0));
                    gone += step;
                    if a < b { out.extend([a, b].map(|k| (w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k))); }
                }
                out
            })
            .collect();
        self.0.line(&cut, width * size, ink);
    }
}

/// 不压缩的 PNG
fn png(c: &Canvas) -> Vec<u8> {
    let mut raw = vec![];
    for row in c.dots.chunks(c.w) {
        raw.push(0);
        for [r, g, b, a] in row { raw.extend([r, g, b].map(|v| if *a > 0.0 { (v / a * 255.0).round() as u8 } else { 0 }).into_iter().chain([(a * 255.0).round() as u8])); }
    }
    let mut z = vec![0x78, 1];
    let last = raw.chunks(65535).count() - 1;
    for (i, part) in raw.chunks(65535).enumerate() {
        z.push(u8::from(i == last));
        z.extend((part.len() as u16).to_le_bytes());
        z.extend((!(part.len() as u16)).to_le_bytes());
        z.extend(part);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw { (a, b) = ((a + u32::from(*v)) % 65521, (b + (a + u32::from(*v)) % 65521) % 65521); }
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = vec![];
    head.extend((c.w as u32).to_be_bytes());
    head.extend((c.h as u32).to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    for (name, data) in [(b"IHDR", head), (b"IDAT", z), (b"IEND", vec![])] {
        out.extend((data.len() as u32).to_be_bytes());
        let body: Vec<u8> = name.iter().copied().chain(data).collect();
        let crc = !body.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| c >> 1 ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 }));
        out.extend(&body);
        out.extend(crc.to_be_bytes());
    }
    out
}

fn board(w: usize, h: usize, color: u32) -> Sheet {
    let mut s = Sheet(Canvas::new(w, h));
    s.0.dots.fill([(color >> 16) as f32 / 255.0, (color >> 8 & 255) as f32 / 255.0, (color & 255) as f32 / 255.0, 1.0]);
    s
}

#[test]
fn sheet() {
    let Ok(folder) = std::env::var("MIO_SHEET") else { return };
    let k = 1.5;
    let (w, h) = (SIZE.0 * k + 10.0, SIZE.1 * k + 40.0);
    let at = |x: usize, y: usize| Xf { x: x as f32 * w + 5.0, y: y as f32 * h + 35.0, ..Xf::sized(k, k) };
    let coats = [Coat::Patch, Coat::Cream, Coat::Apricot, Coat::Grey];
    let mut s = board(w as usize * 5, h as usize * 4, 0xE6EEF1);
    for (y, coat) in coats.into_iter().enumerate() {
        for (x, pose) in [Pose::Awake, Pose::Sleep, Pose::Joy, Pose::Mail, Pose::Sad].into_iter().enumerate() { Cat::new(coat, pose, Crop::Whole).draw(0.0, at(x, y), &mut s); }
    }
    std::fs::write(format!("{folder}/poses.png"), png(&s.0)).unwrap();

    // 每一行是一个动作，从左到右是时间
    let times = [0.02, 0.1, 0.2, 0.35, 0.6, 1.0, 1.6, 2.4];
    let mut s = board(w as usize * times.len(), h as usize * 6, 0xE6EEF1);
    let acts: [(Pose, fn(&mut Cat)); 6] = [
        (Pose::Awake, |c| c.show(Coat::Patch, Pose::Sleep, 1.0)),
        (Pose::Sleep, |c| c.show(Coat::Patch, Pose::Awake, 1.0)),
        (Pose::Awake, |c| c.show(Coat::Patch, Pose::Joy, 1.0)),
        (Pose::Awake, |c| c.pet(1.0, 1.0)),
        (Pose::Mail, |c| c.pet(-1.0, 1.0)),
        (Pose::Awake, |c| for _ in 0..3 { c.pet(1.0, 1.0); }),
    ];
    for (y, (pose, act)) in acts.into_iter().enumerate() {
        let mut c = Cat::new(Coat::Patch, pose, Crop::Whole);
        act(&mut c);
        for (x, t) in times.into_iter().enumerate() {
            for n in 0..=100 { c.tick(1.0 + t * f64::from(n) / 100.0); }
            c.draw(1.0 + t, at(x, y), &mut s);
        }
    }
    std::fs::write(format!("{folder}/moves.png"), png(&s.0)).unwrap();

    // 托盘图标，放大六倍看
    let (big, cell) = (6, 34 * 6);
    let mut s = board(cell * 8, cell * 8, 0xEEF3F6);
    for y in s.0.h / 2..s.0.h { s.0.dots[y * s.0.w..(y + 1) * s.0.w].fill([0.12, 0.14, 0.15, 1.0]); }
    for (n, half) in [0, 4].into_iter().enumerate() {
        for (y, size) in [16, 20, 24, 32].into_iter().enumerate() {
            let looks = [(coats[n * 2], Dot::None, 0), (coats[n * 2], Dot::Red, 0), (coats[n * 2 + 1], Dot::Blue, 0), (coats[n * 2 + 1], Dot::None, 0), (Coat::Patch, Dot::Red, 1), (Coat::Patch, Dot::Red, 3), (Coat::Patch, Dot::Blue, 8), (Coat::Patch, Dot::Red, 27)];
            for (x, (coat, dot, count)) in looks.into_iter().enumerate() {
                let icon = tray::draw(Look { coat, dot, count, size });
                for i in 0..icon.w * big * icon.h * big {
                    let (px, py) = (i % (icon.w * big), i / (icon.w * big));
                    let from = icon.dots[py / big * icon.w + px / big];
                    let to = &mut s.0.dots[((y + half) * cell + py + 6) * cell * 8 + x * cell + px + 6];
                    for (c, v) in to.iter_mut().zip(from) { *c = *c * (1.0 - from[3]) + v; }
                }
            }
        }
    }
    std::fs::write(format!("{folder}/tray.png"), png(&s.0)).unwrap();
}
