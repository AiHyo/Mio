//! 改数据的操作。能反悔的都留一份原样，撤销时只把这几条的这几项改回去，中间变过的别的内容不受影响。
use std::rc::Rc;

use mio_core::T;
use mio_core::card::{self, Card, Kind};
use mio_core::database::{Database, Problem, Settings};
use mio_core::day::{Day, Moment};
use mio_core::id::Id;
use mio_core::language as say;
use mio_core::money;
use mio_core::quick::QuickLine;
use mio_core::reminders::{QUIET_END, Reminder};
use mio_core::subscription::{Cycle, Subscription};
use mio_core::{brands, money::Amount};

use super::mail::Tab;
use super::nav::{Ask, Choice, Draft, Naming, Page, Sheet, Slot, Toast, Where, key};
use super::{App, Order, Paw, Tag, brand, short};
use crate::ui::node::Act;
use crate::ui::parts::Look as Style;

/// 常见的几种，添加时直接列出来
pub const KNOWN_CARDS: [&str; 6] = ["visa", "mastercard", "unionpay", "amex", "jcb", "discover"];
pub fn is_known_card(brand: &str) -> bool { KNOWN_CARDS.contains(&brand) }

impl App {
    // ---- 翻页、提示、确认 ----

    pub fn push(&mut self, at: Where, page: Page) {
        self.hush(at);
        let custom = match page {
            Page::New => self.nav(at).draft.as_ref().is_some_and(|d| !Cycle::PRESETS.contains(&d.sub.cycle)),
            Page::Edit(id) => self.db.sub(id).is_some_and(|s| !Cycle::PRESETS.contains(&s.cycle)),
            Page::Card(id) => self.card(id).is_some_and(|c| !c.brand().is_empty() && !is_known_card(c.brand())),
            Page::Add | Page::Found | Page::Letter(_) => false,
        };
        self.nav_mut(at).go(Sheet::new(page, custom));
        self.over = None;
        self.left_scan(at);
        if page == Page::Add { self.orders.push(Order::Peek); }
        self.aim(at, page);
    }

    /// 新翻开的一页，光标先放到该填的那一格。等页面滑到位再放，不然字和框会错开
    fn aim(&mut self, at: Where, page: Page) {
        let slot = match page {
            Page::Add => Slot::Search,
            Page::New => match &self.nav(at).draft {
                Some(d) if d.sub.name.is_empty() => Slot::Name,
                Some(d) if !d.sub.amount.is_positive() => Slot::Amount,
                _ => return,
            },
            Page::Card(None) => Slot::Tail,
            _ => return,
        };
        self.after(if self.look.calm { 0.0 } else { 0.28 }, Tag::Focus(at), move |a| if a.nav(at).top() == Some(page) { a.nav_mut(at).focus = Some(key((page, slot))); });
    }

    pub fn pop(&mut self, at: Where) {
        self.cancel(Tag::Focus(at));
        self.nav_mut(at).pop();
        self.left_scan(at);
        if self.nav(at).top().is_none() { self.scan.miss = None; }
        if at == Where::Panel && !self.panel.pages.iter().any(|s| matches!(s.page, Page::Letter(_))) { self.close_letter(); }
    }

    /// 点加号：有没填完的就接着填
    pub fn add(&mut self, at: Where) {
        self.hush(at);
        if !(self.nav(at).has_kept() && self.nav_mut(at).resume()) { self.push(at, Page::Add); }
    }
    pub fn add_card(&mut self, at: Where) {
        let nav = self.nav_mut(at);
        (nav.payer, nav.card) = (nav.top(), Some(Card::new("", Some(Kind::Credit), "", "")));
        self.push(at, Page::Card(None));
    }

    pub fn say(&mut self, at: Option<Where>, text: impl Into<String>, undo: Option<Act>) {
        let Some(at) = at else { return };
        self.toasts += 1;
        let time = if undo.is_none() { 3.2 } else { 6.0 };
        self.nav_mut(at).toast = Some(Toast { id: self.toasts, text: text.into(), undo });
        self.after(time, Tag::Toast(at), move |a| a.nav_mut(at).toast = None);
    }
    pub fn hush(&mut self, at: Where) {
        self.cancel(Tag::Toast(at));
        self.nav_mut(at).toast = None;
    }
    pub fn undo_last(&mut self, at: Where) -> bool {
        let Some(undo) = self.nav(at).toast.as_ref().and_then(|t| t.undo.clone()) else { return false };
        self.hush(at);
        undo(self);
        true
    }

