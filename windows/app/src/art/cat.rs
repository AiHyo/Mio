//! 猫。每个部位是一层，会动的地方各有各的弹簧，动作和 Mac 版一样。
//! 出现时动一小会儿就静下来，之后只偶尔眨眼。静着的时候一帧都不画。
use std::hash::{BuildHasher, Hasher, RandomState};

use mio_core::database::Coat;

use super::motion::{BASE, Blend, How, POP, QUICK, SOFT, Spring, Track};
use super::shape::{self as cat, Fur, LINE, Shape, shape};
use crate::ui::node::Color;

/// 猫的状态：醒着、睡着、开心、叼着信、难过
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pose {
    Awake,
    Sleep,
    Joy,
    Mail,
    Sad,
    /// 正在看东西：左看看右看看
    Read,
}

/// 画多少。Peek 是趴在卡片后面的那只，有身子没有尾巴
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crop {
    Whole,
    Head,
    Peek,
}

impl Crop {
    /// 取画布上的哪一块：左、上、宽、高
    pub fn frame(self) -> (f32, f32, f32, f32) { if self == Self::Whole { (0.0, 0.0, SIZE.0, SIZE.1) } else { (12.0, 1.0, 104.0, 84.0) } }
}

/// 被摸着：往一边靠（1 是右，-1 是左，0 是不动身子只眯眼），或者笑开了
#[derive(Clone, Copy, PartialEq)]
enum Touch {
    Lean(f32),
    Laugh,
}

/// 平面上的变换：点 (x, y) 去到 (a·x + c·y + x0, b·x + d·y + y0)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Xf {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub x: f32,
    pub y: f32,
}
impl Xf {
    pub const ONE: Self = Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, x: 0.0, y: 0.0 };
    pub const fn moved(x: f32, y: f32) -> Self { Self { x, y, ..Self::ONE } }
    pub const fn sized(x: f32, y: f32) -> Self { Self { a: x, d: y, ..Self::ONE } }
    /// 先做自己，再做 o
    pub fn then(self, o: Self) -> Self {
        Self { a: self.a * o.a + self.b * o.c, b: self.a * o.b + self.b * o.d, c: self.c * o.a + self.d * o.c, d: self.c * o.b + self.d * o.d, x: self.x * o.a + self.y * o.c + o.x, y: self.x * o.b + self.y * o.d + o.y }
    }
}

/// 摆在哪、转几度、多大
#[derive(Clone, Copy, PartialEq, Debug)]
struct Spot {
    x: f32,
    y: f32,
    turn: f32,
    sx: f32,
    sy: f32,
}
impl Spot {
    const ONE: Self = Self { x: 0.0, y: 0.0, turn: 0.0, sx: 1.0, sy: 1.0 };
    const fn at(x: f32, y: f32) -> Self { Self { x, y, ..Self::ONE } }
    const fn sized(sx: f32, sy: f32) -> Self { Self { sx, sy, ..Self::ONE } }
    const fn new(x: f32, y: f32, turn: f32) -> Self { Self { x, y, turn, ..Self::ONE } }
    fn xf(self) -> Xf {
        let (s, c) = self.turn.to_radians().sin_cos();
        Xf { a: c * self.sx, b: s * self.sx, c: -s * self.sy, d: c * self.sy, x: self.x, y: self.y }
    }
}
impl Blend for Spot {
    fn blend(&self, o: &Self, k: f32) -> Self { Self { x: self.x.blend(&o.x, k), y: self.y.blend(&o.y, k), turn: self.turn.blend(&o.turn, k), sx: self.sx.blend(&o.sx, k), sy: self.sy.blend(&o.sy, k) } }
}

/// 眼睛眯成一条线、嘴合上、信收起来的样子
const SQUINT: Spot = Spot::sized(1.0, 0.1);
const CLOSED: Spot = Spot::sized(0.7, 0.01);
const FOLDED: Spot = Spot::sized(0.05, 0.05);
const WINCE: Spring = Spring::new(0.14, 1.0);
const LEANING: Spring = Spring::new(0.62, 0.76);
const RUBBING: Spring = Spring::new(0.5, 0.95);

/// 叠在原来样子上的小动作
struct Extra {
    begin: f64,
    time: f64,
    shape: Box<dyn Fn(f64) -> Xf>,
}

