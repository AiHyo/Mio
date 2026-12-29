//! 管理窗口：左边是目录，右边是内容。编辑、新建和面板里是同一套页面。
use mio_core::card::Card;
use mio_core::database::{Coat, NoteStyle, Theme};
use mio_core::language::{self as say, Lang};
use mio_core::reminders::{QUIET_END, yearly_total};
use mio_core::subscription::Subscription;
use mio_core::update::PAGE;
use mio_core::{T, money};

use super::{above, cards, deck, drop, head, pick};
use crate::App;
use crate::art::cat::{Crop, Pose};
use crate::model::nav::{Page, Where, key};
use crate::model::update::VERSION;
use crate::model::{Order, Pane, Shortcut, brand, short};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

const AT: Where = Where::Window;
/// 标题栏多高。最小化、关闭这几个按钮是系统画的
pub const BAR: f32 = 34.0;
const WHITE: Color = Color::rgb(0xFF_FFFF);

pub fn view(a: &App) -> Node {
    let p = palette();
    // 这一条的底和右边的三个按钮是系统画的，盖上就看不见了
    let bar = row((head(a.settings().coat, 16.0), text("Mio").small().color(p.fg))).gap(9.0).h(BAR).pad((16.0, 0.0));
    let body = row((aside(a), stack(deck(a, AT, pane(a))).grow().clip().key("body"))).align(Align::Stretch).grow();
    stack((col((bar, if a.look.glass { body } else { body.bg(p.win) })), above(a, AT)))
}

fn face(x: Pane) -> (&'static str, Glyph, Color) {
    match x {
        Pane::Subs => (T!("订阅"), Glyph::Again, Color::rgb(0x0A_6CF0)),
        Pane::Cards => (T!("银行卡"), Glyph::Card, Color::rgb(0x7A_5BDB)),
        Pane::Mail => (T!("邮箱"), Glyph::Mail, Color::rgb(0x2F_9E5F)),
        Pane::Remind => (T!("提醒"), Glyph::Bell, Color::rgb(0xE5_484D)),
        Pane::Look => (T!("外观"), Glyph::Paw, Color::rgb(0xEE_8A2C)),
        Pane::General => (T!("通用"), Glyph::Toggle, Color::rgb(0x7A_838C)),
    }
}

fn aside(a: &App) -> Node {
    let p = palette();
    let now = Pane::ALL.iter().position(|x| *x == a.manage.pane).unwrap_or(0) as f32 * 39.0;
    let plate = row(()).size(182.0, 36.0).radius(4.0).bg(p.fill2).at(0.0, now).key("plate");
    let mark = row(()).size(3.0, 16.0).radius(1.5).bg(p.accent).at(0.0, now + 10.0).key("mark").z(1);
    let rows = Pane::ALL.map(|x| {
        let (title, g, tone) = face(x);
        let tile = row(glyph(g, 14.0).color(WHITE)).center().size(20.0, 20.0).radius(4.0).bg(tone.mix(WHITE, 0.8)).fade(tone);
        row((tile, text(title))).gap(10.0).h(36.0).pad((12.0, 0.0)).radius(4.0).hover(p.fill).role(Role::Tab(x == a.manage.pane)).on(move |a| a.show_pane(x))
    });
    col(stack((plate, mark, col(rows).gap(3.0).key("rows").z(2)))).w(196.0).pad((8.0, 6.0, 6.0, 8.0))
}

fn pane(a: &App) -> Node {
    let n = match a.manage.pane {
        Pane::Subs => subs(a),
        Pane::Cards => wallet(a),
        Pane::Mail => sheet(T!("邮箱"), (), None, super::mail::pane(a)),
        Pane::Remind => remind(a),
        Pane::Look => looks(a),
        Pane::General => general(a),
    };
    stack(n.key(("pane", a.manage.pane)).enter(Enter::from(0.0, 16.0)))
}