    /// 退一步：先收起菜单、确认框，再退一页。没什么可退的返回假
    pub fn back(&mut self, at: Where) -> bool {
        let nav = self.nav_mut(at);
        if nav.menu.take().is_some() || nav.ask.take().is_some() { return true; }
        if nav.pages.is_empty() { return false; }
        self.pop(at);
        true
    }

    /// 收起面板：没填完的留着，下次接着填
    pub fn rest(&mut self) {
        // 趁首页还露着就记下看到了哪些：正收起时才到点的，没人看见
        if self.at_home() { self.reminded(None, None); }
        self.cancel(Tag::Toast(Where::Panel));
        self.cancel(Tag::Focus(Where::Panel));
        self.rest_mail();
        self.panel.rest();
        (self.over, self.stamp) = (None, None);
        if self.timers.iter().any(|t| t.1 == Tag::Save) { self.save(); }
    }

    // ---- 存 ----

    /// 日期变了、唤醒了、换时区了
    pub fn refresh_day(&mut self) {
        self.today = Day::of(self.now(), &*self.zone);
        // 试用早就转成正常扣款的，从下一期起当普通订阅
        let mut all = self.db.subscriptions.clone();
        for s in &mut all { s.graduate(self.today, &self.db.settings.default_leads(s.cycle, true), self.db.settings.default_leads(s.cycle, false)); }
        if all != self.db.subscriptions {
            self.db.subscriptions = all;
            self.save();
        }
    }

    pub fn save(&mut self) {
        self.cancel(Tag::Save);
        match self.store.save(&self.db, self.today) {
            Ok(()) => {
                self.saved = true;
                self.after(1.6, Tag::Saved, |a| a.saved = false);
            }
            Err(e) => {
                self.saved = false;
                // 磁盘可能只是一时写不了，过会儿再试；退出前也会再试一次
                self.after(30.0, Tag::Save, Self::save);
                let text = T!("没有存上：%@", &e.to_string());
                // 晚一步说，免得被紧跟着的“已添加”盖掉
                self.after(0.0, Tag::Trouble, move |a| for at in [Where::Panel, Where::Window] { a.say(Some(at), text.clone(), None); });
            }
        }
    }

    /// soon 是还在打字，稍等一下再存
    pub(super) fn changed(&mut self, soon: bool) {
        self.edited = true;
        if soon { self.after(0.6, Tag::Save, Self::save); } else { self.save(); }
    }

    pub fn change(&mut self, id: Id, soon: bool, edit: impl FnOnce(&mut Subscription)) {
        let Some(old) = self.db.sub(id).cloned() else { return };
        let mut s = old.clone();
        edit(&mut s);
        if s == old { return; }
        let (now, zone) = (self.now(), self.zone.clone());
        let plan = self.plan_in(&*zone);
        // 因为这一改才到点的，改的人就在眼前，不用再弹。本来就该弹的不受影响
        if plan.due(&[old], now).is_empty() && let Some(r) = plan.due(std::slice::from_ref(&s), now).first() { plan.tell(&mut s, r, now, None); }
        *self.db.sub_mut(id).unwrap() = s;
        self.changed(soon);
    }

    pub fn set(&mut self, edit: impl FnOnce(&mut Settings)) {
        let old = self.db.settings.clone();
        edit(&mut self.db.settings);
        if self.db.settings == old { return; }
        say::choose(&self.db.settings, &self.languages);
        self.changed(false);
    }

    /// 这些提醒送到了。不写是哪些，就是现在该弹的全部。popped 是弹出来的那一天，在面板里看到的不写
    pub fn reminded(&mut self, list: Option<&[Reminder]>, popped: Option<Day>) {
        let (now, zone) = (self.now(), self.zone.clone());
        let plan = self.plan_in(&*zone);
        let mut all = self.db.subscriptions.clone();
        let due = plan.due(&all, now);
        for r in list.unwrap_or(&due) { if let Some(s) = all.iter_mut().find(|s| s.id == r.subscription) { plan.tell(s, r, now, popped); } }
        if all != self.db.subscriptions {
            self.db.subscriptions = all;
            self.edited = true;
            self.save();
        }
    }

    fn undo(&self, ids: &[Id], put: impl Fn(&mut Subscription, &Subscription) + 'static) -> Act {
        let before: Vec<_> = self.subs().iter().filter(|s| ids.contains(&s.id)).cloned().collect();
        Rc::new(move |a| {
            for old in &before { if let Some(s) = a.db.sub_mut(old.id) { put(s, old); } }
            a.changed(false);
        })
    }

