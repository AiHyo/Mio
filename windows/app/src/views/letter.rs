//! 在面板里看一封信：抬头、一段一段的正文、图，和寄信的商家有哪个订阅。
use std::collections::BTreeSet;
use std::sync::Arc;

use mio_core::brands;
use mio_core::day::Day;
use mio_core::language as say;
use mio_core::mail::body::{Block, GAP, Kind as What, Picture, Rank, Run};
use mio_core::subscription::Subscription;
use mio_core::{T, money};

use super::pages::page_with;
use super::{LETTER, drop, pick};
use crate::App;
use crate::model::album::{Album, Reach};
use crate::model::mail::{Reading, State};
use crate::model::nav::{Where, key};
use crate::model::{Order, Paw, brand};
use crate::ui::node::*;
use crate::ui::palette;
use crate::ui::parts::*;

const AT: Where = Where::Panel;
/// 字离卡片边多远。大图不管它，一直铺到边上
const SIDE: f32 = 14.0;
const INNER: f32 = LETTER.inner as f32;

pub fn view(a: &App) -> Option<Node> {
    let r = a.reading.as_ref()?;
    let letter = r.letter.clone();
    let out = button(Look::Plain, (text(T!("在 Gmail 里打开")), glyph(Glyph::Out, 13.0)), move |a| a.open_in_gmail(&letter));
    let live = a.mail.state == State::Live;
    let content = match (&r.body, a.mail.album(&r.letter)) {
        (Some(body), Some(album)) => {
            let from = &r.letter.from;
            let letter = r.letter.clone();
            let more = move |a: &mut App| a.open_in_gmail(&letter);
            col((notices(a, r, album), Text { from, album, reach: a.reach(), scale: a.scale }.all(&body.blocks), doors(body, more))).key("body").enter(Enter::from(0.0, 8.0))
        }
        _ if live && !r.failed => waiting(r.slow).key("wait"),
        _ => trouble(a, r).key("trouble").enter(Enter::FADE),
    };
    let rule = col(row(()).h(1.0).bg(palette().line)).pad((SIDE, 13.0));
    let paper = card((head(a, r), rule, content)).pad((0.0, 13.0, 0.0, 15.0)).key("letter");
    let about: Vec<Node> = if r.pays && (r.body.is_some() || r.failed || !live) { a.subs_about(&r.letter).into_iter().map(|s| paid(a, s)).collect() } else { vec![] };
    let strip = (!about.is_empty()).then(|| col(about).gap(6.0).pad((12.0, 0.0, 12.0, 8.0)).key("about").enter(Enter::from(0.0, 20.0)));
    Some(page_with(AT, "", (more(a, r), out), paper, strip))
}

fn more(a: &App, r: &Reading) -> Node {
    let name = key(("letter", r.letter.id));
    drop(a, AT, name, square(Glyph::More, T!("更多操作"), false, |_| {}), Align::End, || {
        let (mute, muted) = (r.letter.clone(), a.is_muted(&r.letter));
        let text = r.body.as_ref().filter(|b| !b.blocks.is_empty()).map(|b| b.text());
        menu((
            pick(AT, T!("标为未读"), None, App::set_aside),
            pick(AT, if muted { T!("恢复提醒 %@", &mute.from) } else { T!("不再提醒 %@", &mute.from) }, None, move |a| a.mute(&mute, !muted)),
            text.map(|t| pick(AT, T!("复制全文"), None, move |a| {
                a.orders.push(Order::Copy(t.clone()));
                a.say(Some(AT), T!("已复制"), None);
            })),
        ))
    })
}

