//! 新建和编辑共用的一套表单。
use mio_core::day::{Day, minute};
use mio_core::language as say;
use mio_core::subscription::{Cycle, Subscription, Unit};
use mio_core::{T, currencies, money};

use super::{cards, drop, pick, scan};
use crate::App;
use crate::model::brand;
use crate::model::nav::{Page, Slot, Where, key};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

/// 照截图填的，每一行前面那个小点在哪
const DOT: (f32, f32) = (5.0, 22.0);

pub fn view(a: &App, at: Where, page: Page, s: &Subscription) -> Vec<Node> {
    let new = page == Page::New;
    let draft = a.nav(at).draft.as_ref().filter(|_| new);
    let (dated, cycled, priced) = draft.map_or((true, true, true), |d| (d.dated, d.cycled, d.priced));
    let bill = draft.and_then(|d| d.bill.as_ref());
    // 照截图填的几格
    let [name, price, pace, date_read, paid_by] = draft.map_or([false; 5], |d| scan::same(a, d));
    let next = s.coming(a.today);
    let mut all = vec![scan::marked(a, 0, name, (64.0, 22.0), title(a, at, page, s, (dated, cycled && priced), bill.is_some()))];
    if !new { all.extend(paid(a, s)); }

    // 金额和日期
    let amount = shown(a, at, page, Slot::Amount, || if priced { money::plain_text(s.amount, &s.currency) } else if s.amount.is_positive() { s.amount.plain() } else { String::new() });
    let wrong = money::parse(&amount).is_none() && !(new && amount.is_empty());
    let number = |slot: Slot, name: &str, value: &str, hint: &str, wide: f32, wrong: bool| input(entry(at, page, slot, field(value, hint, move |a, v| a.typed(at, page, slot, &v)).right().label(name))).w(wide).wrong(wrong);
    let custom = a.nav(at).sheet(page).is_some_and(|x| x.custom);
    let steps = [T!("月"), T!("季"), T!("半年"), T!("年"), T!("其他")];
    let steps: Vec<_> = steps.iter().enumerate().map(|(i, t)| (i, (*t).to_owned(), String::new())).collect();
    let step = if custom { 4 } else if !cycled { steps.len() } else { Cycle::PRESETS.iter().position(|c| *c == s.cycle).unwrap_or(4) };
    let often = segments((page, "cycle"), &steps, step, move |a, i| {
        if let Some(x) = a.nav_mut(at).sheet_mut(page) {
            x.custom = i == 4;
            x.clear(Slot::Count);
        }
        if i < 4 { a.set_cycle(at, page, Cycle::PRESETS[i], false); } else if page == Page::New && let Some(d) = &mut a.nav_mut(at).draft { d.cycled = true; }
    });
    let every = custom.then(|| {
        let count = shown(a, at, page, Slot::Count, || s.cycle.count.to_string());
        let bad = !count.trim().parse::<i64>().is_ok_and(|n| (1..=99).contains(&n));
        let n = s.cycle.count;
        let units = [(Unit::Week, T!("周")), (Unit::Month, T!("个月")), (Unit::Year, T!("年"))].map(|(u, t)| (u, t.to_owned(), String::new()));
        col((rule(), line(T!("每隔"), (number(Slot::Count, T!("间隔"), &count, "1", 58.0, bad), segments((page, "unit"), &units, s.cycle.unit, move |a, u| a.set_cycle(at, page, Cycle::new(n, u), false)))))).key("every").enter(Enter::from(0.0, -8.0))
    });
    let date = key((page, "date"));
    let day = text(if dated { say::date_with_weekday(next.day, a.today) } else { T!("选择日期").into() });
    let day = drop(a, at, date, button(Look::Plain, day, |_| {}), Align::End, || calendar(a, at, page, dated.then_some(next.day))).on(move |a| {
        let nav = a.nav_mut(at);
        nav.menu = (nav.menu != Some(date)).then_some(date);
        if let Some(x) = nav.sheet_mut(page) { x.month = None; }
    });
    // 截图上没写哪天的，提醒去选
    let day = if bill.is_some() && !dated { day.stroked(palette().due.alpha(0.6), 2.0) } else { day };
    all.push(card((
        scan::marked(a, 1, price, DOT, line(T!("金额"), (currency(a, at, page, priced.then_some(&*s.currency)), number(Slot::Amount, T!("金额"), &amount, "0.00", 100.0, wrong)))),
        bill.and_then(|b| scan::amounts(at, b, s)),
        rule(),
        scan::marked(a, 2, pace, DOT, line(T!("多久扣一次"), often)),
        every,
        rule(),
        scan::marked(a, 3, date_read, DOT, line(if s.trial { T!("试用到期日") } else { T!("下次扣款日") }, day)),
        bill.and_then(|b| scan::days(a, at, b, dated.then_some(next.day))),
        rule(),
        line(T!("正在试用"), switch((page, "trial"), s.trial, { let on = s.trial; move |a| a.set_trial(at, page, !on) }).label(T!("正在试用"))),
    )).key("money"));

    // 提前几天提醒
    let days: Vec<Node> = [14, 7, 3, 1].into_iter().filter(|d| s.allows(*d)).map(|d| chip(T!("%d 天", d), s.leads.contains(&d), move |a| a.toggle_lead(at, page, d)).role(Role::Toggle(s.leads.contains(&d)))).collect();
    all.push(card((line(T!("提前提醒"), wrap(days).gap(5.0).justify(Align::End).grow()), text(hint(a, s, next.day, dated)).small().lines(0).pad((14.0, 0.0, 14.0, 12.0)))).key("leads"));

    // 用哪张卡付、归在哪一组
    all.push(card((scan::marked(a, 4, paid_by, DOT, line(T!("付款卡"), cards::picker(a, at, page, s.card))), bill.and_then(|b| scan::cards(a, at, b, s)), rule(), line(T!("分组"), groups(a, at, page)))).key("more"));
    all
}

