//! 一个窗口：把描述排好版、交给画面；收鼠标和键盘，找到点的是哪一块；正在打字的那一格换成系统自己的输入框。
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mio_core::T;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::{EM_GETSEL, EM_SETCUEBANNER, EM_SETPASSWORDCHAR, EM_SETSEL};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Vector3;

use super::node::{Act, Align, Color, Enter, Field, Kind, Lit, Node, Over, Pop, Rect, Rich, Role, Typed, blank};
use super::stage::{Shine, Stage};
use super::tip::Tip;
use super::{Look, palette};
use crate::App;
use crate::art::cat::Wake;
use crate::art::motion::{Spring, now};
use crate::gfx::Gfx;
use crate::shell::event::{Keys, WM_BEAT};
use crate::shell::speak::label;
use crate::shell::window::{Own, SHAPE, watch_edit};

pub type Id = u64;

#[derive(Clone, Copy, Default)]
struct Roll {
    y: f32,
    most: f32,
}

struct Edit {
    hwnd: HWND,
    node: Id,
    font: HFONT,
    /// 框里现在的字
    value: String,
}

impl Drop for Edit {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(self.font.into());
        }
    }
}

/// 每一帧敲一下。只在猫动的时候开着
struct Pulse {
    alive: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
}
impl Pulse {
    fn new(hwnd: HWND) -> Self {
        let (alive, busy, to) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)), hwnd.0 as isize);
        let me = Self { alive: alive.clone(), busy: busy.clone() };
        let _ = std::thread::Builder::new().stack_size(1 << 16).spawn(move || {
            while alive.load(Ordering::Relaxed) {
                // 等屏幕刷新；上一下还没画完就先不敲
                if unsafe { DwmFlush() }.is_err() { std::thread::sleep(std::time::Duration::from_millis(16)); }
                if alive.load(Ordering::Relaxed) && !busy.swap(true, Ordering::Relaxed) && unsafe { PostMessageW(Some(HWND(to as _)), WM_BEAT, WPARAM(0), LPARAM(0)) }.is_err() { busy.store(false, Ordering::Relaxed); }
            }
        });
        me
    }
}
impl Drop for Pulse {
    fn drop(&mut self) { self.alive.store(false, Ordering::Relaxed); }
}

/// 要应用去做的事
pub enum Do {
    Act(Act),
    Type(Typed, String),
    /// 把选中的字放进剪贴板
    Copy(String),
}

pub struct Host {
    /// 写在最前面，拆的时候窗口最先走
    _own: Own,
    pub hwnd: HWND,
    pub stage: Stage,
    pub tree: Node,
    view: fn(&App) -> Node,
    pub size: (f32, f32),
    /// 上面有多少看不见，内容从这里往下摆
    pub top: f32,
    /// 内容多高窗口就多高，最高到这里。坐标从底边往上算，长高时最下面一排不动
    pub most: Option<f32>,
    /// 坐标的零点在窗口里多低的地方：从上往下算的是 0，从底边算的就是窗口现在的高
    base: f32,
    rolls: HashMap<Id, Roll>,
    mouse: Option<(f32, f32)>,
    hover: Option<Id>,
    /// 按下时指着谁、在哪
    press: Option<(Id, f32, f32)>,
    /// 选中的字：从哪一段的第几个，到哪一段的第几个。先按下的在前
    pick: Option<[(Id, u32); 2]>,
    /// 正按着拖，要接着选
    drag: bool,
    /// 上一下点在哪、什么时候、连着第几下
    tap: (f64, f32, f32, u32),
    focus: Option<Id>,
    /// 用键盘选的才画圈
    ring: bool,
    /// 菜单、确认框开着时，记着原来选在哪
    trap: Option<(Id, Option<Id>)>,
    /// 鼠标停着的那块要知道的
    over: Option<(Id, Over)>,
    edit: Option<Edit>,
    tip: Option<Tip>,
    pulse: Option<Pulse>,
    /// 窗口自己还在动，不能停
    pub gliding: bool,
    /// 收成了最小化，什么都不画
    pub away: bool,
    /// 离开输入框、鼠标来去时该做的事，做完手上的再做
    pub owed: Vec<Act>,
}

const WAKE: usize = 1;
/// 滚轮转一格走多远
const NOTCH: f32 = 96.0;
const ROLLING: Spring = Spring::new(0.3, 1.0);

impl Host {
    pub fn new(own: Own, size: (f32, f32), view: fn(&App) -> Node, look: Look) -> Result<Self> {
        let hwnd = own.0;
        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        Ok(Self { _own: own, hwnd, stage: Stage::new(hwnd, scale, look.calm)?, tree: blank(0.0, 0.0), view, size, top: 0.0, most: None, base: 0.0, rolls: HashMap::new(), mouse: None, hover: None, press: None, pick: None, drag: false, tap: (f64::MIN, 0.0, 0.0, 0), focus: None, ring: false, trap: None, over: None, edit: None, tip: None, pulse: None, gliding: false, away: false, owed: vec![] })
    }

    fn scale(&self) -> f32 { self.stage.scale }

    /// 换到了缩放不一样的屏幕：画过的都不能用了，从头画
    pub fn rescale(&mut self) -> Result<()> {
        self.leave_edit()?;
        self.stage.clear(unsafe { GetDpiForWindow(self.hwnd) } as f32 / 96.0)
    }

