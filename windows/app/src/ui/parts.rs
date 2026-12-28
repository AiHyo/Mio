//! 全应用共用的控件，样子照定稿的效果图。
use std::hash::Hash;

use mio_core::brands::Brand;
use mio_core::language::english;

use super::node::*;
use super::palette;
use crate::App;

/// 16×16 的线条图标，和 Mac 版同一套
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Glyph {
    Plus,
    Tune,
    Back,
    Next,
    Down,
    Check,
    Close,
    Find,
    More,
    Again,
    Card,
    Mail,
    Bell,
    Toggle,
    Load,
    Out,
    Clip,
    Image,
    Shield,
    Frame,
    Snip,
    Ask,
    Paw,
}
impl Glyph {
    const fn path(self) -> &'static str {
        match self {
            Self::Plus => "M8 3v10M3 8h10",
            Self::Tune => "M2 5h7M13 5h1M2 11h1M7 11h7M9 5a2 2 0 1 0 4 0a2 2 0 1 0-4 0M3 11a2 2 0 1 0 4 0a2 2 0 1 0-4 0",
            Self::Back => "M10 3 5 8l5 5",
            Self::Next => "m6 3.5 4.5 4.5L6 12.5",
            Self::Down => "m4 6 4 4 4-4",
            Self::Check => "m3 8.5 3.3 3.3L13 4.8",
            Self::Close => "m4 4 8 8M12 4l-8 8",
            Self::Find => "M2.8 7a4.2 4.2 0 1 0 8.4 0a4.2 4.2 0 1 0-8.4 0m7.4 3.2 3.3 3.3",
            Self::More => "M3.5 8h.01M8 8h.01M12.5 8h.01",
            Self::Again => "M3 7.2V6a2.5 2.5 0 0 1 2.5-2.5H12.5M10.5 1.5l2 2-2 2M13 8.8V10a2.5 2.5 0 0 1-2.5 2.5H3.5M5.5 14.5l-2-2 2-2",
            Self::Card => "M3.7 3.2h8.6a2.2 2.2 0 0 1 2.2 2.2v5.2a2.2 2.2 0 0 1-2.2 2.2H3.7a2.2 2.2 0 0 1-2.2-2.2V5.4a2.2 2.2 0 0 1 2.2-2.2ZM1.5 6.5h13",
            Self::Mail => "M3.7 3h8.6a2.2 2.2 0 0 1 2.2 2.2v5.6a2.2 2.2 0 0 1-2.2 2.2H3.7a2.2 2.2 0 0 1-2.2-2.2V5.2A2.2 2.2 0 0 1 3.7 3ZM2 5l6 4 6-4",
            Self::Bell => "M4 7a4 4 0 0 1 8 0c0 3.5 1.5 4.5 1.5 4.5h-11S4 10.5 4 7ZM6.8 14h2.4",
            Self::Toggle => "M5.5 4h5a4 4 0 0 1 0 8h-5a4 4 0 0 1 0-8ZM8.7 8a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0-3.6 0",
            Self::Load => "M8 2.5v8M4.7 7.3 8 10.6l3.3-3.3M3.2 13.5h9.6",
            Self::Out => "M6 3.5h6.5V10M12.5 3.5 4 12",
            Self::Clip => "M12.7 7.3 7.6 12.4a3.1 3.1 0 0 1-4.4-4.4l5.4-5.4a2.1 2.1 0 0 1 3 3L6.3 10.9a1.05 1.05 0 0 1-1.5-1.5L9.5 4.7",
            Self::Image => "M3.9 2.8h8.2a2.1 2.1 0 0 1 2.1 2.1v6.2a2.1 2.1 0 0 1-2.1 2.1H3.9a2.1 2.1 0 0 1-2.1-2.1V4.9a2.1 2.1 0 0 1 2.1-2.1ZM2 11.5l3.3-3.3 2.7 2.7 2-2 4 3.9M9.7 6h.01",
            Self::Shield => "M8 1.9c1.5 1.1 3.2 1.7 5 1.8v4.1c0 3-1.9 5.3-5 6.4-3.1-1.1-5-3.4-5-6.4V3.7c1.8-.1 3.5-.7 5-1.8Z",
            Self::Frame => "M2.2 5.6V4.3a2.1 2.1 0 0 1 2.1-2.1h1.3M10.4 2.2h1.3a2.1 2.1 0 0 1 2.1 2.1v1.3M13.8 10.4v1.3a2.1 2.1 0 0 1-2.1 2.1h-1.3M5.6 13.8H4.3a2.1 2.1 0 0 1-2.1-2.1v-1.3M5.4 6.4h5.2M5.4 9.6h3.2",
            Self::Snip => "M2 5V3.7A1.7 1.7 0 0 1 3.7 2H5M11 2h1.3A1.7 1.7 0 0 1 14 3.7V5M14 11v1.3a1.7 1.7 0 0 1-1.7 1.7H11M5 14H3.7A1.7 1.7 0 0 1 2 12.3V11M8 5.6v4.8M5.6 8h4.8",
            Self::Ask => "M8 4.2v4.6M8 11.6h.01",
            Self::Paw => "M8 7.6c2.2 0 4 2.3 4 4.1 0 1.4-1 2.1-2.2 2.1-.7 0-1.1-.4-1.8-.4s-1.1.4-1.8.4C5 13.8 4 13.1 4 11.7c0-1.8 1.8-4.1 4-4.1ZM1.96 8.04a1.45 1.95-22 1 1 2.68-1.08a1.45 1.95-22 1 1-2.68 1.08ZM4.71 4.46a1.5 2.1-6 1 1 2.98-.32a1.5 2.1-6 1 1-2.98.32ZM8.31 4.14a1.5 2.1 6 1 1 2.98.32a1.5 2.1 6 1 1-2.98-.32ZM11.36 6.96a1.45 1.95 22 1 1 2.68 1.08a1.45 1.95 22 1 1-2.68-1.08Z",
        }
    }
}

