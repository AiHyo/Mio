//! 面板首页：大数字和猫、快扣款的、接下来的。切换和按钮在最下面一排。
use mio_core::database::NoteStyle;
use mio_core::day::Day;
use mio_core::id::Id;
use mio_core::language as say;
use mio_core::reminders::{Later, upcoming_total};
use mio_core::subscription::{Status, Subscription};
use mio_core::{T, money};

use super::{WIDTH, drop, foot, mail, pick};
use crate::App;
use crate::art::cat::{Crop, Pose};
use crate::model::mail::Tab;
use crate::model::nav::{Page, Where, key};
use crate::model::update::Stage;
use crate::model::{Order, Pane, Paw, brand};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

const AT: Where = Where::Panel;

pub fn view(a: &App) -> Node {
    let subs = a.tab == Tab::Subs;
    let unread = a.mail.unread().len();
    let badge = if a.mail.is_stuck() { "!".into() } else if unread == 0 { String::new() } else if unread > 99 { "99+".into() } else { unread.to_string() };
    let bar = row((
        segments("tab", &[(Tab::Subs, T!("订阅").to_owned(), String::new()), (Tab::Mail, T!("邮件").to_owned(), badge)], a.tab, App::turn_to),
        space(),
        subs.then(|| square(Glyph::Plus, T!("添加订阅"), true, |a| a.add(AT)).key("plus").enter(Enter::grow(0.8)).leave(Enter::grow(0.8))),
        square(Glyph::Tune, T!("设置"), false, move |a| a.orders.push(Order::Manage((!subs).then_some(Pane::Mail)))),
    ));
    let side = if subs { -46.0 } else { 46.0 };
    let list = if subs { list(a) } else { mail::list(a) }.key(("tab", a.tab)).enter(Enter::from(side, 0.0)).leave(Enter::from(side, 0.0));
    let body = col((hero(a), list)).pad((12.0, 4.0, 12.0, 8.0));
    col((scroll(body).key("scroll").grow(), foot(bar)))
}

fn hero(a: &App) -> Node {
    let p = palette();
    let count = a.active().len();
    let show = a.settings().show_cat;
    let room = WIDTH - 24.0 - 10.0 - if show { 112.0 } else { 10.0 };
    let (top, big, small) = if a.tab == Tab::Mail {
        let (top, big, small) = mail::summary(a);
        (top, big, text(small).small())
    } else if count == 0 {
        (T!("订阅"), T!("还没有").to_owned(), text(T!("记下第一个，扣款前会提醒你")).small())
    } else {
        let sums = upcoming_total(a.subs(), a.today, 30);
        let first = sums.first().map_or_else(|| money::text(money::Amount::ZERO, &a.usual_currency()), |(c, v)| money::text(*v, c));
        let rest = if sums.len() < 2 { text(T!("共 %d 个订阅", count)).small() } else {
            let rest = sums[1..].iter().map(|(c, v)| money::text(*v, c)).collect::<Vec<_>>().join(T!("、"));
            row((text(T!("另有")).small(), text(rest).font(13.0, 600).grow())).gap(4.0)
        };
        (T!("未来 30 天"), first, rest)
    };
    let words = col((text(top).color(p.fg2), rolling(&big, 30.0, room, 650, p.fg).h(36.0), small)).gap(1.0).w(room + 10.0).pad((10.0, 9.0, 0.0, 0.0)).at(0.0, 0.0);
    let puss = show.then(|| cat(a.settings().coat, pose(a), Crop::Whole).w(104.0).at(-0.0, 12.0).label(T!("摸摸猫")).role(Role::Button).key("cat"));
    stack((words, puss)).h(94.0).key("hero").tag("hero").z(2)
}

fn pose(a: &App) -> Pose { if a.joyful { Pose::Joy } else if a.tab == Tab::Mail { mail::pose(a) } else if !a.subs().is_empty() && a.due_count() == 0 { Pose::Sleep } else { Pose::Awake } }

fn list(a: &App) -> Node {
    let p = palette();
    if a.subs().is_empty() {
        let add = button(Look::Primary, (glyph(Glyph::Plus, 14.0), text(T!("添加订阅"))), |a| a.add(AT)).h(32.0);
        return col(card(add).pad(12.0).key("start"));
    }
    let (due, rest): (Vec<_>, Vec<_>) = a.active().into_iter().partition(|s| a.is_due(s));
    let (near, far): (Vec<_>, Vec<_>) = rest.into_iter().partition(|s| s.coming(a.today).day - a.today < 30);
    let ended = a.ended().len();
    let more = if ended == 0 { T!("管理全部订阅").to_owned() } else { T!("管理全部，含已退订 %d 个", ended) };
    let more = row((text(&more), glyph(Glyph::Next, 13.0))).center().gap(4.0).h(36.0).radius(4.0).bg(p.btn).stroke(p.stroke).hover(p.fill);
    col((
        due.into_iter().map(|s| due_card(a, s)).collect::<Vec<_>>(),
        newer(a),
        setup(a),
        listing(a, T!("接下来"), &near),
        listing(a, T!("30 天以后"), &far),
        more.key("more").on(|a| a.orders.push(Order::Manage(Some(Pane::Subs)))),
    ))
    .gap(6.0)
}