    // ---- 订阅 ----

    /// due 是通知所属的那一期；日期后来改过的，旧通知就不再起作用
    pub(super) fn current(&self, id: Id, due: Option<Day>) -> Option<&Subscription> { self.db.sub(id).filter(|s| s.ended.is_none() && due.is_none_or(|d| d == s.next(self.today).day)) }

    pub fn handle(&mut self, id: Id, due: Option<Day>, at: Option<Where>) {
        let Some(next) = self.current(id, due).map(|s| s.next(self.today)) else { return };
        let back = self.undo(&[id], |s, old| (s.handled, s.snooze) = (old.handled, old.snooze));
        self.change(id, false, |s| (s.handled, s.snooze) = (Some(next.day), None));
        self.smile(1.5);
        self.say(at, if next.trial_end { T!("试用到期前不再提醒") } else { T!("这一期不再提醒") }, Some(back));
    }

    /// 这一期的钱已经付了。和“知道了”不同：不再算进合计，直接看下一期
    pub fn pay(&mut self, id: Id, due: Option<Day>, at: Option<Where>) {
        let Some(charge) = self.db.sub(id).and_then(|s| s.payable(self.today, due)) else { return };
        let back = self.undo(&[id], |s, old| s.paid = old.paid);
        self.change(id, false, |s| s.pay(charge));
        self.smile(1.9);
        self.say(at, T!("%@这期已付", &say::date(charge.day, self.today)), Some(back));
    }
    pub fn unpay(&mut self, id: Id) { self.change(id, false, |s| s.paid = None); }

    /// 猫先盖个章，再真的去做。这半秒里再点也不算，免得连点两下标到补上来的下一条
    pub fn press(&mut self, id: Id, paw: Paw, at: impl Into<Option<Where>>) {
        if self.stamp.is_some() { return; }
        let at = at.into();
        self.stamp = Some((id, paw));
        let due = self.db.sub(id).and_then(|s| if paw == Paw::Paid { s.payable(self.today, None) } else { Some(s.next(self.today)) }).map(|c| c.day);
        self.after(if self.look.calm { 0.1 } else { 0.36 }, Tag::Stamp, move |a| {
            a.stamp = None;
            if paw == Paw::Paid { a.pay(id, due, at); } else { a.handle(id, due, at); }
        });
    }

    pub fn snooze(&mut self, id: Id, due: Option<Day>, until: Moment, at: Option<Where>) {
        let Some(next) = self.current(id, due).map(|s| s.next(self.today)) else { return };
        let back = self.undo(&[id], |s, old| s.snooze = old.snooze);
        self.change(id, false, |s| s.snooze = Some(mio_core::subscription::Snooze { due: next.day, until }));
        let day = Day::of(until, &*self.zone);
        self.say(at, T!("%@ %@ 再提醒", &say::relative(day - self.today), &say::clock(until, &*self.zone)), Some(back));
    }

    /// 新建订阅的起点：默认货币、默认提前天数
    pub fn draft(&self, name: &str, icon: Option<&str>, line: Option<&QuickLine>) -> Draft {
        let cycle = line.map_or(Cycle::MONTHLY, |l| l.cycle);
        let day = line.and_then(|l| l.day);
        let currency = line.and_then(|l| l.currency).map_or_else(|| self.usual_currency(), Into::into);
        let mut sub = Subscription::new(name, line.and_then(|l| l.amount).unwrap_or_default(), &currency, cycle, day.unwrap_or(self.today), self.settings().default_leads(cycle, false));
        sub.icon = icon.or_else(|| line.and_then(|l| l.brand)).map(Into::into);
        sub.month_day = line.and_then(|l| l.month_day);
        Draft::new(sub, day.is_some())
    }
    pub fn start(&mut self, draft: Draft, at: Where) {
        self.nav_mut(at).draft = Some(draft);
        self.push(at, Page::New);
    }

    pub fn is_ready(&self, at: Where) -> bool { self.nav(at).draft.as_ref().is_some_and(|d| d.dated && d.cycled && d.priced && d.sub.is_complete()) }

