//! 从截图添加：添加页最上面的那一条、正在看的样子、一张图里认出好几个、拖着图进来。
use mio_core::bills::{Bill, Offer};
use mio_core::card::Card;
use mio_core::day::Day;
use mio_core::language as say;
use mio_core::subscription::Subscription;
use mio_core::{T, brands, money};

use super::cards;
use super::pages::page;
use crate::App;
use crate::art::cat::{Crop, Pose};
use crate::model::Order;
use crate::model::nav::{Draft, Page, Where};
use crate::model::scan::Miss;
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

/// 添加页最上面的一条。剪贴板里有图就请人点一下，没有就给一个“截图”
pub fn entry(a: &App, at: Where) -> Node {
    let p = palette();
    if a.scan.reading == Some(at) { return reading(a); }
    let strip = |name: &'static str, inside: Node| card(inside.gap(11.0).min_h(58.0).pad(9.0)).key(("strip", name)).enter(Enter::grow(0.985));
    let tile = |g: Glyph, back: Color, ink: Color| row(glyph(g, 18.0).color(ink)).center().size(38.0, 38.0).radius(6.0).bg(back);
    let words = |title: &str, note: &str| col((text(title).weight(600).lines(0), text(note).small().leading(17.0).lines(0))).gap(1.0).grow();
    let again = || pill(Look::Plain, T!("重新截一张"), move |a| a.snip(at));
    if let Some(m) = a.scan.miss {
        let (title, note) = match m {
            Miss::Nothing => (T!("没看出订阅信息"), T!("截图里要有名称、金额或扣款日")),
            Miss::Failed => (T!("这张图没看成"), T!("再试一次，或者换一张")),
            Miss::Blind => (T!("这台电脑没装文字识别"), T!("到系统的“语言和区域”里，给中文加上“光学字符识别”")),
        };
        let next = if m == Miss::Blind { pill(Look::Plain, T!("去打开"), |a| a.orders.push(Order::Visit("ms-settings:regionlanguage".into()))) } else { again() };
        return strip("miss", row((tile(Glyph::Ask, p.due.alpha(0.2), p.due.mix(p.fg, 0.62)), words(title, note), next)));
    }
    if a.scan.clip {
        let n = strip("clip", row((tile(Glyph::Image, p.accent, p.on), words(T!("认一下刚复制的图"), T!("点了才读，只在这台电脑上认")), again())));
        return n.bg(p.accent.alpha(0.13)).stroke(p.accent.alpha(0.42)).hover(p.accent.alpha(0.09)).label(T!("认一下刚复制的图")).on(move |a| a.paste_picture(at));
    }
    let key = a.shortcut(crate::model::Shortcut::Snip).map(|k| k.to_string());
    let snip = button(Look::Plain, (glyph(Glyph::Snip, 17.0), text(T!("截图")).weight(600)), move |a| a.snip(at)).gap(8.0).h(38.0).pad((12.0, 0.0, 15.0, 0.0));
    strip("snip", row((if let Some(k) = key { snip.tip(k) } else { snip }, text(T!("截好的图也可以按 Ctrl+V 粘贴，或直接拖进来")).small().leading(17.0).lines(0).grow())))
}

/// 猫盯着看，一道光从左扫到右
fn reading(a: &App) -> Node {
    let p = palette();
    let s = a.settings();
    let puss = s.show_cat.then(|| cat(s.coat, Pose::Read, Crop::Head).w(60.0).key("cat"));
    let words = col((text(T!("正在看账单…")).weight(600), text(T!("只在这台电脑上看，不上传")).small().lines(0))).gap(1.0).grow();
    let inside = row((puss, words, tiny(Glyph::Close, T!("停下"), App::stop_scan))).gap(12.0).min_h(58.0).pad((12.0, 4.0, 8.0, 4.0));
    let light = beam(p.accent.alpha(0.17), 130.0, 700.0).at(0.0, 0.0).h(76.0).key("light");
    stack((light, inside)).bg(p.card).stroke(p.stroke).radius(8.0).clip().key("reading").enter(Enter::grow(0.97)).lively()
}

/// 拖着图停在上面：整个面板都接得住
pub fn drop_zone(a: &App, at: Where) -> Option<Node> {
    if a.scan.over != Some(at) { return None; }
    let p = palette();
    let s = a.settings();
    let puss = s.show_cat.then(|| cat(s.coat, Pose::Joy, Crop::Whole).w(116.0).key("cat"));
    let words = col((puss, blank(1.0, 10.0), text(T!("放在这里")).font(17.0, 600).leading(24.0), text(T!("只在这台电脑上认，不上传")).small())).gap(3.0).align(Align::Center);
    let inside = stack(words).center().grow().radius(6.0).bg(p.accent.alpha(0.08)).stroked(p.accent.alpha(0.7), 2.0).dashed();
    Some(stack(inside).pad(10.0).at(0.0, 0.0).grow().bg(p.win).solid().z(9).key("drop").enter(Enter::FADE).label(T!("放在这里")))
}

