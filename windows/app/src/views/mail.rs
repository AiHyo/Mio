//! 邮件：面板里的列表，管理窗口里的“邮箱”。
use mio_core::T;
use mio_core::brands;
use mio_core::language as say;
use mio_core::mail::Letter;

use super::manage::{heading, rows, setting, toggle};
use super::{drop, pick};
use crate::App;
use crate::art::cat::{Crop, Pose};
use crate::model::mail::State;
use crate::model::nav::{Where, key};
use crate::model::{Order, Pane};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

// ---- 面板 ----

/// 上面的大字：现在怎么样、有几封、一句说明
pub fn summary(a: &App) -> (&'static str, String, &'static str) {
    let n = a.mail.unread().len();
    let count = if n > 0 { T!("%d 封未读", n) } else { T!("都看完了").into() };
    let (big, small) = match a.mail.state {
        State::Off => (T!("还没连接").into(), T!("连上后，新邮件一到就提醒你")),
        State::Broken => (T!("没连上").into(), T!("密码失效了，重新填一次就好")),
        State::Connecting => (count, T!("正在连接…")),
        State::Offline => (count, T!("网络断开了，恢复后自动补上")),
        State::Live => (count, T!("实时接收中")),
    };
    ("Gmail", big, small)
}
pub fn pose(a: &App) -> Pose {
    match a.mail.state {
        State::Off => Pose::Awake,
        State::Broken => Pose::Sad,
        _ => if a.mail.unread().is_empty() { Pose::Sleep } else { Pose::Mail },
    }
}

pub fn list(a: &App) -> Node {
    let p = palette();
    let start = |words: &str, title: &str| {
        let go = pill(Look::Primary, title, |a| a.orders.push(Order::Manage(Some(Pane::Mail)))).h(32.0);
        card((text(words).color(p.fg2).lines(0).pad((4.0, 0.0)), go)).gap(12.0).pad(12.0).key("start").enter(Enter::from(0.0, -10.0))
    };
    let head = match a.mail.state {
        State::Off => return col(start(T!("不用装别的软件，也不经过任何第三方服务器。"), T!("连接 Gmail"))),
        State::Broken => Some(start(T!("密码失效了，通常是改过 Google 密码。重新填一次应用专用密码就能恢复。"), T!("重新连接"))),
        _ => None,
    };
    let (new, old): (Vec<_>, Vec<_>) = a.mail.letters.iter().partition(|l| l.unread);
    let none = (head.is_none() && new.is_empty() && old.is_empty()).then(|| card(text(T!("新邮件会出现在这里")).small().centered()).pad((0.0, 26.0)).key("none"));
    col((head, pile(a, T!("未读"), &new, true, 30), pile(a, T!("较早"), &old, false, 12), none)).gap(6.0)
}

/// 一叠信。面板只是看一眼，太多的去 Gmail 看
fn pile(a: &App, title: &'static str, letters: &[&Letter], all: bool, most: usize) -> Option<Node> {
    let p = palette();
    if letters.is_empty() { return None; }
    let read = all.then(|| row(text(T!("全部已读")).font(12.0, 600).color(p.link())).h(20.0).pad((6.0, 0.0)).radius(4.0).hover(p.fill2).on(App::read_all));
    let head = row((text(title).small().weight(600).role(Role::Heading), space(), read)).pad((9.0, 4.0, 3.0, 2.0));
    let more = (letters.len() > most).then(|| {
        let words = T!("还有 %d 封，去 Gmail 看", letters.len() - most);
        row((text(words).font(12.0, 500).color(p.fg2), glyph(Glyph::Out, 12.0).color(p.fg2))).center().gap(4.0).h(32.0).radius(5.0).hover(p.fill).on(App::open_inbox)
    });
    Some(card((head, letters.iter().take(most).map(|l| letter_row(a, l)).collect::<Vec<_>>(), more)).pad(5.0).glide().key(title).enter(Enter::from(0.0, -10.0)))
}

