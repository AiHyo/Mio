//! 银行卡：画出来的卡面、小卡片、选卡，和一张卡自己的那一页。
use std::cell::RefCell;
use std::collections::HashMap;

use mio_core::card::{Card, Kind as Sort};
use mio_core::id::Id;
use mio_core::language as say;
use mio_core::subscription::Subscription;
use mio_core::{T, brands, money};

use super::form::{entry, groups, plus, shown};
use super::pages::{page, saved};
use super::paws;
use crate::App;
use crate::art::cat::{Crop, Pose};
use crate::art::svg::{self, Step};
use crate::model::acts::KNOWN_CARDS;
use crate::model::brand;
use crate::model::nav::{Page, Slot, Where};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

const JCB: &str = "M13.05 9.8643c.9723.0736 1.7257.3671 2.3545.6843v-1.31s-1.2577-.3162-2.4408-.368c-4.1256-.1849-5.295 1.4344-5.295 3.1292 0 1.6947 1.1694 3.3145 5.295 3.1296 1.1831-.0536 2.4408-.3694 2.4408-.3694v-1.3086c-.6193.3081-1.3826.6107-2.3545.683-1.6793.1272-2.6898-.6907-2.6898-2.1342 0-1.4448 1.0105-2.2613 2.6898-2.1354m7.685 4.1223c-.0513.0105-.1581.02-.215.02h-1.8005V12.376H20.52c.0568 0 .1636.01.2149.02a.8056.8056 0 01.6325.7951c0 .4162-.2872.721-.6325.796zm-2.0155-4.0374h1.6325c.059 0 .1454.0077.1772.0137.3376.0572.6256.3307.6256.7392 0 .409-.288.6815-.626.7392a1.571 1.571 0 01-.1773.0137h-1.6311V9.9506zm3.4994 1.9856v-.0364c.9133-.1331 1.4149-.726 1.4149-1.4199 0-.8828-.7343-1.3916-1.7293-1.4416-.0772-.0032-.203-.011-.3044-.011h-5.3323v5.9467h5.7548c1.13 0 1.9774-.6043 1.9774-1.5466 0-.8701-.7724-1.4222-1.781-1.4917zm-17.8644.6788c0 .8787-.5906 1.5311-1.6656 1.5311-.917 0-1.8174-.2726-2.6889-.6938V14.76s1.4021.383 3.191.383c2.9714 0 3.8374-1.125 3.8374-2.529V9.0266H4.3541v3.5876Z";
// 万事达：左右两个圆，中间重叠的那一瓣
const LEFT: &str = "M0 8a5 5 0 1 0 10 0a5 5 0 1 0 -10 0Z";
const RIGHT: &str = "M6 8a5 5 0 1 0 10 0a5 5 0 1 0 -10 0Z";
const LENS: &str = "M8 3.417A5 5 0 0 1 8 12.583A5 5 0 0 1 8 3.417Z";
// 银联：斜着的三块，后面的盖住前面的
const JADE: &str = "M3.2 5.5H27.8A3.2 3.2 0 0 1 31 8.7V22.3A3.2 3.2 0 0 1 27.8 25.5H3.2A3.2 3.2 0 0 1 0 22.3V8.7A3.2 3.2 0 0 1 3.2 5.5Z";
const SEA: &str = "M3.2 5.5H23.9L19.5 25.5H3.2A3.2 3.2 0 0 1 0 22.3V8.7A3.2 3.2 0 0 1 3.2 5.5Z";
const RUBY: &str = "M3.2 5.5H13.67L9.27 25.5H3.2A3.2 3.2 0 0 1 0 22.3V8.7A3.2 3.2 0 0 1 3.2 5.5Z";

const WHITE: Color = Color::rgb(0xFF_FFFF);

fn tones(key: &str) -> (Color, Color) {
    let (a, b) = match key {
        "visa" => (0x3B_6BE8, 0x15_247A),
        "mastercard" => (0x4C_4C55, 0x18_181C),
        "unionpay" => (0x14_979B, 0x0B_3C63),
        "amex" => (0x62_AEE6, 0x1A_5BA3),
        "jcb" => (0x3E_8FD6, 0x12_3B78),
        "discover" => (0xF7_A04F, 0xC4_490D),
        "" => (0x9B_A5AD, 0x5D_6770),
        _ => {
            let base = tone(brands::matching(key), key);
            return (base.mix(WHITE, 0.78), base.mix(Color::rgb(0), 0.78));
        }
    };
    (Color::rgb(a), Color::rgb(b))
}