/// 部位，按从后往前画的顺序排，孩子紧跟在父亲后面
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(usize)]
#[allow(dead_code, reason = "有的部位不用单独点名，只占住顺序")]
enum P {
    Tail,
    Head,
    Bob,
    Chin,
    Body,
    Outline,
    Skull,
    Muzzle,
    Marks,
    Rim,
    EarL,
    InnerL,
    Flip,
    EarR,
    InnerR,
    Face,
    Blush,
    EyeL,
    GlintL,
    EyeR,
    GlintR,
    LidL,
    LidR,
    Brows,
    Tears,
    Nose,
    Jaw,
    JawLine,
    Mouth,
    Letter,
    Fold,
    Wrap,
    Mitts,
    DreamA,
    DreamB,
}

type Ink = fn(&Fur) -> Color;

struct Part {
    up: Option<P>,
    pivot: (f32, f32),
    fill: Option<Ink>,
    line: f32,
    path: Track<Shape>,
    spot: Track<Spot>,
    alpha: Track<f32>,
    /// 描边从哪里起、到哪里止，按全长的几成算
    trim: (Track<f32>, Track<f32>),
    extra: Vec<Extra>,
}

struct Heart {
    begin: f64,
    time: f64,
    size: f32,
    /// 起点、横飘、竖飘、摇摆
    way: [f32; 4],
}

#[derive(Clone, Copy)]
enum Later {
    Settle,
    Rub(f32),
    Doze,
    Blink,
    /// 往哪边看
    Scan(f32),
}

/// 接下来什么时候要再画
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wake {
    Now,
    At(f64),
    Never,
}

/// 画图的那支笔
pub trait Pen {
    /// 每个部位有自己的编号，形状没变时可以沿用上次准备好的
    fn draw(&mut self, id: usize, shape: &Shape, at: Xf, fill: Color, ink: Color, width: f32, trim: (f32, f32));
}

pub struct Cat {
    crop: Crop,
    pub coat: Coat,
    pub pose: Pose,
    pub dark: bool,
    /// 系统打开了“减弱动态效果”
    pub calm: bool,
    fur: Fur,
    touch: Option<Touch>,
    parts: Vec<Part>,
    hearts: Vec<Heart>,
    heart: Shape,
    later: Vec<(f64, Option<u32>, Later)>,
    visit: u32,
    pats: u32,
    looking: bool,
    peeked: f64,
}

pub const SIZE: (f32, f32) = (140.0, 116.0);
const MIDDLE: (f32, f32) = (64.0, 50.0);

fn chance() -> f64 { RandomState::new().build_hasher().finish() as f64 / u64::MAX as f64 }
fn between(a: f64, b: f64) -> f64 { a + (b - a) * chance() }

impl Cat {
    pub fn new(coat: Coat, pose: Pose, crop: Crop) -> Self {
        let mut c = Self { crop, coat, pose, dark: false, calm: false, fur: Fur::new(coat), touch: None, parts: vec![], hearts: vec![], heart: shape(cat::HEART), later: vec![], visit: 0, pats: 0, looking: false, peeked: 0.0 };
        c.build();
        c.apply(false, Pose::Awake, 0.0);
        c
    }