    /// 点了“添加”
    pub fn finish(&mut self, at: Where) {
        if !self.is_ready(at) { return; }
        let d = self.nav_mut(at).draft.take().unwrap();
        let (mut s, row) = (d.sub, d.row);
        s.name = s.name.trim().into();
        s.since = Some(self.now());
        // 草稿收着的时候，那张卡可能删掉了
        s.card = self.card(s.card).map(|c| c.id);
        let (id, name) = (s.id, s.name.clone());
        self.db.subscriptions.push(s);
        self.changed(false);
        self.smile(1.9);
        let nav = self.nav_mut(at);
        if let Some(f) = row.and_then(|i| nav.found.get_mut(i)) { f.added = true; }
        // 一张截图里有好几个的，加完一个回到那张单子上接着加
        if row.is_some() && nav.found.iter().any(|f| !f.added) { nav.pop(); } else {
            nav.wipe();
            nav.reveal = Some(key(id));
        }
        if at == Where::Panel {
            self.close_letter();
            self.tab = Tab::Subs;
        }
        self.manage.ended = false;
        self.say(Some(at), T!("已添加 %@", &name), Some(Rc::new(move |a| {
            a.db.subscriptions.retain(|s| s.id != id);
            if let Some(f) = row.and_then(|i| a.nav_mut(at).found.get_mut(i)) { f.added = false; }
            a.changed(false);
        })));
    }

    /// 改的是新建的草稿，还是存着的那条
    pub fn edit(&mut self, at: Where, page: Page, soon: bool, edit: impl FnOnce(&mut Subscription)) {
        match page {
            Page::Edit(id) => self.change(id, soon, edit),
            _ => if let Some(d) = &mut self.nav_mut(at).draft { edit(&mut d.sub); }
        }
    }
    pub fn editing(&self, at: Where, page: Page) -> Option<&Subscription> { if let Page::Edit(id) = page { self.db.sub(id) } else { self.nav(at).draft.as_ref().map(|d| &d.sub) } }

    /// 名字、金额、间隔这几格里打的字
    pub fn typed(&mut self, at: Where, page: Page, slot: Slot, text: &str) {
        let new = page == Page::New;
        if let Some(s) = self.nav_mut(at).sheet_mut(page) { s.put(slot, text); }
        match slot {
            Slot::Name if new || !text.trim().is_empty() => self.edit(at, page, true, |s| {
                s.icon = brands::matching(text).map(|b| b.key.into());
                s.name = text.into();
            }),
            Slot::Amount => match money::parse(text) {
                Some(v) => self.edit(at, page, true, |s| s.amount = v),
                None if new => self.edit(at, page, true, |s| s.amount = Amount::ZERO),
                None => {}
            },
            Slot::Count => if let Ok(n) = text.trim().parse::<i64>()
                && (1..=99).contains(&n)
                && let Some(unit) = self.editing(at, page).map(|s| s.cycle.unit)
            {
                self.set_cycle(at, page, Cycle::new(n, unit), true);
            },
            _ => {}
        }
    }
    /// 离开那一格：没填对的恢复成存着的。新建时填错的金额先留着，让人看见错在哪
    pub fn left(&mut self, at: Where, page: Page, slot: Slot) {
        let wrong = page == Page::New && slot == Slot::Amount && self.editing(at, page).is_some_and(|s| !s.amount.is_positive());
        if !wrong && let Some(s) = self.nav_mut(at).sheet_mut(page) { s.clear(slot); }
    }

    pub fn set_cycle(&mut self, at: Where, page: Page, c: Cycle, soon: bool) {
        let (today, now, settings) = (self.today, self.now(), self.db.settings.clone());
        self.edit(at, page, soon, |s| if s.cycle != c {
            s.set_cycle(c, today, now);
            s.leads = settings.default_leads(c, s.trial);
        });
        if page == Page::New && let Some(d) = &mut self.nav_mut(at).draft { d.cycled = true; }
    }
    pub fn set_date(&mut self, at: Where, page: Page, day: Day) {
        let now = self.now();
        self.edit(at, page, false, |s| s.set_date(day, now));
        let nav = self.nav_mut(at);
        if page == Page::New && let Some(d) = &mut nav.draft { d.dated = true; }
        nav.menu = None;
    }
    pub fn set_trial(&mut self, at: Where, page: Page, on: bool) {
        let (today, now, settings) = (self.today, self.now(), self.db.settings.clone());
        self.edit(at, page, false, |s| {
            s.set_trial(on, today, now);
            s.leads = settings.default_leads(s.cycle, on);
        });
    }
    pub fn set_currency(&mut self, at: Where, page: Page, code: &str) {
        self.edit(at, page, false, |s| s.currency = code.into());
        if page == Page::New && let Some(d) = &mut self.nav_mut(at).draft { (d.priced, d.chosen) = (true, Some(code.into())); }
        if self.editing(at, page).is_some_and(|s| s.amount.is_positive()) && let Some(x) = self.nav_mut(at).sheet_mut(page) { x.clear(Slot::Amount); }
    }
    pub fn toggle_lead(&mut self, at: Where, page: Page, d: i64) { self.edit(at, page, false, |s| toggle(&mut s.leads, d)); }