/// 图案真正占了画布的哪一块
fn bounds(d: &'static str) -> Rect {
    thread_local! { static KNOWN: RefCell<HashMap<usize, Rect>> = RefCell::default(); }
    KNOWN.with_borrow_mut(|k| *k.entry(d.as_ptr() as usize).or_insert_with(|| {
        let (mut low, mut high, mut at) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN), (0.0, 0.0));
        let mut see = |p: (f32, f32)| (low, high) = ((low.0.min(p.0), low.1.min(p.1)), (high.0.max(p.0), high.1.max(p.1)));
        for s in svg::parse(d) {
            match s {
                Step::Move(p) | Step::Line(p) => {
                    see(p);
                    at = p;
                }
                Step::Curve(a, b, p) => {
                    for i in 1..=8 {
                        let t = i as f32 / 8.0;
                        let one = |v: [f32; 4]| { let u = 1.0 - t; u * u * u * v[0] + 3.0 * u * u * t * v[1] + 3.0 * u * t * t * v[2] + t * t * t * v[3] };
                        see((one([at.0, a.0, b.0, p.0]), one([at.1, a.1, b.1, p.1])));
                    }
                    at = p;
                }
                Step::Close => {}
            }
        }
        Rect::new(low.0, low.1, high.0 - low.0, high.1 - low.1)
    }))
}

/// 卡上的标志。画不出来的写名字
fn logo(key: &str, h: f32) -> Node {
    let over = |parts: Vec<(&'static str, u32)>, canvas: f32, ratio: f32| {
        let all: Vec<Node> = parts.into_iter().map(|(d, c)| row(icon(d, h * ratio).canvas(canvas, (0.0, 0.0)).filled().color(Color::rgb(c))).center()).collect();
        stack(all).size(h * ratio, h)
    };
    match key {
        "mastercard" => return over(vec![(LEFT, 0xEB_001B), (RIGHT, 0xF7_9E1B), (LENS, 0xFF_5F00)], 16.0, 1.6),
        "unionpay" => {
            let mut n = over(vec![(JADE, 0x0A_8A8F), (SEA, 0x0B_5BA6), (RUBY, 0xE0_252D)], 31.0, 1.55);
            n.kids.push(row(text("银联").font(h * 0.5, 800).leading(h).color(WHITE)).center());
            return n;
        }
        _ => {}
    }
    let path = if key == "jcb" { Some(JCB) } else { brands::get(key).or_else(|| brands::matching(key)).and_then(|b| b.path) };
    let Some(d) = path else { return text(key).font(h * 0.68, 600).color(WHITE) };
    // 字形扁的矮一点，看着才一样大
    let b = bounds(d);
    let k = (h / b.h).min(h * 1.9 / b.w);
    row(icon(d, b.w * k).canvas(b.w, (b.x, b.y - (b.w - b.h) / 2.0)).filled().color(WHITE)).center().size(b.w * k, b.h * k)
}

/// 小小的一张卡，按钮和列表里用
pub fn mark(key: &str, h: f32) -> Node {
    let (from, to) = tones(key);
    let known = KNOWN_CARDS.contains(&key) || brands::matching(key).is_some_and(|b| b.path.is_some());
    let inside = match key {
        "" => row(()).size(h * 1.5, h * 0.2).bg(Color(0x59_000000)),
        "unionpay" => logo(key, h),
        _ if known => logo(key, h * 0.56),
        _ => text(key.chars().next().unwrap().to_string()).font(h * 0.62, 600).color(WHITE),
    };
    row(inside).center().size(h * 1.5, h).radius(h * 0.22).bg(from).slant(to, 0.0).stroked(Color(0x4D_FFFFFF), 0.5)
}

pub const RATIO: f32 = 1.586;

/// 画出来的一张卡，大小按宽度缩放
pub fn face(card: &Card, width: f32) -> Node {
    let k = width / 236.0;
    let small = (13.0 * k).max(12.0);
    let (from, to) = tones(card.brand());
    let ink = |n: Node| n.font(small, 500).color(WHITE);
    let numbered = !card.last4().is_empty() || KNOWN_CARDS.contains(&card.brand()) || card.brand().is_empty();
    let number = numbered.then(|| rolling(&format!("•••• {:•<4}", card.last4()), 17.0 * k, 150.0 * k, 500, WHITE));
    let brand = (!card.brand().is_empty()).then(|| logo(card.brand(), 24.0 * k).key(("logo", card.brand())).enter(Enter::grow(0.7)));
    let body = col((
        row((ink(text(card.group())).grow(), card.kind.map(|s| ink(text(say::kind(s))).color(Color(0xBF_FFFFFF))))).gap(8.0),
        col(()).grow(),
        row((number, space(), brand)).gap(8.0).align(Align::End),
    ));
    let body = body.pad(16.0 * k).bg(from).slant(to, k).stroked(Color(0x40_FFFFFF), 1.0).radius(12.0 * k);
    stack(body).size(width, (width / RATIO).round()).radius(12.0 * k).bg(to).shadow().label(say::spoken(card)).role(Role::Image)
}