/// 标题一行，加能滚动的内容
fn sheet(title: &str, right: impl Put, below: Option<Node>, content: impl Put) -> Node {
    let head = row((text(title).font(24.0, 600).display().leading(32.0).role(Role::Heading).grow(), right)).gap(6.0).pad((20.0, 4.0, 16.0, 6.0)).min_h(48.0);
    let fit = |n: Node| n.max_w(840.0);
    col((fit(head), below.map(fit), scroll(fit(col(content).pad((20.0, 6.0, 20.0, 20.0)))).key("scroll").grow()))
}
pub fn heading(title: &str, note: &str, first: bool) -> Node { row((text(title).weight(600).role(Role::Heading), text(note).small())).gap(6.0).h(24.0 + 7.0 + if first { 2.0 } else { 17.0 }).pad((12.0, if first { 2.0 } else { 17.0 }, 4.0, 7.0)) }
fn plus(title: &'static str, act: impl Fn(&mut App) + 'static) -> Node { button(Look::Primary, (glyph(Glyph::Plus, 13.0), text(title)), act) }

// ---- 订阅 ----

fn subs(a: &App) -> Node {
    let p = palette();
    let m = &a.manage;
    let all = if m.ended { a.ended() } else { a.active() };
    let q = m.search.trim().to_lowercase();
    let has = |s: &Subscription| {
        let c = a.card(s.card).map(|c| [c.brand().to_owned(), say::card(c), say::spoken(c)]).into_iter().flatten();
        [s.name.clone(), s.group.clone()].into_iter().chain(c).any(|w| w.to_lowercase().contains(&q))
    };
    let found: Vec<_> = all.iter().copied().filter(|s| q.is_empty() || has(s)).collect();
    let find = field(&m.search, T!("搜索"), |a, v| a.manage.search = v).label(T!("搜索订阅")).tag("search").on_escape(|a| a.manage.search.clear());
    let find = row((glyph(Glyph::Find, 16.0).color(p.fg2), find.grow())).gap(8.0).size(178.0, 30.0).pad((12.0, 0.0)).radius(4.0).lit(Lit::Box);
    let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
    let total = say::total(&yearly_total(all.iter().copied()));
    let kinds = segments("ended", &[(false, T!("使用中").to_owned(), count(a.active().len())), (true, T!("已退订").to_owned(), count(a.ended().len()))], m.ended, |a, on| a.manage.ended = on);
    let sum = (!all.is_empty()).then(|| text(if m.ended { T!("一年少花 %@", &total) } else { T!("一年约 %@", &total) }).small());
    let below = row((kinds, space(), sum)).gap(10.0).pad((20.0, 2.0, 20.0, 6.0));
    let names: Vec<String> = a.groups().into_iter().chain([String::new()]).filter(|g| found.iter().any(|s| s.group == *g)).collect();
    let lists: Vec<Node> = names.iter().enumerate().map(|(i, g)| {
        let mine: Vec<_> = found.iter().copied().filter(|s| s.group == *g).collect();
        let note = T!("一年 %@", &say::total(&yearly_total(mine.iter().copied())));
        col((group_head(a, false, g, &note, !m.ended, i == 0), card(mine.into_iter().map(|s| wide_row(a, s)).collect::<Vec<_>>()).pad(5.0).glide())).key(("group", g))
    }).collect();
    let none = found.is_empty().then(|| {
        let words = if !q.is_empty() { T!("没有找到") } else if m.ended { T!("退订的会放在这里，随时能恢复") } else { T!("还没有订阅") };
        let puss = a.settings().show_cat.then(|| cat(a.settings().coat, if q.is_empty() { Pose::Sleep } else { Pose::Sad }, Crop::Whole).w(116.0));
        col((puss, text(words).color(p.fg2))).gap(12.0).align(Align::Center).pad((0.0, 46.0)).key("none")
    });
    sheet(T!("订阅"), (find, plus(T!("添加"), |a| a.add(AT))), Some(below), (lists, none))
}