    /// 照现在的数据重新摆一遍，和上一遍不一样的地方才动
    pub fn render(&mut self, app: &App, animated: bool) -> Result<()> {
        let gfx = self.stage.gfx.clone();
        let mut tree = (self.view)(app);
        tree.number(1);
        tree.measure(&gfx, self.size.0);
        let mut pop = tree.lift();
        let editing = self.edit.as_ref().map(|e| e.node).filter(|id| tree.trail(*id).last().is_some_and(|n| n.enabled && matches!(n.kind, Kind::Field(_))));
        if editing.is_none() { self.edit = None; }
        if let Some(most) = self.most {
            let high = tree.kids.iter_mut().filter(|k| !k.covered).map(|k| k.measure(&gfx, self.size.0).1).fold(0.0, f32::max);
            // 弹出来的菜单、日历比面板还高的话，面板跟着长
            let room = pop.as_mut().map_or(0.0, |p| p.1.node.measure(&gfx, self.size.0 - EDGE * 2.0).1 + EDGE * 2.0);
            let high = high.max(room).min(most).round();
            // 高矮要变的，先按原来的高摆一遍：新来的那页也从原来的高长起，和窗口一起走
            if animated && high != self.size.1 && pop.is_none() {
                tree.arrange(&gfx, self.whole());
                tree.rect = Rect::new(0.0, 0.0, self.size.0, 0.0);
                light(&mut tree, editing);
                doze(&mut tree, None, &self.rolls);
                self.stage.show(&tree, editing, true)?;
            }
            self.size.1 = high;
        }
        tree.arrange(&gfx, self.whole());
        // 面板最外层自己不动，里面的各自从底边算
        if self.most.is_some() { tree.rect = Rect::new(0.0, 0.0, self.size.0, 0.0); }
        // 内容变短了，卷过头的退回来
        let before = std::mem::take(&mut self.rolls);
        self.rolls = rolls(&tree, &before);
        if let Some((id, pop)) = pop {
            hang(&gfx, &mut tree, &self.rolls, id, pop, self.whole());
            self.rolls = rolls(&tree, &before);
        }
        light(&mut tree, editing);
        doze(&mut tree, None, &self.rolls);
        self.mark(&mut tree);
        // 先换上，没画成时找东西也还对得上
        self.tree = tree;
        let fresh = self.stage.is_empty();
        self.stage.show(&self.tree, editing, animated)?;
        for (id, r) in &self.rolls { if before.get(id).filter(|_| !fresh).map_or(0.0, |b| b.y) != r.y { self.stage.scroll(*id, r.y, r.most, animated.then_some(ROLLING))?; } }
        self.fence()?;
        self.follow()?;
        self.settle();
        self.beat()
    }

    fn whole(&self) -> Rect { if self.most.is_some() { Rect::new(0.0, -self.size.1, self.size.0, self.size.1) } else { Rect::new(0.0, self.top, self.size.0, self.size.1 - self.top) } }

    /// 窗口现在这么高了。只给坐标从底边算的用
    pub fn rise(&mut self, high: f32) -> Result<()> {
        self.base = high;
        self.stage.root.SetOffset(Vector3 { x: 0.0, y: high * self.scale(), z: 0.0 })?;
        self.settle();
        Ok(())
    }
    /// 鼠标在内容的哪里
    fn spot(&self, x: i32, y: i32) -> (f32, f32) { (x as f32 / self.scale(), y as f32 / self.scale() - self.base) }
    /// 这一块在窗口里的位置，按像素算。窗口还在长高的，按长好以后算
    pub fn pixels(&self, r: Rect) -> Rect {
        let (k, base) = (self.scale(), if self.most.is_some() { self.size.1 } else { 0.0 });
        Rect::new(r.x * k, (r.y + base) * k, r.w * k, r.h * k)
    }

    /// 菜单、确认框刚开，键盘进到里面；关了就回到原来那里
    fn fence(&mut self) -> Result<()> {
        let now = self.tree.trapped().map(|n| n.id);
        if self.trap.map(|t| t.0) == now { return Ok(()); }
        let back = self.trap.take().and_then(|t| t.1);
        if let Some(id) = now {
            self.leave_edit()?;
            self.trap = Some((id, back.or(self.focus)));
            self.focus = None;
            if self.ring { self.focus = self.stops().first().copied(); }
        } else {
            self.focus = back.filter(|id| self.tree.find(*id).is_some());
        }
        Ok(())
    }

    // ---- 找到是哪一块 ----

    fn rolled(&self, n: &Node) -> f32 { self.rolls.get(&n.id).map_or(0.0, |r| r.y) }

    /// 从外到里，最后一个是最里面的。上面的挡不住鼠标时，落到下面那一层
    fn path<'a>(&'a self, n: &'a Node, x: f32, y: f32) -> Option<Vec<&'a Node>> {
        let inside = if n.spots.is_empty() { n.rect.has(x, y) } else { n.spots.iter().any(|s| s.has(x, y)) };
        if n.covered || n.clip && !inside { return None; }
        let dy = if let Kind::Scroll = n.kind { self.rolled(n) } else { 0.0 };
        if let Some(mut path) = n.kids.iter().rev().find_map(|k| self.path(k, x, y + dy)) {
            path.insert(0, n);
            return Some(path);
        }
        (inside && (n.act.is_some() || n.solid || matches!(n.kind, Kind::Field(_) | Kind::Rich(_) | Kind::Scroll | Kind::Cat { .. }))).then(|| vec![n])
    }

    fn at(&self, x: f32, y: f32) -> Vec<&Node> { self.path(&self.tree, x, y).unwrap_or_default() }

    /// 在窗口里的位置，算上卷走的；还有露得出来的那一块
    pub fn place(&self, id: Id) -> Option<(Rect, Rect)> { place(&self.tree, &self.rolls, id, 0.0, self.whole()) }

    /// 应用起了名字的那一块
    pub fn tagged(&self, tag: u64) -> Option<Id> {
        let mut found = None;
        self.tree.walk(&mut |n| if n.tag == Some(tag) { found = Some(n.id); });
        found
    }

