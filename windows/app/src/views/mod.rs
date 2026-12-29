//! 全部界面。只读应用的数据；点了什么，就调它的操作。
mod cards;
mod form;
mod home;
mod letter;
mod mail;
mod manage;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod note;
mod pages;
mod scan;

use mio_core::T;
use mio_core::database::Coat;

use crate::App;
use crate::model::Order;
use crate::model::album::Room;
use crate::art::cat::{Crop, Pose};
use crate::art::shape::{EAR, Fur, LINE, NOSE, PAW, SKULL};
use crate::model::nav::{Ask, Toast, Where};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

#[cfg(windows)]
pub use manage::{BAR, view as window};

pub const WIDTH: f32 = 384.0;
/// 信那一页：整张卡片多宽，里面的字多宽
pub const LETTER: Room = Room { card: 360.0, inner: 332.0, scale: 1.0 };

/// 托盘上面的面板
pub fn panel(a: &App) -> Node {
    let p = palette();
    // 底板贴着底边，比面板最高时还高。这样面板长高变矮、换页的时候，它和最下面一排的底都纹丝不动
    let foot = col((row(()).h(1.0).bg(p.stroke), row(()).h(FOOT).bg(p.fg.alpha(0.03))));
    let back = col((space(), foot)).size(WIDTH, 640.0).at(0.0, -0.0).covered(true).bg(if a.look.glass { p.glass } else { p.win }).key("back");
    stack((back, deck(a, Where::Panel, home::view(a)), above(a, Where::Panel)))
}

/// 右键点托盘图标弹出的菜单
#[cfg_attr(not(windows), allow(dead_code))]
pub fn tray_menu(a: &App) -> Node {
    let p = palette();
    let one = |g: Glyph, title: &'static str, order: Order| {
        row((glyph(g, 15.0).color(p.fg2), text(title))).gap(12.0).h(34.0).pad((12.0, 0.0, 22.0, 0.0)).radius(4.0).hover(p.fill2).role(Role::MenuItem).label(title).on(move |a| a.orders.push(order.clone()))
    };
    let line = col(row(()).h(1.0).bg(p.line)).pad((0.0, 3.0));
    let all = col((one(Glyph::Plus, T!("添加订阅"), Order::Add), one(Glyph::Snip, T!("截图添加"), Order::Snap), one(Glyph::Tune, T!("设置…"), Order::Manage(None)), line, one(Glyph::Close, T!("退出 Mio"), Order::Quit)));
    stack(all.gap(1.0)).pad(4.0).min_w(168.0).trap().role(Role::Menu).bg(if a.look.glass { p.glass } else { p.win })
}

/// 面板最下面一排多高
const FOOT: f32 = 50.0;
/// 面板最下面的一排，离任务栏最近：切换、返回、标题、按钮都在这里，面板长高变矮它也不动
fn foot(inside: Node) -> Node { inside.gap(6.0).pad((12.0, 10.0, 12.0, 10.0)).h(FOOT + 1.0).opacity(1.0).key("foot") }

/// 一叠页面：最上面的露着，下面的退到左边等着
fn deck(a: &App, at: Where, root: Node) -> Vec<Node> {
    let pages = &a.nav(at).pages;
    let lay = |n: Node, i: usize| {
        let covered = i < pages.len();
        n.at(if covered { -44.0 } else { 0.0 }, 0.0).grow().opacity(if covered { 0.0 } else { 1.0 }).covered(covered)
    };
    let mut all = vec![lay(root.key("root"), 0)];
    for (i, s) in pages.iter().enumerate() { if let Some(n) = pages::view(a, at, s) { all.push(lay(n.key(s.page).solid().enter(Enter::from(76.0, 0.0)).leave(Enter::from(52.0, 0.0)), i + 1)); } }
    all
}

/// 盖在页面上面的：提示条、确认框
fn above(a: &App, at: Where) -> Vec<Node> {
    let nav = a.nav(at);
    let ask = nav.ask.as_ref().map(|q| [stack(()).bg(Color(0x4D00_0000)).solid().at(0.0, 0.0).grow().key("veil").on(move |a| a.nav_mut(at).ask = None).label(T!("取消")), ask(a, at, q)]);
    nav.toast.as_ref().map(|t| toast(at, t)).into_iter().chain(ask.into_iter().flatten()).chain(scan::drop_zone(a, at)).collect()
}

/// 底部的提示条，能撤销的给一个“撤销”
fn toast(at: Where, t: &Toast) -> Node {
    let (back, ink) = if palette().dark { (0xF3_F3F3, 0x1B_1B1B) } else { (0x2B_2B2B, 0xFF_FFFF) };
    let ink = Color::rgb(ink);
    let undo = t.undo.is_some().then(|| row(text(T!("撤销")).weight(600).color(ink)).role(Role::Button).center().h(28.0).pad((13.0, 0.0)).radius(4.0).bg(ink.alpha(0.16)).hover(ink.alpha(0.12)).on(move |a| { a.undo_last(at); }));
    let (right, room) = if undo.is_some() { (6.0, 240.0) } else { (14.0, 320.0) };
    let bar = row((text(&t.text).lines(3).color(ink).max_w(if at == Where::Panel { room } else { room + 130.0 }), undo)).gap(12.0).min_h(40.0).pad((14.0, 6.0, right, 6.0)).radius(6.0).bg(Color::rgb(back)).shadow().solid();
    let bar = bar.key(t.id).enter(Enter { scale: 0.94, ..Enter::from(0.0, 24.0) }).leave(Enter::from(0.0, 8.0)).lively();
    stack(bar).align(Align::Center).justify(Align::End).pad((0.0, 0.0, 0.0, if at == Where::Panel { 64.0 } else { 14.0 })).at(0.0, 0.0).grow().key("toast").z(3)
}

