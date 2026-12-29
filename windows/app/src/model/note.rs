//! 猫送来的那张卡片：写什么、走到哪一步、点了做什么。从托盘上的猫那里升起一颗珠子，长成卡片，看完再缩回去。
use mio_core::T;
use mio_core::brands::Brand;
use mio_core::day::{Day, Moment};
use mio_core::id::Id;
use mio_core::language as say;
use mio_core::mail::Letter;
use mio_core::money::{self, Amount};
use mio_core::reminders::{Later, Reminder};
use mio_core::subscription::{Charge, Cycle, Subscription};

use super::{App, Order, Tag, brand};

/// 一条要送出去的通知。猫咪卡片和系统通知用同样的内容
#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    /// 说的是扣款，或者说的是新邮件，只有一种
    pub charges: Vec<Reminder>,
    pub letters: Vec<Letter>,
    pub title: String,
    pub lines: Vec<String>,
    /// 只说一个订阅时，卡片上带它的图标和名字
    pub icon: Option<(Option<&'static Brand>, String)>,
    /// 弹出的那一天，“明天扣款”从它算起
    pub day: Day,
    /// “来一条试试”：只看样子，按钮不碰真的数据
    pub demo: bool,
}
impl Note {
    pub fn is_mail(&self) -> bool { !self.letters.is_empty() }
    /// 只说了一封信的，点了直接看那封
    fn letter(&self) -> Option<&Letter> { if let ([l], false) = (&self.letters[..], self.demo) { Some(l) } else { None } }
    /// 停多久自己收起
    fn stay(&self) -> f64 { if self.is_mail() { 7.0 } else { 12.0 } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// 窗口还没开
    Hidden,
    Bead,
    Open,
    /// 缩回珠子
    Shrink,
    Gone,
}

/// 正在亮着的那张
pub struct Show {
    pub id: u32,
    pub note: Note,
    pub phase: Phase,
    /// 托盘图标在卡片里的横坐标
    pub icon: f32,
    /// 点了“稍后”，正在挑时间
    pub later: bool,
    /// 展开够久，看得清了
    pub seen: bool,
    hover: bool,
    /// 等这张收回去再送的
    pub next: Option<Note>,
}

impl App {
    /// 说的订阅都不在了，就没什么可送的
    pub fn note(&self, list: &[Reminder]) -> Option<Note> { self.write(&list.iter().filter_map(|r| self.db.sub(r.subscription).map(|s| (*r, s))).collect::<Vec<_>>(), false) }

    fn write(&self, items: &[(Reminder, &Subscription)], demo: bool) -> Option<Note> {
        let day = self.today;
        let what = |c: Charge| {
            let soon = say::relative(c.day - day);
            say::inline(&if c.trial_end { T!("%@试用到期", &soon) } else { T!("%@扣款", &soon) })
        };
        let (title, lines) = match items {
            [] => return None,
            [(r, s)] => {
                let card = self.card(s.card).map(say::card);
                (format!("{} {}", s.name, what(r.charge)), vec![[Some(money::text(s.amount, &s.currency)), card].into_iter().flatten().collect::<Vec<_>>().join(T!("，"))])
            }
            all => {
                let mut lines: Vec<_> = all.iter().take(3).map(|(r, s)| format!("{} {}{}{}", s.name, what(r.charge), T!("，"), money::text(s.amount, &s.currency))).collect();
                if all.len() > 3 { lines.push(T!("还有 %d 个", all.len() - 3)); }
                (T!("%d 个订阅快扣款了", all.len()), lines)
            }
        };
        let icon = if let [(_, s)] = items { Some((brand(s), s.name.clone())) } else { None };
        Some(Note { letters: vec![], charges: items.iter().map(|i| i.0).collect(), title, lines, icon, day, demo })
    }

    /// 设置里的“来一条试试”：拿第一个订阅做样子，一个都没有就用示例
    pub fn sample(&self) -> Option<Note> {
        let made = Subscription::new(T!("示例订阅"), Amount::from(10), "USD", Cycle::MONTHLY, self.today + 1, vec![]);
        let s = self.active().into_iter().next().unwrap_or(&made);
        self.write(&[(Reminder { subscription: s.id, charge: s.coming(self.today), date: self.now(), reached: None }, s)], true)
    }

    fn up(&self) -> Option<&Show> { self.show.as_ref().filter(|s| !matches!(s.phase, Phase::Shrink | Phase::Gone)) }
    pub fn is_showing(&self, r: &Reminder) -> bool { self.up().is_some_and(|s| !s.note.demo && s.note.charges.iter().any(|c| (c.subscription, c.charge.day) == (r.subscription, r.charge.day))) }

    pub(super) fn is_telling_mail(&self) -> bool { self.up().is_some_and(|s| s.note.is_mail()) }

