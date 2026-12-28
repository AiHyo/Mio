//! 从首页推进来的几页：添加、新建、编辑、银行卡。
use mio_core::brands::{self, Brand};
use mio_core::id::Id;
use mio_core::language as say;
use mio_core::quick::QuickLine;
use mio_core::subscription::Subscription;
use mio_core::{T, money};

use super::{cards, foot, form, scan};
use crate::App;
use crate::model::brand;
use crate::model::nav::{Page, Sheet, Slot, Where};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

pub fn view(a: &App, at: Where, s: &Sheet) -> Option<Node> {
    match s.page {
        Page::Add => Some(add(a, at)),
        Page::New => a.nav(at).draft.as_ref().map(|d| {
            let done = pill(Look::Primary, T!("添加"), move |a| a.finish(at)).enabled(a.is_ready(at)).main();
            page(at, T!("新建订阅"), done, (scan::told(a, d), form::view(a, at, s.page, &d.sub)))
        }),
        Page::Found => Some(scan::found(a, at)),
        Page::Edit(id) => a.db.sub(id).map(|s| if s.ended.is_none() { edit(a, at, s) } else { ended(a, at, s) }),
        Page::Card(id) => cards::sheet(a, at, id),
        Page::Letter(_) => super::letter::view(a),
    }
}

/// 能滚动的内容，加固定的一排：返回、标题、按钮。窗口里在上面，面板里在下面
pub fn page(at: Where, title: &str, right: impl Put, content: impl Put) -> Node { page_with(at, title, right, content, None) }
/// strip 是贴着那一排、不跟着滚的
pub fn page_with(at: Where, title: &str, right: impl Put, content: impl Put, strip: Option<Node>) -> Node {
    let back = square(Glyph::Back, T!("返回"), false, move |a| a.pop(at));
    if at == Where::Window {
        let head = row((back, text(title).font(20.0, 600).display().pad((4.0, 0.0, 0.0, 0.0)).grow(), right)).gap(6.0).pad((14.0, 4.0, 16.0, 6.0)).min_h(48.0);
        return col((head, scroll(col(content).gap(9.0).pad((20.0, 6.0, 20.0, 20.0))).key("scroll").grow(), strip));
    }
    let bar = row((back, text(title).font(15.0, 650).role(Role::Heading).pad((4.0, 0.0, 0.0, 0.0)).grow(), right));
    col((scroll(col(content).gap(9.0).pad((12.0, 12.0, 12.0, 8.0))).key("scroll").grow(), strip, foot(bar)))
}

/// 随改随存的页面右上角：存了一下就闪一下“已保存”
pub fn saved(a: &App) -> Node {
    let p = palette();
    let word = if a.saved { row((glyph(Glyph::Check, 14.0).line(2.0).color(p.ok), text(T!("已保存")).font(12.0, 600).color(p.ok))).gap(4.0) } else { row(text(T!("自动保存")).small()) };
    let from = if a.saved { 7.0 } else { -7.0 };
    row(word.key(("saved", a.saved)).enter(Enter::from(0.0, from)).leave(Enter::from(0.0, -from))).pad((0.0, 0.0, 6.0, 0.0))
}

/// 没搜索时只摆最常用的 25 个，其余的一搜就有
const SHOWN: usize = 25;