pub fn glyph(g: Glyph, size: f32) -> Node {
    icon(g.path(), size).canvas(16.0, (0.0, 0.0)).line(match g { Glyph::Paw => 0.0, Glyph::More => 2.4, Glyph::Ask => 2.0, _ => 1.5 })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    Primary,
    Danger,
    Kill,
}

/// 按钮。里面放什么自己给
pub fn button(look: Look, inside: impl Put, act: impl Fn(&mut App) + 'static) -> Node {
    let p = palette();
    let mut n = row(inside).center().gap(6.0).h(30.0).pad((12.0, 0.0)).radius(4.0);
    let ink = match look { Look::Primary => p.on, Look::Kill => Color::rgb(0xFF_FFFF), Look::Danger => p.red, Look::Plain => p.fg };
    n.kids = n.kids.into_iter().map(|k| k.color(ink)).collect();
    match look {
        Look::Primary | Look::Kill => n.bg(if look == Look::Primary { p.accent } else { p.kill }).stroke(Color(0x14FF_FFFF)).under(Color(0x4700_0000), 1.0).hover(Color(0x1AFF_FFFF)),
        _ => n.bg(p.btn).stroke(p.stroke).under(p.stroke2.alpha(0.5), 1.0).hover(p.fill),
    }
    .on(act)
}
pub fn pill(look: Look, title: impl AsRef<str>, act: impl Fn(&mut App) + 'static) -> Node { button(look, text(title), act) }

/// 只有图标的方按钮
pub fn square(g: Glyph, title: impl AsRef<str>, primary: bool, act: impl Fn(&mut App) + 'static) -> Node {
    let p = palette();
    let n = row(glyph(g, 16.0).color(if primary { p.on } else { p.fg })).center().size(32.0, 32.0).radius(4.0).label(&title).tip(title);
    if primary { n.bg(p.accent).stroke(Color(0x14FF_FFFF)).under(Color(0x4700_0000), 1.0).hover(Color(0x1AFF_FFFF)) } else { n.hover(p.fill2) }.on(act)
}

/// 更小的一个，24 见方
pub fn tiny(g: Glyph, title: impl AsRef<str>, act: impl Fn(&mut App) + 'static) -> Node {
    let p = palette();
    row(glyph(g, 14.0).color(p.fg)).center().size(24.0, 24.0).radius(4.0).label(&title).tip(title).hover(p.fill2).on(act)
}

/// 输入框
pub fn input(field: Node) -> Node { row(field.grow()).h(30.0).pad((10.0, 0.0)).radius(4.0).lit(Lit::Box) }

/// 菜单里的一项。勾着的是现在选的
pub fn item(title: impl AsRef<str>, on: Option<bool>, act: Act) -> Node {
    let check = on.map(|on| if on { glyph(Glyph::Check, 14.0) } else { blank(14.0, 14.0) });
    row((check, text(title))).gap(8.0).h(32.0).pad((12.0, 0.0)).radius(4.0).hover(palette().fill2).role(on.map_or(Role::MenuItem, Role::Choice)).on(move |a| act(a))
}
/// 菜单、日历的底
pub fn sheet(n: Node) -> Node {
    let p = palette();
    n.radius(8.0).bg(p.win.mix(Color::rgb(0xFF_FFFF), 0.96)).stroke(p.ring).shadow()
}
pub fn menu(items: impl Put) -> Node { sheet(col(scroll(col(items).pad(4.0).glide()).grow())).min_w(168.0).role(Role::Menu) }

/// 分段选择，白色滑块跟着滑
pub fn segments<T: Copy + PartialEq + 'static>(name: impl Hash + Copy, options: &[(T, String, String)], value: T, pick: impl Fn(&mut App, T) + Clone + 'static) -> Node {
    let p = palette();
    let cells: Vec<Node> = options
        .iter()
        .enumerate()
        .map(|(i, (v, title, badge))| {
            let (on, v, pick) = (*v == value, *v, pick.clone());
            let words = row((text(title).weight(if on { 600 } else { 400 }).color(if on { p.fg } else { p.fg2 }), (!badge.is_empty()).then(|| text(badge).color(p.fg2.alpha(0.8))))).center().gap(4.0).pad((if english() && options.len() > 3 { 7.0 } else { 11.0 }, 0.0)).key(("title", i, on));
            let thumb = on.then(|| {
                let line = row(()).size(16.0, 3.0).radius(1.5).bg(p.accent);
                col(line).align(Align::Center).justify(Align::End).pad((0.0, 0.0, 0.0, 1.0)).radius(4.0).bg(p.raised).stroke(p.stroke).shared(("thumb", name)).z(-1)
            });
            stack((thumb, words)).h(27.0).radius(4.0).role(Role::Tab(on)).label(title).on(move |a| pick(a, v))
        })
        .collect();
    row(cells).align(Align::Stretch).pad(2.0).radius(5.0).bg(p.fill).key(("segments", name))
}

