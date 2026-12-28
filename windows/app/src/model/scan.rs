//! 从账单截图填订阅：谁在看、看出来了什么、接着翻到哪一页。取图、看图由外壳去办。
use mio_core::bills::{Bill, Offer};
use mio_core::card::Card;
use mio_core::subscription::{Cycle, Subscription};
use mio_core::{T, brands};

use super::mail::Tab;
use super::nav::{Ask, Choice, Draft, Found, Page, Slot, Where};
use super::{App, Order, Tag, slow};
use crate::art::motion::now;
use crate::ui::parts::Look as Style;

/// 看完一张图的结果
#[derive(Clone, Debug)]
pub enum Seen {
    Bills(Vec<Bill>),
    /// 这台电脑没装文字识别
    Blind,
    Failed,
}

/// 上一张为什么没填成
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Miss {
    Nothing,
    Blind,
    Failed,
}

/// 用系统的截图框账单。写着的那几个字先替人收着
#[derive(Clone, PartialEq, Debug)]
pub struct Snip {
    pub at: Where,
    /// 是从添加页点的：没截的话回到那一页
    pub back: bool,
    query: String,
}

#[derive(Default)]
pub struct Scanner {
    /// 正在看，结果交给哪边
    pub reading: Option<Where>,
    pub snip: Option<Snip>,
    pub miss: Option<Miss>,
    /// 剪贴板里有张没看过的图。只看有没有，不读内容
    pub clip: bool,
    /// 拖着图停在哪边上面
    pub over: Option<Where>,
    /// 刚照截图填好，填上的几格正亮着
    pub lit: bool,
    /// 第几张。停下、重来都加一，旧的那张回来晚了就不算数
    turn: usize,
    began: f64,
    /// 面板收着的时候看完的，有话要说
    landed: Option<Seen>,
}

impl App {
    /// 这会儿能不能收图：订阅列表和添加页可以，填到一半的不行，免得盖掉
    pub fn takes_picture(&self, at: Where) -> bool {
        let nav = self.nav(at);
        nav.ask.is_none() && match nav.top() { None => at == Where::Window || self.tab == Tab::Subs, page => page == Some(Page::Add) }
    }
    pub fn paste_picture(&mut self, at: Where) { if self.takes_picture(at) { self.orders.push(Order::Paste(at)); } }

    /// 请系统来截图，截好了直接看
    pub fn snip(&mut self, at: Where) {
        self.stop_scan();
        // 又点了一次：还记着头一次是从哪来的
        if let Some(s) = &self.scan.snip { return self.orders.push(Order::Snip(s.at)); }
        let back = self.nav(at).top() == Some(Page::Add);
        self.scan.snip = Some(Snip { at, back, query: if back { std::mem::take(&mut self.nav_mut(at).query) } else { String::new() } });
        self.orders.push(Order::Snip(at));
    }
    /// 截图那边完事了。没截的话，从哪来回哪去；要重新打开面板的返回真
    pub fn unsnip(&mut self, taken: bool) -> Option<Where> {
        let s = self.scan.snip.take()?;
        if !taken && !s.back { return None; }
        self.panel_only(s.at);
        if self.nav(s.at).top() != Some(Page::Add) { self.push(s.at, Page::Add); }
        // 截好了就看图去了，搜到一半的字先收着，下次打开还在
        if taken && s.at == Where::Panel { self.panel.set_aside(s.query); } else { self.nav_mut(s.at).query = s.query; }
        Some(s.at)
    }
    /// 刚打开的面板上只留添加这一页，原来没填完的先收好
    fn panel_only(&mut self, at: Where) {
        if at == Where::Window { return; }
        self.tab = Tab::Subs;
        if self.panel.top() != Some(Page::Add) { self.panel.rest(); }
    }

    /// 拿到图了，开始看。返回这是第几张
    pub fn start_scan(&mut self, at: Where) -> usize {
        self.stop_scan();
        self.hush(at);
        self.panel_only(at);
        if self.nav(at).top() != Some(Page::Add) { self.push(at, Page::Add); }
        (self.scan.reading, self.scan.began, self.scan.landed, self.scan.clip) = (Some(at), now(), None, false);
        self.scan.turn
    }
    pub fn stop_scan(&mut self) {
        if self.scan.reading.take().is_some() { self.orders.push(Order::Halt(self.scan.turn)); }
        self.scan.turn += 1;
        self.scan.miss = None;
        self.cancel(Tag::Scan);
    }
    /// 翻去了别的页，就是不要了
    pub(super) fn left_scan(&mut self, at: Where) { if self.scan.reading == Some(at) && self.nav(at).top() != Some(Page::Add) { self.stop_scan(); } }

    /// 看完了。太快了会一闪而过，至少露半秒
    pub fn seen(&mut self, turn: usize, seen: Seen) {
        if turn != self.scan.turn { return; }
        let wait = (self.scan.began - now()) / slow() + 0.5;
        self.after(wait.max(0.0), Tag::Scan, move |a| {
            let Some(at) = a.scan.reading.take() else { return };
            a.orders.push(Order::Halt(turn));
            if a.nav(at).top() == Some(Page::Add) { a.deliver(&seen, at); } else { a.land(&seen); }
        });
    }