    /// 鼠标底下的、键盘选中的，跟着新的位置走
    fn follow(&mut self) -> Result<()> {
        let path = self.mouse.map(|(x, y)| self.at(x, y)).unwrap_or_default();
        let hover = path.iter().rfind(|n| n.enabled && n.act.is_some()).map(|n| n.id);
        let lit: Vec<usize> = (0..path.len()).filter(|i| path[*i].enabled && (path[*i].act.is_some() || path[*i].lit != Lit::None && self.edit.is_none()) && path[*i].hover.is_some()).collect();
        let list = path.iter().position(|n| n.glide);
        let gliding = list.and_then(|g| lit.iter().copied().find(|i| *i > g));
        let shine = |i: usize, over: usize| {
            let (n, l) = (path[i], self.stage.layer_of(&path[..=over])?);
            Some(Shine { layer: l.id, group: path[over].id, at: n.rect.moved(-l.rect.x, -l.rect.y), color: n.hover?, radius: n.radius })
        };
        let line = gliding.and_then(|i| shine(i, list?));
        let spot = lit.last().filter(|i| Some(**i) != gliding).and_then(|i| shine(*i, *i));
        let over = path.iter().rev().find_map(|n| Some((n.id, n.over.clone()?)));
        // 正选着字，划过链接也不变成手
        let shape = if self.drag { Some(IDC_IBEAM) } else { path.last().filter(|n| n.enabled).and_then(|n| if n.role == Role::Link { Some(IDC_HAND) } else if matches!(n.kind, Kind::Field(_) | Kind::Rich(_)) { Some(IDC_IBEAM) } else { None }) };
        let ring = self.focus.filter(|_| self.ring && self.edit.is_none()).and_then(|id| {
            let path = self.tree.trail(id);
            let (n, l) = (*path.last()?, self.stage.layer_of(&path)?);
            Some((l.id, n.id, n.rect.moved(-l.rect.x, -l.rect.y), n.radius))
        });
        let hint = path.iter().rfind(|n| n.enabled && n.tip.is_some()).map(|n| (n.id, n.tip.clone().unwrap()));
        self.hover = hover;
        self.hint(hint)?;
        if over.as_ref().map(|o| o.0) != self.over.as_ref().map(|o| o.0) {
            let left = std::mem::replace(&mut self.over, over);
            let tell = |o: Over, on: bool| -> Act { Rc::new(move |a: &mut App| o(a, on)) };
            self.owed.extend(left.map(|o| tell(o.1, false)));
            self.owed.extend(self.over.as_ref().map(|o| tell(o.1.clone(), true)));
        }
        if SHAPE.replace(shape) != shape && self.mouse.is_some() { unsafe { SetCursor(LoadCursorW(None, shape.unwrap_or(IDC_ARROW)).ok()) }; }
        self.stage.hover([line, spot])?;
        self.stage.ring(ring)
    }

    fn hint(&mut self, to: Option<(Id, Rc<str>)>) -> Result<()> {
        if self.tip.is_none() && to.is_some() { self.tip = Some(Tip::new(self.hwnd)?); }
        let to = to.and_then(|(id, words)| self.place(id).map(|(r, _)| (id, words, self.pixels(r))));
        if let Some(t) = &mut self.tip { t.point(to.as_ref().map(|(id, words, at)| (*id, &**words, *at))); }
        Ok(())
    }

    // ---- 鼠标 ----

    pub fn moved(&mut self, x: i32, y: i32) -> Result<()> {
        let (px, py) = (x, y);
        let (x, y) = self.spot(x, y);
        self.mouse = Some((x, y));
        for id in self.stage.cats.keys().copied().collect::<Vec<_>>() {
            if let Some((at, _)) = self.place(id) {
                let unit = self.stage.cats[&id].unit;
                self.stage.tease(id, |c, t| {
                    c.follow((x - at.x) / unit, (y - at.y) / unit, t);
                    if at.has(x, y) { c.peek(t); }
                });
            }
        }
        if self.drag { self.stretch(x, y)?; }
        self.follow()?;
        if let Some(t) = &self.tip { t.relay(WM_MOUSEMOVE, px, py); }
        self.beat()
    }

    pub fn gone(&mut self) -> Result<()> {
        self.mouse = None;
        self.follow()
    }

    pub fn down(&mut self, x: i32, y: i32, right: bool) -> Result<()> {
        self.moved(x, y)?;
        if let Some(t) = &self.tip { t.relay(WM_LBUTTONDOWN, x, y); }
        self.ring = false;
        let (fx, fy) = self.mouse.unwrap();
        let path = self.at(fx, fy);
        if right { return Ok(()); }
        if let Some(n) = path.last().filter(|n| n.enabled && matches!(n.kind, Kind::Field(_))) {
            let id = n.id;
            self.type_in(id, false)?;
            // 这一下转给输入框，光标落在点的地方，按着拖还能选字
            if let Some(e) = &self.edit {
                unsafe {
                    let _ = ReleaseCapture();
                    let mut p = [POINT { x, y }];
                    MapWindowPoints(Some(self.hwnd), Some(e.hwnd), &mut p);
                    let _ = PostMessageW(Some(e.hwnd), WM_LBUTTONDOWN, WPARAM(1), LPARAM((p[0].y as isize) << 16 | p[0].x as isize & 0xFFFF));
                }
            }
            return Ok(());
        }
        let cat = path.iter().rev().find(|n| matches!(n.kind, Kind::Cat { .. })).map(|n| (n.id, fx < n.rect.x + n.rect.w * 0.46));
        self.press = self.hover.map(|id| (id, fx, fy));
        self.leave_edit()?;
        self.grab(fx, fy)?;
        if let Some((id, left)) = cat { self.stage.tease(id, |c, t| c.pet(if left { -1.0 } else { 1.0 }, t)); }
        self.stage.press(true)?;
        self.beat()
    }