/// 数字变化时一位一位滚过去。从右往左数第几位，这样变长变短时没变的数字不动。太长的缩到 room 以内
pub fn rolling(words: &str, size: f32, room: f32, weight: u16, color: Color) -> Node {
    let wide: f32 = words.chars().map(|c| match c { ',' | '.' | ' ' => 0.27, '0'..='9' => 0.58, c if c.is_ascii() => 0.66, _ => 1.0 }).sum();
    let size = size.min(room / wide);
    let n = words.chars().count();
    let all: Vec<Node> = words
        .chars()
        .enumerate()
        .map(|(i, c)| text(c.to_string()).font(size, weight).display().leading((size * 1.2).round()).color(color).key((n - i, c)).enter(Enter::from(0.0, size * 0.55)).leave(Enter::from(0.0, size * -0.55)))
        .collect();
    row(all).label(words).role(Role::Heading).key("rolling")
}

pub fn chip(title: impl AsRef<str>, on: bool, act: impl Fn(&mut App) + 'static) -> Node {
    let p = palette();
    let n = row(text(&title).color(if on { p.link() } else { p.fg })).center().h(27.0).pad((10.0, 0.0)).radius(4.0).hover(p.fill).role(Role::Choice(on)).on(act);
    if on { n.bg(p.accent.alpha(0.17)) } else { n.bg(p.btn).stroke(p.stroke) }
}