/// 添加：搜索、直接写一句话、或者点图标
fn add(a: &App, at: Where) -> Node {
    let p = palette();
    let query = &a.nav(at).query;
    let typed = QuickLine::read(query, a.today);
    let found = matches(query, typed.as_ref());
    let find = field(query, T!("搜索，或直接写“健身房 300元 每季 1月19日”"), move |a, v| a.nav_mut(at).query = v);
    let find = find.label(T!("搜索服务，或直接写一句话")).tag((Page::Add, Slot::Search)).on_enter(move |a| submit(a, at)).on_escape(move |a| if a.nav(at).query.is_empty() { a.pop(at) } else { a.nav_mut(at).query.clear() });
    let quick = typed.filter(|l| l.brand.is_none() || l.amount.is_some()).map(|l| {
        let name = if l.name.is_empty() { query.clone() } else { l.name.clone() };
        let mut parts = vec![];
        if let Some(v) = l.amount { parts.push(money::text(v, l.currency.unwrap_or(&a.usual_currency()))); }
        if l.amount.is_some() || l.day.is_some() { parts.push(say::every(l.cycle)); }
        if let Some(d) = l.day { parts.push(say::date(d, a.today)); }
        let note = if parts.is_empty() { T!("自己填写金额和日期").into() } else { parts.join(T!("，")) };
        let words = col((text(T!("添加“%@”", &name)).weight(600), text(note).small())).gap(1.0).grow();
        card(row((brand_icon(l.brand.and_then(brands::get), &name, 38.0, false), words, glyph(Glyph::Next, 13.0).color(p.fg3))).gap(11.0).pad((9.0, 9.0, 12.0, 9.0)).radius(8.0).hover(p.fill).on(move |a| {
            let d = a.draft(&name, None, Some(&l));
            a.start(d, at);
        })).key("quick").enter(Enter::from(0.0, -8.0))
    });
    let cells: Vec<Node> = found.into_iter().map(|b| {
        let long = b.title.chars().count() > 10;
        col((brand_icon(Some(b), b.title, 46.0, false).own(Align::Center), text(b.title).font(if long { 11.0 } else { 12.0 }, 400).leading(17.0).centered())).gap(6.0).pad((1.0, 9.0, 1.0, 7.0)).radius(6.0).hover(p.fill2).key(b.key).on(move |a| {
            let d = a.draft(b.title, Some(b.key), None);
            a.start(d, at);
        })
    }).collect();
    let more = query.is_empty().then(|| text(T!("没有你要的？直接输入名字，还有 %d 个现成图标", brands::ALL.len() - SHOWN)).small().centered().lines(0).pad((0.0, 2.0)));
    let find = row((glyph(Glyph::Find, 16.0).color(p.fg2), find.grow())).gap(8.0).h(32.0).pad((12.0, 0.0)).radius(4.0).lit(Lit::Box);
    page(at, T!("添加订阅"), (), (scan::entry(a, at), find, quick, grid(if at == Where::Panel { 5 } else { 8 }, cells).gap(2.0), more))
}

fn matches(query: &str, line: Option<&QuickLine>) -> Vec<&'static Brand> {
    let Some(line) = line else { return brands::ALL.iter().take(SHOWN).collect() };
    if let Some(b) = line.brand.and_then(brands::get) { return vec![b]; }
    let q = query.trim().to_lowercase();
    brands::ALL.iter().filter(|b| b.title.to_lowercase().contains(&q) || b.names.iter().any(|n| n.to_lowercase().contains(&q))).take(SHOWN).collect()
}

fn submit(a: &mut App, at: Where) {
    let query = a.nav(at).query.clone();
    let Some(line) = QuickLine::read(&query, a.today) else { return };
    let found = matches(&query, Some(&line));
    let d = if line.brand.is_some() || line.amount.is_some() || found.is_empty() { a.draft(if line.name.is_empty() { &query } else { &line.name }, None, Some(&line)) } else { a.draft(found[0].title, Some(found[0].key), None) };
    a.start(d, at);
}

/// 编辑：改完自动保存。退订保留记录，删除才是真的没了
fn edit(a: &App, at: Where, s: &Subscription) -> Node {
    let id = s.id;
    let foot = row((pill(Look::Plain, T!("标记为已退订"), move |a| a.ask_unsubscribe(id, at)), space(), pill(Look::Danger, T!("删除"), move |a| a.ask_delete(id, at)))).pad((0.0, 3.0, 0.0, 0.0));
    page(at, T!("编辑"), saved(a), (form::view(a, at, Page::Edit(id), s), foot.key("foot")))
}

fn ended(a: &App, at: Where, s: &Subscription) -> Node {
    let id: Id = s.id;
    let fact = |title: &str, value: Node| line(title, value);
    let head = row((faded(brand_icon(brand(s), &s.name, 58.0, false)), col((text(&s.name).font(20.0, 650).display(), text(T!("%@退订", &say::date(s.ended.unwrap_or(a.today), a.today))).small())).gap(3.0).grow())).gap(14.0).pad((4.0, 2.0, 4.0, 5.0));
    let facts = card((
        fact(T!("原来的价格"), text(T!("%@，%@", &money::text(s.amount, &s.currency), &say::every(s.cycle)))),
        rule(),
        fact(T!("一年少花"), text(money::text(s.per_year(), &s.currency)).weight(600)),
        a.card(s.card).map(|c| (rule(), fact(T!("付款卡"), text(say::card(c))))),
    ));
    let foot = row((pill(Look::Plain, T!("重新启用"), move |a| a.revive(id, at)), space(), pill(Look::Danger, T!("删除记录"), move |a| a.ask_delete(id, at)))).pad((0.0, 3.0, 0.0, 0.0));
    page(at, T!("已退订"), (), (head, facts, foot))
}