/// 确认框。退订时猫会探头问一句；删除这类不能反悔的不放猫
fn ask(a: &App, at: Where, q: &Ask) -> Node {
    const WIDTH: f32 = 340.0;
    let p = palette();
    let choice = |i: usize| {
        let c = &q.choices[i];
        let act = c.act.clone();
        let n = button(c.look, (text(&c.title), c.out.then(|| glyph(Glyph::Out, 13.0))), move |a| {
            a.nav_mut(at).ask = None;
            act(a);
        });
        if c.look == Look::Primary { n.h(32.0).main() } else { n.h(32.0) }
    };
    // 照 Windows 的习惯，要做的在左边，取消在右边
    let buttons = if q.choices.len() == 2 { row((choice(1).grow(), choice(0).grow())) } else { col((0..q.choices.len()).map(choice).collect::<Vec<_>>()) };
    let paper = col((text(&q.title).font(18.0, 600).leading(24.0).lines(0).role(Role::Heading), text(&q.text).lines(0).color(p.fg2).pad((0.0, 9.0, 0.0, 18.0)), buttons.gap(8.0)));
    let paper = paper.pad(22.0).radius(8.0).bg(p.win.mix(Color::rgb(0xFF_FFFF), 0.96)).stroke(p.ring).shadow().solid();
    let body = if q.cat && a.settings().show_cat {
        let (puss, paws) = climb(a.settings().coat, Pose::Awake, WIDTH / 2.0, 0.12);
        stack((puss, col((blank(0.0, PEEK), paper)).key("paper").z(1), paws))
    } else {
        paper
    };
    let whole = stack(body.w(WIDTH)).align(Align::Center).justify(if at == Where::Panel { Align::End } else { Align::Center }).pad(12.0).at(0.0, 0.0).grow();
    whole.trap().role(Role::Dialog).label(&q.title).key("ask").z(5).enter(Enter { scale: 0.97, ..Enter::from(0.0, 60.0) }).leave(Enter::from(0.0, 26.0))
}

/// 趴着的猫露出多高
const PEEK: f32 = 68.0;

/// 猫从卡片后面跳上来，落下时两只爪子搭住上沿。头、身子、爪子是一整只，用同一条弹簧。
/// 卡片的上沿在 y = PEEK，正中在 x。前一个放在卡片后面，后一个盖在卡片前面
fn climb(coat: Coat, pose: Pose, x: f32, wait: f32) -> (Node, Node) {
    const WIDE: f32 = 88.0;
    /// 弹簧冲过头、跳到最高的时刻。这时爪子整个在沿上面，从卡片后面换到前面看不出来
    const TOP: f32 = 0.25;
    let jump = |n: Node| n.enter(Enter { wait, alone: true, ..Enter::from(0.0, 78.0) }).lively();
    let (fur, k) = (Fur::new(coat), WIDE / 104.0);
    let one = |side: f32| {
        let size = 24.0 * k;
        let part = || icon(PAW, size).canvas(24.0, (-12.0, -12.0));
        stack((part().filled().color(fur.fur), part().line(LINE).color(fur.line))).size(size, size).at(30.0 + side * 19.8 * k - size / 2.0, 20.0 - size / 2.0).key(("paw", side > 0.0))
    };
    let paws = stack(jump(stack((one(-1.0), one(1.0))).size(60.0, 40.0).at(0.0, 0.0).key("both"))).size(60.0, 40.0).at(x - 30.0, PEEK - 20.0).sill(20.0, wait + TOP).key("paws").z(2);
    (jump(cat(coat, pose, Crop::Peek).w(WIDE).at(x - WIDE / 2.0, 0.0).key("cat")), paws)
}

/// 托盘图标上的那张小脸
fn head(coat: Coat, size: f32) -> Node {
    const RIGHT: &str = "M40.4 -15.1C41.8 -22.2 41.2 -30 39.2 -34.9C36.9 -40.8 33.9 -44.6 28.8 -44.6C22.3 -44.6 15.4 -40.2 10.9 -35.4";
    const EYES: &str = "M-26 1Q-18.2 9.1 -10.4 1M10.4 1Q18.2 9.1 26 1";
    let fur = Fur::new(coat);
    let on = |d: &'static str| icon(d, size).canvas(98.0, (-49.0, -54.0)).at(0.0, 0.0);
    let (fill, line) = (|d, c| on(d).filled().color(c), |d| on(d).line(6.4).color(fur.line));
    let nose = icon(NOSE, size).canvas(98.0 / 1.45, (-33.8, -34.4)).filled().color(fur.line).at(0.0, 0.0);
    let face = (fill(SKULL, fur.fur), fur.marks.map(|m| fill(m, fur.mark)), line(SKULL));
    let ears = (fill(EAR, fur.fur), line(EAR), fill(RIGHT, if fur.patched { fur.mark } else { fur.fur }), line(RIGHT));
    stack((face, ears, on(EYES).line(3.9).color(fur.line), nose)).size(size, size)
}

/// 点一下弹出东西的按钮，再点一下收起来
fn drop(a: &App, at: Where, name: u64, n: Node, align: Align, node: impl FnOnce() -> Node) -> Node {
    let open = a.nav(at).menu == Some(name);
    n.on(move |a| {
        let nav = a.nav_mut(at);
        nav.menu = (nav.menu != Some(name)).then_some(name);
    })
    .pop(open, align, move |a| a.nav_mut(at).menu = None, node)
}
/// 菜单里的一项，选了就收起菜单
fn pick(at: Where, title: impl AsRef<str>, on: Option<bool>, act: impl Fn(&mut App) + 'static) -> Node {
    item(title, on, std::rc::Rc::new(move |a: &mut App| {
        a.nav_mut(at).menu = None;
        act(a);
    }))
}