    pub fn up(&mut self, x: i32, y: i32, right: bool) -> Result<Option<Do>> {
        self.moved(x, y)?;
        self.stage.press(false)?;
        let mut pressed = self.press.take();
        let (fx, fy) = self.mouse.unwrap();
        // 选了几个字就不算点；没选到的，当没按过
        if std::mem::take(&mut self.drag) {
            if self.picked().is_empty() { self.pick = None; } else { pressed = None; }
            self.follow()?;
        }
        if right {
            if let Some(n) = self.at(fx, fy).iter().rev().find(|n| matches!(n.kind, Kind::Rich(_) | Kind::Picture(_)) || n.role == Role::Link).map(|n| n.id) { return self.words_menu(n, x, y); }
            return Ok(self.at(fx, fy).iter().rev().find(|n| n.enabled && n.alt.is_some()).and_then(|n| n.alt.clone()).map(Do::Act));
        }
        // 按下时输入框收尾，可能让列表变了样。手没挪过，点的就还是按下时指着的那个
        let same = |(id, x, y): (Id, f32, f32)| (self.hover == Some(id) || (fx - x).hypot(fy - y) < 4.0).then(|| self.tree.trail(id)).filter(|t| t.iter().all(|n| n.enabled && !n.covered))?.last().and_then(|n| n.act.clone());
        Ok(pressed.and_then(same).map(Do::Act))
    }

    pub fn wheel(&mut self, turn: i32, x: i32, y: i32) -> Result<()> {
        let mut p = POINT { x, y };
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let (x, y) = self.spot(p.x, p.y);
        let Some(id) = self.at(x, y).iter().rev().find(|n| matches!(n.kind, Kind::Scroll) && self.rolls[&n.id].most > 0.0).map(|n| n.id) else { return Ok(()) };
        let r = self.rolls[&id];
        // 一格一格转的滚轮走得平滑一点；触摸板本来就是连续的，直接跟手
        let whole = turn % 120 == 0;
        self.roll(id, r.y - turn as f32 / 120.0 * NOTCH, whole && self.edit.is_none())
    }

    pub fn roll(&mut self, id: Id, y: f32, smooth: bool) -> Result<()> {
        let r = self.rolls.get_mut(&id).unwrap();
        let y = y.clamp(0.0, r.most);
        if y == r.y { return Ok(()); }
        r.y = y;
        let most = r.most;
        self.stage.scroll(id, y, most, smooth.then_some(ROLLING))?;
        if doze(&mut self.tree, None, &self.rolls) { self.stage.show(&self.tree, self.edit.as_ref().map(|e| e.node), true)?; }
        self.follow()?;
        self.settle();
        Ok(())
    }

    /// 卷到看得见这一块
    pub fn reveal(&mut self, id: Id) -> Result<()> {
        let path = self.tree.trail(id);
        let Some((s, n)) = path.iter().rev().find(|n| matches!(n.kind, Kind::Scroll)).zip(path.last()) else { return Ok(()) };
        let (top, bottom, view) = (n.rect.y - s.rect.y, n.rect.y + n.rect.h - s.rect.y, s.rect.h);
        let (id, y) = (s.id, self.rolled(s));
        let to = if top - 12.0 < y { top - 12.0 } else if bottom + 12.0 > y + view { bottom + 12.0 - view } else { return Ok(()) };
        self.roll(id, to, true)
    }

    // ---- 键盘 ----

    /// 能用键盘选到的，按出现的先后
    fn stops(&self) -> Vec<Id> {
        fn see(n: &Node, out: &mut Vec<Id>) {
            if n.covered { return; }
            if n.enabled && (n.act.is_some() || matches!(n.kind, Kind::Field(_)) || n.is_pet()) { out.push(n.id); }
            for k in &n.kids { see(k, out); }
        }
        let mut out = vec![];
        see(self.tree.trapped().unwrap_or(&self.tree), &mut out);
        out
    }

    /// 露在外面、能用的才找得到
    fn reach(&self, id: Id) -> Option<&Node> { Some(self.tree.trail(id)).filter(|t| t.iter().all(|n| n.enabled))?.last().copied() }

    /// 不用鼠标点这一样
    pub fn press(&mut self, id: Id) -> Result<Option<Do>> {
        let n = self.reach(id);
        if let Some(id) = n.filter(|n| n.is_pet()).map(|n| n.id) {
            self.stage.tease(id, |c, t| c.pet(1.0, t));
            self.beat()?;
            return Ok(None);
        }
        if n.is_some_and(|n| matches!(n.kind, Kind::Field(_))) {
            self.focus_on(id)?;
            return Ok(None);
        }
        Ok(n.and_then(|n| n.act.clone()).map(Do::Act))
    }
    /// 不经过输入框，直接填好
    pub fn fill(&self, id: Id, words: String) -> Option<Do> {
        let Kind::Field(f) = &self.reach(id)?.kind else { return None };
        Some(Do::Type(f.change.clone(), words))
    }
    /// 键盘选在哪
    pub fn focused(&self) -> Option<Id> { self.focus.filter(|id| self.ring && self.reach(*id).is_some()) }
    /// 正在打字的是哪一格
    pub fn editing(&self) -> Option<Id> { self.edit.as_ref().map(|e| e.node) }