    fn build(&mut self) {
        let none: Shape = [].into();
        let thin = 1.6;
        let white: Ink = |_| Color::rgb(0xFF_FFFF);
        let mut add = |up: Option<P>, path: Shape, fill: Option<Ink>, line: f32, pivot: (f32, f32)| {
            self.parts.push(Part { up, pivot, fill, line, path: Track::new(path), spot: Track::new(Spot::ONE), alpha: Track::new(1.0), trim: (Track::new(0.0), Track::new(1.0)), extra: vec![] });
        };
        let zero = (0.0, 0.0);
        let torso = cat::seated();
        add(None, cat::tail(), Some(|f| f.mark), LINE, (94.0, 108.0));
        // 头里面的坐标都以头的正中为原点
        add(None, none.clone(), None, 0.0, zero);
        add(Some(P::Head), none.clone(), None, 0.0, (0.0, 26.0));
        // 下巴的线垫在身子后面，跟着头一起动：头和身子怎么错开，轮廓都是连着的
        add(Some(P::Bob), shape(cat::CHIN), None, LINE, zero);
        add(None, torso.fill, Some(|f| f.fur), 0.0, (64.0, 112.0));
        add(Some(P::Body), torso.line, None, LINE, zero);
        add(Some(P::Bob), shape(cat::SCALP), Some(|f| f.fur), 0.0, zero);
        add(Some(P::Bob), shape(cat::MUZZLE), Some(|f| f.light), 0.0, zero);
        add(Some(P::Bob), none.clone(), Some(|f| f.mark), 0.0, zero);
        add(Some(P::Bob), shape(cat::SKULL), None, LINE, zero);
        add(Some(P::Bob), shape(cat::EAR), Some(|f| f.fur), LINE, (-26.0, -25.0));
        add(Some(P::EarL), shape(cat::INNER), Some(|f| f.inner), 0.0, zero);
        add(Some(P::Bob), none.clone(), None, 0.0, zero);
        add(Some(P::Flip), shape(cat::EAR), Some(|f| if f.patched { f.mark } else { f.fur }), LINE, (-26.0, -25.0));
        add(Some(P::EarR), shape(cat::INNER), Some(|f| f.inner), 0.0, zero);
        add(Some(P::Bob), none.clone(), None, 0.0, zero);
        add(Some(P::Face), shape(cat::BLUSH), Some(|f| f.blush), 0.0, zero);
        for (eye, x) in [(P::EyeL, -18.2), (P::EyeR, 18.2)] {
            add(Some(P::Face), shape(&cat::oval(x, 4.1, 4.7, 5.3)), Some(|f| f.line), 0.0, (x, 4.4));
            add(Some(eye), shape(&cat::oval(x - 0.9, 2.0, 1.75, 1.75)), Some(white), 0.0, zero);
        }
        for _ in 0..2 { add(Some(P::Face), shape(cat::LID_FLAT), None, 2.7, zero); }
        add(Some(P::Face), shape(cat::BROWS), None, 1.7, zero);
        add(Some(P::Face), shape(&(cat::oval(-16.6, 6.6, 1.0, 1.0) + &cat::oval(19.8, 6.6, 1.0, 1.0))), Some(white), 0.0, zero);
        add(Some(P::Face), shape(cat::NOSE), Some(|f| f.line), 0.0, zero);
        // 嘴张开时从上嘴唇往下长
        add(Some(P::Face), shape(cat::TONGUE), Some(|f| f.tongue), 0.0, (0.0, 11.0));
        add(Some(P::Jaw), shape(cat::JAW), None, thin, zero);
        add(Some(P::Face), shape(cat::CALM), None, thin, zero);
        add(Some(P::Face), shape(cat::LETTER), Some(white), 2.0, (0.0, 15.0));
        add(Some(P::Letter), shape(cat::FOLD), None, 2.0, zero);
        add(None, shape(cat::UNWRAPPED), Some(|f| f.mark), LINE, zero);
        add(None, shape(cat::MITTS), Some(|f| f.fur), LINE, zero);
        add(None, shape("M0 0H5.4L0 6.2H5.4"), None, 1.8, zero);
        add(None, shape("M0 0H7L0 8H7"), None, 1.8, zero);

        self.part(P::Flip).spot = Track::new(Spot::sized(-1.0, 1.0));
        self.part(P::Wrap).trim.0 = Track::new(0.105);
        self.part(P::Mitts).spot = Track::new(Spot::at(12.1, 0.0));
        for p in [P::LidL, P::LidR, P::Brows, P::Tears, P::Jaw, P::Wrap, P::Mitts, P::DreamA, P::DreamB] { self.part(p).alpha = Track::new(0.0); }
        self.recolor();
    }

    fn part(&mut self, p: P) -> &mut Part { &mut self.parts[p as usize] }

    fn recolor(&mut self) {
        self.fur = Fur::new(self.coat);
        let marks = self.fur.marks.map_or_else(|| [].into(), shape);
        self.part(P::Marks).path = Track::new(marks);
    }

    // ---- 姿势 ----

    pub fn show(&mut self, coat: Coat, pose: Pose, t: f64) {
        if self.coat != coat {
            self.coat = coat;
            self.recolor();
        }
        if self.pose != pose {
            self.visit += 1;
            self.pats = 0;
            self.change(t, |c| (c.pose, c.touch) = (pose, None));
            self.read(t);
        }
    }