    /// 送一张出去。正亮着一张同类的，把两张的内容并在一起，收回去重新送
    pub fn present(&mut self, note: Note) {
        let Some(s) = &self.show else {
            self.shows += 1;
            self.show = Some(Show { id: self.shows, note, phase: Phase::Hidden, icon: 0.0, later: false, seen: false, hover: false, next: None });
            return;
        };
        let old = s.note.clone();
        if self.up().is_none() || note.demo && !old.demo {
            // 真的提醒不排队：等这张收完会重新算一遍该弹什么
            if note.demo { self.show.as_mut().unwrap().next = Some(note); }
        } else if old == note {
            self.linger(note.stay());
        } else {
            let next = if old.demo {
                Some(note)
            } else if old.is_mail() && note.is_mail() {
                let mut list = note.letters;
                list.extend(old.letters.into_iter().filter(|l| !list.iter().any(|n| n.id == l.id)).collect::<Vec<_>>());
                Some(self.mail_note(list, false))
            } else if old.is_mail() {
                // 扣款的先说，这几封回头再说
                self.requeue(&old.letters);
                None
            } else {
                let mut list = note.charges;
                list.extend(old.charges.iter().filter(|r| !list.iter().any(|n| n.subscription == r.subscription)).copied().collect::<Vec<_>>());
                list.sort_by_key(|r| r.charge.day);
                self.note(&list)
            };
            self.show.as_mut().unwrap().next = next;
            self.furl();
        }
    }

    fn step(&mut self, id: u32, phase: Phase) { if let Some(s) = self.show.as_mut().filter(|s| s.id == id) { s.phase = phase; } }

    /// 窗口开好了，珠子升起来
    pub fn rise(&mut self, icon: f32) {
        let calm = self.look.calm;
        let Some(s) = self.show.as_mut().filter(|s| s.phase == Phase::Hidden) else { return };
        (s.icon, s.phase) = (icon, if calm { Phase::Open } else { Phase::Bead });
        let id = s.id;
        if calm { self.spread(id); } else { self.after(0.11, Tag::Note, move |a| { a.step(id, Phase::Open); a.spread(id); }); }
    }
    /// 展开了，字都看得见才算提醒过
    fn spread(&mut self, id: u32) {
        self.after(0.4, Tag::Seen, move |a| {
            let Some(s) = a.show.as_mut().filter(|s| s.id == id && !a.covered) else { return };
            s.seen = true;
            if s.note.demo || s.note.is_mail() { return; }
            let (list, day) = (s.note.charges.clone(), s.note.day);
            a.reminded(Some(&list), Some(day));
        });
        self.stay();
    }
    /// 解锁了。锁着的时候没人看得见，亮着的那张从头算起
    pub fn reveal(&mut self) { if let Some(id) = self.up().filter(|s| s.phase == Phase::Open).map(|s| s.id) { self.spread(id); } }
    /// 从头数该停多久
    pub fn stay(&mut self) { if let Some(t) = self.up().map(|s| s.note.stay()) { self.linger(t); } }

    /// 停够时间就收起。指针停在上面，等它移开
    pub fn linger(&mut self, seconds: f64) {
        self.after(seconds, Tag::Expire, |a| if !a.covered && a.up().is_some_and(|s| !s.hover) { a.orders.push(Order::Expire); });
    }
    pub fn hover_note(&mut self, on: bool) {
        let Some(s) = &mut self.show else { return };
        s.hover = on;
        if !on && self.up().is_some() && !self.is_waiting(Tag::Expire) { self.linger(2.0); }
    }

    pub fn fold(&mut self) {
        // 正换着内容就要收起来，还没送的那张也不送了。扣款的该不该弹会重新算
        if let Some(n) = self.show.as_mut().and_then(|s| s.next.take()) && n.is_mail() && !n.demo { self.requeue(&n.letters); }
        self.furl();
    }
    fn furl(&mut self) {
        if self.up().is_none() { return; }
        let calm = self.look.calm;
        let s = self.show.as_mut().unwrap();
        let (id, opened) = (s.id, s.phase != Phase::Hidden);
        self.cancel(Tag::Seen);
        self.cancel(Tag::Expire);
        if !opened { return self.gone(); }
        if calm { return self.sink(id); }
        self.step(id, Phase::Shrink);
        self.after(0.2, Tag::Note, move |a| a.sink(id));
    }
    fn sink(&mut self, id: u32) {
        self.step(id, Phase::Gone);
        self.after(0.18, Tag::Note, |a| a.gone());
    }
    /// 没画出来，当没说过
    pub fn unsaid(&mut self) {
        for t in [Tag::Note, Tag::Seen, Tag::Expire] { self.cancel(t); }
        self.show = None;
    }
    /// 收完了。压着的、排着的，外壳会再来问一遍
    pub fn gone(&mut self) {
        for t in [Tag::Note, Tag::Seen, Tag::Expire] { self.cancel(t); }
        // 收起的这一会儿里，已经处理掉的就不再说了
        let next = self.show.take().and_then(|s| s.next).and_then(|n| {
            if n.demo { return Some(n); }
            if n.is_mail() {
                let list = self.worth(n.letters);
                return (!list.is_empty()).then(|| self.mail_note(list, false));
            }
            let list: Vec<_> = n.charges.into_iter().filter(|r| self.current(r.subscription, Some(r.charge.day)).is_some_and(|s| s.handled != Some(r.charge.day) && s.paid != Some(r.charge.day))).collect();
            self.note(&list)
        });
        self.edited = true;
        if let Some(n) = next { self.present(n); }
    }