    /// 面板收着的时候看完的。认出来的先当草稿收好，等人回来
    fn land(&mut self, seen: &Seen) {
        self.forget_glance();
        match seen {
            Seen::Bills(b) if b.len() > 1 => self.panel.keep(Page::Found, None, b.iter().cloned().map(Found::new).collect()),
            Seen::Bills(b) if b.first().is_some_and(|b| !b.stopped) => {
                let d = self.draft_from(&b[0], None);
                self.panel.keep(Page::New, Some(d), vec![]);
            }
            _ => self.scan.landed = Some(seen.clone()),
        }
    }
    /// 打开面板时先接着看账单。没有这回事就返回假
    pub(super) fn resume_scan(&mut self) -> bool {
        let landed = self.scan.landed.take();
        if landed.is_none() && self.scan.reading != Some(Where::Panel) { return false; }
        self.push(Where::Panel, Page::Add);
        if let Some(s) = landed { self.deliver(&s, Where::Panel); }
        true
    }

    /// 什么都还没保存，只是把“新建订阅”那页填好
    fn deliver(&mut self, seen: &Seen, at: Where) {
        self.nav_mut(at).found.clear();
        let bills = match seen {
            Seen::Bills(b) => b,
            Seen::Blind => return self.scan.miss = Some(Miss::Blind),
            Seen::Failed => return self.scan.miss = Some(Miss::Failed),
        };
        match &bills[..] {
            [] => self.scan.miss = Some(Miss::Nothing),
            [b] if b.stopped => {
                let b = b.clone();
                let choices = vec![Choice::new(T!("还是要记"), Style::Plain, move |a| a.fill_from(&b, None, at)), Choice::new(T!("不用记了"), Style::Primary, |_| {})];
                self.ask(at, Ask { title: T!("这个订阅不会再扣款了").into(), text: T!("页面上写着已经取消，或者关掉了自动续费。").into(), cat: false, choices });
            }
            [b] => self.fill_from(b, None, at),
            _ => {
                self.nav_mut(at).found = bills.iter().cloned().map(Found::new).collect();
                self.push(at, Page::Found);
            }
        }
    }
    /// row 是单子上的第几个
    pub fn fill_from(&mut self, b: &Bill, row: Option<usize>, at: Where) {
        let d = self.draft_from(b, row);
        self.start(d, at);
        self.scan.lit = true;
        self.after(2.0, Tag::Lit, |a| a.scan.lit = false);
    }

    /// 认出来几项填几项，没把握的空着
    fn draft_from(&self, b: &Bill, row: Option<usize>) -> Draft {
        let cycle = b.cycle.unwrap_or(Cycle::MONTHLY);
        let currency = b.currency.map_or_else(|| self.usual_currency(), Into::into);
        let mut sub = Subscription::new(&b.name, b.amount.unwrap_or_default(), &currency, cycle, b.day.unwrap_or(self.today), self.settings().default_leads(cycle, b.trial));
        sub.icon = b.brand.or_else(|| brands::matching(&b.name).map(|x| x.key)).map(Into::into);
        (sub.month_day, sub.trial) = (b.month_day, b.trial);
        if let [c] = &b.cards[..] { sub.card = self.db.card_like(c).map(|c| c.id); }
        let priced = b.currency.is_some() || b.amount.is_none() && b.amounts.is_empty();
        Draft { cycled: b.cycle.is_some(), priced, bill: Some(b.clone()), row, ..Draft::new(sub, b.day.is_some()) }
    }

    /// 还差哪几样没填
    pub fn missing(&self, d: &Draft) -> Vec<&'static str> {
        let s = &d.sub;
        [(s.name.trim().is_empty(), T!("名称")), (!s.amount.is_positive(), T!("金额")), (!d.priced && s.amount.is_positive(), T!("货币")), (!d.cycled, T!("扣款周期")), (!d.dated, T!("扣款日"))].into_iter().filter(|x| x.0).map(|x| x.1).collect()
    }

    /// 点了页面上的一个金额。货币和周期都跟着它走；它没写的，不能沿用上一个金额带来的，还得自己选
    pub fn take_offer(&mut self, at: Where, o: Offer) {
        let Some(d) = self.nav(at).draft.clone() else { return };
        let several = d.bill.as_ref().is_some_and(|b| b.amounts.iter().any(|x| x.cycle.is_some()));
        let code = o.currency.map(str::to_owned).or(d.chosen);
        if let Some(d) = &mut self.nav_mut(at).draft {
            d.sub.amount = o.amount;
            d.priced = code.is_some();
            if let Some(c) = code { d.sub.currency = c; }
        }
        let custom = match o.cycle {
            Some(c) => {
                self.set_cycle(at, Page::New, c, false);
                Some(!Cycle::PRESETS.contains(&c))
            }
            None if several => {
                if let Some(d) = &mut self.nav_mut(at).draft { d.cycled = false; }
                Some(false)
            }
            None => None,
        };
        if let Some(s) = self.nav_mut(at).sheet_mut(Page::New) {
            for slot in [Slot::Amount, Slot::Count] { s.clear(slot); }
            if let Some(c) = custom { s.custom = c; }
        }
    }

    /// 截图里的卡，要人点一下的：有好几张的，和还没存过的。只看得出尾号、又没存过的，不提
    pub fn cards_seen<'a>(&'a self, b: &'a Bill) -> Vec<(&'a Card, Option<&'a Card>)> {
        let all: Vec<_> = b.cards.iter().map(|c| (c, self.db.card_like(c))).collect();
        if let [(_, Some(_))] = all[..] { return vec![]; }
        all.into_iter().filter(|(c, old)| !c.brand().is_empty() || c.kind.is_some() || old.is_some()).collect()
    }
    /// 点了截图里的一张卡：没存过的顺手存下来
    pub fn choose_seen(&mut self, at: Where, c: &Card) {
        let id = self.db.card_like(c).map(|c| c.id).unwrap_or_else(|| self.keep_card(c));
        self.edit(at, Page::New, false, |s| s.card = Some(id));
    }
}