    /// 摸着的时候是醒着的样子，叼着的信不松口
    fn mood(&self) -> Pose {
        match self.touch {
            None => self.pose,
            Some(Touch::Laugh) => Pose::Joy,
            Some(Touch::Lean(_)) => if self.pose == Pose::Mail { Pose::Mail } else { Pose::Awake },
        }
    }
    /// 身子和耳朵的姿势。减弱动态效果时不往哪边靠，摸着只换表情，睡着的不会突然坐起来
    /// 演练用：脸上什么样、身子什么样
    #[cfg(feature = "rehearse")]
    pub fn told(&self) -> (String, String) {
        let face = match self.touch {
            Some(Touch::Laugh) => "笑开了".into(),
            Some(Touch::Lean(s)) => if s > 0.0 { "往右蹭" } else if s < 0.0 { "往左蹭" } else { "眯着眼" }.into(),
            None => format!("{:?}", self.pose).to_lowercase(),
        };
        (face, format!("{:?}", self.posture()).to_lowercase())
    }
    fn posture(&self) -> Pose { if self.touch == Some(Touch::Lean(0.0)) { self.pose } else { self.mood() } }
    fn side(&self) -> f32 { if let Some(Touch::Lean(s)) = self.touch { s } else { 0.0 } }

    fn change(&mut self, t: f64, act: impl FnOnce(&mut Self)) {
        let before = self.posture();
        act(self);
        self.apply(true, before, t);
        let after = self.posture();
        if after == Pose::Joy { self.cheer(t); } else if (before == Pose::Sleep) != (after == Pose::Sleep) { self.stir(t); }
    }

    fn apply(&mut self, animated: bool, before: Pose, t: f64) {
        let (mood, posture, side, touched) = (self.mood(), self.posture(), self.side(), self.touch.is_some());
        let (nap, joy, sad, mail) = (posture == Pose::Sleep, mood == Pose::Joy, posture == Pose::Sad, mood == Pose::Mail);
        let shut = nap || joy || touched;
        let on = animated && !self.calm;
        let wait = |d: f64| if on { d } else { 0.0 };
        self.stand(1.0, if side != 0.0 { LEANING } else if joy && before != Pose::Sleep { POP } else { SOFT }, on, t);
        if std::mem::take(&mut self.looking) { self.go(P::Bob, Spot::ONE, SOFT, on, t, 0.0); }
        self.go(P::Letter, if mail { Spot::new(0.0, 0.0, if side == 0.0 { -3.0 } else if side > 0.0 { -15.0 } else { 13.0 }) } else { FOLDED }, if mail { POP } else { QUICK }, on, t, 0.0);
        self.fade(P::Letter, f32::from(mail), animated, 0.04, t, if mail { 0.0 } else { wait(0.14) });
        self.fade(P::Wrap, f32::from(nap), animated, if nap { 0.13 } else { 0.07 }, t, wait(if nap { 0.31 } else { 0.02 }));
        self.morph(P::Wrap, shape(if nap { cat::WRAP } else { cat::UNWRAPPED }), if nap { SOFT } else { BASE }, on, t, if nap { 0.26 } else { 0.0 });
        self.fade(P::Mitts, f32::from(nap), animated, 0.13, t, wait(if nap { 0.05 } else { 0.1 }));
        self.go(P::Mitts, Spot::at(if nap { 0.0 } else { 12.1 }, 0.0), SOFT, on, t, 0.0);
        for (z, x, y, low, alpha) in [(P::DreamA, 100.0, 33.0, 8.0, 0.5), (P::DreamB, 109.0, 20.0, 12.0, 0.36)] {
            self.fade(z, if nap { alpha } else { 0.0 }, animated, if nap { 0.35 } else { 0.08 }, t, if nap { wait(0.3) } else { 0.0 });
            self.go(z, Spot::new(x, y + if nap { 0.0 } else { low }, -6.0), SOFT, on, t, if nap { 0.3 } else { 0.0 });
        }
        for (ear, inner) in [(P::EarL, P::InnerL), (P::EarR, P::InnerR)] {
            self.morph(ear, shape(if sad { cat::DROOP } else { cat::EAR }), POP, on, t, 0.0);
            self.fade(inner, f32::from(!sad), animated, 0.13, t, 0.0);
        }
        // 眼睛先眯成一条线，再弯起来；睁开时反过来。眯眼要快，慢了像翻白眼
        for (eye, lid, x) in [(P::EyeL, P::LidL, -18.2), (P::EyeR, P::LidR, 18.2)] {
            self.go(eye, if shut { SQUINT } else { Spot::ONE }, if shut { WINCE } else { POP }, on, t, if shut { 0.0 } else { 0.04 });
            self.part(lid).spot = Track::new(Spot::at(x, 0.0));
            self.morph(lid, shape(if nap && !touched { cat::LID_DOZE } else if shut { cat::LID_SMILE } else { cat::LID_FLAT }), POP, on, t, if shut { 0.05 } else { 0.0 });
            for (l, alpha) in [(eye, !shut), (lid, shut)] { self.fade(l, f32::from(alpha), animated, 0.03, t, wait(if shut { 0.08 } else { 0.02 })); }
        }
        self.morph(P::Mouth, shape(if joy { cat::LAUGH } else if mood == Pose::Sad { cat::FROWN } else if mail { cat::BITE } else { cat::CALM }), POP, on, t, 0.0);
        self.go(P::Jaw, if joy { Spot::ONE } else { CLOSED }, if joy { POP } else { QUICK }, on, t, if joy { 0.06 } else { 0.0 });
        self.fade(P::Jaw, f32::from(joy), animated, 0.04, t, wait(if joy { 0.07 } else if mail { 0.0 } else { 0.1 }));
        for p in [P::Brows, P::Tears] { self.fade(p, f32::from(mood == Pose::Sad), animated, 0.13, t, 0.0); }
        self.fade(P::Blush, if joy || touched { 1.0 } else { 0.86 }, animated, 0.13, t, 0.0);
        self.go(P::Face, Spot::at(0.0, if sad { 1.4 } else { 0.0 }), QUICK, on, t, 0.0);
    }

