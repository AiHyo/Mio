//! 猫送来的卡片。
use mio_core::T;
use mio_core::brands;
use mio_core::language as say;
use mio_core::reminders::Later;

use super::*;
use crate::model::brand;
use crate::model::note::{Phase, Show};

/// 卡片四周留给影子的地方：左，上，右，下
pub const ROOM: (f32, f32, f32, f32) = (22.0, 22.0, 16.0, 16.0);

/// 整个窗口。珠子没升起来、已经缩回去时，什么也没有
pub fn view(a: &App) -> Node {
    let card = a.show.as_ref().filter(|s| !matches!(s.phase, Phase::Hidden | Phase::Gone)).map(|s| face(a, s).at(ROOM.0, ROOM.1).key("note"));
    stack(card)
}

/// 量高度用的：展开以后的样子
pub fn full(a: &App) -> Node { stack(a.show.as_ref().map(|s| face(a, s))) }

fn face(a: &App, s: &Show) -> Node {
    let p = palette();
    let (open, note) = (s.phase == Phase::Open, &s.note);
    // 还是珠子时先占着位置，展开时一行接一行滑进来
    let come = |i: usize, n: Node| {
        let risen = s.phase != Phase::Bead;
        n.key(("line", i, risen)).opacity(if open { 1.0 } else { 0.0 }).enter(Enter { wait: 0.05 + 0.03 * i as f32, ..Enter::from(18.0, 0.0) })
    };
    let mut rows = vec![come(0, row((text(&note.title).weight(600).role(Role::Heading).grow(), text(T!("现在")).small())).gap(8.0))];
    rows.extend(note.lines.iter().enumerate().map(|(i, l)| come(i + 1, if note.is_mail() && i == 0 { text(l).font(13.0, 400) } else { text(l).font(if note.is_mail() { 12.0 } else { 13.0 }, 400).color(p.fg2) })));
    rows.push(come(rows.len(), col(acts(a, s)).pad((0.0, 8.0, 0.0, 0.0))));

    let one = note.charges.first().filter(|_| note.charges.len() == 1).and_then(|r| a.db.sub(r.subscription));
    let icon = if let [l] = &note.letters[..] {
        let known = brands::sender(&l.from, &l.address);
        Some((brand_icon(known, &l.from, 28.0, known.is_none()), if known.is_none() { 16.5 } else { 10.0 }))
    } else {
        one.map(|s| (brand_icon(brand(s), &s.name, 28.0, false), 10.0))
    };
    let badge = icon.map(|(i, round)| row(i).pad(2.5).radius(round).bg(p.win).at(-0.5, -0.5).z(1));
    let who = if s.phase == Phase::Bead {
        blank(86.0, 71.0)
    } else {
        stack((cat(a.settings().coat, if note.is_mail() { Pose::Mail } else { Pose::Awake }, Crop::Whole).w(86.0), badge)).w(86.0).key("who").opacity(if open { 1.0 } else { 0.0 }).enter(Enter { scale: 0.3, ..Enter::from(0.0, 24.0) }).lively()
    };
    let who = col(who).w(92.0).justify(Align::End).pad((6.0, 0.0, 0.0, 6.0)).own(Align::Stretch);
    let inside = row((who, col(rows).gap(1.0).pad((6.0, 13.0, 15.0, 12.0)).grow())).align(Align::Center);
    let told = std::iter::once(&note.title).chain(&note.lines).map(String::as_str).collect::<Vec<_>>().join(T!("，"));
    bubble((s.phase != Phase::Open).then_some(s.icon), a.look.glass, inside)
        .w(WIDTH).min_h(96.0).radius(8.0)
        .bg(if a.look.glass { p.veil } else { p.win }).stroke(p.ring)
        .enter(Enter { scale: 0.3, ..Enter::from(0.0, 46.0) }).leave(Enter { scale: 0.3, ..Enter::from(0.0, 46.0) })
        .solid().label(told).over(|a, on| a.hover_note(on)).on(App::note_open)
}

fn acts(a: &App, s: &Show) -> Node {
    if s.note.is_mail() {
        let many = s.note.letters.len() > 1;
        return row((
            button(Look::Plain, (glyph(Glyph::Check, 13.0), text(T!("标为已读"))), App::note_read).pad((6.0, 0.0)).grow(),
            pill(Look::Plain, if many { T!("查看") } else { T!("打开") }, App::note_open).pad((6.0, 0.0)).grow(),
        ))
        .gap(7.0).key("acts");
    }
    let list = &s.note.charges;
    // 几个一起时，用扣款最早的那个决定能推迟到什么时候
    let options = list.iter().min_by_key(|r| r.charge.day).map(|r| a.plan().later(r.charge, a.now())).unwrap_or_default();
    if s.later {
        let picks: Vec<_> = options.into_iter().map(|(kind, at)| {
            let words = if kind == Later::TwoHours { T!("2 小时后").to_owned() } else { T!("明天 %@", &say::clock(at, &*a.zone)) };
            pill(Look::Plain, words, move |a| a.note_later(at)).pad((6.0, 0.0)).grow()
        }).collect();
        return row((button(Look::Plain, glyph(Glyph::Back, 13.0), |a| a.note_choose(false)).label(T!("返回")).w(30.0).pad(0.0), picks)).gap(7.0).key("times").enter(Enter::from(14.0, 0.0));
    }
    let single = list.len() == 1;
    row((
        button(Look::Plain, (glyph(Glyph::Check, 13.0), text(if single { T!("知道了") } else { T!("全部知道了") })), App::note_seen).pad((6.0, 0.0)).grow(),
        (single && !list[0].charge.trial_end).then(|| pill(Look::Plain, T!("已付"), App::note_paid).pad((6.0, 0.0)).tip(T!("自己付过了，这期不再提醒")).grow()),
        (!options.is_empty()).then(|| button(Look::Plain, (text(T!("稍后")), glyph(Glyph::Down, 13.0)), |a| a.note_choose(true)).pad((6.0, 0.0)).grow()),
    ))
    .gap(7.0).key("acts").enter(Enter::from(-14.0, 0.0))
}