fn head(a: &App, r: &Reading) -> Node {
    let p = palette();
    let l = &r.letter;
    let (known, day) = (brands::sender(&l.from, &l.address), Day::of(l.date, &*a.zone));
    let clock = say::clock(l.date, &*a.zone);
    let when = if day == a.today { clock } else { format!("{} {clock}", say::date(day, a.today)) };
    let caught = r.body.as_ref().filter(|b| !b.trackers.is_empty()).map(|b| {
        let words = T!("拦下 %d 个追踪：发信人想靠它们知道你看没看", b.trackers.len());
        let sites: BTreeSet<_> = b.trackers.iter().map(String::as_str).collect();
        let tip = std::iter::once(&*words).chain(sites.into_iter().take(8)).collect::<Vec<_>>().join("\n");
        row((glyph(Glyph::Shield, 11.0).color(p.fg2), text(b.trackers.len().to_string()).small())).gap(3.0).own(Align::End).solid().label(words).tip(tip).key("caught").enter(Enter::FADE)
    });
    let one = |words: &str, size, weight, color| prose(words, size, weight, color).rich(|r| r.lines = 1);
    let who = col((one(&l.from, 14.0, 600, p.fg), (l.from != l.address).then(|| one(&l.address, 12.0, 400, p.fg2)))).gap(1.0).grow();
    let subject = if l.subject.is_empty() { T!("（没有标题）") } else { &*l.subject };
    let top = row((brand_icon(known, &l.from, 34.0, known.is_none()), who, col((text(&when).small(), caught)).gap(1.0))).gap(11.0);
    col((top, prose(subject, 17.0, 600, p.fg).rich(|r| r.height = 24.0).role(Role::Heading))).gap(11.0).pad((SIDE, 0.0))
}

/// 图没取的，在最上面说一声，点了才取。可能认得出你的另外问；没取到的能单独再试，不用先答应别的
fn notices(a: &App, r: &Reading, album: &Album) -> Vec<Node> {
    let p = palette();
    let bar = |g: Glyph, words: String, verb: &str, act: fn(&mut App)| {
        let go = row(text(verb).font(12.0, 600).color(p.link())).h(24.0).pad((6.0, 0.0)).radius(4.0).hover(p.fill2).on(act);
        let inside = row((glyph(g, 14.0).color(p.fg2), text(&words).font(12.0, 500).grow(), go)).gap(7.0).h(32.0).pad((10.0, 0.0, 4.0, 0.0)).radius(4.0).bg(p.fill);
        col(inside).pad((SIDE, 0.0, SIDE, 12.0)).key(("bar", verb)).enter(Enter::FADE)
    };
    let caught = r.body.as_ref().map_or(0, |b| b.trackers.len());
    let ask = match album.next(a.reach()) {
        Some(Reach::Common) => Some(bar(Glyph::Shield, if caught == 0 { T!("为保护隐私，没有加载图片").into() } else { T!("拦下 %d 个追踪，图片没有加载", caught) }, T!("显示图片"), |a| a.allow(Reach::Common))),
        Some(Reach::All) => Some(bar(Glyph::Shield, T!("%d 张图可能让发信人知道你看过", album.risky()), T!("照样显示"), |a| a.allow(Reach::All))),
        _ => None,
    };
    let lost = (r.missed() > 0).then(|| bar(Glyph::Image, T!("%d 张图片没取到", r.missed()), T!("再试一次"), App::retry));
    ask.into_iter().chain(lost).collect()
}

/// 等正文的时候先占个位置。很快就到的，不闪这一下
fn waiting(slow: bool) -> Node {
    let bars = [1.0, 0.92, 0.97, 0.55].map(|w| row(()).size(INNER * w, 9.0).radius(4.5).bg(palette().fill2));
    let bars = col(bars).gap(10.0).align(Align::Start);
    let bars = if slow { bars.breathe().key("bars").label(T!("正在取正文")).solid() } else { bars.opacity(0.0).key("still") };
    col(bars).pad((SIDE, 4.0))
}

fn trouble(a: &App, r: &Reading) -> Node {
    let p = palette();
    let live = a.mail.state == State::Live;
    let words = match a.mail.state {
        State::Live => T!("没取到正文，可能已经归档或删掉了"),
        State::Off | State::Broken => T!("邮箱停着，重新连接后才能看正文"),
        State::Connecting | State::Offline => T!("没连上 Gmail，连上后自动显示正文"),
    };
    let snippet = (!r.letter.snippet.is_empty()).then(|| prose(&r.letter.snippet, 14.0, 400, p.fg));
    col((snippet, text(words).small().lines(0), live.then(|| row(pill(Look::Plain, T!("再试一次"), App::retry))))).gap(11.0).pad((SIDE, 0.0))
}

