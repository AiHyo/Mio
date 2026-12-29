//! 画面：把描述变成一层层的图，交给系统去合成。动起来时由系统的合成器推着走，程序自己不逐帧计算；只有猫是自己画的。
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::rc::Rc;

use windows::Foundation::{IReference, TimeSpan};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2, Vector3};

use super::node::{Color, Enter, Kind, Node, Rect};
use super::palette;
use super::print::Print;
use crate::art::cat::{self, Cat, Crop, Wake, Xf};
use crate::art::motion::{BASE, POP, Spring, now, slow};
use crate::art::pen::{Brush, Kept};
use crate::gfx::{Gfx, Paint};

/// 底板的样子。同样的底板只画一小块，用的时候四角不动、中间拉开
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Plate {
    bg: Color,
    stroke: (Color, u32),
    under: (Color, u32),
    radius: u32,
    shadow: bool,
}
impl Plate {
    /// 渐变的底拉开会变形，不走这条路，和字一起画
    fn of(n: &Node, dim: f32) -> Option<Self> {
        let thin = |x: Option<(Color, f32)>| x.map_or((Color::CLEAR, 0), |(c, w)| (c.alpha(dim), w.to_bits()));
        let p = Self { bg: n.bg.alpha(dim), stroke: thin(n.stroke), under: thin(n.under), radius: n.radius.to_bits(), shadow: n.shadow };
        (n.fade.is_none() && !n.dashed && (p.bg.a() > 0.0 || p.stroke.0.a() > 0.0 || p.under.0.a() > 0.0 || p.shadow)).then_some(p)
    }
    fn plain(bg: Color, radius: f32) -> Self { Self { bg, stroke: (Color::CLEAR, 0), under: (Color::CLEAR, 0), radius: radius.to_bits(), shadow: false } }
    /// 影子往外伸多远
    fn out(self) -> f32 { if self.shadow { 22.0 } else { 0.0 } }
}

/// 一个节点自己的底：底色、描边、底边的线
fn board(n: &Node, at: Rect, dim: f32, to: &mut Vec<Paint>) {
    let radius = n.radius.min(at.w / 2.0).min(at.h / 2.0);
    if let (Some(halo), Some(end)) = (n.slant, n.fade) { to.push(Paint::Slant { at, radius, color: n.bg.alpha(dim), to: end.alpha(dim), halo }); } else if n.bg.a() > 0.0 { to.push(Paint::Fill { at, radius, color: n.bg.alpha(dim), to: n.fade.unwrap_or(n.bg).alpha(dim) }); }
    if let Some((c, width)) = n.under { to.push(Paint::Under { at, radius, color: c.alpha(dim), width }); }
    if let Some((c, width)) = n.stroke { to.push(Paint::Ring { at, radius, color: c.alpha(dim), width, dashed: n.dashed }); }
}

struct Art {
    sprite: SpriteVisual,
    surface: CompositionDrawingSurface,
    paints: Vec<Paint>,
    size: (i32, i32),
}

/// 会变形的玻璃。形状只有一份，底、边、内容的裁切都照着它，动起来就不会错开
struct Glass {
    shape: CompositionRoundedRectangleGeometry,
    shadow: SpriteVisual,
    at: Rect,
}
/// 珠子多大
const BEAD: f32 = 38.0;
/// 弹簧会冲过头一点，四周多留这么多
const SPILL: f32 = 12.0;

struct Layer {
    visual: ContainerVisual,
    glass: Option<Glass>,
    /// 装孩子的那一层，滚动时挪它
    inside: Option<ContainerVisual>,
    plate: Option<(SpriteVisual, Plate)>,
    art: Option<Art>,
    photo: Option<(SpriteVisual, Rc<Print>)>,
    thumb: Option<SpriteVisual>,
    at: Vector3,
    size: Vector2,
    /// 从哪一点放大、缩小
    center: Vector3,
    opacity: f32,
    kids: Vec<u64>,
    up: u64,
    leave: Enter,
    round: u32,
}

/// 自己画的猫
pub struct Puppet {
    pub cat: Cat,
    kept: Kept,
    sprite: SpriteVisual,
    surface: CompositionDrawingSurface,
    size: (i32, i32),
    base: Matrix3x2,
    /// 画布上的一格合多少
    pub unit: f32,
    wake: Wake,
    /// 在被盖住的那一页上
    hidden: bool,
}

/// 鼠标停着的那块要亮起来。at 是相对那一层的位置；group 一样的共用一块，换行时滑过去
#[derive(Clone, Copy, PartialEq)]
pub struct Shine {
    pub layer: u64,
    pub group: u64,
    pub at: Rect,
    pub color: Color,
    pub radius: f32,
}

/// 鼠标停着的那块、键盘选中的那一圈
struct Glow {
    layer: u64,
    node: u64,
    sprite: SpriteVisual,
    at: Rect,
    plate: Plate,
}