    /// 没用上的键返回 false，由应用接着看
    pub fn key(&mut self, key: VIRTUAL_KEY, keys: Keys) -> Result<(bool, Option<Do>)> {
        let arrows = self.edit.is_none() && (self.ring || self.trap.is_some());
        let step = match key {
            VK_C | VK_INSERT if keys.ctrl && self.edit.is_none() && self.pick.is_some() => return Ok((true, Some(Do::Copy(self.picked())))),
            VK_A if keys.ctrl && self.edit.is_none() => {
                self.pick_all()?;
                return Ok((true, None));
            }
            VK_TAB if !keys.ctrl => if keys.shift { -1 } else { 1 },
            VK_DOWN | VK_RIGHT if arrows => 1,
            VK_UP | VK_LEFT if arrows && !keys.alt => -1,
            VK_RETURN | VK_SPACE if self.edit.is_none() && self.focused().is_some() => return Ok((true, self.press(self.focus.unwrap())?)),
            VK_RETURN if self.edit.is_some() => {
                let act = self.field().and_then(|f| f.enter.clone());
                // 没有专门的事要做，就算打完了
                if act.is_none() { self.leave_edit()?; }
                return Ok((true, act.map(Do::Act)));
            }
            VK_RETURN => {
                let act = self.stops().into_iter().filter_map(|id| self.reach(id)).rfind(|n| n.main).and_then(|n| n.act.clone());
                return Ok((act.is_some(), act.map(Do::Act)));
            }
            VK_ESCAPE if self.edit.is_some() => {
                let act = self.field().and_then(|f| f.escape.clone());
                if act.is_none() { self.leave_edit()?; }
                return Ok((true, act.map(Do::Act)));
            }
            VK_PRIOR | VK_NEXT | VK_HOME | VK_END if self.edit.is_none() => {
                if let Some((id, r)) = self.rolls.iter().find(|(id, r)| r.most > 0.0 && !self.tree.trail(**id).is_empty()).map(|(id, r)| (*id, *r)) {
                    let page = self.tree.find(id).map_or(0.0, |n| n.rect.h * 0.85);
                    self.roll(id, match key { VK_PRIOR => r.y - page, VK_NEXT => r.y + page, VK_HOME => 0.0, _ => r.most }, true)?;
                }
                return Ok((true, None));
            }
            _ => return Ok((false, None)),
        };
        let stops = self.stops();
        if stops.is_empty() { return Ok((true, None)); }
        let n = stops.len() as i32;
        let next = self.focus.and_then(|id| stops.iter().position(|s| *s == id)).map_or(if step > 0 { 0 } else { n - 1 }, |i| (i as i32 + step).rem_euclid(n));
        self.focus_on(stops[next as usize])?;
        Ok((true, None))
    }

    pub fn focus_on(&mut self, id: Id) -> Result<()> {
        if self.reach(id).is_none() { return Ok(()); }
        self.leave_edit()?;
        (self.focus, self.ring) = (Some(id), true);
        self.reveal(id)?;
        if self.tree.find(id).is_some_and(|n| matches!(n.kind, Kind::Field(_))) { self.type_in(id, true)?; }
        self.follow()
    }

    // ---- 打字 ----

    /// 把光标放进这一格，有字就全选
    pub fn write(&mut self, id: Id) -> Result<()> { self.type_in(id, true) }

    fn field(&self) -> Option<&Field> { if let Kind::Field(f) = &self.tree.find(self.edit.as_ref()?.node)?.kind { Some(f) } else { None } }