/// 面板里看不了的，点了去 Gmail
fn doors(body: &mio_core::mail::body::Body, more: impl Fn(&mut App) + Clone + 'static) -> Vec<Node> {
    let p = palette();
    let door = |g: Glyph, title: &str, gap: f32| {
        let out = (g != Glyph::Out).then(|| glyph(Glyph::Out, 11.0).color(p.fg3));
        let inside = row((glyph(g, 14.0).color(p.fg2), text(title).font(12.0, 500).grow(), out)).gap(7.0).h(30.0).pad((10.0, 0.0)).radius(4.0).bg(p.fill).hover(p.fill).tip(T!("在 Gmail 里打开")).on(more.clone());
        col(inside).pad((SIDE, gap, SIDE, 0.0)).lazy()
    };
    let cut = body.cut.then(|| door(Glyph::Out, T!("后面还有，去 Gmail 里看"), 12.0));
    let files = body.files.iter().take(5).enumerate().map(|(i, name)| door(Glyph::Clip, name, if i == 0 { 14.0 } else { 5.0 }));
    let rest = (body.files.len() > 5).then(|| door(Glyph::Clip, &T!("还有 %d 个附件", body.files.len() - 5), 5.0));
    cut.into_iter().chain(files).chain(rest).collect()
}

/// 正文：一段一段排好，网址能点，字能选
struct Text<'a> {
    from: &'a str,
    album: &'a Album,
    reach: Reach,
    scale: f64,
}

/// 一段最多这么多字，再长就分成几截。太长的画不下
const LONG: usize = 1500;