pub struct Stage {
    pub gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    pub root: ContainerVisual,
    layers: HashMap<u64, Layer>,
    plates: HashMap<Plate, CompositionNineGridBrush>,
    pub cats: HashMap<u64, Puppet>,
    /// 正在淡出的，到点拿掉
    leaving: Vec<(f64, VisualCollection, Visual)>,
    /// 列表里滑动的那条，和单个按钮上的那块
    glows: [Option<Glow>; 2],
    ring: Option<Glow>,
    round: u32,
    pub scale: f32,
    /// 系统打开了“减弱动态效果”
    pub calm: bool,
}

fn value<T: Into<IReference<T>> + RuntimeType>(v: T) -> IReference<T> { v.into() }
fn span(seconds: f64) -> TimeSpan { TimeSpan { duration: (seconds * slow() * 1e7) as i64 } }
/// 系统弹簧说的“周期”是角频率的倒数，不是来回一次的时间（实测曲线对出来的）
fn period(s: Spring) -> TimeSpan { span(s.response / TAU) }

/// 列表里的高亮从一行滑到另一行
const GLIDE: Spring = Spring::new(0.26, 0.9);

/// 猫的画布四周多留的地方：头会伸出来，爱心会飘上去
const ROOM: (f32, f32, f32, f32) = (12.0, 26.0, 12.0, 4.0);
/// 趴着的那只跳到最高时，头下面还要露出一截身子
const BELOW: f32 = 16.0;

impl Stage {
    pub fn new(hwnd: HWND, scale: f32, calm: bool) -> Result<Self> {
        let gfx = Gfx::shared()?;
        let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        Ok(Self { gfx, _target: target, root, layers: HashMap::new(), plates: HashMap::new(), cats: HashMap::new(), leaving: vec![], glows: [None, None], ring: None, round: 0, scale, calm })
    }