/// 猫盖的章
pub fn paw(size: f32, of: Paw) -> Node {
    let p = palette();
    glyph(Glyph::Paw, size).color(if of == Paw::Paid { p.ok } else { p.due }).tilt(-14.0).enter(Enter::grow(2.1)).lively().key("stamp")
}

/// 快扣款的一条：只占一行，要做的合成一个按钮
fn due_card(a: &App, s: &Subscription) -> Node {
    let p = palette();
    let (id, charge) = (s.id, s.next(a.today));
    let stamp = a.stamp.filter(|x| x.0 == id).map(|x| x.1);
    let soon = say::relative(charge.day - a.today);
    let hot = if charge.trial_end { T!("%@试用到期", &soon) } else { T!("%@扣款", &soon) };
    let every = if charge.trial_end { T!("到期后%@", &say::every(s.cycle)) } else { say::every(s.cycle) };
    let price = money::text(s.amount, &s.currency);
    let again = s.snooze.as_ref().filter(|z| z.due == charge.day && z.until > a.now()).map(|z| T!("%@ %@ 再提醒", &say::relative(Day::of(z.until, &*a.zone) - a.today), &say::clock(z.until, &*a.zone)));
    let card = a.card(s.card).map(say::spoken);
    let label = [Some(s.name.clone()), Some(hot.clone()), Some(price.clone()), Some(every.clone()), card, again.clone()].into_iter().flatten().collect::<Vec<_>>().join(T!("，"));
    let facts = row((text(&hot).weight(600).color(p.hot()), text(&price).weight(600), text(again.unwrap_or(every)).small())).gap(6.0);

    let options = if s.snooze.as_ref().is_some_and(|z| z.due == charge.day && z.until > a.now()) { vec![] } else { a.plan().later(charge, a.now()) };
    let paid = !charge.trial_end;
    let seen = row((glyph(Glyph::Check, 14.0), text(T!("知道了")))).gap(6.0).h(30.0).pad((10.0, 0.0)).radius(4.0).hover(p.fill).role(Role::Button).label(T!("知道了")).on(move |a| a.press(id, Paw::Seen, AT));
    let more = (paid || !options.is_empty()).then(|| {
        let face = row(glyph(Glyph::Down, 13.0)).center().size(28.0, 30.0).radius(4.0).hover(p.fill).role(Role::Button).label(T!("更多操作")).tip(if paid { T!("已付、稍后提醒") } else { T!("稍后提醒") });
        let face = drop(a, AT, key(("later", id)), face, Align::End, || menu((
            paid.then(|| pick(AT, T!("已付"), None, move |a| a.press(id, Paw::Paid, AT)).tip(T!("自己付过了，这期不再提醒"))),
            (paid && !options.is_empty()).then(rule),
            options.iter().map(|(kind, at)| {
                let (at, clock) = (*at, say::clock(*at, &*a.zone));
                pick(AT, if *kind == Later::TwoHours { T!("2 小时后（%@）", &clock) } else { T!("明天 %@", &clock) }, None, move |a| a.snooze(id, None, at, Some(AT)))
            }).collect::<Vec<_>>(),
        )));
        (row(()).size(1.0, 30.0).bg(p.stroke), face)
    });
    let split = row((seen, more)).radius(4.0).bg(p.btn).stroke(p.stroke).opacity(if stamp.is_some() { 0.0 } else { 1.0 }).key("acts");
    let body = row((brand_icon(brand(s), &s.name, 36.0, false), col((text(&s.name).weight(600), facts)).gap(1.0).grow(), split)).gap(11.0).pad((10.0, 9.0));
    stack((body, stamp.map(|x| row((space(), paw(52.0, x))).pad((0.0, 0.0, 26.0, 0.0)))))
        .bg(p.due_card()).stroke(p.due_edge()).radius(8.0).key(id).tag(id).enter(Enter { scale: 0.97, ..Enter::from(0.0, -10.0) }).leave(Enter::grow(0.95))
        .label(label).over(over_of(id)).on(move |a| a.push(AT, Page::Edit(id)))
}

pub fn over_of(id: Id) -> impl Fn(&mut App, bool) { move |a, on| if on { a.over = Some(id); } else if a.over == Some(id) { a.over = None; } }

fn listing(a: &App, title: &'static str, items: &[&Subscription]) -> Option<Node> {
    let head = || text(title).small().weight(600).role(Role::Heading).pad((9.0, 6.0, 9.0, 4.0));
    (!items.is_empty()).then(|| card((head(), items.iter().map(|s| sub_row(a, s)).collect::<Vec<_>>())).pad(5.0).glide().key(title).enter(Enter::from(0.0, -10.0)))
}