impl Text<'_> {
    fn all(&self, blocks: &[Block]) -> Vec<Node> {
        let p = palette();
        if blocks.is_empty() { return vec![col(text(T!("这封信里没有能显示的内容")).small()).pad((SIDE, 0.0))]; }
        // 商标的说明不用再念一遍，上面已经写着发件人了。信里没有别的字，就都留着
        let lone = !blocks.iter().any(|b| b.kind != What::Image && !b.is_blank());
        let empty = |b: &Block| b.kind == What::Image && b.pictures.iter().all(|p| self.album.is_shut(p, self.reach)) && (b.is_blank() || !lone && b.names(self.from));
        let mut out: Vec<Node> = vec![];
        let mut last: Option<&Block> = None;
        for (i, b) in blocks.iter().enumerate().filter(|(_, b)| !empty(b)) {
            let gap = match last {
                None => 0.0,
                // 图和图之间照原来隔多高，切成几条的正好接上
                Some(l) if b.kind == What::Image => if l.kind != What::Image { 12.0 } else if b.air < 4.0 { 0.0 } else { b.air.min(12.0) as f32 },
                Some(_) if !b.apart => if b.kind == What::Row { 5.0 } else { 3.0 },
                Some(_) => if b.kind == What::Title { 15.0 } else { 10.0 },
            };
            // 连着的几段引用，左边的竖线不断开
            let joined = b.quoted && last.is_some_and(|l| l.quoted);
            let mut parts = if b.kind == What::Image { self.rack(b, gap).into_iter().collect() } else { self.block(b, gap) };
            last = Some(b);
            for (j, n) in parts.drain(..).enumerate() {
                let n = if b.quoted {
                    let bar = row(()).w(2.5).bg(p.fill2).own(Align::Stretch);
                    let n = row((bar, col(n.0).pad((9.5, if joined || j > 0 { n.1 } else { 0.0 }, 0.0, 0.0)).grow())).align(Align::Stretch);
                    col(n).pad((SIDE + shift(b), if joined || j > 0 { 0.0 } else { gap }, SIDE, 0.0))
                } else {
                    let side = if n.2 { 0.0 } else { SIDE };
                    col(n.0).pad((side + shift(b), n.1, side, 0.0))
                };
                out.push(n.key((i, j)).lazy());
            }
        }
        out
    }

    /// 一段字：画成什么样、上面空多少、是不是铺到卡片的边上
    fn block(&self, b: &Block, gap: f32) -> Vec<(Node, f32, bool)> {
        let p = palette();
        let (size, height) = match b.kind { What::Title => (17.0, 24.0), What::Code => (12.5, 18.0), _ if b.small => (12.0, 18.0), _ => (14.0, 21.0) };
        let tone = if b.small || b.quoted { p.fg2 } else { p.fg };
        let before = if b.apart { "\n\n" } else { "\n" };
        let set = |runs: &[Run], tone: Color, before: &'static str| written(runs, size, tone, b.kind == What::Title).rich(|r| (r.height, r.before) = (height, before));
        match &b.kind {
            What::Button => {
                let buttons = b.cells.iter().filter_map(|c| {
                    let url = c.iter().find_map(|r| r.link.clone())?;
                    let words: String = c.iter().map(|r| &*r.text).collect();
                    Some(row((text(words).max_w(INNER - shift(b) - 44.0), glyph(Glyph::Out, 12.0))).gap(5.0).h(30.0).pad((12.0, 0.0)).radius(4.0).bg(p.btn).stroke(p.stroke).under(p.stroke2.alpha(0.5), 1.0).hover(p.fill).visit(&url).role(Role::Button))
                }).collect::<Vec<_>>();
                return vec![(wrap(buttons).gap(7.0), gap, false)];
            }
            What::Row => {
                let first = set(&b.cells[0], if b.small { p.fg2 } else { tone.alpha(0.75) }, before).grow();
                let rest = b.cells[1..].iter().map(|c| set(c, tone, "  ").rich(|r| r.align = Align::End).max_w(INNER * 0.6)).collect::<Vec<_>>();
                return vec![(row((first, rest)).gap(14.0).align(Align::Start), gap, false)];
            }
            _ => {}
        }
        let icon = b.pictures.first().filter(|x| !self.album.is_gone(x, self.reach));
        let parts = split(&b.cells[0]);
        parts.iter().enumerate().map(|(i, runs)| {
            let words = set(runs, tone, if i == 0 { before } else { "" });
            let n = match (&b.kind, icon) {
                (What::Item(mark), _) => {
                    let long = mark.chars().count() > 1;
                    let mark = text(if i == 0 { mark } else { "" }).font(size, 400).leading(height).color(p.fg2).w(14.0);
                    let mark = if long { mark.right() } else { mark.centered() };
                    row((mark, words.grow())).gap(3.0).align(Align::Start)
                }
                (What::Code, _) => col(words).pad((9.0, if i == 0 { 7.0 } else { 0.0 }, 9.0, if i + 1 == parts.len() { 7.0 } else { 0.0 })).radius(4.0).bg(p.fill),
                (_, Some(x)) if i == 0 => {
                    let long = b.text().chars().count() > 60;
                    row((self.shot(x, b.rooms(0.0, 0.0)[0], None), words.grow())).gap(9.0).align(if long { Align::Start } else { Align::Center })
                }
                _ => words,
            };
            (n, if i == 0 { gap } else { 0.0 }, false)
        }).collect()
    }

    /// 一行图。大图占满整张卡片，别的和字对齐
    fn rack(&self, b: &Block, gap: f32) -> Option<(Node, f32, bool)> {
        let p = palette();
        if b.pictures.iter().all(|x| self.album.is_gone(x, self.reach)) {
            // 图没有，和浏览器一样看它自带的说明
            let words = b.pictures.iter().filter(|x| !x.alt.is_empty()).map(|x| {
                let run = Run { link: x.link.clone(), ..Run::new(x.alt.clone()) };
                written(&[run], 14.0, p.fg2, false)
            }).collect::<Vec<_>>();
            return (!words.is_empty()).then(|| (col(words).gap(3.0).pad((0.0, 0.0, 0.0, 6.0)), gap.max(8.0), false));
        }
        // 同一行里别的还在，没取到的就留着位置写上说明。没说明的不占了，除非是一张图切开的，少一块就对不齐
        let joined = b.rank == Rank::Joined;
        let shown: Vec<_> = b.pictures.iter().zip(b.rooms(LETTER.card, LETTER.inner)).filter(|(x, _)| joined || !x.alt.is_empty() || !self.album.is_gone(x, self.reach)).collect();
        let sizes: Vec<_> = shown.iter().map(|(x, r)| self.album.size(x, *r, self.scale)).collect();
        let wide = (joined || shown.len() == 1) && sizes.iter().map(|s| s.0).sum::<f64>() > LETTER.inner;
        // 一张图切开的几格，缩小后高低会差一点点，拉成一样高
        let tall = joined.then(|| sizes.iter().map(|s| s.1).fold(0.0, f64::max));
        let shots: Vec<_> = shown.iter().map(|(x, r)| self.shot(x, *r, Some((wide, tall)))).collect();
        let space = if joined { 0.0 } else { GAP as f32 };
        let n = if b.rank == Rank::Flow { wrap(shots).gap(space) } else { row(shots).gap(space) };
        Some((if wide { n.justify(Align::Center) } else { n }, gap, wide))
    }

    /// 一张图。没取来之前先占着位置，来了淡入。rack 是放在一行图里的：铺没铺到边上，同一行最高的有多高
    fn shot(&self, x: &Picture, room: (f64, f64), rack: Option<(bool, Option<f64>)>) -> Node {
        let p = palette();
        let (wide, tall) = rack.unwrap_or_default();
        let (w, h) = self.album.size(x, room, self.scale);
        // 差得不多就跟最高的一样
        let h = tall.filter(|t| t - h <= 3.0).unwrap_or(h);
        let (w, h) = (w as f32, h as f32);
        let shot = self.album.shot(x);
        let n = if let Some(print) = &shot.print {
            let back = plate(x, shot.tone, wide);
            let (inset, radius) = (if back.is_none() || wide { 0.0 } else { (h / 8.0).min(5.0) }, if wide { 0.0 } else { (h / 5.0).min(8.0) });
            let face = picture(print.clone()).size(w - inset * 2.0, h - inset * 2.0).radius(if inset > 0.0 { 0.0 } else { radius }).key("face").enter(Enter::FADE);
            col(face).pad(inset).size(w, h).radius(radius).bg(back.map_or(Color::CLEAR, Color::rgb))
        } else {
            let (gone, big) = (rack.is_some() && self.album.is_gone(x, self.reach), w > 90.0 && h > 26.0);
            let mark = (gone && w.min(h) >= 20.0).then(|| glyph(Glyph::Image, 13.0).color(p.fg3));
            let words = (big && !x.alt.is_empty()).then(|| text(&x.alt).font(11.0, 400).color(p.fg3).lines(2).centered().max_w(w - 24.0 - 19.0));
            row((mark, words)).gap(6.0).center().size(w, h).radius(if wide { 0.0 } else { 6.0 }).bg(p.fill)
        };
        let n = n.key(("shot", x.id));
        match &x.link {
            Some(url) => n.visit(url).label(if x.alt.is_empty() { T!("图片") } else { &x.alt }),
            None if !x.alt.is_empty() => n.role(Role::Image).label(&x.alt),
            None => n,
        }
    }
}