/// 一组的标题，“···”里改名、解散
fn group_head(a: &App, cards: bool, name: &str, note: &str, more: bool, first: bool) -> Node {
    let top = if first { 2.0 } else { 17.0 };
    if let Some((of, old, text)) = &a.manage.renaming && (*of, old.as_str()) == (cards, name) {
        let f = field(text, T!("分组名称"), |a, v| if let Some(r) = &mut a.manage.renaming { r.2 = short(&v); }).label(T!("分组名称")).tag("rename").on_enter(|a| a.finish_rename(true)).on_done(|a| a.finish_rename(true)).on_escape(|a| a.finish_rename(false));
        return row(input(f).size(132.0, 26.0)).h(31.0 + top).pad((12.0, top - 1.0, 4.0, 6.0));
    }
    let title = text(if name.is_empty() { T!("没分组") } else { name }).weight(600).role(Role::Heading);
    let more = (more && !name.is_empty()).then(|| {
        let (old, gone) = (name.to_owned(), name.to_owned());
        drop(a, AT, key(("group", cards, name)), tiny(Glyph::More, T!("分组“%@”的操作", name), |_| {}), Align::Start, move || menu(vec![
            pick(AT, T!("改名"), None, move |a| {
                a.manage.renaming = Some((cards, old.clone(), old.clone()));
                a.window.focus = Some(key("rename"));
            }),
            pick(AT, if cards { T!("解散分组，卡保留") } else { T!("解散分组，订阅保留") }, None, move |a| a.dissolve(cards, &gone, AT)),
        ]))
    });
    row((title, text(note).small(), more)).gap(6.0).h(31.0 + top).pad((12.0, top, 4.0, 7.0))
}

fn wide_row(a: &App, s: &Subscription) -> Node {
    let p = palette();
    let id = s.id;
    let note = match s.ended {
        Some(day) => text(T!("%@退订", &say::date(day, a.today))).small(),
        None if a.is_due(s) => text(say::line(s, a.today)).small().weight(600).color(p.hot()),
        None => text(say::line(s, a.today)).small(),
    };
    let icon = brand_icon(brand(s), &s.name, 34.0, false);
    row((
        if s.ended.is_some() { faded(icon) } else { icon },
        col((text(&s.name).weight(600), note)).gap(1.0).grow(),
        row(a.card(s.card).map(|c| cards::tag(a, c, p.fg2))).w(118.0),
        text(money::text(s.amount, &s.currency)).right().min_w(72.0),
        glyph(Glyph::Next, 13.0).color(p.fg3),
    ))
    .gap(11.0).pad((9.0, 6.0, 8.0, 6.0)).radius(5.0).hover(p.fill).key(id).tag(id).on(move |a| a.push(AT, Page::Edit(id)))
}

// ---- 银行卡 ----

fn wallet(a: &App) -> Node {
    let cards = a.cards();
    let add = || plus(T!("添加"), |a| a.add_card(AT));
    if cards.is_empty() {
        let empty = Card::new("", None, "", "");
        let words = text(T!("常用的卡记在这里，加订阅时点一下就选好")).color(palette().fg2).centered().lines(0);
        return sheet(T!("银行卡"), (), None, col((cards::stand(a, &empty), words, row(add()))).gap(14.0).align(Align::Center).pad((0.0, 26.0)));
    }
    let groups = a.card_groups();
    let lists: Vec<Node> = groups.iter().map(String::as_str).chain([""]).filter(|g| cards.iter().any(|c| c.group() == *g)).enumerate().map(|(i, g)| {
        let spots: Vec<Node> = cards.iter().filter(|c| c.group() == g).map(|c| spot(a, c)).collect();
        col(((!groups.is_empty()).then(|| group_head(a, true, g, "", true, i == 0)), wrap(spots).gap(12.0))).key(("group", g))
    }).collect();
    sheet(T!("银行卡"), add(), None, lists)
}