    /// 把这一格换成真的输入框。all 是先全选
    fn type_in(&mut self, id: Id, all: bool) -> Result<()> {
        if self.edit.as_ref().is_some_and(|e| e.node == id) { return Ok(()); }
        self.leave_edit()?;
        let Some(Kind::Field(f)) = self.tree.find(id).map(|n| &n.kind) else { return Ok(()) };
        unsafe {
            let side = match f.text.align { Align::End => ES_RIGHT, Align::Center => ES_CENTER, _ => ES_LEFT };
            let style = WS_CHILD | WINDOW_STYLE((ES_AUTOHSCROLL | side | if f.secret { ES_PASSWORD } else { 0 }) as u32);
            let hwnd = CreateWindowExW(WS_EX_LAYERED, w!("EDIT"), &HSTRING::from(&f.value), style, 0, 0, 0, 0, Some(self.hwnd), None, None, None)?;
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            let family = if f.text.display { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
            let font = CreateFontW(-(f.text.size * self.scale()).round() as i32, 0, 0, 0, i32::from(f.text.weight), 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, family);
            let send = |m: u32, w: usize, l: isize| SendMessageW(hwnd, m, Some(WPARAM(w)), Some(LPARAM(l)));
            send(WM_SETFONT, font.0 as usize, 0);
            if f.secret { send(EM_SETPASSWORDCHAR, '•' as usize, 0); }
            send(EM_SETCUEBANNER, 0, HSTRING::from(&*f.hint).as_ptr() as isize);
            if all { send(EM_SETSEL, 0, -1); }
            watch_edit(hwnd);
            label(hwnd, &self.tree.find(id).map(Node::spoken).unwrap_or_default());
            self.edit = Some(Edit { hwnd, node: id, font, value: f.value.clone() });
        }
        self.focus = Some(id);
        self.relight()?;
        self.settle();
        let e = self.edit.as_ref().unwrap();
        unsafe {
            let _ = ShowWindow(e.hwnd, SW_SHOWNA);
            let _ = SetFocus(Some(e.hwnd));
        }
        Ok(())
    }

    /// 输入框亮起来、暗下去，不用等数据变
    fn relight(&mut self) -> Result<()> {
        let editing = self.edit.as_ref().map(|e| e.node);
        light(&mut self.tree, editing);
        self.stage.show(&self.tree, editing, true)
    }

    // ---- 选字 ----

    /// 按着的时候：选中从按下的地方到这里
    fn stretch(&mut self, x: f32, y: f32) -> Result<()> {
        // 拖到边上，页面跟着卷
        let all = self.whole();
        if let Some((id, at)) = self.at(x.clamp(1.0, all.w - 1.0), y.clamp(all.y + 1.0, all.y + all.h - 1.0)).iter().rev().find(|n| matches!(n.kind, Kind::Scroll)).map(|n| (n.id, n.rect)) {
            let by = if y < at.y + 14.0 { -18.0 } else if y > at.y + at.h - 14.0 { 18.0 } else { 0.0 };
            if by != 0.0 { self.roll(id, self.rolls[&id].y + by, false)?; }
        }
        let (Some(to), Some(p)) = (self.nearest(x, y), &mut self.pick) else { return Ok(()) };
        if p[1] == to || self.tap.3 > 1 { return Ok(()); }
        p[1] = to;
        self.repick()
    }

    /// 按下：从这里开始选。连点两下是一个词，三下是一整段
    fn grab(&mut self, x: f32, y: f32) -> Result<()> {
        let (t, had) = (now(), self.pick.take().is_some());
        let near = (self.tap.1 - x).hypot(self.tap.2 - y) < 4.0 && t - self.tap.0 < f64::from(unsafe { GetDoubleClickTime() }) / 1000.0;
        self.tap = (t, x, y, if near { self.tap.3 % 3 + 1 } else { 1 });
        let on = self.at(x, y).iter().any(|n| matches!(n.kind, Kind::Rich(_)));
        self.drag = on;
        if let Some((id, i)) = self.nearest(x, y).filter(|_| on) {
            let (from, to) = match self.tap.3 {
                1 => (i, i),
                n => self.tree.find(id).and_then(|n| if let Kind::Rich(r) = &n.kind { Some(r.words()) } else { None }).map_or((i, i), |w| if n == 2 { word(&w, i) } else { (0, w.encode_utf16().count() as u32) }),
            };
            self.pick = Some([(id, from), (id, to)]);
        }
        if had || self.pick.is_some_and(|p| p[0] != p[1]) { self.repick() } else { Ok(()) }
    }

    /// 露在外面的几段，按先后
    fn proses<'a>(tree: &'a Node) -> Vec<(&'a Node, &'a Rich)> {
        fn see<'a>(n: &'a Node, out: &mut Vec<(&'a Node, &'a Rich)>) {
            if n.covered { return; }
            if let Kind::Rich(r) = &n.kind { out.push((n, r)); }
            for k in &n.kids { see(k, out); }
        }
        let mut out = vec![];
        see(tree, &mut out);
        out
    }

    /// 离这一点最近的那段，和在它的第几个字
    fn nearest(&self, x: f32, y: f32) -> Option<(Id, u32)> {
        let far = |r: Rect| (r.y - y).max(y - r.y - r.h).max(0.0) * 100.0 + (r.x - x).max(x - r.x - r.w).max(0.0);
        let (n, r, at) = Self::proses(&self.tree).into_iter().filter(|(n, _)| !n.asleep).filter_map(|(n, r)| Some((n, r, self.place(n.id)?.0))).min_by(|a, b| far(a.2).total_cmp(&far(b.2)))?;
        let inner = at.inset(n.pad);
        Some((n.id, self.stage.gfx.point(r, inner.w, (x - inner.x, y - inner.y), self.tap.3 < 2)))
    }

    /// 把选中的记到每一段上，画的时候垫一层底色
    fn mark(&mut self, tree: &mut Node) {
        fn paint(n: &mut Node, on: &HashMap<Id, (u32, u32)>) {
            if let Kind::Rich(r) = &mut n.kind { r.picked = on.get(&n.id).copied().unwrap_or_default(); }
            for k in &mut n.kids { paint(k, on); }
        }
        let mut on = HashMap::new();
        if let Some([a, b]) = self.pick {
            let all = Self::proses(tree);
            let seat = |id| all.iter().position(|(n, _)| n.id == id);
            if let (Some(i), Some(j)) = (seat(a.0), seat(b.0)) {
                let (a, b) = if (i, a.1) <= (j, b.1) { ((i, a.1), (j, b.1)) } else { ((j, b.1), (i, a.1)) };
                for (k, (n, _)) in all.iter().enumerate().take(b.0 + 1).skip(a.0) { on.insert(n.id, (if k == a.0 { a.1 } else { 0 }, if k == b.0 { b.1 } else { u32::MAX })); }
            } else {
                self.pick = None;
            }
        }
        paint(tree, &on);
    }
    fn repick(&mut self) -> Result<()> {
        let mut tree = std::mem::replace(&mut self.tree, blank(0.0, 0.0));
        self.mark(&mut tree);
        self.tree = tree;
        self.stage.show(&self.tree, self.edit.as_ref().map(|e| e.node), true)
    }

    fn pick_all(&mut self) -> Result<()> {
        let all = Self::proses(&self.tree);
        let ends = all.first().zip(all.last()).map(|(a, b)| [(a.0.id, 0), (b.0.id, b.1.words().encode_utf16().count() as u32)]);
        if ends.is_none() { return Ok(()); }
        self.pick = ends;
        self.repick()
    }

    /// 选中的字
    pub fn picked(&self) -> String {
        let mut out = String::new();
        for (_, r) in Self::proses(&self.tree) {
            let (from, to) = r.picked;
            if from >= to { continue; }
            let words: Vec<u16> = r.words().encode_utf16().take(to as usize).skip(from as usize).collect();
            if words.is_empty() { continue; }
            if !out.is_empty() { out += r.before; }
            out += &String::from_utf16_lossy(&words);
        }
        out
    }

    /// 在字上点右键：系统自己的菜单，和输入框里的一样
    fn words_menu(&mut self, id: Id, x: i32, y: i32) -> Result<Option<Do>> {
        let words = self.picked();
        let link = self.tree.find(id).filter(|n| n.role == Role::Link).and_then(|n| n.address.clone());
        if link.is_none() && !matches!(self.tree.find(id).map(|n| &n.kind), Some(Kind::Rich(_))) { return Ok(None); }
        let chosen = unsafe {
            let menu = CreatePopupMenu()?;
            let add = |id: usize, on: bool, name: &str| { let _ = AppendMenuW(menu, if on { MF_STRING } else { MF_GRAYED }, id, &HSTRING::from(name)); };
            add(1, !words.is_empty(), T!("复制"));
            if link.is_some() { add(2, true, T!("复制链接")); }
            add(3, true, T!("全选"));
            let mut p = POINT { x, y };
            let _ = ClientToScreen(self.hwnd, &mut p);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, self.hwnd, None).0;
            let _ = DestroyMenu(menu);
            chosen
        };
        match chosen {
            1 => return Ok(Some(Do::Copy(words))),
            2 => return Ok(link.map(|l| Do::Copy(l.to_string()))),
            3 => self.pick_all()?,
            _ => {}
        }
        Ok(None)
    }

    /// 输入框贴着它那一格，卷出去的部分裁掉
    fn settle(&mut self) {
        let Some(e) = &self.edit else { return };
        let Some((at, clip)) = self.place(e.node) else { return };
        let Some(Kind::Field(f)) = self.tree.find(e.node).map(|n| &n.kind) else { return };
        let (k, down) = (self.scale(), |r: Rect| r.moved(0.0, self.base));
        let (at, clip) = (down(at), down(clip));
        let inner = at.inset(self.tree.find(e.node).unwrap().pad);
        unsafe {
            if !f.secret && f.value != e.value {
                // 换字会把光标挪到最前面，放回原来的地方
                let mut to = 0u32;
                SendMessageW(e.hwnd, EM_GETSEL, None, Some(LPARAM(&raw mut to as isize)));
                let _ = SetWindowTextW(e.hwnd, &HSTRING::from(&f.value));
                SendMessageW(e.hwnd, EM_SETSEL, Some(WPARAM(to as usize)), Some(LPARAM(to as isize)));
                self.edit.as_mut().unwrap().value = f.value.clone();
            }
            let e = self.edit.as_ref().unwrap();
            let dc = GetDC(Some(e.hwnd));
            let old = SelectObject(dc, e.font.into());
            let mut m = TEXTMETRICW::default();
            let _ = GetTextMetricsW(dc, &mut m);
            SelectObject(dc, old);
            ReleaseDC(Some(e.hwnd), dc);
            // 字的底线和平时画的对齐，点进去字不会跳
            let top = inner.y + (inner.h - f.text.height) / 2.0;
            let base = ((top + (f.text.height - f.text.size * 1.33) / 2.0 + f.text.size * 1.079) * k).round() as i32;
            let (x, y, w, h) = ((inner.x * k).round() as i32, base - m.tmAscent, (inner.w * k).round() as i32, m.tmHeight);
            let _ = SetWindowPos(e.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let seen = cross(clip, at);
            let cut = |v: f32| (v * k).round() as i32;
            let whole = cut(seen.y) <= y && cut(seen.y + seen.h) >= y + h;
            let part = (!whole).then(|| CreateRectRgn(0, cut(seen.y) - y, w, (cut(seen.y + seen.h) - y).max(cut(seen.y) - y)));
            // 设上去的归系统管，没设上的自己收
            if SetWindowRgn(e.hwnd, part, true) == 0 && let Some(r) = part { let _ = DeleteObject(r.into()); }
        }
    }

    pub fn typed(&mut self) -> Option<Do> {
        let e = self.edit.as_mut()?;
        let text = read(e.hwnd);
        if text == e.value { return None; }
        // 提示的字要整格重画才擦得干净
        if text.is_empty() != e.value.is_empty() { let _ = unsafe { InvalidateRect(Some(e.hwnd), None, true) }; }
        e.value.clone_from(&text);
        Some(Do::Type(self.field()?.change.clone(), text))
    }

    /// 焦点自己跑了：点了别处，或者切到了别的窗口
    pub fn left(&mut self, edit: HWND) -> Result<()> {
        if self.edit.as_ref().is_some_and(|e| e.hwnd == edit) && unsafe { GetFocus() } != edit { self.leave_edit()?; }
        self.follow()
    }

    /// 不打了
    pub fn leave_edit(&mut self) -> Result<()> {
        let (change, done) = self.field().map(|f| (f.change.clone(), f.done.clone())).unzip();
        let Some(e) = self.edit.take() else { return Ok(()) };
        if unsafe { GetFocus() } == e.hwnd { let _ = unsafe { SetFocus(Some(self.hwnd)) }; }
        // 焦点一走，输入法才把拼到一半的字交出来，这里不收就没了
        let text = read(e.hwnd);
        if let Some(c) = change.filter(|_| text != e.value) { self.owed.push(Rc::new(move |a: &mut App| c(a, text.clone()))); }
        self.owed.extend(done.flatten());
        drop(e);
        self.relight()
    }

    // ---- 一帧 ----

    pub fn pulsed(&mut self) -> Result<()> {
        if let Some(p) = &self.pulse { p.busy.store(false, Ordering::Relaxed); }
        self.beat()
    }

    /// 该画的画了，再约好下次什么时候来
    pub fn beat(&mut self) -> Result<()> {
        let t = now();
        let wake = if self.away { Wake::Never } else { self.stage.beat(t)? };
        if wake == Wake::Now || self.gliding {
            if self.pulse.is_none() { self.pulse = Some(Pulse::new(self.hwnd)); }
            return Ok(());
        }
        self.pulse = None;
        unsafe {
            if let Wake::At(when) = wake { SetTimer(Some(self.hwnd), WAKE, ((when - t) * 1000.0).max(10.0) as u32 + 1, None); } else { let _ = KillTimer(Some(self.hwnd), WAKE); }
        }
        Ok(())
    }

}

