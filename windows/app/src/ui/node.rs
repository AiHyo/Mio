//! 界面的描述：一棵由行、列、文字、图标组成的树。每次有变化就整棵重写一遍，和上一棵比较之后只改不同的地方。
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use mio_core::database::Coat;
use mio_core::mail::web::Url;

use super::print::Print;
use crate::App;
use crate::art::cat::{Crop, Pose};
use crate::model::Order;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w, h } }
    pub fn has(self, x: f32, y: f32) -> bool { x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h }
    /// 把两块都包进去
    pub fn join(self, o: Self) -> Self {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Self { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }
    pub fn moved(self, dx: f32, dy: f32) -> Self { Self { x: self.x + dx, y: self.y + dy, ..self } }
    pub fn inset(self, p: Pad) -> Self { Self { x: self.x + p.l, y: self.y + p.t, w: (self.w - p.l - p.r).max(0.0), h: (self.h - p.t - p.b).max(0.0) } }
}

/// 颜色，0xAARRGGBB
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Color(pub u32);
impl Color {
    pub const CLEAR: Self = Self(0);
    pub const fn rgb(v: u32) -> Self { Self(0xFF00_0000 | v) }
    pub fn alpha(self, a: f32) -> Self { Self(((self.a() * a * 255.0).round() as u32) << 24 | self.0 & 0xFF_FFFF) }
    pub fn a(self) -> f32 { (self.0 >> 24) as f32 / 255.0 }
    pub fn channel(self, shift: u32) -> f32 { (self.0 >> shift & 255) as f32 / 255.0 }
    /// 和另一个颜色混在一起，k 是自己占几成
    pub fn mix(self, o: Self, k: f32) -> Self {
        let one = |s: u32| ((self.0 >> s & 255) as f32 * k + (o.0 >> s & 255) as f32 * (1.0 - k)).round() as u32;
        Self(one(24) << 24 | one(16) << 16 | one(8) << 8 | one(0))
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pad {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}
impl From<f32> for Pad {
    fn from(v: f32) -> Self { Self { l: v, t: v, r: v, b: v } }
}
/// （左右，上下）
impl From<(f32, f32)> for Pad {
    fn from((x, y): (f32, f32)) -> Self { Self { l: x, t: y, r: x, b: y } }
}
/// （左，上，右，下）
impl From<(f32, f32, f32, f32)> for Pad {
    fn from((l, t, r, b): (f32, f32, f32, f32)) -> Self { Self { l, t, r, b } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

pub type Act = Rc<dyn Fn(&mut App)>;
pub type Typed = Rc<dyn Fn(&mut App, String)>;
/// 鼠标来了是真，走了是假
pub type Over = Rc<dyn Fn(&mut App, bool)>;

#[derive(Clone, PartialEq, Debug)]
pub struct Text {
    pub words: Rc<str>,
    pub size: f32,
    pub weight: u16,
    pub color: Color,
    /// 最多几行，放不下的用省略号；0 是不限
    pub lines: u32,
    pub align: Align,
    /// 大标题用的字形
    pub display: bool,
    pub height: f32,
}

/// 样子一样的一截字
#[derive(Clone, PartialEq, Debug)]
pub struct Span {
    pub words: Rc<str>,
    pub size: f32,
    pub weight: u16,
    pub color: Color,
    /// 每个字一样宽，写代码的那种
    pub mono: bool,
}

/// 能选中、能复制的一段字，里面可以有粗有细。链接是它的孩子，各占其中一截
#[derive(Clone, PartialEq, Debug)]
pub struct Rich {
    pub spans: Vec<Span>,
    pub height: f32,
    /// 同 Text
    pub lines: u32,
    pub align: Align,
    /// 和上一段一起复制时，中间隔着什么
    pub before: &'static str,
    /// 选中了第几个字到第几个，按 UTF-16 数
    pub picked: (u32, u32),
}
impl Rich {
    pub fn words(&self) -> String { self.spans.iter().map(|s| &*s.words).collect() }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Icon {
    /// SVG 的路径
    pub path: &'static str,
    /// 画布多大，通常是 24
    pub canvas: f32,
    /// 画布的左上角
    pub origin: (f32, f32),
    pub size: f32,
    pub color: Color,
    /// 描边的粗细；0 是填满
    pub line: f32,
}

#[derive(Clone)]
pub struct Field {
    pub value: String,
    pub hint: Rc<str>,
    pub text: Text,
    pub secret: bool,
    pub change: Typed,
    pub enter: Option<Act>,
    /// 按了 Esc：不要刚打的了
    pub escape: Option<Act>,
    /// 打完字、焦点离开时
    pub done: Option<Act>,
}

/// 从某一块弹出来的菜单、日历
pub struct Pop {
    pub node: Node,
    pub close: Act,
    /// 和它的左边对齐，还是右边
    pub align: Align,
}

#[derive(Clone)]
pub enum Kind {
    Row,
    Col,
    /// 一个叠一个，后面的在上面
    Stack,
    /// 一行放不下就换行
    Wrap,
    Grid(usize),
    Text(Text),
    Rich(Rich),
    Icon(Icon),
    Picture(Rc<Print>),
    /// 一道光，从左扫到右，来回不停。后面是要走多远
    Beam(Color, f32),
    Field(Field),
    Scroll,
    Cat { coat: Coat, pose: Pose, crop: Crop },
    /// 会变形的玻璃：bead 有值时是一颗珠子，停在底边的这个横坐标上；没有就铺满。里面的东西不跟着动，只露出它盖住的部分
    Bubble { bead: Option<f32>, glass: bool },
}

/// 输入框外面那一圈
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lit {
    #[default]
    None,
    /// 打字时换成不透明的底，底边亮起来
    Box,
    /// 同上，不打字时看不见框
    Bare,
}

/// 读屏软件听到的是什么
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Role {
    #[default]
    None,
    Button,
    Text,
    Heading,
    Edit,
    Tab(bool),
    Toggle(bool),
    Choice(bool),
    Link,
    Menu,
    MenuItem,
    Dialog,
    Image,
}

/// 出现时从哪里来，等几秒再动
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Enter {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub wait: f32,
    /// 跟着整页一起出现时也自己进场，到点就在，不淡入
    pub alone: bool,
}
impl Enter {
    pub const FADE: Self = Self { x: 0.0, y: 0.0, scale: 1.0, wait: 0.0, alone: false };
    pub const fn from(x: f32, y: f32) -> Self { Self { x, y, ..Self::FADE } }
    pub const fn grow(scale: f32) -> Self { Self { scale, ..Self::FADE } }
}

pub struct Node {
    pub kind: Kind,
    pub kids: Vec<Node>,
    pub id: u64,
    key: Option<u64>,
    seat: u64,
    /// 名字在整个窗口里算数，换到别的地方也还是同一个
    shared: bool,
    /// 同一层里谁画在上面，大的在上
    pub z: i8,
    /// 单独一层：位置、大小、颜色变了会平滑地过去
    pub layer: bool,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub min: (f32, f32),
    pub max: (f32, f32),
    pub grow: f32,
    pub pad: Pad,
    pub gap: f32,
    pub align: Align,
    pub justify: Align,
    pub own_align: Option<Align>,
    /// 在叠放里相对左上角的位置；负数从右边、下边数
    pub at: Option<(f32, f32)>,
    pub bg: Color,
    /// 底色从上到下渐变到这个颜色
    pub fade: Option<Color>,
    /// 从左上到右下渐变；数字是右上角那两圈光的大小，0 是没有
    pub slant: Option<f32>,
    pub radius: f32,
    pub stroke: Option<(Color, f32)>,
    pub under: Option<(Color, f32)>,
    pub shadow: bool,
    pub clip: bool,
    /// 刚出现时下面这么高的一截先挡着，过多久再放开
    pub sill: Option<(f32, f32)>,
    pub opacity: f32,
    /// 斜着放，转几度
    pub tilt: f32,
    pub enter: Option<Enter>,
    /// 离开时往哪里去
    pub leave: Enter,
    /// 动起来更有弹性
    pub lively: bool,
    pub act: Option<Act>,
    pub alt: Option<Act>,
    pub over: Option<Over>,
    pub hover: Option<Color>,
    /// 里面几行共用一块高亮，跟着鼠标滑
    pub glide: bool,
    /// 回车就是点它
    pub main: bool,
    pub enabled: bool,
    pub role: Role,
    pub label: Option<Rc<str>>,
    pub tip: Option<Rc<str>>,
    /// 挡得住鼠标，点它不会落到下面那一层
    pub solid: bool,
    pub lit: Lit,
    /// 输入框里的内容不对
    pub wrong: bool,
    /// 应用按这个名字找它：放光标、卷到看得见
    pub tag: Option<u64>,
    pub pop: Option<Box<Pop>>,
    /// 开着它的时候，键盘出不去
    pub trap: bool,
    /// 上面盖着别的页，点不到也听不到
    pub covered: bool,
    /// 很长的一页里，离得远的先不画。lazy 是可以这样，asleep 是现在正这样
    pub lazy: bool,
    pub asleep: bool,
    /// 一明一暗地等着
    pub breathe: bool,
    /// 描边画成虚线
    pub dashed: bool,
    /// 链接占上级那段字里的第几个到第几个；折了行就不是一整块，按这几块算
    pub part: Option<(u32, u32)>,
    /// 链接去哪，右键能复制
    pub address: Option<Arc<Url>>,
    pub spots: Vec<Rect>,
    pub rect: Rect,
    pub(super) wants: (f32, f32, f32),
}

/// 可以放进行、列里的东西
pub trait Put {
    fn put(self, to: &mut Vec<Node>);
}
impl Put for Node {
    fn put(self, to: &mut Vec<Node>) { to.push(self); }
}
impl Put for () {
    fn put(self, _: &mut Vec<Node>) {}
}
impl<T: Put> Put for Option<T> {
    fn put(self, to: &mut Vec<Node>) { if let Some(x) = self { x.put(to); } }
}
impl<T: Put> Put for Vec<T> {
    fn put(self, to: &mut Vec<Node>) { for (i, x) in self.into_iter().enumerate() { seat(to, i, x); } }
}
impl<T: Put, const N: usize> Put for [T; N] {
    fn put(self, to: &mut Vec<Node>) { for (i, x) in self.into_iter().enumerate() { seat(to, i, x); } }
}
macro_rules! tuples {
    ($($($t:ident)+;)*) => { $(#[allow(non_snake_case)] impl<$($t: Put),+> Put for ($($t,)+) { fn put(self, to: &mut Vec<Node>) { let ($($t,)+) = self; let mut i = 0..; $(seat(to, i.next().unwrap(), $t);)+ } })* };
}
/// 记下写在第几个位置。前面的这次没有，后面的也不会认错
fn seat(to: &mut Vec<Node>, i: usize, x: impl Put) {
    let from = to.len();
    x.put(to);
    for n in &mut to[from..] { n.seat = (n.seat ^ (i as u64 + 1)).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
}
tuples! { A; A B; A B C; A B C D; A B C D E; A B C D E F; A B C D E F G; A B C D E F G H; A B C D E F G H I; A B C D E F G H I J; A B C D E F G H I J K; A B C D E F G H I J K L; }

fn node(kind: Kind, kids: impl Put) -> Node {
    let mut list = vec![];
    kids.put(&mut list);
    Node {
        kind,
        kids: list,
        id: 0,
        key: None,
        seat: 0,
        shared: false,
        z: 0,
        layer: false,
        w: None,
        h: None,
        min: (0.0, 0.0),
        max: (f32::INFINITY, f32::INFINITY),
        grow: 0.0,
        pad: Pad::default(),
        gap: 0.0,
        align: Align::Stretch,
        justify: Align::Start,
        own_align: None,
        at: None,
        bg: Color::CLEAR,
        fade: None,
        slant: None,
        radius: 0.0,
        stroke: None,
        under: None,
        shadow: false,
        clip: false,
        sill: None,
        opacity: 1.0,
        tilt: 0.0,
        enter: None,
        leave: Enter::FADE,
        lively: false,
        act: None,
        alt: None,
        over: None,
        hover: None,
        glide: false,
        main: false,
        enabled: true,
        role: Role::None,
        label: None,
        tip: None,
        solid: false,
        lit: Lit::None,
        wrong: false,
        tag: None,
        pop: None,
        trap: false,
        covered: false,
        lazy: false,
        asleep: false,
        breathe: false,
        dashed: false,
        part: None,
        address: None,
        spots: vec![],
        rect: Rect::default(),
        wants: (-1.0, 0.0, 0.0),
    }
}

pub fn row(kids: impl Put) -> Node { Node { align: Align::Center, ..node(Kind::Row, kids) } }
pub fn col(kids: impl Put) -> Node { node(Kind::Col, kids) }
pub fn stack(kids: impl Put) -> Node { node(Kind::Stack, kids) }
pub fn wrap(kids: impl Put) -> Node { Node { align: Align::Center, ..node(Kind::Wrap, kids) } }
pub fn grid(columns: usize, kids: impl Put) -> Node { node(Kind::Grid(columns), kids) }
/// 里面的东西单独一层，滚动时整层挪
pub fn scroll(inside: Node) -> Node { Node { layer: true, clip: true, ..node(Kind::Scroll, Node { layer: true, ..inside }) } }
pub fn space() -> Node { node(Kind::Row, ()).grow() }
/// 空出一段
pub fn blank(w: f32, h: f32) -> Node { node(Kind::Row, ()).size(w, h) }
pub fn cat(coat: Coat, pose: Pose, crop: Crop) -> Node { Node { layer: true, ..node(Kind::Cat { coat, pose, crop }, ()) } }

pub fn bubble(bead: Option<f32>, glass: bool, inside: impl Put) -> Node { Node { layer: true, ..node(Kind::Bubble { bead, glass }, inside) } }

pub fn text(words: impl AsRef<str>) -> Node {
    let t = Text { words: words.as_ref().into(), size: 14.0, weight: 400, color: super::palette().fg, lines: 1, align: Align::Start, display: false, height: 20.0 };
    Node { role: Role::Text, ..node(Kind::Text(t), ()) }
}
/// 能选中的字。links 是其中的链接
pub fn rich(spans: Vec<Span>, links: Vec<Node>) -> Node {
    let height = spans.first().map_or(20.0, |s| (s.size * 1.5).round());
    Node { role: Role::Text, ..node(Kind::Rich(Rich { spans, height, lines: 0, align: Align::Start, before: "\n", picked: (0, 0) }), links) }
}
/// 同上，从头到尾一个样子
pub fn prose(words: impl AsRef<str>, size: f32, weight: u16, color: Color) -> Node { rich(vec![Span { words: words.as_ref().into(), size, weight, color, mono: false }], vec![]) }
/// 一段字里的链接，占第几个到第几个
pub fn link(part: (u32, u32), words: impl AsRef<str>) -> Node { Node { part: Some(part), ..node(Kind::Row, ()) }.label(words) }
pub fn beam(color: Color, wide: f32, far: f32) -> Node { Node { layer: true, ..node(Kind::Beam(color, far), ()) }.w(wide) }
pub fn picture(print: Rc<Print>) -> Node { Node { layer: true, ..node(Kind::Picture(print), ()) } }
pub fn icon(path: &'static str, size: f32) -> Node { node(Kind::Icon(Icon { path, canvas: 24.0, origin: (0.0, 0.0), size, color: super::palette().fg, line: 1.7 }), ()) }
pub fn field(value: &str, hint: impl AsRef<str>, change: impl Fn(&mut App, String) + 'static) -> Node {
    let Kind::Text(text) = text("").kind else { unreachable!() };
    Node { role: Role::Edit, ..node(Kind::Field(Field { value: value.into(), hint: hint.as_ref().into(), text, secret: false, change: Rc::new(change), enter: None, escape: None, done: None }), ()) }
}

impl Node {
    fn with(mut self, f: impl FnOnce(&mut Self)) -> Self {
        f(&mut self);
        self
    }
    fn words(self, f: impl FnOnce(&mut Text)) -> Self {
        self.with(|n| match &mut n.kind {
            Kind::Text(t) => f(t),
            Kind::Field(x) => f(&mut x.text),
            _ => {}
        })
    }
    /// 一段能选中的字，怎么排
    pub fn rich(self, f: impl FnOnce(&mut Rich)) -> Self { self.with(|n| if let Kind::Rich(r) = &mut n.kind { f(r) }) }

    /// 给它一个名字：排在哪里都认得出是同一个，变化时自己动
    pub fn key(self, key: impl Hash) -> Self {
        self.with(|n| {
            n.name(key);
            n.layer = true;
        })
    }
    /// 整个窗口里只有一个的，比如跟着选中项滑的那一块：换了父级也是滑过去，不是淡出再淡入
    pub fn shared(self, key: impl Hash) -> Self { Self { shared: true, ..self.key(key) } }
    pub fn z(self, z: i8) -> Self { Self { z, layer: true, ..self } }
    fn name(&mut self, key: impl Hash) {
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        self.key = Some(h.finish());
    }

    pub fn w(self, w: f32) -> Self { Self { w: Some(w), ..self } }
    pub fn h(self, h: f32) -> Self { Self { h: Some(h), ..self } }
    pub fn size(self, w: f32, h: f32) -> Self { Self { w: Some(w), h: Some(h), ..self } }
    pub fn min_w(self, w: f32) -> Self { Self { min: (w, self.min.1), ..self } }
    pub fn min_h(self, h: f32) -> Self { Self { min: (self.min.0, h), ..self } }
    pub fn max_w(self, w: f32) -> Self { Self { max: (w, self.max.1), ..self } }
    pub fn max_h(self, h: f32) -> Self { Self { max: (self.max.0, h), ..self } }
    pub fn grow(self) -> Self { Self { grow: 1.0, ..self } }
    pub fn pad(self, p: impl Into<Pad>) -> Self { Self { pad: p.into(), ..self } }
    pub fn gap(self, gap: f32) -> Self { Self { gap, ..self } }
    pub fn align(self, align: Align) -> Self { Self { align, ..self } }
    pub fn justify(self, justify: Align) -> Self { Self { justify, ..self } }
    /// 自己在父级里的对齐，不跟着别人
    pub fn own(self, a: Align) -> Self { Self { own_align: Some(a), ..self } }
    pub fn at(self, x: f32, y: f32) -> Self { Self { at: Some((x, y)), ..self } }
    pub fn center(self) -> Self { Self { align: Align::Center, justify: Align::Center, ..self } }

    pub fn bg(self, bg: Color) -> Self { Self { bg, ..self } }
    pub fn fade(self, to: Color) -> Self { Self { fade: Some(to), ..self } }
    pub fn slant(self, to: Color, halo: f32) -> Self { Self { fade: Some(to), slant: Some(halo), ..self } }
    pub fn radius(self, radius: f32) -> Self { Self { radius, ..self } }
    pub fn stroke(self, c: Color) -> Self { Self { stroke: Some((c, 1.0)), ..self } }
    pub fn stroked(self, c: Color, width: f32) -> Self { Self { stroke: Some((c, width)), ..self } }
    /// 底边的一道线：输入框、按钮的立体感
    pub fn under(self, c: Color, width: f32) -> Self { Self { under: Some((c, width)), ..self } }
    pub fn shadow(self) -> Self { Self { shadow: true, layer: true, ..self } }
    pub fn clip(self) -> Self { Self { clip: true, layer: true, ..self } }
    pub fn sill(self, low: f32, wait: f32) -> Self { Self { sill: Some((low, wait)), ..self.clip() } }
    pub fn opacity(self, opacity: f32) -> Self { Self { opacity, layer: true, ..self } }
    pub fn tilt(self, degrees: f32) -> Self { Self { tilt: degrees, layer: true, ..self } }
    pub fn enter(self, e: Enter) -> Self { Self { enter: Some(e), layer: true, ..self } }
    pub fn leave(self, e: Enter) -> Self { Self { leave: e, ..self } }
    pub fn lively(self) -> Self { Self { lively: true, ..self } }

    pub fn on(self, act: impl Fn(&mut App) + 'static) -> Self {
        let role = if self.role == Role::None { Role::Button } else { self.role };
        Self { act: Some(Rc::new(act)), role, ..self }
    }
    /// 点了用浏览器打开。停在上面时写着去哪个网站
    pub fn visit(self, url: &Arc<Url>) -> Self {
        let (go, host) = (url.clone(), url.host());
        // 长得离谱的只写末尾，是谁的网站看末尾就知道
        let tail = host.char_indices().rev().nth(79).map_or(host, |(i, _)| &host[i..]);
        Self { address: Some(url.clone()), ..self.role(Role::Link).tip(tail) }.on(move |a| a.orders.push(Order::Visit(go.to_string())))
    }
    pub fn alt(self, act: impl Fn(&mut App) + 'static) -> Self { Self { alt: Some(Rc::new(act)), ..self } }
    pub fn over(self, act: impl Fn(&mut App, bool) + 'static) -> Self { Self { over: Some(Rc::new(act)), ..self } }
    pub fn hover(self, c: Color) -> Self { Self { hover: Some(c), ..self } }
    pub fn glide(self) -> Self { Self { glide: true, ..self } }
    pub fn main(self) -> Self { Self { main: true, ..self } }
    pub fn enabled(self, enabled: bool) -> Self { Self { enabled, ..self } }
    pub fn role(self, role: Role) -> Self { Self { role, ..self } }
    pub fn label(self, l: impl AsRef<str>) -> Self { Self { label: Some(l.as_ref().into()), ..self } }
    pub fn tip(self, l: impl AsRef<str>) -> Self { Self { tip: Some(l.as_ref().into()), ..self } }
    pub fn solid(self) -> Self { Self { solid: true, ..self } }
    pub fn lit(self, lit: Lit) -> Self { Self { lit, ..self } }
    pub fn wrong(self, wrong: bool) -> Self { Self { wrong, ..self } }
    pub fn tag(self, tag: impl Hash) -> Self { Self { tag: Some(crate::model::nav::key(tag)), ..self } }
    pub fn trap(self) -> Self { Self { trap: true, ..self } }
    pub fn covered(self, covered: bool) -> Self { Self { covered, ..self } }
    pub fn lazy(self) -> Self { Self { lazy: true, layer: true, ..self } }
    pub fn dashed(self) -> Self { Self { dashed: true, ..self } }
    pub fn breathe(self) -> Self { Self { breathe: true, layer: true, ..self } }
    /// 开着的时候从自己这里弹出来
    pub fn pop(self, open: bool, align: Align, close: impl Fn(&mut App) + 'static, node: impl FnOnce() -> Node) -> Self {
        if !open { return self; }
        Self { pop: Some(Box::new(Pop { node: node(), close: Rc::new(close), align })), ..self }
    }

    pub fn font(self, size: f32, weight: u16) -> Self { self.words(|t| (t.size, t.weight, t.height) = (size, weight, (size * 1.43).round())) }
    pub fn small(self) -> Self { self.font(12.0, 400).color(super::palette().fg2) }
    pub fn weight(self, w: u16) -> Self { self.words(|t| t.weight = w) }
    pub fn leading(self, h: f32) -> Self { self.words(|t| t.height = h) }
    pub fn lines(self, n: u32) -> Self { self.words(|t| t.lines = n) }
    pub fn centered(self) -> Self { self.words(|t| t.align = Align::Center) }
    pub fn right(self) -> Self { self.words(|t| t.align = Align::End) }
    pub fn display(self) -> Self { self.words(|t| t.display = true).role(Role::Heading) }
    pub fn color(self, c: Color) -> Self {
        self.words(|t| t.color = c).with(|n| if let Kind::Icon(i) = &mut n.kind { i.color = c })
    }
    pub fn line(self, w: f32) -> Self { self.with(|n| if let Kind::Icon(i) = &mut n.kind { i.line = w }) }
    pub fn filled(self) -> Self { self.line(0.0) }
    /// 图案画在多大的画布上，左上角在哪
    pub fn canvas(self, canvas: f32, origin: (f32, f32)) -> Self { self.with(|n| if let Kind::Icon(i) = &mut n.kind { (i.canvas, i.origin) = (canvas, origin); }) }
    pub fn secret(self) -> Self { self.with(|n| if let Kind::Field(f) = &mut n.kind { f.secret = true }) }
    pub fn on_enter(self, act: impl Fn(&mut App) + 'static) -> Self { self.with(|n| if let Kind::Field(f) = &mut n.kind { f.enter = Some(Rc::new(act)) }) }
    pub fn on_escape(self, act: impl Fn(&mut App) + 'static) -> Self { self.with(|n| if let Kind::Field(f) = &mut n.kind { f.escape = Some(Rc::new(act)) }) }
    pub fn on_done(self, act: impl Fn(&mut App) + 'static) -> Self { self.with(|n| if let Kind::Field(f) = &mut n.kind { f.done = Some(Rc::new(act)) }) }

    /// 读给人听的话：自己写的，或者里面所有的字
    pub fn spoken(&self) -> String {
        if let Some(l) = &self.label { return l.to_string(); }
        match &self.kind {
            Kind::Text(t) => t.words.to_string(),
            Kind::Rich(r) => r.words(),
            Kind::Field(f) => f.hint.to_string(),
            _ => self.kids.iter().map(Self::spoken).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("，"),
        }
    }

    /// 从上到下给每个节点编号。有名字的按名字，没有的按写在哪个位置
    pub fn number(&mut self, id: u64) {
        self.id = id;
        for k in &mut self.kids {
            let mut h = DefaultHasher::new();
            (if k.shared { 0 } else { id }, k.key.ok_or(k.seat)).hash(&mut h);
            k.number(h.finish());
        }
    }

    /// 把弹出来的那块摘下来，连同它挂在谁身上
    pub fn lift(&mut self) -> Option<(u64, Pop)> {
        if let Some(p) = self.pop.take() { return Some((self.id, *p)); }
        self.kids.iter_mut().rev().find_map(Self::lift)
    }

    pub fn find(&self, id: u64) -> Option<&Self> { if self.id == id { Some(self) } else { self.kids.iter().find_map(|k| k.find(id)) } }
    /// 从最外面到它，一路经过谁。被盖住的不算
    pub fn trail(&self, id: u64) -> Vec<&Self> {
        fn dig<'a>(n: &'a Node, id: u64, out: &mut Vec<&'a Node>) -> bool {
            if n.covered { return false; }
            out.push(n);
            if n.id == id || n.kids.iter().any(|k| dig(k, id, out)) { return true; }
            out.pop();
            false
        }
        let mut out = vec![];
        dig(self, id, &mut out);
        out
    }
    /// 最上面那个开着的菜单或确认框
    pub fn trapped(&self) -> Option<&Self> {
        if self.covered { return None; }
        self.kids.iter().rev().find_map(Self::trapped).or_else(|| self.trap.then_some(self))
    }
    /// 能摸的猫
    pub fn is_pet(&self) -> bool { self.label.is_some() && matches!(self.kind, Kind::Cat { .. }) }
    /// 只走露着的那几页
    #[cfg(feature = "rehearse")]
    pub fn seen<'a>(&'a self, see: &mut impl FnMut(&'a Self)) {
        if self.covered { return; }
        see(self);
        for k in &self.kids { k.seen(see); }
    }
    pub fn walk<'a>(&'a self, see: &mut impl FnMut(&'a Self)) {
        see(self);
        for k in &self.kids { k.walk(see); }
    }
}