/// 一张截图里有好几个订阅：点哪个加哪个
pub fn found(a: &App, at: Where) -> Node {
    let p = palette();
    let all = &a.nav(at).found;
    let one = |(i, f): (usize, &crate::model::nav::Found)| {
        let b = &f.bill;
        let name = if b.name.is_empty() { T!("没认出名称") } else { &b.name };
        let facts: Vec<String> = b.day.map(|d| say::date(d, a.today)).into_iter().chain(b.cycle.map(say::every)).collect();
        let note = if facts.is_empty() { T!("自己填写金额和日期").to_owned() } else { facts.join(T!("，")) };
        let end = if f.added {
            row((glyph(Glyph::Check, 14.0).line(2.0).color(p.ok), text(T!("已添加")).font(12.0, 400).color(p.ok))).gap(4.0)
        } else {
            row((b.amount.map(|v| text(price(v, b.currency)).weight(600)), glyph(Glyph::Next, 13.0).color(p.fg3))).gap(8.0)
        };
        let bill = b.clone();
        let n = row((brand_icon(b.brand.and_then(brands::get), &b.name, 34.0, false), col((text(name).weight(600), text(note).small())).gap(1.0).grow(), end));
        n.gap(11.0).pad((9.0, 8.0)).radius(6.0).hover(p.fill2).key(("found", i)).enabled(!f.added).on(move |a| a.fill_from(&bill, Some(i), at))
    };
    let rows: Vec<Node> = all.iter().enumerate().map(one).collect();
    page(at, &T!("找到 %d 个订阅", all.len()), (), (card(col(rows).glide()).pad(5.0), text(T!("点一个，看一眼再添加")).small().pad((14.0, 0.0))))
}

/// 新建页最上面：照截图填好了没有，还差什么
pub fn told(a: &App, d: &Draft) -> Option<Node> {
    d.bill.as_ref()?;
    let p = palette();
    let missing = a.missing(d);
    let (g, back, ink, words) = if missing.is_empty() {
        (Glyph::Check, p.accent.alpha(0.13), p.accent.mix(p.fg, 0.78), T!("按截图填好了，看一眼没错就添加").to_owned())
    } else {
        (Glyph::Snip, p.due.alpha(0.15), p.due.mix(p.fg, 0.48), T!("按截图填的，还差%@", &missing.join(T!("、"))))
    };
    Some(row((glyph(g, 16.0).line(1.8).color(ink), text(words).weight(600).leading(18.0).lines(0).color(ink).grow())).gap(8.0).pad((12.0, 9.0)).radius(8.0).bg(back).key("told"))
}

/// 照截图填上的一格：刚填好时一格接一格亮一下，再留一个小点，改过就没了
/// left、top 是小点的位置
pub fn marked(a: &App, i: usize, own: bool, (left, top): (f32, f32), n: Node) -> Node {
    let p = palette();
    let glow = (own && a.scan.lit).then(|| row(()).at(0.0, 0.0).grow().radius(6.0).bg(p.accent.alpha(0.2)).key("glow").enter(Enter { wait: 0.26 + 0.12 * i as f32, ..Enter::FADE }));
    // 底板的角比它还大，单独成层会缺角，所以画在外面这一层里
    let dot = own.then(|| row(row(()).size(4.0, 4.0).radius(2.0).bg(p.accent)).at(left, top).key("dot").enter(Enter::FADE));
    // 点没了，外面这一层也留着：少了它就成了另一格，正打着的字会断
    stack((glow, n, dot))
}
/// 这几格是不是还和截图上的一样：名称、金额、周期、日期、卡
pub fn same(a: &App, d: &Draft) -> [bool; 5] {
    let Some(b) = &d.bill else { return [false; 5] };
    let s = &d.sub;
    [!b.name.is_empty() && b.name == s.name, b.amount == Some(s.amount), d.cycled && b.cycle == Some(s.cycle), d.dated && b.day == Some(s.anchor), s.card.is_some() && b.cards.iter().any(|c| a.db.card_like(c).map(|c| c.id) == s.card)]
}

/// 不知道是哪种货币的，只写数
fn price(v: money::Amount, code: Option<&str>) -> String { code.map_or_else(|| v.plain(), |c| money::text(v, c)) }

/// 拿不准的，把页面上写的几个摆出来点
fn choose(name: &'static str, title: &str, chips: Vec<Node>) -> Node { col((text(title).small().lines(0), wrap(chips).gap(6.0).justify(Align::End))).gap(7.0).pad((14.0, 0.0, 12.0, 9.0)).key(name) }

pub fn amounts(at: Where, b: &Bill, s: &Subscription) -> Option<Node> {
    if b.amounts.is_empty() { return None; }
    let one = |o: &Offer| {
        let o = *o;
        let every = o.cycle.map_or(String::new(), |c| format!(" {}", say::every(c)));
        chip(price(o.amount, o.currency) + &every, s.amount == o.amount && o.currency.is_none_or(|c| c == s.currency), move |a| a.take_offer(at, o))
    };
    Some(choose("amounts", if b.amounts.len() > 1 { T!("页面上有几个金额，是哪个？") } else { T!("是这个吗？") }, b.amounts.iter().map(one).collect()))
}
pub fn days(a: &App, at: Where, b: &Bill, now: Option<Day>) -> Option<Node> {
    if b.days.is_empty() { return None; }
    let chips = b.days.iter().map(|d| { let d = *d; chip(say::date(d, a.today), now == Some(d), move |a| a.set_date(at, Page::New, d)) }).collect();
    Some(choose("days", if b.days.len() > 1 { T!("页面上分不清是哪天，点一个") } else { T!("是这天吗？") }, chips))
}
pub fn cards(a: &App, at: Where, b: &Bill, s: &Subscription) -> Option<Node> {
    let all = a.cards_seen(b);
    if all.is_empty() { return None; }
    let several = all.len() > 1;
    let one = |(c, old): (&Card, Option<&Card>)| {
        let (on, c) = (old.is_some_and(|o| s.card == Some(o.id)), old.unwrap_or(c).clone());
        cards::chip(a, &c, on, old.is_none()).on(move |a| a.choose_seen(at, &c))
    };
    Some(choose("cards", if several { T!("页面上有几张卡，是哪张？") } else { T!("页面上写着这张，点一下存起来") }, all.into_iter().map(one).collect()))
}