    /// 头、身子、尾巴用同一条弹簧一起动。amount 是往旁边靠过去几成
    fn stand(&mut self, amount: f32, spring: Spring, on: bool, t: f64) {
        let (side, nap, joy, sad) = (self.side(), self.posture() == Pose::Sleep, self.mood() == Pose::Joy, self.posture() == Pose::Sad);
        let k = side * amount;
        let y = if joy { -1.2 } else if sad { 2.6 } else { -0.6 * k.abs() };
        let head = if nap { Spot { sx: 0.92, sy: 0.92, ..Spot::new(-10.0, 29.2, -10.0) } } else { Spot::new(2.4 * k, y, 19.0 * k) };
        self.go(P::Head, Spot { x: head.x + MIDDLE.0, y: head.y + MIDDLE.1, ..head }, spring, on, t, 0.0);
        // 下巴这一段由身子后面那条线来画；趴下时下巴压在爪子上，要画在前面
        let gap = if nap || self.crop == Crop::Head { 0.0 } else { 0.2 };
        let how = on.then_some(How::Spring(spring));
        let rim = &mut self.part(P::Rim).trim;
        rim.0.go(gap, how, t, 0.0);
        rim.1.go(1.0 - gap, how, t, 0.0);
        let (lean, tail) = cat::leaning(side, amount);
        let torso = if nap { cat::loaf() } else if sad { cat::slumped() } else if side != 0.0 { lean } else if self.crop == Crop::Peek { cat::perched() } else { cat::seated() };
        self.morph(P::Body, torso.fill, spring, on, t, 0.0);
        self.morph(P::Outline, torso.line, spring, on, t, 0.0);
        self.morph(P::Tail, if joy { shape(cat::TAIL_UP) } else if side == 0.0 { cat::tail() } else { tail }, if joy { SOFT } else { spring }, on, t, 0.0);
    }

    fn go(&mut self, p: P, to: Spot, s: Spring, on: bool, t: f64, delay: f64) { self.part(p).spot.go(to, on.then_some(How::Spring(s)), t, delay); }
    fn morph(&mut self, p: P, to: Shape, s: Spring, on: bool, t: f64, delay: f64) { self.part(p).path.go(to, on.then_some(How::Spring(s)), t, delay); }
    fn fade(&mut self, p: P, to: f32, on: bool, over: f64, t: f64, delay: f64) { self.part(p).alpha.go(to, on.then_some(How::Even(over)), t, delay); }

    // ---- 动一小会儿就静下来 ----

    /// 按几个关键的数走一遍，中间慢进慢出
    fn keys(&mut self, p: P, values: Vec<f32>, times: &'static [f32], time: f64, t: f64, shape: fn(f32) -> Xf) {
        let shape = Box::new(move |t: f64| {
            let k = (t / time) as f32;
            let i = (1..times.len() - 1).find(|i| k < times[*i]).unwrap_or(times.len() - 1);
            let part = ((k - times[i - 1]) / (times[i] - times[i - 1])).clamp(0.0, 1.0);
            shape(values[i - 1].blend(&values[i], part * part * (3.0 - 2.0 * part)))
        });
        self.part(p).extra.push(Extra { begin: t, time, shape });
    }