/// 开关
pub fn switch(name: impl Hash, on: bool, act: impl Fn(&mut App) + 'static) -> Node {
    let p = palette();
    let knob = row(()).size(12.0, 12.0).radius(6.0).bg(if on { p.on } else { p.knob }).at(if on { 24.0 } else { 4.0 }, 4.0).key("knob");
    let n = stack(knob).size(40.0, 20.0).radius(10.0).key(name).role(Role::Toggle(on)).on(act);
    if on { n.bg(p.accent) } else { n.stroke(p.fg2) }
}

/// 一块圆角底板
pub fn card(inside: impl Put) -> Node {
    let p = palette();
    col(inside).bg(p.card).stroke(p.stroke).radius(8.0)
}
/// 底板里的一行：左边写是什么，右边放能改的
pub fn line(title: impl AsRef<str>, right: impl Put) -> Node { row((text(title), row(right).gap(6.0).justify(Align::End).grow())).gap(14.0).min_h(48.0).pad((14.0, 7.0, 12.0, 7.0)) }
/// 两行中间的细线
pub fn rule() -> Node { col(row(()).h(1.0).bg(palette().line)).pad((14.0, 0.0, 0.0, 0.0)) }

/// 服务图标：圆角方块，没有图标的显示首字母
pub fn brand_icon(brand: Option<&'static Brand>, name: &str, size: f32, round: bool) -> Node {
    let base = tone(brand, name);
    let bright = |c: Color| {
        let lin = |s: u32| { let x = c.channel(s); if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
        0.2126 * lin(16) + 0.7152 * lin(8) + 0.0722 * lin(0)
    };
    // 黄色、白色这样很亮的底，配深色图案才看得清
    let ink = if brand.is_some() && bright(base) > 0.488 { Color(0xD100_0000) } else { Color::rgb(0xFF_FFFF) };
    let mark = match brand.and_then(|b| b.path) {
        Some(d) => icon(d, size * 0.6).filled().color(ink),
        None => text(name.trim().chars().next().map_or("?".into(), |c| c.to_uppercase().to_string())).font(size * 0.48, 600).centered().color(ink),
    };
    row(mark).center().size(size, size).radius(if round { size / 2.0 } else { size * 0.2 }).bg(base.mix(Color::rgb(0xFF_FFFF), 0.84)).fade(base).stroked(Color(0x47FF_FFFF), 0.5).role(Role::Image)
}

/// 退订了的：褪成灰的，淡一点
pub fn faded(mut n: Node) -> Node {
    fn grey(c: Color) -> Color {
        let v = (0.2126 * c.channel(16) + 0.7152 * c.channel(8) + 0.0722 * c.channel(0)) * 255.0;
        Color(c.0 & 0xFF00_0000 | v.round() as u32 * 0x1_0101)
    }
    fn drain(n: &mut Node) {
        n.bg = grey(n.bg);
        n.fade = n.fade.map(grey);
        for k in &mut n.kids { drain(k); }
    }
    drain(&mut n);
    n.opacity(0.62)
}

pub fn tone(brand: Option<&Brand>, name: &str) -> Color {
    if let Some(b) = brand { return Color::rgb(b.color); }
    let hue = (name.chars().fold(0u32, |s, c| s.wrapping_add(c as u32 * 37)) % 360) as f32;
    // HSL(hue, 44%, 47%)
    let (s, l) = (0.44, 0.47);
    let one = |n: f32| {
        let k = (n + hue / 30.0) % 12.0;
        ((l - s * f32::min(l, 1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u32
    };
    Color::rgb(one(0.0) << 16 | one(8.0) << 8 | one(4.0))
}