/// 摆出来的一张卡，鼠标停上去会抬起来一点
fn spot(a: &App, c: &Card) -> Node {
    const WIDTH: f32 = 172.0;
    let id = c.id;
    let subs: Vec<Subscription> = a.subs_on(id).into_iter().cloned().collect();
    let lines = if subs.is_empty() { vec![T!("没有订阅在用").to_owned()] } else { vec![T!("%d 个订阅", subs.len()), say::ahead(&subs, a.today)] };
    let label = [say::spoken(c)].into_iter().chain(lines.iter().cloned()).collect::<Vec<_>>().join(", ");
    let used: Vec<Node> = lines.into_iter().enumerate().map(|(i, l)| if i == 0 && !subs.is_empty() { text(l) } else { text(l).small().lines(2) }).collect();
    let up = if a.over == Some(id) && !a.look.calm { 0.0 } else { 4.0 };
    let high = (WIDTH / cards::RATIO).round() + 4.0;
    let face = stack(cards::face(c, WIDTH).at(0.0, up).key("face").lively()).size(WIDTH, high);
    col((face, col(used).gap(1.0).min_h(38.0).pad((4.0, 0.0)))).gap(9.0).w(WIDTH).key(id).tag(id).label(label).enter(Enter::grow(0.9)).leave(Enter::grow(0.9)).over(super::home::over_of(id)).on(move |a| a.push(AT, Page::Card(Some(id))))
}

// ---- 设置 ----

/// 一行设置：名字，下面可以有一句说明，右边是能改的
pub fn setting(title: &str, note: &str, right: impl Put) -> Node {
    let words = col((text(title), (!note.is_empty()).then(|| text(note).small().lines(0)))).grow();
    row((words, row(right).gap(6.0))).gap(14.0).min_h(48.0).pad((14.0, 7.0, 12.0, 7.0))
}
/// 一组设置，行与行之间有细线
pub fn rows(all: Vec<Option<Node>>) -> Node { card(all.into_iter().flatten().enumerate().map(|(i, n)| ((i > 0).then(rule), n)).collect::<Vec<_>>()) }
/// 两组中间空一点
fn gap() -> Node { blank(0.0, 9.0) }

pub fn toggle(name: &'static str, on: bool, set: impl Fn(&mut App, bool) + 'static) -> Node { switch(name, on, move |a| set(a, !on)).label(name) }

/// 点开是菜单的小按钮
fn choice<T: Clone + PartialEq + 'static>(a: &App, name: &'static str, options: Vec<(T, String)>, value: &T, set: impl Fn(&mut App, T) + Clone + 'static) -> Node {
    let now = options.iter().find(|o| o.0 == *value).map_or("", |o| &*o.1).to_owned();
    let face = button(Look::Plain, (text(&now), glyph(Glyph::Down, 12.0)), |_| {}).label(format!("{name}，{now}"));
    drop(a, AT, key(name), face, Align::End, || menu(options.into_iter().map(|(v, title)| {
        let (on, set) = (v == *value, set.clone());
        pick(AT, title, Some(on), move |a| set(a, v.clone()))
    }).collect::<Vec<_>>()).max_h(396.0))
}

fn remind(a: &App) -> Node {
    let s = a.settings();
    let days = |kind: &'static str, title: &'static str| {
        let on = s.leads.get(kind).cloned().unwrap_or_default();
        let chips: Vec<Node> = [14, 7, 3, 1].into_iter().filter(|d| kind != "month" || *d < 28).map(|d| {
            let days = T!("%d 天", d);
            chip(&days, on.contains(&d), move |a| a.toggle_default(kind, d)).role(Role::Toggle(on.contains(&d))).label(format!("{title}，{days}"))
        }).collect();
        Some(setting(title, "", chips))
    };
    let mut times: Vec<i64> = [420, 450, 480, 510, 540, 600, 660, 720, 840, 960, 1080, 1200, 1260, 1320].into_iter().filter(|t| !s.quiet || *t >= QUIET_END).collect();
    if !times.contains(&s.remind_at) { times.push(s.remind_at); }
    times.sort_unstable();
    let times = times.into_iter().map(|t| (t, say::clock_minute(t))).collect();
    let styles = [(NoteStyle::Cat, T!("猫咪送来")), (NoteStyle::System, T!("系统通知"))].map(|(v, t)| (v, t.to_owned(), String::new()));
    let off = s.note_style == NoteStyle::System && a.notes == Some(false);
    sheet(T!("提醒"), (), None, (
        heading(T!("提前多久提醒"), T!("新建订阅时的默认值"), true),
        rows(vec![days("month", T!("月付")), days("quarter", T!("季付")), days("half", T!("半年付")), days("year", T!("年付")), days("trial", T!("试用到期"))]),
        heading(T!("时间"), "", false),
        rows(vec![
            Some(setting(T!("每天提醒时间"), T!("同一天的扣款合并成一条"), choice(a, T!("每天提醒时间"), times, &s.remind_at, |a, v| a.set(|s| s.remind_at = v)))),
            Some(setting(T!("夜间不打扰"), T!("23:00 到次日 8:30"), toggle(T!("夜间不打扰"), s.quiet, App::set_quiet))),
        ]),
        heading(T!("通知样式"), "", false),
        rows(vec![
            Some(setting(T!("谁来通知"), "", segments("style", &styles, s.note_style, |a, v| a.set(|s| s.note_style = v)))),
            off.then(|| setting(T!("允许系统通知"), T!("被关掉了，现在还是由猫来送"), pill(Look::Plain, T!("去打开"), |a| a.orders.push(Order::Visit("ms-settings:notifications".into()))))),
            Some(setting(T!("看看效果"), "", pill(Look::Plain, T!("来一条试试"), |a| a.orders.push(Order::Try)))),
        ]),
    ))
}