fn sub_row(a: &App, s: &Subscription) -> Node {
    let p = palette();
    let id = s.id;
    let stamped = a.stamp.filter(|x| x.0 == id).map(|x| paw(34.0, x.1));
    let payable = stamped.is_none() && a.over == Some(id) && s.payable(a.today, None).is_some();
    let paid = matches!(s.status(a.today), Status::Paid(..)).then(|| glyph(Glyph::Check, 11.0).line(2.2).color(p.ok));
    row((
        brand_icon(brand(s), &s.name, 34.0, false),
        col((text(&s.name).weight(600), row((paid, text(say::line(s, a.today)).small())).gap(4.0))).gap(1.0).grow(),
        payable.then(|| pill(Look::Plain, T!("已付"), move |a| a.press(id, Paw::Paid, AT)).tip(T!("自己付过了，这期不再提醒")).key("paid").enter(Enter::grow(0.8)).leave(Enter::grow(0.8))),
        stamped,
        text(money::text(s.amount, &s.currency)),
        glyph(Glyph::Next, 13.0).color(p.fg3),
    ))
    .gap(11.0).pad((9.0, 6.0, 8.0, 6.0)).radius(5.0).hover(p.fill).key(id).tag(id).enter(Enter::from(0.0, -10.0)).over(over_of(id)).on(move |a| a.push(AT, Page::Edit(id)))
}

/// 有新版了。点了叉，这一版就不再提，设置里还能更新
fn newer(a: &App) -> Option<Node> {
    let p = palette();
    let new = a.update.found.as_deref().filter(|_| a.update.is_wanted())?;
    let mark = row(glyph(Glyph::Load, 18.0).color(p.fg2)).center().size(34.0, 34.0).radius(6.0).bg(p.fill);
    let shut = (a.update.stage == Stage::Idle).then(|| tiny(Glyph::Close, T!("这一版不再提示"), App::hush_update));
    let words = col((text(T!("Mio 有新版 %@", new)).weight(600), text(T!("装好后自己重新打开")).small().lines(0))).gap(1.0).grow();
    Some(card(row((mark, words, update_button(a, AT, Look::Plain), shut)).gap(11.0).pad((9.0, 6.0, 3.0, 6.0))).pad(5.0).key("newer").enter(Enter::from(0.0, -10.0)).leave(Enter::from(0.0, -10.0)))
}

/// 没新版时是“检查更新”，有新版时是“更新”，装的时候写着百分之几
pub fn update_button(a: &App, at: Where, look: Look) -> Node {
    let new = a.update.found.is_some();
    let words = match a.update.stage {
        Stage::Idle => if new { T!("更新") } else { T!("检查更新") }.to_owned(),
        Stage::Checking => T!("正在检查…").to_owned(),
        Stage::Working(n) => T!("正在更新 %d%%", i64::from(n)),
    };
    pill(look, words, move |a| if a.update.found.is_some() { a.install_update(at) } else { a.check_update(Some(at)) }).enabled(a.update.stage == Stage::Idle).key("update")
}

/// 让提醒靠得住的两件事，都弄好了、或者点了叉，就不再出现
fn setup(a: &App) -> Option<Node> {
    let p = palette();
    // 选了系统通知，系统却不让弹
    let shut = a.notes == Some(false) && a.settings().note_style == NoteStyle::System;
    if a.settings().setup_seen || !shut && a.pinned != Some(false) && a.login != Some(false) { return None; }
    let one = |g: Glyph, title: &'static str, note: &'static str, act: fn(&mut App)| {
        let mark = row(glyph(g, 18.0).color(p.fg2)).center().size(34.0, 34.0).radius(6.0).bg(p.fill);
        row((mark, col((text(title).weight(600), text(note).small().lines(0))).gap(1.0).grow(), pill(Look::Plain, T!("去打开"), act).label(format!("{} {title}", T!("去打开"))))).gap(11.0).pad((9.0, 6.0, 8.0, 6.0)).key(title)
    };
    let head = row((text(T!("让提醒更可靠")).small().weight(600).role(Role::Heading), space(), tiny(Glyph::Close, T!("不再提示"), |a| a.set(|s| s.setup_seen = true)))).pad((9.0, 3.0, 3.0, 1.0));
    let bell = shut.then(|| one(Glyph::Bell, T!("允许系统通知"), T!("没打开，现在由猫来送"), |a| a.orders.push(Order::Visit("ms-settings:notifications".into()))));
    let pin = (a.pinned == Some(false)).then(|| one(Glyph::Paw, T!("让小猫一直露着"), T!("现在收在任务栏的小箭头里"), |a| a.orders.push(Order::Pin)));
    let login = (a.login == Some(false)).then(|| one(Glyph::Toggle, T!("开机时打开 Mio"), T!("重启电脑后不用自己开"), |a| a.orders.push(Order::Login(true))));
    Some(card((head, bell, pin, login)).pad(5.0).key("setup").enter(Enter::from(0.0, -10.0)))
}