/// 小卡片加末四位。标志画得出来的，名字就不写了
pub fn tag(a: &App, c: &Card, ink: Color) -> Node {
    let words = if c.last4().is_empty() || !KNOWN_CARDS.contains(&c.brand()) { say::card(c) } else { c.last4().into() };
    // 名字和尾号都一样的，靠分组区分
    let twin = !c.group().is_empty() && a.db.cards.iter().any(|x| x.id != c.id && say::card(x) == say::card(c));
    row((mark(c.brand(), 16.0), text(words).color(ink), twin.then(|| text(c.group()).color(ink.alpha(0.7))))).gap(5.0).label(say::spoken(c))
}

/// 能点的小卡片。fresh 是还没存过的，带个加号
pub fn chip(a: &App, c: &Card, on: bool, fresh: bool) -> Node {
    let p = palette();
    let n = row((tag(a, c, if on { p.link() } else { p.fg }), fresh.then(|| glyph(Glyph::Plus, 11.0).color(p.fg2)))).gap(5.0).h(27.0).pad((5.0, 0.0, 9.0, 0.0)).radius(4.0).hover(p.fill).role(Role::Choice(on)).tip(say::spoken(c));
    if on { n.bg(p.accent.alpha(0.17)) } else { n.bg(p.btn).stroke(p.stroke) }
}

/// 表单里选卡：点一下选上，再点取消，右键修改
pub fn picker(a: &App, at: Where, page: Page, value: Option<Id>) -> Node {
    if a.db.cards.is_empty() { return button(Look::Plain, (glyph(Glyph::Plus, 13.0), text(T!("添加银行卡"))), move |a| a.add_card(at)); }
    let chips: Vec<Node> = a.cards().into_iter().map(|c| {
        let (id, on) = (c.id, Some(c.id) == value);
        chip(a, c, on, false).on(move |a| a.edit(at, page, false, |s| s.card = if on { None } else { Some(id) })).alt(move |a| a.push(at, Page::Card(Some(id))))
    }).collect();
    wrap((chips, plus(T!("添加银行卡"), move |a| a.add_card(at)))).gap(5.0).justify(Align::End).grow()
}

/// 一张卡：新建时点“添加”才算，修改是随改随存
pub fn sheet(a: &App, at: Where, id: Option<Id>) -> Option<Node> {
    let c = a.paper(at, id)?;
    let head = if id.is_none() { pill(Look::Primary, T!("添加"), move |a| a.finish_card(at)).enabled(c.is_complete()).main() } else { saved(a) };
    let last = match id {
        None => vec![text(T!("只存这几样，不存完整卡号")).small().pad((14.0, 0.0))],
        Some(card) => {
            let mut all = uses(a, at, c);
            all.push(row((space(), pill(Look::Danger, T!("删除"), move |a| a.ask_delete_card(card, at)))).pad((0.0, 3.0, 0.0, 0.0)).key("foot"));
            all
        }
    };
    Some(page(at, if id.is_none() { T!("添加银行卡") } else { T!("编辑") }, head, (stand(a, c), fields(a, at, id, c), last)))
}

/// 放大的一张卡，猫趴在上沿看着
pub fn stand(a: &App, c: &Card) -> Node {
    const WIDTH: f32 = 236.0;
    let coat = a.settings().coat;
    let show = a.settings().show_cat;
    let top = if show { 68.0 } else { 8.0 };
    let peek = show.then(|| cat(coat, if c.is_complete() { Pose::Joy } else { Pose::Awake }, Crop::Head).w(88.0).at((WIDTH - 88.0) / 2.0, 2.0).label(T!("摸摸猫")).role(Role::Button).enter(Enter { wait: 0.24, ..Enter::from(0.0, 60.0) }).lively().key("cat"));
    let hold = show.then(|| paws(coat, WIDTH / 2.0, top, 88.0 / 104.0));
    let whole = stack((peek, col((blank(0.0, top), face(c, WIDTH))).key("face").z(1), hold)).w(WIDTH).key("stand");
    row(whole).justify(Align::Center).pad((0.0, 0.0, 0.0, 12.0))
}