pub fn read(h: HWND) -> String {
    let mut text = vec![0; unsafe { GetWindowTextLengthW(h) } as usize + 1];
    let n = unsafe { GetWindowTextW(h, &mut text) } as usize;
    String::from_utf16_lossy(&text[..n])
}

fn rolls(tree: &Node, before: &HashMap<Id, Roll>) -> HashMap<Id, Roll> {
    let mut out = HashMap::new();
    tree.walk(&mut |n| {
        if let Kind::Scroll = n.kind {
            let most = (n.kids[0].rect.h - n.rect.h).max(0.0);
            out.insert(n.id, Roll { y: before.get(&n.id).map_or(0.0, |r| r.y).min(most), most });
        }
    });
    out
}

/// 很长的信只画露出来的，和上下各一屏；卷到跟前再画别的。有变化就回答真
fn doze(n: &mut Node, view: Option<(f32, f32)>, rolls: &HashMap<Id, Roll>) -> bool {
    let mut changed = false;
    if let Some((top, bottom)) = view.filter(|_| n.lazy) {
        // 醒着的要离得更远才睡，不然在边上来回卷时没完没了
        let room = (bottom - top) * if n.asleep { 1.0 } else { 1.5 };
        let far = n.rect.y > bottom + room || n.rect.y + n.rect.h < top - room;
        changed = far != std::mem::replace(&mut n.asleep, far);
    }
    let view = if let Kind::Scroll = n.kind { rolls.get(&n.id).map(|r| (n.rect.y + r.y, n.rect.y + r.y + n.rect.h)) } else { view };
    for k in &mut n.kids { changed |= doze(k, view, rolls); }
    changed
}