/// 正在打的字；没在打，就是存着的
pub fn shown(a: &App, at: Where, page: Page, slot: Slot, saved: impl FnOnce() -> String) -> String { a.nav(at).sheet(page).and_then(|x| x.typed(slot)).map_or_else(saved, Into::into) }

/// 一格输入框：离开时收尾，新建时按回车就添加
pub fn entry(at: Where, page: Page, slot: Slot, f: Node) -> Node {
    let f = f.tag((page, slot)).on_done(move |a| a.left(at, page, slot));
    match page {
        Page::New => f.on_enter(move |a| a.finish(at)),
        Page::Card(None) => f.on_enter(move |a| a.finish_card(at)),
        _ => f,
    }
}

/// 最上面：大图标、名字、一句话总结
fn title(a: &App, at: Where, page: Page, s: &Subscription, (dated, sure): (bool, bool), read: bool) -> Node {
    let p = palette();
    let name = shown(a, at, page, Slot::Name, || s.name.clone());
    let next = s.coming(a.today);
    let soon = say::relative(next.day - a.today);
    let what = if next.trial_end { T!("%@试用到期", &soon) } else { T!("%@扣款", &soon) };
    let year = money::text(s.per_year(), &s.currency);
    let sum = if !s.amount.is_positive() || !sure { if page == Page::New && (!read || !dated) { T!("填好金额和日期就能添加").into() } else { what } } else if dated { T!("%@，一年约 %@", &what, &year) } else { T!("一年约 %@", &year) };
    let edit = field(&name, T!("名称"), move |a, v| a.typed(at, page, Slot::Name, &v)).font(20.0, 650).display().role(Role::Edit).leading(27.0);
    let edit = row(entry(at, page, Slot::Name, edit).label(T!("名称")).grow()).h(31.0).pad((7.0, 0.0)).radius(4.0).lit(Lit::Bare).hover(p.fill);
    row((brand_icon(brand(s), if name.is_empty() { &s.name } else { &name }, 58.0, false), col((edit, text(sum).small().pad((7.0, 0.0, 0.0, 0.0)))).gap(3.0).grow())).gap(7.0).pad((4.0, 2.0, 4.0, 5.0)).key("title")
}

/// 这一期是不是已经自己付过了
fn paid(a: &App, s: &Subscription) -> Vec<Node> {
    let p = palette();
    let id = s.id;
    let strip = |name: &'static str, inside: Node| card(inside.gap(7.0).min_h(48.0).pad((14.0, 7.0, 12.0, 7.0))).key(name);
    let done = s.settled(a.today).map(|c| strip("settled", row((glyph(Glyph::Check, 14.0).line(2.0).color(p.ok), text(T!("%@这期已付", &say::date(c.day, a.today))), space(), pill(Look::Plain, T!("撤销"), move |a| a.unpay(id))))));
    let ask = s.payable(a.today, None).map(|c| strip("payable", row((text(T!("%@这期付过了？", &say::date(c.day, a.today))), space(), button(Look::Plain, (glyph(Glyph::Check, 13.0), text(T!("已付"))), move |a| a.pay(id, Some(c.day), None))))));
    done.into_iter().chain(ask).collect()
}

fn hint(a: &App, s: &Subscription, next: Day, dated: bool) -> String {
    if !dated { return T!("选好日期后，这里会显示哪天提醒你").into(); }
    if s.handled == Some(next) { return T!("这一期不再提醒，下一期照常").into(); }
    if s.leads.is_empty() { return T!("不会提醒，只在列表里显示").into(); }
    let at = a.settings().remind_at;
    let mut leads = s.leads.clone();
    leads.sort_unstable_by(|x, y| y.cmp(x));
    let days: Vec<_> = leads.iter().map(|l| next - *l).filter(|d| *d > a.today || *d == a.today && minute(a.now(), &*a.zone) < at).map(|d| say::date(d, a.today)).collect();
    if days.is_empty() { return T!("提醒日已经到了，会直接出现在面板最上面").into(); }
    T!("会在 %@ %@ 提醒你", &days.join(T!("、")), &say::clock_minute(at))
}