    pub fn unsubscribe(&mut self, id: Id, at: Where) {
        let Some(saved) = self.db.sub(id).map(|s| money::text(s.per_year(), &s.currency)) else { return };
        let (back, today) = (self.undo(&[id], |s, old| (s.ended, s.snooze) = (old.ended, old.snooze)), self.today);
        self.change(id, false, |s| (s.ended, s.snooze) = (Some(today), None));
        self.leave(at, id);
        self.smile(1.9);
        self.say(Some(at), T!("一年少花 %@", &saved), Some(back));
    }
    pub fn revive(&mut self, id: Id, at: Where) {
        let Some(name) = self.db.sub(id).map(|s| s.name.clone()) else { return };
        let (back, now) = (self.undo(&[id], |s, old| (s.ended, s.handled, s.snooze, s.told, s.since) = (old.ended, old.handled, old.snooze, old.told, old.since)), self.now());
        self.change(id, false, |s| s.revive(now));
        self.leave(at, id);
        self.smile(1.5);
        self.say(Some(at), T!("%@ 已重新启用", &name), Some(back));
    }
    fn leave(&mut self, at: Where, id: Id) { self.nav_mut(at).pages.retain(|s| s.page != Page::Edit(id)); }

    pub fn delete(&mut self, id: Id, at: Where) {
        let Some(name) = self.db.sub(id).map(|s| s.name.clone()) else { return };
        for w in [Where::Panel, Where::Window] { self.nav_mut(w).forget(|p| p == Page::Edit(id)); }
        self.db.subscriptions.retain(|s| s.id != id);
        self.changed(false);
        self.say(Some(at), T!("已删除 %@", &name), None);
    }

    pub fn ask_unsubscribe(&mut self, id: Id, at: Where) {
        let Some(s) = self.db.sub(id) else { return };
        let mut choices = vec![Choice::new(T!("是，已经退订了"), Style::Primary, move |a| a.unsubscribe(id, at))];
        if let Some(b) = brand(s) && let Some(link) = b.manage { choices.push(Choice::new(T!("去 %@ 官网退订", b.title), Style::Plain, move |a| a.orders.push(Order::Visit(link.into()))).out()); }
        choices.push(Choice::new(T!("还没退订"), Style::Plain, |_| {}));
        let title = T!("已经退订 %@ 了吗？", &s.name);
        self.ask(at, Ask { title, text: T!("Mio 不能替你退订，要先在官网完成。标记后不再提醒，记录会留在“已退订”里，随时能恢复。").into(), cat: true, choices });
    }
    pub fn ask_delete(&mut self, id: Id, at: Where) {
        let Some(s) = self.db.sub(id) else { return };
        let text = if s.ended.is_some() { T!("这条记录会被永久删除，不能恢复。") } else { T!("删除后不能恢复，适合删掉加错的。如果只是不续了，用“标记为已退订”更好。") };
        let title = T!("删除 %@？", &s.name);
        self.ask(at, Ask { title, text: text.into(), cat: false, choices: vec![Choice::new(T!("取消"), Style::Plain, |_| {}), Choice::new(T!("永久删除"), Style::Kill, move |a| a.delete(id, at))] });
    }
    pub(super) fn ask(&mut self, at: Where, ask: Ask) {
        let nav = self.nav_mut(at);
        (nav.menu, nav.ask) = (None, Some(ask));
    }

    // ---- 分组 ----