fn letter_row(a: &App, l: &Letter) -> Node {
    let p = palette();
    let (known, name) = (brands::sender(&l.from, &l.address), key(("letter", l.id)));
    let shown = a.eyed == Some(l.id) || a.panel.menu == Some(name);
    let (ink, bold) = if l.unread { (p.fg, 600) } else { (p.fg2, 400) };
    let dot = l.unread.then(|| row(row(()).size(10.0, 10.0).radius(5.0).bg(p.accent)).center().size(14.0, 14.0).radius(7.0).bg(p.win).at(24.0, -4.0).key("dot").z(1).enter(Enter::grow(0.01)).leave(Enter::grow(0.01)).lively());
    let subject = if l.subject.is_empty() { T!("（没有标题）") } else { &*l.subject };
    let words = col((
        text(&l.from).weight(if l.unread { 600 } else { 500 }).color(ink),
        text(subject).weight(bold).color(ink),
        (!l.snippet.is_empty()).then(|| text(&l.snippet).small()),
    )).gap(1.0).grow();
    let when = say::when(l.date, a.today, &*a.zone);
    let inside = row((stack((brand_icon(known, &l.from, 34.0, known.is_none()), dot)).size(34.0, 34.0), words, text(&when).small().key("time").opacity(if shown { 0.0 } else { 1.0 }))).gap(11.0).align(Align::Start).pad((9.0, 8.0));
    let (muted, mine, open, eye) = (a.is_muted(l), l.clone(), l.clone(), l.clone());
    let more = drop(a, Where::Panel, name, tiny(Glyph::More, T!("更多操作"), |_| {}).bg(p.btn).stroke(p.stroke), Align::End, move || {
        let (one, two, three) = (mine.clone(), mine.clone(), mine.clone());
        menu((
            pick(Where::Panel, if mine.unread { T!("标为已读") } else { T!("标为未读") }, None, move |a| a.mark(&one, !one.unread)),
            pick(Where::Panel, T!("在 Gmail 里打开"), None, move |a| a.open_in_gmail(&two)),
            pick(Where::Panel, if muted { T!("恢复提醒 %@", &mine.from) } else { T!("不再提醒 %@", &mine.from) }, None, move |a| a.mute(&three, !muted)),
        ))
    });
    let more = more.at(-5.0, 5.0).key("more").opacity(if shown { 1.0 } else { 0.0 });
    let told = [if l.unread { T!("未读") } else { "" }, &l.from, subject, &l.snippet, &when].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(T!("，"));
    stack((inside, more)).radius(5.0).hover(p.fill).key(l.id).tag(("letter", l.id)).enter(Enter::from(0.0, -10.0)).label(told).over(move |a, on| a.eye(&eye, on)).on(move |a| a.show_letter(&open))
}

// ---- 管理窗口 ----

pub fn pane(a: &App) -> Vec<Node> { if matches!(a.mail.state, State::Off | State::Broken) { vec![connect(a)] } else { connected(a) } }

fn connect(a: &App) -> Node {
    let p = palette();
    let step = |n: u32, title: &str, words: &str, act: Node| {
        let mark = row(text(n.to_string()).weight(600)).center().size(26.0, 26.0).radius(13.0).bg(p.fill2);
        row((mark, col((text(title).weight(600).lines(0), text(words).color(p.fg2).lines(0).pad((0.0, 2.0, 0.0, 10.0)), act)).grow())).gap(12.0).align(Align::Start).pad(14.0)
    };
    let visit = |title: &str, page: &str| {
        let to = format!("https://myaccount.google.com/{page}");
        row(button(Look::Plain, (text(title), glyph(Glyph::Out, 13.0)), move |a| a.orders.push(Order::Visit(to.clone()))))
    };
    let address = field(&a.manage.address, T!("Gmail 邮箱，例如 name@gmail.com"), |a, v| a.manage.address = v).label(T!("Gmail 邮箱")).tag("address").on_enter(|a| a.window.focus = Some(key("password")));
    let password = field(&a.manage.password, T!("16 位密码"), |a, v| a.manage.password = v).secret().label(T!("应用专用密码")).tag("password").on_enter(App::link);
    let problem = a.mail.problem.as_ref().map(|w| text(w).font(12.0, 400).color(p.red).lines(0).key("problem").enter(Enter::FADE));
    let busy = a.mail.is_linking();
    let go = pill(Look::Primary, if busy { T!("正在连接…") } else { T!("连接") }, App::link).enabled(a.can_link());
    let form = col((input(address), input(password).wrong(a.mail.problem.is_some()), problem, row(go).pad((0.0, 2.0, 0.0, 0.0)))).gap(7.0);
    card((
        step(1, T!("打开两步验证"), T!("没开的账号，Google 不给应用专用密码。已经开了就跳过。"), visit(T!("去 Google 打开"), "signinoptions/two-step-verification")),
        rule(),
        step(2, T!("生成应用专用密码"), T!("这不是你的登录密码，随时能作废。如果页面说账号不支持，多半是上一步没开，或者登录的是公司、学校的账号。"), visit(T!("去 Google 生成"), "apppasswords")),
        rule(),
        step(3, T!("填写 Gmail 邮箱和这个密码"), T!("Mio 只用它读新邮件、改已读状态。密码由 Windows 加密，存在这台电脑的“凭据管理器”里。直接连 Google，不经过别的服务器。"), form),
    )).key("connect")
}