    /// 打开面板、睡下、醒来的时候动一下：尾巴摆一次、呼吸一次，然后完全静止
    pub fn stir(&mut self, t: f64) {
        if self.calm || self.crop != Crop::Whole { return; }
        let nap = self.posture() == Pose::Sleep;
        let (time, deep) = if nap { (2.8, 0.022) } else { (2.6, 0.014) };
        self.keys(P::Body, vec![0.0, deep, 0.0], &[0.0, 0.5, 1.0], time, t, |v| Xf::sized(1.0 - v / 2.0, 1.0 + v));
        self.keys(P::Bob, vec![0.0, if nap { -1.5 } else { -1.0 }, 0.0], &[0.0, 0.5, 1.0], time, t, |v| Xf::moved(0.0, v));
        if !nap { self.keys(P::Tail, vec![0.0, -9.0, 3.0, -5.0, 0.0], &[0.0, 0.28, 0.55, 0.8, 1.0], time, t, |v| Spot::new(0.0, 0.0, v).xf()); }
    }

    /// 高兴：身子往下一缩再弹起来，头、耳朵、尾巴一个比一个晚一点
    fn cheer(&mut self, t: f64) {
        if self.calm { return; }
        for (ear, late) in [(P::EarL, 0.03), (P::EarR, 0.05)] { self.nudge(ear, Spring::new(0.36, 0.26), t + late, |k| tip(-0.22 * k)); }
        self.nudge(P::Bob, Spring::new(0.44, 0.32), t, |k| Xf::moved(0.0, 4.4 * k));
        if self.crop == Crop::Head { return; }
        self.squash(0.055, Spring::new(0.42, 0.34), t);
        self.nudge(P::Tail, Spring::new(0.8, 0.2), t + 0.06, |k| Spot::new(0.0, 0.0, -9.0 * k).xf());
    }

    /// 身子往下一缩，头跟着低一点
    fn squash(&mut self, amount: f32, spring: Spring, t: f64) {
        self.nudge(P::Body, spring, t, move |k| Xf::sized(1.0 + amount / 2.0 * k, 1.0 - amount * k));
        self.nudge(P::Bob, spring, t, move |k| Xf::moved(0.0, 34.0 * amount * k));
    }

    /// 碰一下就弹回来的动作，按弹簧受力之后的样子算。只叠加、不替换，连着摸几下也接得上。shape 收到的是偏离了几成
    fn nudge(&mut self, p: P, s: Spring, begin: f64, shape: impl Fn(f32) -> Xf + 'static) {
        let w = std::f64::consts::TAU / s.response;
        let (fall, ring) = (s.damping * w, w * (1.0 - s.damping * s.damping).sqrt());
        let peak = ring.atan2(fall) / ring;
        let top = (-fall * peak).exp() * (ring * peak).sin();
        self.part(p).extra.push(Extra { begin, time: 4.6 / fall, shape: Box::new(move |t| shape(((-fall * t).exp() * (ring * t).sin() / top) as f32)) });
    }

    // ---- 摸一摸 ----

    /// 整只往手这边靠，眯着眼蹭两下；连着摸就笑开。嘴里叼着信就不张嘴，减弱动态效果时只眯眼
    pub fn pet(&mut self, side: f32, t: f64) {
        self.visit += 1;
        self.pats += 1;
        let laugh = self.pose != Pose::Mail && self.pats > 2 && !self.calm;
        let next = if laugh { Touch::Laugh } else { Touch::Lean(if self.calm { 0.0 } else { side }) };
        if self.touch != Some(next) { self.change(t, |c| c.touch = Some(next)); } else if laugh { self.cheer(t); } else { self.stand(1.0, LEANING, !self.calm, t); }
        let mine = Some(self.visit);
        self.later.push((t + if laugh { 1.5 } else { 1.75 }, mine, Later::Settle));
        if self.calm { return; }
        self.love(t);
        if laugh { return; }
        for (at, amount) in [(0.42, 0.62), (0.72, 1.0), (1.02, 0.68), (1.3, 1.0)] { self.later.push((t + at, mine, Later::Rub(amount))); }
        let press = Spring::new(0.36, 0.5);
        self.squash(0.03, press, t);
        self.nudge(P::Bob, press, t, |k| Xf::moved(0.0, 1.6 * k));
        self.nudge(if side > 0.0 { P::EarR } else { P::EarL }, Spring::new(0.5, 0.4), t + 0.14, |k| tip(0.12 * k));
    }