fn fields(a: &App, at: Where, id: Option<Id>, c: &Card) -> Node {
    let p = palette();
    let page = Page::Card(id);
    let custom = a.nav(at).sheet(page).is_some_and(|x| x.custom);
    let tile = |title: &str, on: bool, mark: Node, known: Option<&'static str>| {
        let n = row(mark).center().pad(3.0).radius(6.0).label(title).tip(title).role(Role::Choice(on)).on(move |a| a.choose_brand(at, id, known));
        if on { n.bg(p.accent.alpha(0.17)).stroked(p.accent, 2.0) } else { n.hover(p.fill2) }
    };
    let mut tiles: Vec<Node> = KNOWN_CARDS.into_iter().map(|k| tile(say::mark(k), c.brand() == k && !custom, mark(k, 20.0), Some(k))).collect();
    tiles.push(tile(T!("其他"), custom, row(glyph(Glyph::More, 16.0).color(if custom { p.accent } else { p.fg2 })).center().size(30.0, 20.0), None));
    let name = custom.then(|| {
        let name = shown(a, at, page, Slot::Name, || if KNOWN_CARDS.contains(&c.brand()) { String::new() } else { c.brand().into() });
        input(entry(at, page, Slot::Name, field(&name, T!("自己写，例如 PayPal"), move |a, v| a.typed_card(at, id, Slot::Name, &v)).label(T!("种类")))).w(190.0).key("name").enter(Enter::from(0.0, -6.0))
    });
    let kinds: Vec<_> = Sort::ALL.into_iter().map(|s| (Some(s), say::kind(s).to_owned(), String::new())).collect();
    let kinds = segments((page, "kind"), &kinds, c.kind, move |a, s| a.edit_card(at, id, false, |c| c.kind = if c.kind == s { None } else { s }));
    let last4 = shown(a, at, page, Slot::Tail, || c.last4().into());
    let last4 = input(entry(at, page, Slot::Tail, field(&last4, "1234", move |a, v| a.typed_card(at, id, Slot::Tail, &v)).right().label(T!("末四位")))).w(74.0);
    card((
        line(T!("种类"), col((row(tiles).gap(3.0), name, kinds)).gap(8.0).align(Align::End).pad((0.0, 5.0))),
        rule(),
        line(T!("末四位"), last4),
        rule(),
        line(T!("分组"), groups(a, at, page)),
    )).key("fields")
}

pub fn title(words: &str, note: &str) -> Node { row((text(words).weight(600).role(Role::Heading), text(note).small())).gap(8.0).pad((12.0, 8.0, 12.0, 0.0)) }

/// 换了新卡，上面这份就是要去商家那边改的清单
fn uses(a: &App, at: Where, c: &Card) -> Vec<Node> {
    let id = c.id;
    let subs = a.subs_on(id);
    let free: Vec<_> = a.active().into_iter().filter(|s| s.card.is_none()).collect();
    let ahead = if subs.is_empty() { T!("还没有").into() } else { say::ahead(&subs.iter().map(|s| (*s).clone()).collect::<Vec<_>>(), a.today) };
    let mut all = vec![title(T!("用它付的"), &ahead).key("uses")];
    if !subs.is_empty() { all.push(card(subs.into_iter().map(|s| user(a, at, s)).collect::<Vec<_>>()).pad(5.0).glide().key("users")); }
    if !free.is_empty() {
        all.push(title(T!("还没选卡的"), T!("点一下，记成用这张付")).key("free"));
        let chips: Vec<Node> = free.into_iter().map(|s| {
            let sub = s.id;
            button(Look::Plain, (brand_icon(brand(s), &s.name, 18.0, false), text(&s.name), glyph(Glyph::Plus, 12.0)), move |a| a.pay_with(sub, id, at)).key(sub).enter(Enter::grow(0.8)).leave(Enter::grow(0.8))
        }).collect();
        all.push(wrap(chips).gap(6.0).pad((10.0, 0.0)).key("others"));
    }
    all
}

fn user(a: &App, at: Where, s: &Subscription) -> Node {
    let p = palette();
    let id = s.id;
    let words = col((text(&s.name).weight(600), text(say::line(s, a.today)).small())).gap(1.0).grow();
    row((brand_icon(brand(s), &s.name, 30.0, false), words, text(money::text(s.amount, &s.currency)), glyph(Glyph::Next, 13.0).color(p.fg3))).gap(11.0).pad((8.0, 5.0)).radius(5.0).hover(p.fill).key(id).on(move |a| a.push(at, Page::Edit(id)))
}