    /// 点一个分组，再点取消
    pub fn choose_group(&mut self, at: Where, page: Page, name: &str) {
        let same = self.group_of(at, page) == name;
        self.set_group(at, page, if same { "" } else { name }, false);
        if let Some(s) = self.nav_mut(at).sheet_mut(page) { s.naming = None; }
    }
    pub fn group_of(&self, at: Where, page: Page) -> &str {
        match page {
            Page::Card(id) => self.paper(at, id).map_or("", Card::group),
            _ => self.editing(at, page).map_or("", |s| &s.group),
        }
    }
    fn set_group(&mut self, at: Where, page: Page, name: &str, soon: bool) {
        if let Page::Card(id) = page { self.edit_card(at, id, soon, |c| c.set_group(name)); } else { self.edit(at, page, soon, |s| s.group = name.into()); }
    }
    /// 当场写个新的。边写边算数，写完直接点“添加”、收起面板都不会丢
    pub fn start_group(&mut self, at: Where, page: Page) {
        let old = self.group_of(at, page).to_owned();
        let mut names = if let Page::Card(_) = page { self.card_groups() } else { self.groups() };
        if !old.is_empty() && !names.contains(&old) { names.push(old.clone()); }
        if let Some(s) = self.nav_mut(at).sheet_mut(page) { s.naming = Some(Naming { old, names, text: String::new() }); }
        self.nav_mut(at).focus = Some(key((page, Slot::Group)));
    }
    pub fn name_group(&mut self, at: Where, page: Page, text: &str) {
        let Some(n) = self.nav_mut(at).sheet_mut(page).and_then(|s| s.naming.as_mut()) else { return };
        n.text = short(text);
        let name = if n.text.trim().is_empty() { n.old.clone() } else { n.text.trim().to_owned() };
        self.set_group(at, page, &name, true);
    }
    /// keep 为假是不要了，退回原来选着的
    pub fn end_group(&mut self, at: Where, page: Page, keep: bool) {
        let Some(n) = self.nav_mut(at).sheet_mut(page).and_then(|s| s.naming.take()) else { return };
        if !keep { self.set_group(at, page, &n.old, false); }
    }

    /// 改名：cards 是银行卡的分组，不然是订阅的
    pub fn rename_group(&mut self, cards: bool, old: &str, new: &str) {
        if cards { for c in self.db.cards.iter_mut().filter(|c| c.group() == old) { c.set_group(new); } } else { for s in self.db.subscriptions.iter_mut().filter(|s| s.group == old) { s.group = new.into(); } }
        self.changed(false);
    }
    pub fn dissolve(&mut self, cards: bool, name: &str, at: Where) {
        let group = name.to_owned();
        let back: Act = if cards {
            let ids: Vec<Id> = self.db.cards.iter().filter(|c| c.group() == name).map(|c| c.id).collect();
            Rc::new(move |a| {
                for c in a.db.cards.iter_mut().filter(|c| ids.contains(&c.id) && c.group().is_empty()) { c.set_group(&group); }
                a.changed(false);
            })
        } else {
            let ids: Vec<Id> = self.subs().iter().filter(|s| s.group == name).map(|s| s.id).collect();
            self.undo(&ids, |s, old| if s.group.is_empty() { s.group.clone_from(&old.group); })
        };
        self.rename_group(cards, name, "");
        self.say(Some(at), T!("已解散“%@”", name), Some(back));
    }
    pub fn finish_rename(&mut self, keep: bool) {
        let Some((cards, old, new)) = self.manage.renaming.take() else { return };
        let new = new.trim();
        if keep && !new.is_empty() && new != old { self.rename_group(cards, &old, new); }
    }

    // ---- 银行卡 ----

    /// 正在新建的那张，或者存着的
    pub fn paper(&self, at: Where, id: Option<Id>) -> Option<&Card> { if id.is_some() { self.card(id) } else { self.nav(at).card.as_ref() } }
    pub fn edit_card(&mut self, at: Where, id: Option<Id>, soon: bool, edit: impl FnOnce(&mut Card)) {
        let Some(id) = id else {
            if let Some(c) = &mut self.nav_mut(at).card { edit(c); }
            return;
        };
        let Some(c) = self.db.cards.iter_mut().find(|c| c.id == id) else { return };
        let old = c.clone();
        edit(c);
        if *c != old { self.changed(soon); }
    }

