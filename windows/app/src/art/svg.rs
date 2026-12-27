/// SVG 的 d 属性拆成一步步的笔画，曲线都换成三次的。支持图标和猫用到的全部命令，包括圆弧
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}
pub type Point = (f32, f32);

struct Reader<'a>(&'a [u8], usize);

impl Reader<'_> {
    fn peek(&self) -> u8 { *self.0.get(self.1).unwrap_or(&0) }
    fn skip(&mut self) { while matches!(self.peek(), b' ' | b',' | b'\n') { self.1 += 1; } }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = self.peek();
        c.is_ascii_alphabetic().then(|| {
            self.1 += 1;
            c
        })
    }

    fn digits(&mut self) { while self.peek().is_ascii_digit() { self.1 += 1; } }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let start = self.1;
        if matches!(self.peek(), b'-' | b'+') { self.1 += 1; }
        self.digits();
        if self.peek() == b'.' {
            self.1 += 1;
            self.digits();
        }
        if self.peek() | 0x20 == b'e' {
            self.1 += 1;
            if self.peek() == b'-' { self.1 += 1; }
            self.digits();
        }
        let v = std::str::from_utf8(&self.0[start..self.1]).ok().and_then(|s| s.parse().ok());
        if v.is_none() { self.1 = start; }
        v
    }

    /// 同一个命令后面还跟着数字，就继续按这个命令读
    fn more(&mut self) -> bool {
        let at = self.1;
        let more = self.number().is_some();
        self.1 = at;
        more
    }

    /// 圆弧的两个开关可以连着写，例如 a1 1 0 01.5.5
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = self.peek();
        matches!(c, b'0' | b'1').then(|| {
            self.1 += 1;
            c == b'1'
        })
    }

    fn point(&mut self) -> Option<Point> { Some((self.number()?, self.number()?)) }
}

pub fn parse(d: &str) -> Vec<Step> {
    let mut out = vec![];
    read(d, &mut out);
    out
}

fn read(d: &str, out: &mut Vec<Step>) -> Option<()> {
    let mut r = Reader(d.as_bytes(), 0);
    let (mut here, mut start): (Point, Point) = ((0.0, 0.0), (0.0, 0.0));
    let (mut last_c, mut last_q): (Option<Point>, Option<Point>) = (None, None);
    while let Some(c) = r.command() {
        let relative = c.is_ascii_lowercase();
        if c.eq_ignore_ascii_case(&b'Z') {
            out.push(Step::Close);
            (here, last_c, last_q) = (start, None, None);
            continue;
        }
        let mut first = true;
        loop {
            let real = |p: Point| if relative { (here.0 + p.0, here.1 + p.1) } else { p };
            let mirror = |p: Option<Point>| p.map_or(here, |p| (2.0 * here.0 - p.0, 2.0 * here.1 - p.1));
            let (mut c2, mut q1) = (None, None);
            // 二次曲线换成三次的
            let quad = |a: Point, p: Point| {
                let mid = |e: Point| (e.0 + (a.0 - e.0) * 2.0 / 3.0, e.1 + (a.1 - e.1) * 2.0 / 3.0);
                Step::Curve(mid(here), mid(p), p)
            };
            let end = match c.to_ascii_uppercase() {
                b'M' => {
                    let p = real(r.point()?);
                    if first { start = p; }
                    out.push(if first { Step::Move(p) } else { Step::Line(p) });
                    p
                }
                b'L' => real(r.point()?),
                b'H' => (r.number()? + if relative { here.0 } else { 0.0 }, here.1),
                b'V' => (here.0, r.number()? + if relative { here.1 } else { 0.0 }),
                b'C' => {
                    let (a, b, p) = (real(r.point()?), real(r.point()?), real(r.point()?));
                    out.push(Step::Curve(a, b, p));
                    c2 = Some(b);
                    p
                }
                b'S' => {
                    let (b, p) = (real(r.point()?), real(r.point()?));
                    out.push(Step::Curve(mirror(last_c), b, p));
                    c2 = Some(b);
                    p
                }
                b'Q' => {
                    let (a, p) = (real(r.point()?), real(r.point()?));
                    out.push(quad(a, p));
                    q1 = Some(a);
                    p
                }
                b'T' => {
                    let (a, p) = (mirror(last_q), real(r.point()?));
                    out.push(quad(a, p));
                    q1 = Some(a);
                    p
                }
                b'A' => {
                    let (radii, turn, large, sweep) = (r.point()?, r.number()?, r.flag()?, r.flag()?);
                    let p = real(r.point()?);
                    arc(out, here, p, radii, turn.to_radians(), large, sweep);
                    p
                }
                _ => return None,
            };
            if matches!(c.to_ascii_uppercase(), b'L' | b'H' | b'V') { out.push(Step::Line(end)); }
            (here, last_c, last_q, first) = (end, c2, q1, false);
            if !r.more() { break; }
        }
    }
    Some(())
}

/// 圆弧按不超过四分之一圈切成几段三次曲线
fn arc(out: &mut Vec<Step>, a: Point, b: Point, (rx, ry): Point, turn: f32, large: bool, sweep: bool) {
    let (rx, ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || a == b { return out.push(Step::Line(b)); }
    let (s, c) = turn.sin_cos();
    let (dx, dy) = ((a.0 - b.0) / 2.0, (a.1 - b.1) / 2.0);
    let (x, y) = (c * dx + s * dy, c * dy - s * dx);
    let grow = (x * x / (rx * rx) + y * y / (ry * ry)).max(1.0).sqrt();
    let (rx, ry) = (rx * grow, ry * grow);
    let bottom = rx * rx * y * y + ry * ry * x * x;
    let top = (rx * rx * ry * ry - bottom).max(0.0);
    let k = if large == sweep { -1.0 } else { 1.0 } * if bottom == 0.0 { 0.0 } else { (top / bottom).sqrt() };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let from = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut span = ((-y - cy) / ry).atan2((-x - cx) / rx) - from;
    let full = std::f32::consts::TAU;
    if sweep && span < 0.0 { span += full } else if !sweep && span > 0.0 { span -= full }
    let place = |px: f32, py: f32| {
        let (px, py) = (px * rx + cx, py * ry + cy);
        (c * px - s * py + (a.0 + b.0) / 2.0, s * px + c * py + (a.1 + b.1) / 2.0)
    };
    let n = (span.abs() / std::f32::consts::FRAC_PI_2 - 1e-3).ceil().max(1.0);
    let step = span / n;
    let pull = 4.0 / 3.0 * (step / 4.0).tan();
    for i in 0..n as usize {
        let (t0, t1) = (from + step * i as f32, from + step * (i + 1) as f32);
        let (s0, c0, s1, c1) = (t0.sin(), t0.cos(), t1.sin(), t1.cos());
        let end = if i + 1 == n as usize { b } else { place(c1, s1) };
        out.push(Step::Curve(place(c0 - pull * s0, s0 + pull * c0), place(c1 + pull * s1, s1 - pull * c1), end));
    }
}