fn looks(a: &App) -> Node {
    let p = palette();
    let s = a.settings();
    let coats = [(Coat::Patch, T!("小灰耳")), (Coat::Cream, T!("奶油")), (Coat::Apricot, T!("杏色虎斑")), (Coat::Grey, T!("蓝灰"))].map(|(coat, name)| {
        let on = s.coat == coat;
        let n = col((cat(coat, if on { Pose::Awake } else { Pose::Sleep }, Crop::Whole).w(100.0).own(Align::Center), text(name).centered())).gap(9.0).pad((0.0, 14.0, 0.0, 9.0)).radius(6.0).hover(p.fill).label(name).role(Role::Choice(on)).on(move |a| a.set(|s| s.coat = coat));
        if on { n.bg(p.accent.alpha(0.09)).stroked(p.accent, 2.0) } else { n.bg(p.fill) }
    });
    let themes = [(Theme::Light, T!("浅色")), (Theme::Dark, T!("深色")), (Theme::Auto, T!("跟随系统"))].map(|(theme, name)| {
        let on = s.theme == theme;
        let edge = row(()).size(THUMB.0, THUMB.1).radius(6.0).stroked(if on { p.accent } else { p.line }, if on { 3.0 } else { 1.0 }).at(0.0, 0.0).key(("edge", on)).z(1);
        col((stack((thumb(theme), edge)).size(THUMB.0, THUMB.1).own(Align::Center), text(name).centered())).gap(7.0).radius(6.0).label(name).role(Role::Choice(on)).on(move |a| a.set(|s| s.theme = theme))
    });
    sheet(T!("外观"), (), None, (
        heading(T!("选一只猫"), "", true),
        card(grid(4, coats).gap(8.0).pad(12.0)),
        gap(),
        rows(vec![Some(setting(T!("在面板里显示猫"), "", toggle(T!("在面板里显示猫"), s.show_cat, |a, on| a.set(|s| s.show_cat = on))))]),
        heading(T!("明暗"), "", false),
        card(grid(3, themes).gap(14.0).pad(14.0)),
    ))
}

const THUMB: (f32, f32) = (160.0, 62.0);
/// 斜着分成两半时，右边深色的那一半，和其中的面板
const HALF: &str = "M89.6 0H154a6 6 0 0 1 6 6V56a6 6 0 0 1-6 6H70.4Z";
const HALF_PANEL: &str = "M86.8 9H146a4 4 0 0 1 4 4V44a4 4 0 0 1-4 4H74.8Z";

/// 小小的示意图：背景上一块面板
fn thumb(theme: Theme) -> Node {
    let box_ = |from: u32, to: u32, face: u32| stack(row(()).size(64.0, 39.0).radius(4.0).bg(Color::rgb(face)).at(86.0, 9.0)).size(THUMB.0, THUMB.1).radius(6.0).bg(Color::rgb(from)).fade(Color::rgb(to));
    let (light, dark) = (|| box_(0xCF_E0E6, 0x7F_A6AC, 0xF8_FAFB), || box_(0x15_2833, 0x0A_151B, 0x37_434A));
    let half = |d: &'static str, c: u32| icon(d, THUMB.0).canvas(THUMB.0, (0.0, 0.0)).filled().color(Color::rgb(c)).at(0.0, 0.0);
    match theme {
        Theme::Light => light(),
        Theme::Dark => dark(),
        Theme::Auto => stack((light(), half(HALF, 0x10_1F28), half(HALF_PANEL, 0x37_434A))),
    }
}

