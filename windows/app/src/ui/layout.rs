//! 排版：先问每个节点想要多大，再从外到里定下位置。
use super::node::{Align, Kind, Node, Rect};
use crate::gfx::Gfx;

fn place(align: Align, space: f32, want: f32) -> (f32, f32) {
    match align {
        Align::Stretch => (0.0, space),
        Align::Start => (0.0, want),
        Align::Center => ((space - want) / 2.0, want),
        Align::End => (space - want, want),
    }
}

impl Node {
    /// 在这么宽的地方想占多大。width 是给它的宽度，可以是无限
    pub fn measure(&mut self, gfx: &Gfx, width: f32) -> (f32, f32) {
        if self.wants.0 == width { return (self.wants.1, self.wants.2); }
        let outer = self.w.unwrap_or(width).min(self.max.0);
        let (px, py) = (self.pad.l + self.pad.r, self.pad.t + self.pad.b);
        let inner = (outer - px).max(0.0);
        let (gap, n) = (self.gap, self.kids.len() as f32);
        let gaps = gap * (n - 1.0).max(0.0);
        let (w, h) = match &self.kind {
            Kind::Text(t) => gfx.measure(t, inner),
            Kind::Rich(r) => {
                let s = gfx.prose(r, &parts(&self.kids), inner);
                (s.w, s.h)
            }
            Kind::Picture(p) => (p.across as f32, p.down as f32),
            Kind::Beam(..) => (0.0, 0.0),
            Kind::Icon(i) => (i.size, i.size),
            Kind::Field(f) => (if inner.is_finite() { inner } else { 120.0 }, f.text.height),
            Kind::Cat { whole, .. } => {
                let w = if inner.is_finite() { inner } else { 100.0 };
                (w, if *whole { w * 116.0 / 140.0 } else { w * 84.0 / 104.0 })
            }
            Kind::Row => {
                let (mut w, mut h) = (gaps, 0.0_f32);
                for k in self.kids.iter_mut().filter(|k| k.grow == 0.0) {
                    let s = k.measure(gfx, (inner - w).max(0.0));
                    w += s.0;
                    h = h.max(s.1);
                }
                let total: f32 = self.kids.iter().map(|k| k.grow).sum();
                if total > 0.0 {
                    let left = (inner - w).max(0.0);
                    for k in self.kids.iter_mut().filter(|k| k.grow > 0.0) {
                        let s = k.measure(gfx, left * k.grow / total);
                        w += if left.is_finite() { left * k.grow / total } else { s.0 };
                        h = h.max(s.1);
                    }
                }
                (w, h)
            }
            Kind::Col | Kind::Scroll => {
                let (mut w, mut h) = (0.0_f32, gaps);
                for k in &mut self.kids {
                    let s = k.measure(gfx, inner);
                    w = w.max(s.0);
                    h += s.1;
                }
                (w, h)
            }
            Kind::Stack | Kind::Bubble { .. } => {
                let (mut w, mut h) = (0.0_f32, 0.0_f32);
                for k in &mut self.kids {
                    let s = k.measure(gfx, inner);
                    if k.at.is_none() { (w, h) = (w.max(s.0), h.max(s.1)); }
                }
                (w, h)
            }
            Kind::Wrap => {
                let sizes: Vec<_> = self.kids.iter_mut().map(|k| k.measure(gfx, inner)).collect();
                let lines = wrapped(&sizes, inner, gap);
                (lines.iter().map(|l| l.w).fold(0.0, f32::max), lines.iter().map(|l| l.h).sum::<f32>() + gap * (lines.len() as f32 - 1.0).max(0.0))
            }
            Kind::Grid(columns) => {
                let cell = (inner - gap * (*columns as f32 - 1.0)) / *columns as f32;
                let heights: Vec<_> = self.kids.iter_mut().map(|k| k.measure(gfx, cell).1).collect();
                let rows: Vec<_> = heights.chunks(*columns).map(|r| r.iter().copied().fold(0.0, f32::max)).collect();
                (inner, rows.iter().sum::<f32>() + gap * (rows.len() as f32 - 1.0).max(0.0))
            }
        };
        let w = self.w.unwrap_or(w + px).max(self.min.0).min(self.max.0);
        let h = self.h.unwrap_or(h + py).max(self.min.1).min(self.max.1);
        self.wants = (width, w, h);
        (w, h)
    }