    /// 全拆掉，换个缩放从头来
    pub fn clear(&mut self, scale: f32) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.layers.clear();
        self.plates.clear();
        self.cats.clear();
        self.leaving.clear();
        (self.glows, self.ring, self.scale) = ([None, None], None, scale);
        Ok(())
    }

    fn px(&self, v: f32) -> f32 { (v * self.scale).round() }
    pub fn is_empty(&self) -> bool { self.layers.is_empty() }
    /// 系统里关了动画，或者又打开了
    pub fn hush(&mut self, calm: bool) {
        self.calm = calm;
        for p in self.cats.values_mut() { p.cat.calm = calm; }
    }

    // ---- 动画 ----

    pub fn slide(&self, v: &impl Interface, to: Vector3, s: Spring, wait: f32) -> Result<()> {
        let a = self.gfx.compositor.CreateSpringVector3Animation()?;
        a.SetDelayTime(span(f64::from(wait)))?;
        a.SetPeriod(period(s))?;
        a.SetDampingRatio(s.damping as f32)?;
        a.SetFinalValue(&value(to))?;
        v.cast::<Visual>()?.StartAnimation(h!("Offset"), &a)
    }

    fn stretch(&self, v: &impl Interface, to: Vector2, s: Spring) -> Result<()> { self.spring(v, h!("Size"), to, s) }
    fn spring(&self, v: &impl Interface, name: &HSTRING, to: Vector2, s: Spring) -> Result<()> {
        let a = self.gfx.compositor.CreateSpringVector2Animation()?;
        a.SetPeriod(period(s))?;
        a.SetDampingRatio(s.damping as f32)?;
        a.SetFinalValue(&value(to))?;
        v.cast::<CompositionObject>()?.StartAnimation(name, &a)
    }

    pub fn fade(&self, v: &impl Interface, to: f32, time: f64, delay: f64) -> Result<()> {
        let a = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(span(time))?;
        a.SetDelayTime(span(delay))?;
        v.cast::<Visual>()?.StartAnimation(h!("Opacity"), &a)
    }

    /// 一明一暗，一直到拿掉为止
    fn breathe(&self, v: &ContainerVisual) -> Result<()> {
        let a = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        for (at, to) in [(0.0, 1.0), (0.5, 0.45), (1.0, 1.0)] { a.InsertKeyFrame(at, to)?; }
        a.SetDuration(span(1.5))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(h!("Opacity"), &a)
    }

    /// 从左边外面扫到右边外面
    fn run(&self, v: &ContainerVisual, from: f32, to: f32) -> Result<()> {
        let c = &self.gfx.compositor;
        let (a, ease) = (c.CreateScalarKeyFrameAnimation()?, c.CreateCubicBezierEasingFunction(Vector2 { x: 0.42, y: 0.0 }, Vector2 { x: 0.58, y: 1.0 })?);
        a.InsertKeyFrame(0.0, from)?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &ease)?;
        a.SetDuration(span(1.25))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(h!("Offset.X"), &a)
    }

    fn swell(&self, v: &impl Interface, center: Vector3, from: Option<f32>, to: f32, s: Spring, wait: f32) -> Result<()> {
        let v: Visual = v.cast()?;
        v.SetCenterPoint(center)?;
        if let Some(k) = from { v.SetScale(Vector3 { x: k, y: k, z: 1.0 })?; }
        let a = self.gfx.compositor.CreateSpringVector3Animation()?;
        a.SetPeriod(period(s))?;
        a.SetDampingRatio(s.damping as f32)?;
        a.SetFinalValue(&value(Vector3 { x: to, y: to, z: 1.0 }))?;
        a.SetDelayTime(span(f64::from(wait)))?;
        v.StartAnimation(h!("Scale"), &a)
    }

    // ---- 底板 ----

    fn plate(&mut self, p: Plate) -> Result<CompositionNineGridBrush> {
        if let Some(b) = self.plates.get(&p) { return Ok(b.clone()); }
        let radius = f32::from_bits(p.radius);
        let edge = self.px(p.out()) + (radius * self.scale).ceil() + 2.0;
        let side = edge * 2.0 + 1.0;
        let surface = self.gfx.surface(side as i32, side as i32)?;
        let (out, k) = (self.px(p.out()) / self.scale, side / self.scale);
        let at = Rect::new(out, out, k - out * 2.0, k - out * 2.0);
        let mut paints = vec![];
        if p.shadow {
            // 一圈圈叠上去，越往外越淡，淡得越来越慢
            let (dark, rings, far) = (if palette().dark { 0.42 } else { 0.16 }, 16, 17.0);
            for i in (0..rings).rev() {
                let part = (i as f32 + 0.5) / rings as f32;
                let (grow, color) = (part * far, Color(0xFF00_0000).alpha(dark * 2.0 * (1.0 - part) / rings as f32));
                paints.push(Paint::Fill { at: Rect::new(at.x - grow, at.y - grow + 5.0, at.w + grow * 2.0, at.h + grow * 2.0), radius: radius + grow, color, to: color });
            }
        }
        paints.push(Paint::Fill { at, radius, color: p.bg, to: p.bg });
        if p.under.1 != 0 { paints.push(Paint::Under { at, radius, color: p.under.0, width: f32::from_bits(p.under.1) }); }
        if p.stroke.1 != 0 { paints.push(Paint::Ring { at, radius, color: p.stroke.0, width: f32::from_bits(p.stroke.1), dashed: false }); }
        self.gfx.draw(&surface, None, self.scale, (0.0, 0.0), |ctx| self.gfx.paint(ctx, &paints, self.scale))?;
        let source = self.gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        source.SetStretch(CompositionStretch::Fill)?;
        let brush = self.gfx.compositor.CreateNineGridBrush()?;
        brush.SetSource(&source)?;
        brush.SetInsetsWithValues(edge, edge, edge, edge)?;
        self.plates.insert(p, brush.clone());
        Ok(brush)
    }

    // ---- 摆一遍 ----

    /// editing 是正在打字的输入框，它的字由真的输入框显示。animated 为假时直接到位
    pub fn show(&mut self, tree: &Node, editing: Option<u64>, animated: bool) -> Result<()> {
        #[cfg(feature = "rehearse")]
        crate::shell::rehearse::broken("draw")?;
        self.round += 1;
        let empty = self.layers.is_empty();
        let visual = self.place(tree, 0, (0.0, 0.0), 1.0, empty, editing, animated)?;
        if empty { self.root.Children()?.InsertAtTop(&visual)?; }
        let gone: Vec<u64> = self.layers.iter().filter(|(_, l)| l.round != self.round).map(|(id, _)| *id).collect();
        let t = now();
        for id in &gone {
            self.cats.remove(id);
            let l = &self.layers[id];
            // 父层也走了，就跟着父层一起淡出
            if let Some(up) = self.layers.get(&l.up).filter(|u| u.round == self.round) {
                let time = if animated { 0.13 } else { 0.0 };
                if animated {
                    self.fade(&l.visual, 0.0, time, 0.0)?;
                    if !self.calm && l.leave != Enter::FADE {
                        self.slide(&l.visual, Vector3 { x: l.at.x + self.px(l.leave.x), y: l.at.y + self.px(l.leave.y), z: 0.0 }, BASE, 0.0)?;
                        if l.leave.scale != 1.0 { self.swell(&l.visual, l.center, None, l.leave.scale, BASE, 0.0)?; }
                    }
                }
                self.leaving.push((t + time, up.inside.as_ref().unwrap().Children()?, l.visual.cast()?));
            }
        }
        for id in gone { self.layers.remove(&id); }
        // 被盖住的那一页，猫也歇着
        for (id, p) in &mut self.cats {
            let hidden = tree.trail(*id).is_empty();
            if p.hidden && !hidden { p.wake = Wake::Now; }
            p.hidden = hidden;
        }
        for g in self.glows.iter_mut().chain([&mut self.ring]) { if g.as_ref().is_some_and(|g| !self.layers.contains_key(&g.layer)) { *g = None; } }
        self.sweep(t)
    }

    /// 淡出完的拿掉
    fn sweep(&mut self, t: f64) -> Result<()> {
        for (_, from, v) in self.leaving.extract_if(.., |l| l.0 <= t) { let _ = from.Remove(&v); }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn place(&mut self, n: &Node, up: u64, origin: (f32, f32), dim: f32, born: bool, editing: Option<u64>, animated: bool) -> Result<ContainerVisual> {
        let c = self.gfx.compositor.clone();
        let old = self.layers.remove(&n.id);
        let new = old.is_none();
        let r = n.rect;
        let at = Vector3 { x: self.px(r.x) - self.px(origin.0), y: self.px(r.y) - self.px(origin.1), z: 0.0 };
        let size = Vector2 { x: self.px(r.x + r.w) - self.px(r.x), y: self.px(r.y + r.h) - self.px(r.y) };
        let center = if let Kind::Bubble { bead: Some(x), .. } = n.kind { Vector3 { x: self.px(x), y: size.y - self.px(BEAD / 2.0), z: 0.0 } } else { Vector3 { x: size.x / 2.0, y: size.y / 2.0, z: 0.0 } };
        let mut l = match old {
            Some(l) => l,
            None => Layer { visual: c.CreateContainerVisual()?, inside: None, glass: None, plate: None, art: None, photo: None, thumb: None, at, size, center, opacity: n.opacity, kids: vec![], up, leave: n.leave, round: 0 },
        };
        (l.round, l.leave, l.center) = (self.round, n.leave, center);
        let (moving, v, spring) = (animated && !self.calm, l.visual.clone(), if n.lively { POP } else { BASE });
        if new {
            v.SetSize(size)?;
            v.SetOpacity(n.opacity)?;
            if n.clip {
                let edge = c.CreateInsetClip()?;
                if let Some((low, wait)) = n.sill.filter(|_| moving) {
                    let a = c.CreateScalarKeyFrameAnimation()?;
                    a.InsertKeyFrame(1.0, 0.0)?;
                    a.SetDuration(span(0.001))?;
                    a.SetDelayTime(span(f64::from(wait)))?;
                    edge.SetBottomInset(self.px(low))?;
                    edge.StartAnimation(h!("BottomInset"), &a)?;
                }
                v.SetClip(&edge)?;
            }
            if n.tilt != 0.0 {
                v.SetCenterPoint(center)?;
                v.SetRotationAngleInDegrees(n.tilt)?;
            }
            v.SetOffset(at)?;
            let e = n.enter.unwrap_or(Enter::FADE);
            if animated && !born || moving && e.alone {
                if moving && (e.x != 0.0 || e.y != 0.0) {
                    v.SetOffset(Vector3 { x: at.x + self.px(e.x), y: at.y + self.px(e.y), z: 0.0 })?;
                    self.slide(&v, at, spring, e.wait)?;
                }
                if moving && e.scale != 1.0 { self.swell(&v, center, Some(e.scale), 1.0, spring, e.wait)?; }
                v.SetOpacity(0.0)?;
                self.fade(&v, n.opacity, if e.alone { 0.001 } else { 0.16 }, f64::from(e.wait))?;
            }
            if n.breathe && !self.calm { self.breathe(&v)?; }
            if let Kind::Beam(_, far) = n.kind { if self.calm { v.SetIsVisible(false)?; } else { self.run(&v, at.x - size.x, at.x + self.px(far))?; } }
        } else {
            if at != l.at && !matches!(n.kind, Kind::Beam(..)) { if moving { self.slide(&v, at, spring, 0.0)? } else { v.SetOffset(at)? } }
            if size != l.size { if moving { self.stretch(&v, size, spring)? } else { v.SetSize(size)? } }
            if n.opacity != l.opacity { if animated { self.fade(&v, n.opacity, 0.16, 0.0)? } else { v.SetOpacity(n.opacity)? } }
        }

        // 底板
        let dim = if n.enabled { dim } else { dim * 0.4 };
        if let Kind::Bubble { bead, glass } = n.kind {
            self.bubble(n, &mut l, bead, glass, moving && !new)?;
        } else if let Some(p) = Plate::of(n, dim) {
            let out = self.px(p.out());
            let full = Vector2 { x: size.x + out * 2.0, y: size.y + out * 2.0 };
            let brush = self.plate(p)?;
            match &mut l.plate {
                Some((sprite, had)) => {
                    if *had != p { sprite.SetBrush(&brush)?; }
                    if size != l.size { if moving { self.stretch(sprite, full, spring)? } else { sprite.SetSize(full)? } }
                    *had = p;
                }
                None => {
                    let sprite = c.CreateSpriteVisual()?;
                    sprite.SetBrush(&brush)?;
                    sprite.SetSize(full)?;
                    sprite.SetOffset(Vector3 { x: -out, y: -out, z: 0.0 })?;
                    v.Children()?.InsertAtBottom(&sprite)?;
                    l.plate = Some((sprite, p));
                }
            }
        } else if let Some((sprite, _)) = l.plate.take() {
            v.Children()?.Remove(&sprite)?;
        }
        (l.at, l.size, l.opacity) = (at, size, n.opacity);

        // 上面画的字和图
        let (mut paints, mut kids) = (vec![], vec![]);
        gather(n, (r.x, r.y), dim, n.fade.is_none() && !n.dashed, editing, &mut paints, &mut kids);
        kids.sort_by_key(|(k, _)| k.z);
        self.art(&mut l, paints)?;
        if let Kind::Cat { coat, pose, crop } = n.kind { self.puppet(n, &l, coat, pose, crop)?; }
        if let Kind::Picture(p) = &n.kind { self.photo(&mut l, p, n.radius)?; }

        // 孩子
        if l.inside.is_none() && !kids.is_empty() {
            let inside = c.CreateContainerVisual()?;
            v.Children()?.InsertAtTop(&inside)?;
            l.inside = Some(inside);
        }
        let mut order = vec![];
        for (k, dim) in &kids { order.push((k.id, self.place(k, n.id, (r.x, r.y), *dim, born || new, editing, animated)?)); }
        let ids: Vec<u64> = order.iter().map(|o| o.0).collect();
        if ids != l.kids {
            let inside = l.inside.as_ref().unwrap().Children()?;
            // 前面次序没变的不动：重新放一遍，正在退场的就被它们盖住了
            let still = l.kids.iter().filter(|k| ids.contains(k)).zip(&ids).take_while(|(a, b)| a == b).count();
            for (id, visual) in &order[still..] {
                if l.kids.contains(id) { inside.Remove(visual)?; }
                inside.InsertAtTop(visual)?;
            }
            l.kids = ids;
        }
        self.layers.insert(n.id, l);
        Ok(v)
    }

    fn bubble(&mut self, n: &Node, l: &mut Layer, bead: Option<f32>, glass: bool, moving: bool) -> Result<()> {
        let c = self.gfx.compositor.clone();
        let (w, h) = (n.rect.w, n.rect.h);
        let (at, radius) = match bead {
            Some(x) => (Rect::new((x - BEAD / 2.0).clamp(0.0, w - BEAD), h - BEAD, BEAD, BEAD), BEAD / 2.0),
            None => (Rect::new(0.0, 0.0, w, h), n.radius),
        };
        let pair = |x: f32, y: f32| Vector2 { x: self.px(x), y: self.px(y) };
        let (spot, size, round) = (pair(at.x, at.y), pair(at.w, at.h), Vector2 { x: radius * self.scale, y: radius * self.scale });
        let shade = Plate { bg: Color::CLEAR, stroke: (Color::CLEAR, 0), under: (Color::CLEAR, 0), radius: radius.to_bits(), shadow: true };
        let out = self.px(shade.out());
        let (cast, long) = (Vector3 { x: spot.x - out, y: spot.y - out, z: 0.0 }, Vector2 { x: size.x + out * 2.0, y: size.y + out * 2.0 });
        let spill = self.px(SPILL);
        let full = Vector2 { x: self.px(w) + spill * 2.0, y: self.px(h) + spill * 2.0 };
        let shadow = self.plate(shade)?;
        if let Some(g) = &mut l.glass {
            if g.at == at { return Ok(()); }
            g.at = at;
            g.shadow.SetBrush(&shadow)?;
            if moving {
                self.spring(&g.shape, h!("Offset"), spot, BASE)?;
                self.spring(&g.shape, h!("Size"), size, BASE)?;
                self.spring(&g.shape, h!("CornerRadius"), round, BASE)?;
                self.slide(&g.shadow, cast, BASE, 0.0)?;
                return self.stretch(&g.shadow, long, BASE);
            }
        } else {
            let ink = |c: Color| windows::UI::Color { A: (c.0 >> 24) as u8, R: (c.0 >> 16) as u8, G: (c.0 >> 8) as u8, B: c.0 as u8 };
            let shape = c.CreateRoundedRectangleGeometry()?;
            let clip = |by: f32| -> Result<CompositionGeometricClip> {
                let k = c.CreateGeometricClipWithGeometry(&shape)?;
                k.SetOffset(Vector2 { x: by, y: by })?;
                Ok(k)
            };
            let kids = l.visual.Children()?;
            let under = c.CreateSpriteVisual()?;
            under.SetBrush(&shadow)?;
            kids.InsertAtTop(&under)?;
            if glass {
                let back = c.CreateSpriteVisual()?;
                back.SetBrush(&c.CreateHostBackdropBrush()?)?;
                back.SetSize(full)?;
                back.SetOffset(Vector3 { x: -spill, y: -spill, z: 0.0 })?;
                back.SetClip(&clip(spill)?)?;
                kids.InsertAtTop(&back)?;
            }
            let face = c.CreateSpriteShapeWithGeometry(&shape)?;
            face.SetFillBrush(&c.CreateColorBrushWithColor(ink(n.bg))?)?;
            if let Some((color, width)) = n.stroke {
                face.SetStrokeBrush(&c.CreateColorBrushWithColor(ink(color))?)?;
                face.SetStrokeThickness((width * self.scale).round().max(1.0))?;
            }
            face.SetOffset(Vector2 { x: spill, y: spill })?;
            let drawn = c.CreateShapeVisual()?;
            drawn.SetSize(full)?;
            drawn.SetOffset(Vector3 { x: -spill, y: -spill, z: 0.0 })?;
            drawn.Shapes()?.Append(&face)?;
            kids.InsertAtTop(&drawn)?;
            let inside = c.CreateContainerVisual()?;
            inside.SetClip(&clip(0.0)?)?;
            kids.InsertAtTop(&inside)?;
            l.inside = Some(inside);
            l.glass = Some(Glass { shape, shadow: under, at });
        }
        let g = l.glass.as_ref().unwrap();
        g.shape.SetOffset(spot)?;
        g.shape.SetSize(size)?;
        g.shape.SetCornerRadius(round)?;
        g.shadow.SetOffset(cast)?;
        g.shadow.SetSize(long)
    }

    fn art(&mut self, l: &mut Layer, paints: Vec<Paint>) -> Result<()> {
        if paints.is_empty() {
            if let Some(a) = l.art.take() { l.visual.Children()?.Remove(&a.sprite)?; }
            return Ok(());
        }
        if l.art.as_ref().is_some_and(|a| a.paints == paints) { return Ok(()); }
        // 只占画到的那一块
        let edge = |f: fn(&Rect) -> f32, pick: fn(f32, f32) -> f32| paints.iter().map(|p| f(p.at())).reduce(pick).unwrap();
        let (left, top) = ((edge(|r| r.x, f32::min) * self.scale).floor() - 2.0, (edge(|r| r.y, f32::min) * self.scale).floor() - 2.0);
        let (right, bottom) = ((edge(|r| r.x + r.w, f32::max) * self.scale).ceil() + 2.0, (edge(|r| r.y + r.h, f32::max) * self.scale).ceil() + 2.0);
        let size = ((right - left).max(1.0) as i32, (bottom - top).max(1.0) as i32);
        if l.art.is_none() {
            let surface = self.gfx.surface(size.0, size.1)?;
            let brush = self.gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            let sprite = self.gfx.compositor.CreateSpriteVisual()?;
            sprite.SetBrush(&brush)?;
            let kids = l.visual.Children()?;
            if let Some((plate, _)) = &l.plate { kids.InsertAbove(&sprite, plate)?; } else { kids.InsertAtBottom(&sprite)?; }
            l.art = Some(Art { sprite, surface, paints: vec![], size });
        }
        let a = l.art.as_mut().unwrap();
        let resize = (a.size != size).then_some(size);
        a.sprite.SetSize(Vector2 { x: size.0 as f32, y: size.1 as f32 })?;
        a.sprite.SetOffset(Vector3 { x: left, y: top, z: 0.0 })?;
        self.gfx.draw(&a.surface, resize, self.scale, (-left / self.scale, -top / self.scale), |ctx| self.gfx.paint(ctx, &paints, self.scale))?;
        (a.paints, a.size) = (paints, size);
        Ok(())
    }

    /// 信里的一张图，四角照 radius 裁圆
    fn photo(&self, l: &mut Layer, print: &Rc<Print>, radius: f32) -> Result<()> {
        let c = &self.gfx.compositor;
        if l.photo.as_ref().is_none_or(|p| !Rc::ptr_eq(&p.1, print)) {
            if let Some((old, _)) = l.photo.take() { l.visual.Children()?.Remove(&old)?; }
            let brush = c.CreateSurfaceBrushWithSurface(&self.gfx.print(print)?)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            let sprite = c.CreateSpriteVisual()?;
            sprite.SetBrush(&brush)?;
            l.visual.Children()?.InsertAtTop(&sprite)?;
            l.photo = Some((sprite, print.clone()));
        }
        let (sprite, round) = (&l.photo.as_ref().unwrap().0, Vector2 { x: radius * self.scale, y: radius * self.scale });
        sprite.SetSize(l.size)?;
        if radius > 0.0 { sprite.SetClip(&c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, l.size.x, l.size.y, round, round, round, round)?)?; }
        Ok(())
    }

    // ---- 滚动 ----

    /// 内容往上卷了 y。most 是最多能卷多少
    pub fn scroll(&mut self, id: u64, y: f32, most: f32, smooth: Option<Spring>) -> Result<()> {
        let thumb = Plate::plain(palette().fg3, 1.5);
        let brush = self.plate(thumb)?;
        let (scale, calm) = (self.scale, self.calm);
        let Some(l) = self.layers.get_mut(&id) else { return Ok(()) };
        let go = |v: &Visual, to: Vector3| match smooth.filter(|_| !calm) {
            Some(s) => {
                let a = v.Compositor()?.CreateSpringVector3Animation()?;
                a.SetPeriod(period(s))?;
                a.SetDampingRatio(s.damping as f32)?;
                a.SetFinalValue(&value(to))?;
                v.StartAnimation(h!("Offset"), &a)
            }
            None => v.SetOffset(to),
        };
        if let Some(inside) = &l.inside { go(&inside.cast()?, Vector3 { x: 0.0, y: -(y * scale).round(), z: 0.0 })?; }
        if most <= 0.0 { return Ok(()); }
        // 右边细细的一条，停下来就淡掉
        let long = l.size.y * l.size.y / (l.size.y + most * scale);
        let place = |y: f32| Vector3 { x: l.size.x - (5.0 * scale).round(), y: (y / most * (l.size.y - long)).round(), z: 0.0 };
        let fresh = l.thumb.is_none();
        if fresh {
            let t = l.visual.Compositor()?.CreateSpriteVisual()?;
            t.SetBrush(&brush)?;
            t.SetOpacity(0.0)?;
            t.SetOffset(place(y))?;
            l.visual.Children()?.InsertAtTop(&t)?;
            l.thumb = Some(t);
        }
        let t = l.thumb.as_ref().unwrap();
        t.SetSize(Vector2 { x: (3.0 * scale).round(), y: long.round() })?;
        if smooth.is_some() || !fresh {
            go(&t.cast()?, place(y))?;
            let a = t.Compositor()?.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, 1.0)?;
            a.InsertKeyFrame(0.7, 1.0)?;
            a.InsertKeyFrame(1.0, 0.0)?;
            a.SetDuration(span(1.3))?;
            t.StartAnimation(h!("Opacity"), &a)?;
        }
        Ok(())
    }

    // ---- 鼠标停着、键盘选中 ----

    pub fn hover(&mut self, to: [Option<Shine>; 2]) -> Result<()> {
        for (i, to) in to.into_iter().enumerate() {
            let old = self.glows[i].take();
            self.glows[i] = self.shine(old, to.map(|s| (s.layer, s.group, s.at, Plate::plain(s.color, s.radius))), true)?;
        }
        Ok(())
    }

    pub fn ring(&mut self, to: Option<(u64, u64, Rect, f32)>) -> Result<()> {
        let to = to.map(|(layer, node, at, radius)| (layer, node, Rect::new(at.x - 2.0, at.y - 2.0, at.w + 4.0, at.h + 4.0), Plate { stroke: (palette().fg, 2.0_f32.to_bits()), ..Plate::plain(Color::CLEAR, radius + 2.0) }));
        let old = self.ring.take();
        self.ring = self.shine(old, to, false)?;
        Ok(())
    }

    fn shine(&mut self, old: Option<Glow>, to: Option<(u64, u64, Rect, Plate)>, below: bool) -> Result<Option<Glow>> {
        let t = now();
        if let Some(mut g) = old {
            if let Some((layer, node, at, plate)) = to && (g.layer, g.node) == (layer, node) {
                if g.plate != plate { g.sprite.SetBrush(&self.plate(plate)?)?; }
                if g.at != at && below && !self.calm {
                    let (x, y) = (self.px(at.x), self.px(at.y));
                    self.slide(&g.sprite, Vector3 { x, y, z: 0.0 }, GLIDE, 0.0)?;
                    self.stretch(&g.sprite, Vector2 { x: self.px(at.x + at.w) - x, y: self.px(at.y + at.h) - y }, GLIDE)?;
                } else if g.at != at {
                    self.fit(&g.sprite, at)?;
                }
                (g.at, g.plate) = (at, plate);
                return Ok(Some(g));
            }
            if let Some(l) = self.layers.get(&g.layer) {
                self.fade(&g.sprite, 0.0, 0.1, 0.0)?;
                self.leaving.push((t + 0.1, l.visual.Children()?, g.sprite.cast()?));
            }
        }
        let Some((layer, node, at, plate)) = to else { return Ok(None) };
        let brush = self.plate(plate)?;
        let Some(l) = self.layers.get(&layer) else { return Ok(None) };
        let sprite = self.gfx.compositor.CreateSpriteVisual()?;
        sprite.SetBrush(&brush)?;
        self.fit(&sprite, at)?;
        sprite.SetOpacity(0.0)?;
        let kids = l.visual.Children()?;
        match (&l.inside, below) {
            (Some(i), true) => kids.InsertBelow(&sprite, i)?,
            _ => kids.InsertAtTop(&sprite)?,
        }
        self.fade(&sprite, 1.0, 0.1, 0.0)?;
        Ok(Some(Glow { layer, node, sprite, at, plate }))
    }

    fn fit(&self, v: &SpriteVisual, at: Rect) -> Result<()> {
        v.SetOffset(Vector3 { x: self.px(at.x), y: self.px(at.y), z: 0.0 })?;
        v.SetSize(Vector2 { x: self.px(at.x + at.w) - self.px(at.x), y: self.px(at.y + at.h) - self.px(at.y) })
    }

    /// 按着的时候淡一点
    pub fn press(&self, down: bool) -> Result<()> { self.glows.iter().flatten().last().map_or(Ok(()), |g| self.fade(&g.sprite, if down { 0.5 } else { 1.0 }, 0.08, 0.0)) }

    // ---- 猫 ----

    fn puppet(&mut self, n: &Node, l: &Layer, coat: mio_core::database::Coat, pose: cat::Pose, crop: Crop) -> Result<()> {
        let t = now();
        let (left, top, wide, high) = crop.frame();
        let unit = n.rect.w / wide;
        let k = unit * self.scale;
        let size = (((wide + ROOM.0 + ROOM.2) * k).ceil() as i32, ((high + ROOM.1 + if crop == Crop::Peek { BELOW } else { ROOM.3 }) * k).ceil() as i32);
        if let Some(p) = self.cats.get_mut(&n.id).filter(|p| p.size == size) {
            p.cat.show(coat, pose, t);
            p.wake = Wake::Now;
            return Ok(());
        }
        if let Some(p) = self.cats.remove(&n.id) { l.visual.Children()?.Remove(&p.sprite)?; }
        let surface = self.gfx.surface(size.0, size.1)?;
        let sprite = self.gfx.compositor.CreateSpriteVisual()?;
        sprite.SetBrush(&self.gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        sprite.SetSize(Vector2 { x: size.0 as f32, y: size.1 as f32 })?;
        sprite.SetOffset(Vector3 { x: -(ROOM.0 * k).round(), y: -(ROOM.1 * k).round(), z: 0.0 })?;
        l.visual.Children()?.InsertAtTop(&sprite)?;
        let mut cat = Cat::new(coat, pose, crop);
        (cat.dark, cat.calm) = (palette().dark, self.calm);
        cat.stir(t);
        cat.live(t);
        let base = Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: (ROOM.0 * k).round() - left * k, m32: (ROOM.1 * k).round() - top * k };
        self.cats.insert(n.id, Puppet { cat, kept: Kept::default(), sprite, surface, size, base, unit, wake: Wake::Now, hidden: false });
        self.beat(t)?;
        Ok(())
    }

    /// 让猫做点什么，马上动起来
    pub fn tease(&mut self, id: u64, act: impl FnOnce(&mut Cat, f64)) {
        if let Some(p) = self.cats.get_mut(&id) {
            act(&mut p.cat, now());
            p.wake = Wake::Now;
        }
    }

    /// 画到点的那几只，拿掉淡出完的，回答接下来什么时候再来
    pub fn beat(&mut self, t: f64) -> Result<Wake> {
        self.sweep(t)?;
        let gfx = self.gfx.clone();
        for p in self.cats.values_mut() {
            if p.hidden || matches!(p.wake, Wake::At(when) if when > t) || p.wake == Wake::Never { continue; }
            p.wake = p.cat.tick(t);
            let (cat, kept, base) = (&p.cat, &mut p.kept, p.base);
            gfx.draw(&p.surface, None, 1.0, (0.0, 0.0), |ctx| {
                let mut at = Matrix3x2::default();
                unsafe { ctx.GetTransform(&mut at) };
                cat.draw(t, Xf::ONE, &mut Brush { gfx: &gfx, ctx, kept, base: base * at });
                Ok(())
            })?;
        }
        let awake = || self.cats.values().filter(|p| !p.hidden);
        let next = self.leaving.iter().map(|l| l.0).chain(awake().filter_map(|p| if let Wake::At(t) = p.wake { Some(t) } else { None })).reduce(f64::min);
        Ok(if awake().any(|p| p.wake == Wake::Now) { Wake::Now } else { next.map_or(Wake::Never, Wake::At) })
    }

    /// 那一层在窗口里的位置
    pub fn layer_of<'a>(&self, path: &[&'a Node]) -> Option<&'a Node> { path.iter().rev().find(|n| self.layers.contains_key(&n.id)).copied() }
}