fn general(a: &App) -> Node {
    let s = a.settings();
    let languages = Lang::ALL.into_iter().map(|l| (l.key().to_owned(), l.title().to_owned())).chain([("system".to_owned(), T!("跟随系统").to_owned())]).collect();
    let dots = [(false, T!("小圆点")), (true, T!("数字"))].map(|(v, t)| (v, t.to_owned(), String::new()));
    sheet(T!("通用"), (), None, (
        rows(vec![
            Some(setting(T!("开机时打开 Mio"), "", toggle(T!("开机时打开 Mio"), a.login == Some(true), |a, on| a.orders.push(Order::Login(on))))),
            Some(setting(T!("语言"), "", choice(a, T!("语言"), languages, &s.language, |a, v| a.set(|s| s.language = v)))),
            Some(setting(T!("任务栏图标"), T!("有事时，小猫角上显示什么"), segments("count", &dots, s.show_count, |a, v| a.set(|s| s.show_count = v)))),
        ]),
        heading(T!("快捷键"), "", false),
        rows([(Shortcut::Open, T!("打开面板"), ""), (Shortcut::Snip, T!("截图，自动填"), T!("按一下，再框出账单"))].into_iter().map(|(which, title, note)| Some(setting(title, if a.blocked[which as usize] { T!("这个快捷键被别的应用占用了") } else { note }, recorder(a, which)))).collect()),
        heading(T!("数据"), "", false),
        rows(vec![Some(setting(T!("备份订阅"), T!("不包含邮箱密码"), (pill(Look::Plain, T!("导出"), |a| a.orders.push(Order::Export)), pill(Look::Plain, T!("导入"), |a| a.orders.push(Order::Import)))))]),
        heading(T!("更新"), "", false),
        rows(vec![
            Some(setting(T!("自动检查更新"), T!("每天最多一次，只连 GitHub"), toggle(T!("自动检查更新"), s.auto_update, |a, on| a.set(|s| s.auto_update = on)))),
            Some(setting(&a.update.found.as_ref().map_or_else(|| T!("现在是 %@", VERSION), |v| T!("有新版 %@", v)), "", (a.update.found.is_some().then(|| pill(Look::Plain, T!("看看改了什么"), |a| a.orders.push(Order::Visit(PAGE.into())))), super::home::update_button(a, AT, Look::Plain)))),
        ]),
        a.memory.map(|mb| text(T!("现在占用内存 %d MB", mb)).small().pad((14.0, 13.0, 0.0, 0.0))),
    ))
}

/// 点一下，再按想要的组合键。Esc 取消，退格清掉
fn recorder(a: &App, which: Shortcut) -> impl Put + use<> {
    let p = palette();
    let on = a.manage.recording == Some(which);
    let now = a.shortcut(which);
    let words = if on { T!("按下组合键…").to_owned() } else { now.map_or_else(|| T!("点一下设置").to_owned(), |c| c.to_string()) };
    let ink = if on { p.link() } else if now.is_some() { p.fg } else { p.fg2 };
    let cap = row(text(words).font(12.0, 400).leading(17.0).color(ink)).center().h(25.0).pad((9.0, 0.0)).radius(4.0).hover(p.fill).on(move |a| a.manage.recording = (a.manage.recording != Some(which)).then_some(which));
    let cap = if on { cap.bg(p.accent.alpha(0.14)) } else { cap.bg(p.btn).stroke(p.stroke).under(p.stroke2, 1.0) };
    let clear = (now.is_some() && !on).then(|| tiny(Glyph::Close, T!("清除快捷键"), move |a| a.orders.push(Order::Hotkey(which, None))));
    (cap, clear)
}