    /// 冒几颗爱心：大小、快慢、飘的路线都不一样，飘没了就拿掉
    fn love(&mut self, t: f64) {
        for (i, (x, size, delay)) in [(20.0, 1.0, 0.14), (-24.0, 0.78, 0.24), (0.0, 0.6, 0.4)].into_iter().enumerate() {
            let way = [x + between(-9.0, 9.0), between(-4.0, 4.0), between(-3.0, 3.0), between(-8.0, 8.0)].map(|v| v as f32);
            self.hearts.push(Heart { begin: t + delay, time: 1.25 + i as f64 * 0.14 + between(-0.1, 0.1), size, way });
        }
    }

    // ---- 眨眼、看人 ----

    /// 开始偶尔眨眼。窗口不在了就不用再叫它
    pub fn live(&mut self, t: f64) {
        self.later.retain(|l| !matches!(l.2, Later::Blink));
        self.later.push((t + between(4.5, 9.5), None, Later::Blink));
    }

    /// 看东西的话，开始左右来回看
    fn read(&mut self, t: f64) {
        self.later.retain(|l| !matches!(l.2, Later::Scan(_)));
        if self.pose == Pose::Read && !self.calm { self.later.push((t, None, Later::Scan(1.0))); }
    }

    fn blink(&mut self, t: f64) {
        if self.calm || self.touch.is_some() || self.pose == Pose::Joy { return; }
        if self.pose != Pose::Sleep && chance() < 0.7 {
            for eye in [P::EyeL, P::EyeR] { self.keys(eye, vec![1.0, 0.08, 0.08, 1.0], &[0.0, 0.35, 0.5, 1.0], 0.22, t, |v| Xf::sized(1.0, v)); }
        } else {
            self.keys(if chance() < 0.5 { P::EarL } else { P::EarR }, vec![0.0, -0.2, 0.0], &[0.0, 0.4, 1.0], 0.4, t, tip);
        }
    }

    /// 眼睛和头跟着指针转一点。坐标是画布上的
    pub fn follow(&mut self, x: f32, y: f32, t: f64) {
        if matches!(self.pose, Pose::Awake | Pose::Mail) { self.gaze(x, y, t); }
    }
    fn gaze(&mut self, x: f32, y: f32, t: f64) {
        if self.touch.is_some() || self.calm { return; }
        let (dx, dy) = (x - MIDDLE.0, y - MIDDLE.1);
        let far = dx.hypot(dy).max(1.0);
        let k = (far / 200.0).min(1.0);
        let (x, y) = (dx / far * k, dy / far * k);
        self.go(P::Face, Spot::at(x * 2.4, y * 1.7), BASE, true, t, 0.0);
        self.go(P::Bob, Spot::new(x * 0.3, y * 0.9, x * 2.2), SOFT, true, t, 0.0);
        self.looking = true;
    }

    /// 睡着时鼠标移过来，睁一只眼看看
    pub fn peek(&mut self, t: f64) {
        if self.mood() != Pose::Sleep || t < self.peeked { return; }
        self.peeked = t + 1.6;
        self.look(true, t);
        self.later.push((t + 1.3, None, Later::Doze));
    }

    fn look(&mut self, ajar: bool, t: f64) {
        self.go(P::EyeR, if ajar { Spot::sized(1.0, 0.7) } else { SQUINT }, if ajar { POP } else { WINCE }, !self.calm, t, 0.0);
        self.fade(P::EyeR, f32::from(ajar), true, 0.13, t, 0.0);
        self.fade(P::LidR, f32::from(!ajar), true, 0.13, t, 0.0);
    }

    // ---- 一帧 ----