/// 收集画在这一层上的东西，和另外成层的孩子。dim 是变灰了几成；bare 是自己的底不用画，另有底板
fn gather<'a>(n: &'a Node, origin: (f32, f32), dim: f32, bare: bool, editing: Option<u64>, paints: &mut Vec<Paint>, kids: &mut Vec<(&'a Node, f32)>) {
    let at = n.rect.moved(-origin.0, -origin.1);
    if !bare { board(n, at, dim, paints); }
    let inner = at.inset(n.pad);
    match &n.kind {
        Kind::Text(t) => {
            let mut text = t.clone();
            text.color = t.color.alpha(dim);
            paints.push(Paint::Words { at: inner, text });
        }
        Kind::Rich(r) => {
            let mut rich = r.clone();
            for s in &mut rich.spans { s.color = s.color.alpha(dim); }
            paints.push(Paint::Prose { at: inner, rich });
        }
        Kind::Beam(color, _) => paints.push(Paint::Beam { at, color: color.alpha(dim) }),
        Kind::Icon(i) => {
            let spot = Rect::new(inner.x + (inner.w - i.size) / 2.0, inner.y + (inner.h - i.size) / 2.0, i.size, i.size);
            paints.push(Paint::Path { at: spot, path: i.path, canvas: i.canvas, origin: i.origin, color: i.color.alpha(dim), line: i.line });
        }
        Kind::Field(f) if editing != Some(n.id) => {
            let mut text = f.text.clone();
            text.words = if f.value.is_empty() { f.hint.clone() } else if f.secret { "•".repeat(f.value.chars().count()).into() } else { f.value.as_str().into() };
            text.color = if f.value.is_empty() { palette().fg2 } else { text.color }.alpha(dim);
            paints.push(Paint::Words { at: inner, text });
        }
        _ => {}
    }
    for k in n.kids.iter().filter(|k| !k.asleep) {
        if k.layer { kids.push((k, dim)); } else { gather(k, origin, if k.enabled { dim } else { dim * 0.4 }, false, editing, paints, kids); }
    }
}