    /// 点了卡片上的按钮。样品只收起来，不碰数据
    fn answer(&mut self, act: impl Fn(&mut Self, &Reminder)) {
        let Some(s) = self.up() else { return };
        if !s.note.demo { for r in s.note.charges.clone() { act(self, &r); } }
        self.fold();
    }
    pub fn note_seen(&mut self) { self.answer(|a, r| a.handle(r.subscription, Some(r.charge.day), None)); }
    pub fn note_paid(&mut self) { self.answer(|a, r| a.pay(r.subscription, Some(r.charge.day), None)); }
    pub fn note_later(&mut self, until: Moment) { self.answer(|a, r| a.snooze(r.subscription, Some(r.charge.day), until, None)); }
    /// 点了卡片别的地方，去面板里看
    pub fn note_open(&mut self) {
        let Some(note) = self.up().map(|s| s.note.clone()) else { return };
        self.fold();
        self.orders.push(if note.is_mail() { Order::Mail(note.letter().cloned()) } else { Order::Home });
    }
    /// 邮件的卡片上点了“标为已读”
    pub fn note_read(&mut self) {
        let Some(note) = self.up().map(|s| s.note.clone()) else { return };
        if !note.demo { for l in &note.letters { self.mark(l, false); } }
        self.fold();
    }
    pub fn note_choose(&mut self, on: bool) {
        if let Some(s) = &mut self.show { s.later = on; }
        self.stay();
    }

    /// 点了系统通知的正文，系统把这句话送回来
    pub fn toast_words(&self, note: &Note) -> String { if !note.is_mail() { "open".into() } else if note.demo { "mail".into() } else { self.mail_words("mail", &note.letters) } }

    /// 系统通知上的按钮：写什么，点了以后系统把后面这句话送回来。演示用的不带按钮，点了也不碰真的数据
    pub fn toast_acts(&self, note: &Note) -> Vec<(&'static str, String)> {
        if note.demo { return vec![]; }
        if note.is_mail() { return vec![(T!("标为已读"), self.mail_words("read", &note.letters))]; }
        let list = note.charges.iter().map(|r| format!("{}|{}", r.subscription, r.charge.day.iso())).collect::<Vec<_>>().join(";");
        let mut acts = vec![];
        if let [r] = &note.charges[..] {
            acts.push((T!("知道了"), "ok"));
            if !r.charge.trial_end { acts.push((T!("已付"), "paid")); }
            acts.extend(self.plan().later(r.charge, self.now()).into_iter().map(|(kind, _)| if kind == Later::TwoHours { (T!("2 小时后"), "two") } else { (T!("明天再提醒"), "tomorrow") }));
        } else {
            acts.push((T!("全部知道了"), "ok"));
        }
        acts.into_iter().map(|(words, what)| (words, format!("{what}|{list}"))).collect()
    }

    /// 点了系统通知。words 是按钮上带的那句话，点在别处的没有
    pub fn clicked(&mut self, words: &str) {
        self.refresh_day();
        let (what, list) = words.split_once('|').unwrap_or((words, ""));
        if matches!(what, "mail" | "read") { return self.mail_clicked(what, list); }
        let list: Vec<_> = list.split(';').filter_map(|x| x.split_once('|').and_then(|(id, day)| Some((Id::parse(id)?, Day::parse(day)?)))).collect();
        if !matches!(what, "ok" | "paid" | "two" | "tomorrow") { return self.orders.push(Order::Home); }
        for &(id, day) in &list {
            let day = Some(day);
            match what {
                "ok" => self.handle(id, day, None),
                "paid" => self.pay(id, day, None),
                _ => {
                    let want = if what == "two" { Later::TwoHours } else { Later::Tomorrow };
                    let Some(charge) = self.db.sub(id).map(|s| s.next(self.today)) else { continue };
                    // 隔了很久才点，已经来不及推迟的，打开面板让人看见
                    let at = self.plan().later(charge, self.now()).into_iter().find(|x| x.0 == want);
                    if let Some((_, at)) = at { self.snooze(id, day, at, None) } else { self.orders.push(Order::Home) }
                }
            }
        }
        if list.is_empty() { self.orders.push(Order::Home); }
    }
}