    /// 定下来占哪一块，再安排里面的
    pub fn arrange(&mut self, gfx: &Gfx, rect: Rect) {
        self.rect = rect;
        let r = rect.inset(self.pad);
        let (gap, align, justify) = (self.gap, self.align, self.justify);
        let gaps = gap * (self.kids.len() as f32 - 1.0).max(0.0);
        match self.kind {
            Kind::Rich(ref t) => {
                let s = gfx.prose(t, &parts(&self.kids), r.w);
                for (k, spots) in self.kids.iter_mut().zip(&s.spots) {
                    k.spots = spots.iter().map(|s| s.moved(r.x, r.y)).collect();
                    k.rect = k.spots.iter().copied().reduce(Rect::join).unwrap_or(Rect::new(r.x, r.y, 0.0, 0.0));
                }
            }
            Kind::Row => {
                let total: f32 = self.kids.iter().map(|k| k.grow).sum();
                let mut left = r.w - gaps;
                let mut sizes: Vec<(f32, f32)> = vec![(0.0, 0.0); self.kids.len()];
                for (i, k) in self.kids.iter_mut().enumerate().filter(|(_, k)| k.grow == 0.0) {
                    sizes[i] = k.measure(gfx, left.max(0.0));
                    left -= sizes[i].0;
                }
                for (i, k) in self.kids.iter_mut().enumerate().filter(|(_, k)| k.grow > 0.0) {
                    let w = left.max(0.0) * k.grow / total;
                    sizes[i] = (w, k.measure(gfx, w).1);
                }
                let mut x = r.x + if total > 0.0 { 0.0 } else { place(if justify == Align::Stretch { Align::Start } else { justify }, left, 0.0).0.max(0.0) };
                for (k, (w, h)) in self.kids.iter_mut().zip(sizes) {
                    let (dy, h) = place(k.own_align.unwrap_or(align), r.h, h);
                    k.arrange(gfx, Rect::new(x, r.y + dy, w, h));
                    x += w + gap;
                }
            }
            Kind::Col | Kind::Scroll => {
                let scroll = matches!(self.kind, Kind::Scroll);
                let total: f32 = if scroll { 0.0 } else { self.kids.iter().map(|k| k.grow).sum() };
                let sizes: Vec<_> = self.kids.iter_mut().map(|k| k.measure(gfx, r.w)).collect();
                let used: f32 = gaps + self.kids.iter().zip(&sizes).filter(|(k, _)| total == 0.0 || k.grow == 0.0).map(|(_, s)| s.1).sum::<f32>();
                let left = r.h - used;
                let mut y = r.y + if total > 0.0 || scroll { 0.0 } else { place(if justify == Align::Stretch { Align::Start } else { justify }, left, 0.0).0.max(0.0) };
                for (k, (w, h)) in self.kids.iter_mut().zip(sizes) {
                    let h = if total > 0.0 && k.grow > 0.0 { left.max(0.0) * k.grow / total } else { h };
                    let (dx, wide) = place(k.own_align.unwrap_or(align), r.w, w);
                    // 太宽的地方不拉满，放在正中间
                    let w = k.w.unwrap_or(wide.min(k.max.0));
                    let dx = if k.w.is_none() && w < wide { dx + (wide - w) / 2.0 } else { dx };
                    k.arrange(gfx, Rect::new(r.x + dx, y, w, h));
                    y += h + gap;
                }
            }
            Kind::Stack | Kind::Bubble { .. } => {
                for k in &mut self.kids {
                    let (w, h) = k.measure(gfx, r.w);
                    let spot = if let Some((x, y)) = k.at {
                        // 同时写了 grow 的，铺满整个底板
                        let (w, h) = if k.grow > 0.0 { (r.w, r.h) } else { (w, h) };
                        let far = |v: f32, space: f32, size: f32| if v.is_sign_negative() { space + v - size } else { v };
                        Rect::new(r.x + far(x, r.w, w), r.y + far(y, r.h, h), w, h)
                    } else {
                        let (dx, w) = if k.w.is_some() { place(if align == Align::Stretch { Align::Start } else { align }, r.w, w) } else { place(k.own_align.unwrap_or(align), r.w, w) };
                        let (dy, h) = if k.h.is_some() { place(justify, r.h, h) } else { place(if justify == Align::Start { Align::Stretch } else { justify }, r.h, h) };
                        Rect::new(r.x + dx, r.y + dy, w, h)
                    };
                    k.arrange(gfx, spot);
                }
            }
            Kind::Wrap => {
                let sizes: Vec<_> = self.kids.iter_mut().map(|k| k.measure(gfx, r.w)).collect();
                let mut y = r.y;
                for line in wrapped(&sizes, r.w, gap) {
                    let mut x = r.x + place(if justify == Align::Stretch { Align::Start } else { justify }, r.w, line.w).0;
                    for i in line.from..line.to {
                        let (w, h) = sizes[i];
                        self.kids[i].arrange(gfx, Rect::new(x, y + (line.h - h) / 2.0, w, h));
                        x += w + gap;
                    }
                    y += line.h + gap;
                }
            }
            Kind::Grid(columns) => {
                let cell = (r.w - gap * (columns as f32 - 1.0)) / columns as f32;
                let mut y = r.y;
                for line in self.kids.chunks_mut(columns) {
                    let h = line.iter_mut().map(|k| k.measure(gfx, cell).1).fold(0.0, f32::max);
                    for (i, k) in line.iter_mut().enumerate() { k.arrange(gfx, Rect::new(r.x + i as f32 * (cell + gap), y, cell, h)); }
                    y += h + gap;
                }
            }
            _ => {}
        }
    }
}

fn parts(links: &[Node]) -> Vec<(u32, u32)> { links.iter().filter_map(|k| k.part).collect() }

struct Line {
    from: usize,
    to: usize,
    w: f32,
    h: f32,
}

fn wrapped(sizes: &[(f32, f32)], width: f32, gap: f32) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    for (i, (w, h)) in sizes.iter().enumerate() {
        match out.last_mut() {
            Some(l) if l.w + gap + w <= width + 0.01 => {
                l.w += gap + w;
                l.h = l.h.max(*h);
                l.to = i + 1;
            }
            _ => out.push(Line { from: i, to: i + 1, w: *w, h: *h }),
        }
    }
    out
}