    /// 做完到点该做的事，回答接下来什么时候再来
    pub fn tick(&mut self, t: f64) -> Wake {
        while let Some(i) = (0..self.later.len()).filter(|i| self.later[*i].0 <= t).min_by(|a, b| self.later[*a].0.total_cmp(&self.later[*b].0)) {
            let (_, visit, what) = self.later.remove(i);
            if visit.is_some_and(|v| v != self.visit) { continue; }
            match what {
                Later::Settle => {
                    self.pats = 0;
                    self.change(t, |c| c.touch = None);
                }
                Later::Rub(amount) => self.stand(amount, RUBBING, true, t),
                Later::Doze => if self.mood() == Pose::Sleep { self.look(false, t) },
                Later::Scan(side) => {
                    self.gaze(MIDDLE.0 + side * 200.0, MIDDLE.1 + 70.0, t);
                    self.later.push((t + 0.62, None, Later::Scan(-side)));
                }
                Later::Blink => {
                    self.blink(t);
                    self.live(t);
                }
            }
        }
        for p in &mut self.parts { p.extra.retain(|e| t < e.begin + e.time); }
        self.hearts.retain(|h| t < h.begin + h.time);
        let end = self.parts.iter().map(|p| p.path.end().max(p.spot.end()).max(p.alpha.end()).max(p.trim.0.end()).max(p.trim.1.end())).fold(0.0, f64::max);
        if t < end || !self.hearts.is_empty() || self.parts.iter().any(|p| !p.extra.is_empty()) { return Wake::Now; }
        self.later.iter().map(|l| l.0).min_by(f64::total_cmp).map_or(Wake::Never, Wake::At)
    }

    /// 把这一刻的样子画出来，at 是画布放到哪、放多大
    pub fn draw(&self, t: f64, at: Xf, pen: &mut dyn Pen) {
        let shown = match self.crop {
            Crop::Whole => 0..self.parts.len(),
            Crop::Head => P::Skull as usize..P::Letter as usize,
            Crop::Peek => P::Chin as usize..P::Letter as usize,
        };
        let mut placed: Vec<(Xf, f32)> = Vec::with_capacity(self.parts.len());
        for (i, p) in self.parts.iter().enumerate() {
            let (up, dim) = p.up.map_or((at, 1.0), |u| placed[u as usize]);
            let extra = p.extra.iter().filter(|e| t >= e.begin).fold(Xf::ONE, |m, e| m.then((e.shape)(t - e.begin)));
            let xf = Xf::moved(-p.pivot.0, -p.pivot.1).then(extra).then(p.spot.now(t).xf()).then(Xf::moved(p.pivot.0, p.pivot.1)).then(up);
            let alpha = dim * p.alpha.now(t);
            placed.push((xf, alpha));
            if alpha <= 0.0 || !shown.contains(&i) { continue; }
            let path = p.path.now(t);
            if path.is_empty() { continue; }
            let fill = p.fill.map_or(Color::CLEAR, |f| f(&self.fur).alpha(alpha));
            let dream = i >= P::DreamA as usize && self.dark;
            let ink = if p.line == 0.0 { Color::CLEAR } else if dream { Color::rgb(0xD5_DAE0).alpha(alpha) } else { self.fur.line.alpha(alpha) };
            pen.draw(i, &path, xf, fill, ink, p.line, (p.trim.0.now(t), p.trim.1.now(t)));
        }
        for h in self.hearts.iter().filter(|h| t >= h.begin) {
            let p = ((t - h.begin) / h.time) as f32;
            let [c, a, b, sway] = h.way;
            let grow = if p < 0.16 { p * 7.5 } else if p < 0.32 { 1.4 - p * 1.25 } else { 1.032 - p * 0.1 };
            let size = (0.62 * h.size * grow).max(0.001);
            let spot = Spot { sx: size, sy: size, ..Spot::new(64.0 + c * (0.9 + 0.6 * (p * 2.6).sin()) + a * p, 22.0 - 35.0 * (1.0 - (1.0 - p).powf(2.2)) + b * p, sway * (p * 5.0).cos()) };
            let glow = if p < 0.1 { p / 0.1 } else if p < 0.55 { 1.0 } else { (1.0 - p) / 0.45 };
            let color = self.fur.heart.alpha(glow);
            pen.draw(self.parts.len(), &self.heart, spot.xf().then(at), color, color, 1.6, (0.0, 1.0));
        }
    }
}

/// 耳朵尖往里歪，负数是往外。只推耳朵尖，耳朵根留在头的线上
fn tip(k: f32) -> Xf { Xf { a: 1.0 - 0.467 * k, b: 0.321 * k, c: -0.679 * k, d: 1.0 + 0.467 * k, x: 0.0, y: 0.0 } }
