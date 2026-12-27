//! 小图标的画法：每个点再分成 8×8 份，数一数盖住几份。图标只有几十个点宽，变样时才画一次，不值得为它载入画图的库。
use super::cat::Xf;
use super::svg::{Point, Step};
use crate::ui::node::Color;

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    /// 红绿蓝和不透明度，颜色已经乘过不透明度
    pub dots: Vec<[f32; 4]>,
}

const FINE: usize = 8;

/// 曲线切成短的直线，每条笔画一组
pub fn flatten(steps: &[Step], at: Xf) -> Vec<Vec<Point>> {
    let go = |p: Point| (p.0 * at.a + p.1 * at.c + at.x, p.0 * at.b + p.1 * at.d + at.y);
    let mut out: Vec<Vec<Point>> = vec![];
    for s in steps {
        match *s {
            Step::Move(p) => out.push(vec![go(p)]),
            Step::Line(p) => out.last_mut().unwrap().push(go(p)),
            Step::Curve(a, b, c) => {
                let line = out.last_mut().unwrap();
                let (p, a, b, c) = (*line.last().unwrap(), go(a), go(b), go(c));
                let long = (p.0 - a.0).hypot(p.1 - a.1) + (a.0 - b.0).hypot(a.1 - b.1) + (b.0 - c.0).hypot(b.1 - c.1);
                let n = (long.sqrt() * 2.0).ceil().clamp(2.0, 40.0);
                for i in 1..=n as usize {
                    let (t, u) = (i as f32 / n, 1.0 - i as f32 / n);
                    let mix = |p: f32, a: f32, b: f32, c: f32| u * u * u * p + 3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t * c;
                    line.push((mix(p.0, a.0, b.0, c.0), mix(p.1, a.1, b.1, c.1)));
                }
            }
            Step::Close => {
                let line = out.last_mut().unwrap();
                line.push(line[0]);
            }
        }
    }
    out
}

/// 这一笔盖到哪里：左、上、右、下
fn bounds(lines: &[Vec<Point>], r: f32) -> (f32, f32, f32, f32) {
    let all = || lines.iter().flatten();
    let (x, y) = (|| all().map(|p| p.0), || all().map(|p| p.1));
    (x().fold(f32::MAX, f32::min) - r, y().fold(f32::MAX, f32::min) - r, x().fold(f32::MIN, f32::max) + r, y().fold(f32::MIN, f32::max) + r)
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self { Self { w, h, dots: vec![[0.0; 4]; w * h] } }

    /// 里面涂满。没封口的当它封上
    pub fn fill(&mut self, lines: &[Vec<Point>], color: Color) {
        let edges: Vec<(Point, Point)> = lines.iter().flat_map(|l| l.iter().copied().zip(l.iter().copied().cycle().skip(1).take(l.len()))).collect();
        let mut row: Vec<(f32, i32)> = vec![];
        self.cover(bounds(lines, 0.0), color, |y, mark| {
            row.clear();
            for (a, b) in &edges {
                if (a.1 <= y) != (b.1 <= y) { row.push((a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0), if a.1 < b.1 { 1 } else { -1 })); }
            }
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut turns = 0;
            for w in row.windows(2) {
                turns += w[0].1;
                if turns != 0 { mark(w[0].0, w[1].0); }
            }
        });
    }

    /// 圆头圆角的线
    pub fn line(&mut self, lines: &[Vec<Point>], width: f32, color: Color) {
        let r = width / 2.0;
        self.cover(bounds(lines, r), color, |y, mark| {
            for l in lines {
                for w in l.windows(2) {
                    let ((ax, ay), (bx, by)) = (w[0], w[1]);
                    if y < ay.min(by) - r || y > ay.max(by) + r { continue; }
                    // 一段线是两头的圆加中间的长条，这一行上各占一截，合起来正好连着
                    let mut span = (f32::MAX, f32::MIN);
                    let mut take = |x: f32| span = (span.0.min(x), span.1.max(x));
                    for (cx, cy) in [w[0], w[1]] {
                        let half = r * r - (y - cy) * (y - cy);
                        if half >= 0.0 {
                            take(cx - half.sqrt());
                            take(cx + half.sqrt());
                        }
                    }
                    let (dx, dy) = (bx - ax, by - ay);
                    let long = dx.hypot(dy);
                    if long > 0.0 {
                        let (nx, ny) = (-dy / long * r, dx / long * r);
                        let box_ = [(ax + nx, ay + ny), (bx + nx, by + ny), (bx - nx, by - ny), (ax - nx, ay - ny)];
                        for i in 0..4 {
                            let (a, b) = (box_[i], box_[(i + 1) % 4]);
                            if (a.1 <= y) != (b.1 <= y) { take(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0)); }
                        }
                    }
                    if span.0 < span.1 { mark(span.0, span.1); }
                }
            }
        });
    }

    /// 一行一行地问盖住了哪几截，再把颜色叠上去。全透明的颜色是擦掉
    fn cover(&mut self, (left, top, right, bottom): (f32, f32, f32, f32), color: Color, mut row: impl FnMut(f32, &mut dyn FnMut(f32, f32))) {
        let fine = FINE as f32;
        let cut = |v: f32, most: usize| v.clamp(0.0, most as f32) as usize;
        let (left, right) = (cut(left.floor(), self.w), cut(right.ceil(), self.w));
        if left >= right { return; }
        let wide = (right - left) * FINE;
        let mut hits = vec![false; wide];
        let mut sums = vec![0u32; right - left];
        let ink = [color.channel(16), color.channel(8), color.channel(0), 1.0].map(|c| c * color.a());
        for y in cut(top.floor(), self.h)..cut(bottom.ceil(), self.h) {
            sums.fill(0);
            for sub in 0..FINE {
                hits.fill(false);
                row(y as f32 + (sub as f32 + 0.5) / fine, &mut |a, b| {
                    let (a, b) = ((a - left as f32) * fine, (b - left as f32) * fine);
                    let (from, to) = (cut((a - 0.5).ceil(), wide), cut((b - 0.5).floor() + 1.0, wide));
                    if from < to { hits[from..to].fill(true); }
                });
                for (x, h) in hits.iter().enumerate().filter(|(_, h)| **h) { sums[x / FINE] += u32::from(*h); }
            }
            for (x, n) in sums.iter().enumerate().filter(|(_, n)| **n > 0) {
                let k = *n as f32 / (fine * fine);
                let dot = &mut self.dots[y * self.w + left + x];
                let keep = 1.0 - k * if color == Color::CLEAR { 1.0 } else { color.a() };
                for (d, c) in dot.iter_mut().zip(ink) { *d = *d * keep + c * k; }
            }
        }
    }

    /// Windows 图标要的排法：蓝绿红加不透明度，颜色乘过不透明度
    pub fn bgra(&self) -> Vec<u8> { self.dots.iter().flat_map(|[r, g, b, a]| [b, g, r, a].map(|v| (v * 255.0).round() as u8)).collect() }
}