/// 第几个字所在的那个词，从第几个到第几个。汉字没有空格，选到标点为止
fn word(words: &str, at: u32) -> (u32, u32) {
    let kind = |c: char| if c.is_whitespace() { 0 } else if !c.is_alphanumeric() && c != '_' { 1 } else if c.is_ascii() { 2 } else { 3 };
    let mut from = 0;
    let mut run = (0, 0, u8::MAX);
    for c in words.chars() {
        let k = kind(c);
        if k != run.2 {
            if from > at { break; }
            run = (from, from, k);
        }
        from += c.len_utf16() as u32;
        run.1 = from;
    }
    (run.0, run.1)
}

fn place(n: &Node, rolls: &HashMap<Id, Roll>, id: Id, dy: f32, clip: Rect) -> Option<(Rect, Rect)> {
    let at = n.rect.moved(0.0, -dy);
    let clip = if n.clip { cross(clip, at) } else { clip };
    if n.id == id { return Some((at, clip)); }
    let dy = dy + if let Kind::Scroll = n.kind { rolls.get(&n.id).map_or(0.0, |r| r.y) } else { 0.0 };
    n.kids.iter().find_map(|k| place(k, rolls, id, dy, clip))
}

/// 菜单、日历贴着点开它的那一块。下面放不下就翻到上面，点别处就收起来
/// 离面板的边多远
const EDGE: f32 = 8.0;
fn hang(gfx: &Gfx, tree: &mut Node, rolls: &HashMap<Id, Roll>, id: Id, pop: Pop, all: Rect) {
    const GAP: f32 = 4.0;
    let Some((at, _)) = place(tree, rolls, id, 0.0, all) else { return };
    let mut n = pop.node;
    let (below, above) = (all.y + all.h - at.y - at.h - GAP - EDGE, at.y - all.y - GAP - EDGE);
    let high = n.measure(gfx, all.w - EDGE * 2.0).1;
    let down = high <= below || below >= above;
    // 两边都放不下，就不贴着它了，能露多少露多少
    let free = high > below.max(above);
    n.max.1 = n.max.1.min(all.h - EDGE * 2.0);
    n.wants.0 = -1.0;
    let (w, h) = n.measure(gfx, all.w - EDGE * 2.0);
    let x = match pop.align { Align::End => at.x + at.w - w, Align::Center => at.x + (at.w - w) / 2.0, _ => at.x };
    let y = if free { all.y + (all.h - h) / 2.0 } else if down { at.y + at.h + GAP } else { at.y - GAP - h };
    (n.layer, n.trap, n.solid, n.z) = (true, true, true, 101);
    n.enter = Some(Enter::from(0.0, if down { -10.0 } else { 10.0 }));
    n.number(id ^ 0x5EED);
    n.arrange(gfx, Rect::new(x.clamp(EDGE, (all.w - w - EDGE).max(EDGE)), y, w, h));
    let mut away = blank(all.w, all.h).solid();
    (away.act, away.rect) = (Some(pop.close), all);
    tree.kids.extend([away, n]);
}

fn cross(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect::new(x, y, ((a.x + a.w).min(b.x + b.w) - x).max(0.0), ((a.y + a.h).min(b.y + b.h) - y).max(0.0))
}

/// 正在打字的那一格换成不透明的底、底边亮起来；内容不对的，底边是红的
fn light(n: &mut Node, editing: Option<Id>) -> bool {
    let p = palette();
    let mut on = Some(n.id) == editing;
    for k in &mut n.kids { on |= light(k, editing); }
    if n.lit == Lit::Box || n.lit == Lit::Bare && on {
        n.bg = if on { p.paper } else { p.btn };
        n.under = Some(if n.wrong { (p.red, 2.0) } else if on { (p.accent, 2.0) } else { (p.stroke2, 1.0) });
        n.stroke = Some((p.stroke, 1.0));
    } else if n.lit == Lit::Bare {
        (n.bg, n.under, n.stroke) = (Color::CLEAR, None, None);
    }
    on
}