/// now 空着是还不知道哪种
fn currency(a: &App, at: Where, page: Page, now: Option<&str>) -> Node {
    let name = now.map_or(T!("选货币"), currencies::name);
    let face = button(Look::Plain, (text(name), glyph(Glyph::Down, 12.0)), |_| {}).label(format!("{}，{name}", T!("货币")));
    let one = |c: &'static str| {
        let title = format!("{}  {}", currencies::name(c), money::symbol(c).trim());
        pick(at, title, Some(Some(c) == now), move |a| a.set_currency(at, page, c))
    };
    drop(a, at, key((page, "currency")), face, Align::End, || {
        let mut all: Vec<Node> = money::COMMON.into_iter().map(one).collect();
        all.push(col(row(()).h(1.0).bg(palette().line)).pad((0.0, 4.0)));
        all.extend(money::OTHERS.iter().copied().map(one));
        menu(all).max_h(396.0)
    })
}

/// 点一个分组，再点取消，或者当场写个新的
pub fn groups(a: &App, at: Where, page: Page) -> Node {
    let value = a.group_of(at, page).to_owned();
    let naming = a.nav(at).sheet(page).and_then(|x| x.naming.as_ref());
    let names = naming.map_or_else(|| {
        let mut all = if let Page::Card(_) = page { a.card_groups() } else { a.groups() };
        if !value.is_empty() && !all.contains(&value) { all.push(value.clone()); }
        all
    }, |n| n.names.clone());
    let chips: Vec<Node> = names.into_iter().map(|g| chip(g.clone(), g == value, move |a| a.choose_group(at, page, &g))).collect();
    let last = match naming {
        Some(n) => {
            let f = field(&n.text, T!("新分组"), move |a, v| a.name_group(at, page, &v)).label(T!("新分组")).tag((page, Slot::Group));
            input(f.on_enter(move |a| a.end_group(at, page, true)).on_escape(move |a| a.end_group(at, page, false)).on_done(move |a| a.end_group(at, page, true))).size(104.0, 27.0)
        }
        None => plus(T!("新分组"), move |a| a.start_group(at, page)),
    };
    wrap((chips, last)).gap(5.0).justify(Align::End).grow()
}

/// 一排选项后面的加号
pub fn plus(title: &'static str, act: impl Fn(&mut App) + 'static) -> Node {
    let p = palette();
    row(glyph(Glyph::Plus, 13.0).color(p.fg2)).center().size(32.0, 27.0).radius(4.0).bg(p.btn).stroke(p.stroke).hover(p.fill).label(title).tip(title).on(act)
}

/// 选日期的小日历，过去的日子不能选
fn calendar(a: &App, at: Where, page: Page, value: Option<Day>) -> Node {
    let p = palette();
    let base = value.unwrap_or(a.today).parts();
    let (first, step) = a.nav(at).sheet(page).and_then(|x| x.month).unwrap_or((Day::new(base.year, base.month, 1), 0));
    let month = first.parts();
    let turn = move |n: i64| move |a: &mut App| if let Some(x) = a.nav_mut(at).sheet_mut(page) { x.month = Some((first.adding_months(n), n)); };
    let head = row((text(say::month(month.year, month.month)).weight(600).pad((6.0, 0.0, 0.0, 0.0)), space(), tiny(Glyph::Back, T!("上个月"), turn(-1)).enabled(first > a.today), tiny(Glyph::Next, T!("下个月"), turn(1)))).h(24.0);
    let names: Vec<Node> = say::weekdays().into_iter().map(|w| text(w).small().centered().leading(24.0)).collect();
    let empty = (0..first.weekday()).map(|_| blank(1.0, 32.0)).collect::<Vec<_>>();
    let days: Vec<Node> = (0..Day::length(month.month, month.year)).map(|i| {
        let day = first + i;
        let (on, now) = (Some(day) == value, day == a.today);
        let n = row(text((i + 1).to_string()).weight(if on || now { 600 } else { 400 }).color(if on { p.on } else if now { p.accent } else { p.fg })).center().h(32.0).radius(16.0);
        let n = n.enabled(day >= a.today).label(say::date_with_weekday(day, a.today)).role(Role::Choice(on)).on(move |a| a.set_date(at, page, day));
        if on { n.bg(p.accent) } else { n.hover(p.fill2) }
    }).collect();
    let days = grid(7, (names, empty, days)).gap(1.0).key(first).enter(Enter::from(34.0 * step as f32, 0.0));
    sheet(col((head, days)).gap(4.0).pad(12.0)).size(258.0, 276.0).label(T!("选择日期")).role(Role::Dialog)
}