fn shift(b: &Block) -> f32 {
    let steps = b.indent.min(5) as f32 * 17.0;
    // 前面的圆点、编号摆在缩进的那一格里
    if matches!(b.kind, What::Item(_)) { (steps - 17.0).max(0.0) } else { steps }
}

/// 透明的图，放在这张卡片上看不清的，垫上它原本的底色。深色时整幅的都垫，免得同一封信里几条不一样
fn plate(x: &Picture, tone: i32, wide: bool) -> Option<u32> {
    let dark = palette().dark;
    let light = |c: u32| ((c >> 16 & 255) * 21 + (c >> 8 & 255) * 72 + (c & 255) * 7) as i32 / 100;
    if tone < 0 || (tone - if dark { 40 } else { 245 }).abs() >= 70 && !(dark && wide) { return None; }
    if let Some(own) = x.backdrop.or(dark.then_some(0xFF_FFFF)).filter(|c| (light(*c) - tone).abs() >= 50) { return Some(own); }
    Some(if tone < 128 { 0xFF_FFFF } else { 0x22_282C })
}

/// 有粗有细、带链接的一段字
fn written(runs: &[Run], size: f32, tone: Color, title: bool) -> Node {
    let p = palette();
    let (mut spans, mut from) = (vec![], 0);
    let mut links: Vec<(&Arc<_>, (u32, u32), String)> = vec![];
    for r in runs {
        let n = r.text.encode_utf16().count() as u32;
        spans.push(Span { words: r.text.as_str().into(), size: if r.code { size - 0.5 } else { size }, weight: if title || r.bold { 600 } else { 400 }, color: if r.link.is_some() { p.link() } else { tone }, mono: r.code });
        // 一条链接里有粗有细的，还是一条
        match (&r.link, links.last_mut()) {
            (Some(url), Some((to, part, words))) if part.1 == from && Arc::ptr_eq(to, url) => { part.1 += n; words.push_str(&r.text); }
            (Some(url), _) => links.push((url, (from, from + n), r.text.clone())),
            _ => {}
        }
        from += n;
    }
    rich(spans, links.into_iter().map(|(url, part, words)| link(part, words).visit(url)).collect())
}