fn connected(a: &App) -> Vec<Node> {
    let p = palette();
    let (s, state) = (a.settings(), a.mail.state);
    let live = state == State::Live;
    let words = match state { State::Live => T!("已连接，实时接收新邮件"), State::Connecting => T!("正在连接…"), _ => T!("网络断开了，恢复后自动补上") };
    let puss = s.show_cat.then(|| cat(s.coat, if live { Pose::Mail } else { Pose::Awake }, Crop::Whole).w(76.0));
    let dot = row(()).size(8.0, 8.0).radius(4.0).bg(if live { p.ok } else { p.fg3 });
    let who = col((prose(s.mail_account.as_deref().unwrap_or(""), 14.0, 600, p.fg).rich(|r| r.lines = 1), row((dot, text(words).small())).gap(6.0))).gap(1.0).grow();
    let muted: Vec<Node> = s.muted.iter().map(|m| {
        let gone = m.clone();
        row((text(m).max_w(230.0), glyph(Glyph::Close, 11.0).color(p.fg2))).gap(6.0).h(27.0).pad((10.0, 0.0)).radius(4.0).bg(p.btn).stroke(p.stroke).hover(p.fill).key(m).label(T!("恢复提醒 %@", m)).on(move |a| a.set(|s| s.muted.retain(|m| *m != gone)))
    }).collect();
    let muted = if muted.is_empty() { text(T!("还没有")).small() } else { wrap(muted).gap(6.0).justify(Align::End).max_w(280.0) };
    let kinds = [(true, T!("完整显示")), (false, T!("只说有新邮件"))].map(|(v, t)| (v, t.to_owned(), String::new()));
    vec![
        card(row((puss, who, pill(Look::Plain, T!("断开"), App::ask_unlink))).gap(13.0).pad((14.0, 13.0))).key("account"),
        heading(T!("提醒哪些邮件"), "", false),
        rows(vec![
            Some(setting(T!("只提醒“主要”分类"), T!("推广、社交和论坛邮件不打扰你"), toggle(T!("只提醒主要分类"), s.primary_only, App::set_primary_only))),
            Some(setting(T!("不提醒的发件人"), T!("鼠标移到邮件上，点右边的“···”添加"), muted)),
        ]),
        heading(T!("看信"), "", false),
        rows(vec![Some(setting(T!("自动显示图片"), if s.auto_pictures { T!("点开信就去取图。用来追踪的不取，可能认得出你的先问你") } else { T!("点开信只连 Gmail，发信人没法知道你看过。想看图，在信里点一下") }, toggle(T!("自动显示图片"), s.auto_pictures, |a, on| a.set(|s| s.auto_pictures = on))))]),
        heading(T!("通知"), "", false),
        rows(vec![
            Some(setting(T!("显示内容"), T!("发件人、标题和一行摘要"), segments("details", &kinds, s.mail_details, |a, v| a.set(|s| s.mail_details = v)))),
            Some(setting(T!("看看效果"), "", pill(Look::Plain, T!("来一封试试"), |a| a.orders.push(Order::TryMail)))),
        ]),
        text(T!("这台电脑上只留发件人、标题和一行摘要，30 天后自动清掉。")).small().lines(0).pad((14.0, 13.0, 14.0, 0.0)),
    ]
}