    /// 卡片页上打的字：自己写的种类、末四位
    pub fn typed_card(&mut self, at: Where, id: Option<Id>, slot: Slot, text: &str) {
        let page = Page::Card(id);
        let had = self.paper(at, id).map(|c| (c.brand().to_owned(), c.last4().to_owned()));
        let Some((brand, last4)) = had else { return };
        if slot == Slot::Tail {
            // 打进来的一个数字都没有，就当没打过，别把原来的也清掉
            let digits = card::tail(text);
            let before = self.nav(at).sheet(page).and_then(|s| s.typed(slot)).unwrap_or(&last4).to_owned();
            let digits = if digits.is_empty() && !text.is_empty() { before } else { digits };
            if let Some(s) = self.nav_mut(at).sheet_mut(page) { s.put(slot, digits.clone()); }
            // 正在改的，凑够四位再存
            if digits != last4 && (id.is_none() || digits.len() == 4 || digits.is_empty() && !brand.is_empty()) { self.edit_card(at, id, true, |c| c.set_last4(&digits)); }
        } else {
            let safe = short(&card::safe(text));
            if let Some(s) = self.nav_mut(at).sheet_mut(page) { s.put(slot, safe.clone()); }
            let name = safe.trim();
            if (id.is_none() || !name.is_empty()) && name != brand { self.edit_card(at, id, true, |c| c.set_brand(name)); }
        }
    }

    /// 选种类。空着是自己写
    pub fn choose_brand(&mut self, at: Where, id: Option<Id>, known: Option<&str>) {
        let page = Page::Card(id);
        if let Some(s) = self.nav_mut(at).sheet_mut(page) {
            s.custom = known.is_none();
            s.clear(Slot::Name);
        }
        match known {
            Some(k) => self.edit_card(at, id, false, |c| {
                c.set_brand(k);
                if id.is_none() && c.kind.is_none() { c.kind = Some(Kind::Credit); }
            }),
            None => {
                if id.is_none() {
                    self.edit_card(at, id, false, |c| {
                        c.kind = None;
                        c.set_brand("");
                    });
                }
                self.nav_mut(at).focus = Some(key((page, Slot::Name)));
            }
        }
    }

    /// 存下新卡，顺手选给要加它的那个订阅
    pub fn finish_card(&mut self, at: Where) {
        let Some(mut c) = self.nav(at).card.clone().filter(Card::is_complete) else { return };
        let name = c.brand().trim().to_owned();
        c.set_brand(&name);
        let n = self.db.cards.len();
        self.pop(at);
        let id = self.keep_card(&c);
        let new = self.db.cards.len() > n;
        match self.nav(at).payer {
            Some(page @ Page::New) => self.edit(at, page, false, |s| s.card = Some(id)),
            Some(Page::Edit(s)) if self.db.sub(s).is_some() => self.change(s, false, |s| s.card = Some(id)),
            _ if new => self.say(Some(at), T!("已添加 %@", &say::card(&c)), Some(Rc::new(move |a| a.drop_card(id)))),
            _ => self.say(Some(at), T!("已经有这张卡了"), None),
        }
    }
    /// 存下一张卡，返回它的编号。已经有的就是原来那张
    pub fn keep_card(&mut self, c: &Card) -> Id {
        let id = self.db.keep(c);
        self.changed(false);
        id
    }

    /// 这个订阅用这张卡付
    pub fn pay_with(&mut self, id: Id, card: Id, at: Where) {
        let Some(name) = self.db.sub(id).map(|s| s.name.clone()) else { return };
        // 后来又选了别的卡的，不动它
        let back = self.undo(&[id], move |s, old| if s.card == Some(card) { s.card = old.card; });
        self.change(id, false, |s| s.card = Some(card));
        self.say(Some(at), T!("已记下，%@ 用这张付", &name), Some(back));
    }

    fn drop_card(&mut self, id: Id) {
        for w in [Where::Panel, Where::Window] { self.nav_mut(w).forget(|p| p == Page::Card(Some(id))); }
        self.db.cards.retain(|c| c.id != id);
        for s in self.db.subscriptions.iter_mut().filter(|s| s.card == Some(id)) { s.card = None; }
        self.changed(false);
    }
    pub fn delete_card(&mut self, id: Id, at: Where) {
        let Some(i) = self.db.cards.iter().position(|c| c.id == id) else { return };
        let (c, users) = (self.db.cards[i].clone(), self.subs().iter().filter(|s| s.card == Some(id)).map(|s| s.id).collect::<Vec<_>>());
        self.drop_card(id);
        self.say(Some(at), T!("已删除 %@", &say::card(&c)), Some(Rc::new(move |a| {
            if a.db.card(id).is_some() { return; }
            a.db.cards.insert(i.min(a.db.cards.len()), c.clone());
            // 这中间选了别的卡的，不动它
            for s in a.db.subscriptions.iter_mut().filter(|s| users.contains(&s.id) && s.card.is_none()) { s.card = Some(id); }
            a.changed(false);
        })));
    }
    pub fn ask_delete_card(&mut self, id: Id, at: Where) {
        let Some(c) = self.db.card(id) else { return };
        let n = self.subs().iter().filter(|s| s.card == Some(id)).count();
        let text = if n == 0 { T!("没有订阅在用").into() } else { T!("%d 个订阅记着这张卡，删除后会空着。订阅和提醒都不受影响。", n) };
        let title = T!("删除 %@？", &say::card(c));
        self.ask(at, Ask { title, text, cat: false, choices: vec![Choice::new(T!("取消"), Style::Plain, |_| {}), Choice::new(T!("删除"), Style::Kill, move |a| a.delete_card(id, at))] });
    }