/// 太长的一段分成几截，尽量在换行、空格的地方断开
fn split(runs: &[Run]) -> Vec<Vec<Run>> {
    let (mut out, mut room) = (vec![vec![]], LONG);
    for r in runs {
        let mut rest = &r.text[..];
        while let Some((end, _)) = rest.char_indices().nth(room) {
            let near = rest[..end].char_indices().rev().take(200).find(|(_, c)| *c == '\n').or_else(|| rest[..end].char_indices().rev().take(80).find(|(_, c)| c.is_whitespace())).map_or(end, |(i, c)| i + c.len_utf8());
            out.last_mut().unwrap().push(Run { text: rest[..near].trim_end_matches('\n').into(), ..r.clone() });
            out.push(vec![]);
            (rest, room) = (&rest[near..], LONG);
        }
        room -= rest.chars().count();
        if !rest.is_empty() { out.last_mut().unwrap().push(Run { text: rest.into(), ..r.clone() }); }
    }
    out.retain(|p| !p.is_empty());
    out
}

/// 这封信是哪个订阅的商家寄来的。自己付过了，看着信就能标
fn paid(a: &App, s: &Subscription) -> Node {
    let p = palette();
    let id = s.id;
    let done = if s.payable(a.today, None).is_none() { s.settled(a.today) } else { None };
    let words = done.map_or_else(|| say::line(s, a.today), |c| say::paid(c, s.coming(a.today), a.today));
    let act = if a.stamp.is_some_and(|x| x.0 == id) {
        row(super::home::paw(30.0, Paw::Paid)).center()
    } else if done.is_some() {
        pill(Look::Plain, T!("撤销"), move |a| a.unpay(id))
    } else {
        pill(Look::Plain, T!("已付"), move |a| a.press(id, Paw::Paid, None)).tip(T!("自己付过了，这期不再提醒"))
    };
    let check = done.map(|_| glyph(Glyph::Check, 11.0).line(2.2).color(p.ok));
    let name = col((text(&s.name).weight(600), row((check, text(words).small().grow())).gap(4.0))).gap(1.0).grow();
    card(row((brand_icon(brand(s), &s.name, 30.0, false), name, text(money::text(s.amount, &s.currency)), row(act.key(("act", done.is_some()))).justify(Align::End).min_w(52.0).h(30.0))).gap(11.0).pad((9.0, 7.0))).key(id)
}