    // ---- 设置 ----

    pub fn toggle_default(&mut self, kind: &'static str, d: i64) { self.set(|s| toggle(s.leads.entry(kind.into()).or_default(), d)); }
    /// 夜间不打扰时，提醒时间不能落在夜里
    pub fn set_quiet(&mut self, on: bool) {
        self.set(|s| {
            s.quiet = on;
            if on && s.remind_at < QUIET_END { s.remind_at = 540; }
        });
    }

    pub fn smile(&mut self, seconds: f64) {
        self.joyful = true;
        self.after(seconds, Tag::Joy, |a| a.joyful = false);
    }

    // ---- 备份 ----

    pub(super) fn export(&self) -> String {
        let mut copy = self.db.clone();
        copy.settings.mail_account = None;
        copy.encode()
    }

    /// 写全了才换上去，写到一半出错也不碰原来的那份
    pub fn export_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let temp = path.with_file_name(format!("{}.{}", path.file_name().unwrap_or_default().to_string_lossy(), Id::new()));
        let mut file = std::fs::File::create_new(&temp)?;
        let done = file.write_all(self.export().as_bytes()).and_then(|()| file.sync_all());
        drop(file);
        done.and_then(|()| std::fs::rename(&temp, path)).inspect_err(|_| { let _ = std::fs::remove_file(&temp); })
    }

    /// 选好了一份备份。看得懂的先问一句，再替换
    pub fn offer(&mut self, data: &[u8], at: Where) {
        match Database::decode(data) {
            Ok(new) => {
                let text = T!("备份里有 %d 个，现在有 %d 个。替换前会先把现在的留一份。", new.subscriptions.len(), self.subs().len());
                self.ask(at, Ask { title: T!("用备份替换现在的订阅？").into(), text, cat: false, choices: vec![Choice::new(T!("取消"), Style::Plain, |_| {}), Choice::new(T!("替换"), Style::Primary, move |a| a.restore(new.clone(), at))] });
            }
            Err(Problem::Newer) => self.say(Some(at), T!("这份备份来自更新版本的 Mio，请先更新"), None),
            Err(Problem::Broken(_)) => self.say(Some(at), T!("这不是 Mio 的备份文件"), None),
        }
    }
    /// 替换现有的订阅和设置；邮箱的连接保持不变
    fn restore(&mut self, mut new: Database, at: Where) {
        new.settings.mail_account.clone_from(&self.db.settings.mail_account);
        // 真的存进去了，才换掉现在的
        let kept = self.store.keep_copy(&self.db, &format!("before-import-{}.json", self.now())).and_then(|()| self.store.save(&new, self.today));
        if let Err(e) = kept { return self.say(Some(at), T!("没有导入成功：%@", &e.to_string()), None); }
        self.db = new;
        say::choose(&self.db.settings, &self.languages);
        self.set_primary_only(self.settings().primary_only);
        self.changed(false);
        // 开着的编辑页、撤销、卡片说的都是换掉之前的事，不能再动新的数据。没填完的新建留着
        for w in [Where::Panel, Where::Window] {
            self.hush(w);
            self.cancel(Tag::Focus(w));
            self.nav_mut(w).forget(|p| matches!(p, Page::Edit(_) | Page::Card(Some(_))));
        }
        self.cancel(Tag::Stamp);
        (self.stamp, self.manage.renaming) = (None, None);
        self.fold();
        self.say(Some(at), T!("已导入 %d 个订阅", self.subs().len()), None);
    }
}

fn toggle(list: &mut Vec<i64>, d: i64) {
    if list.contains(&d) { list.retain(|x| *x != d); } else { list.push(d); }
    list.sort_unstable_by(|a, b| b.cmp(a));
}
