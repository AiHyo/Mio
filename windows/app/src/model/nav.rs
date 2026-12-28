//! 面板或窗口里的一叠页面，加上提示、确认框和点开的菜单。
use std::hash::{DefaultHasher, Hash, Hasher};

use mio_core::bills::Bill;
use mio_core::card::{Card, Kind};
use mio_core::day::Day;
use mio_core::id::Id;
use mio_core::subscription::{Cycle, Subscription};

use super::App;
use crate::art::motion::now;
use crate::ui::node::Act;
use crate::ui::parts::Look;

/// 在哪边：托盘上的面板，还是管理窗口。两边用同一套页面
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Where {
    Panel,
    Window,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Add,
    New,
    /// 一张截图里有好几个订阅
    Found,
    Edit(Id),
    /// 空着是新建一张
    Card(Option<Id>),
    /// 一封信，后面是它的编号
    Letter(u32),
}

/// 能打字的格子
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Slot {
    Name,
    Amount,
    Count,
    Tail,
    Group,
    Search,
}

/// 正在当场写的新分组：原来选着哪个，那时有哪几个，写到哪了
#[derive(Clone, PartialEq, Debug)]
pub struct Naming {
    pub old: String,
    pub names: Vec<String>,
    pub text: String,
}

/// 一页，和页上还没落到数据里的东西
#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    pub page: Page,
    /// 正在打的字。打完就清掉，改回显示存着的
    typed: Vec<(Slot, String)>,
    /// 扣款周期、卡的种类是自己写的
    pub custom: bool,
    /// 日历翻到哪个月，记的是那个月的一号；和上次往哪边翻
    pub month: Option<(Day, i64)>,
    pub naming: Option<Naming>,
}

impl Sheet {
    pub fn new(page: Page, custom: bool) -> Self { Self { page, typed: vec![], custom, month: None, naming: None } }
    pub fn typed(&self, slot: Slot) -> Option<&str> { self.typed.iter().find(|t| t.0 == slot).map(|t| &*t.1) }
    pub fn put(&mut self, slot: Slot, text: impl Into<String>) {
        self.clear(slot);
        self.typed.push((slot, text.into()));
    }
    pub fn clear(&mut self, slot: Slot) { self.typed.retain(|t| t.0 != slot); }
}

#[derive(Clone)]
pub struct Toast {
    pub id: u32,
    pub text: String,
    pub undo: Option<Act>,
}

#[derive(Clone)]
pub struct Choice {
    pub title: String,
    pub look: Look,
    /// 要去网页上办的，后面画个小箭头
    pub out: bool,
    pub act: Act,
}
impl Choice {
    pub fn new(title: impl Into<String>, look: Look, act: impl Fn(&mut App) + 'static) -> Self { Self { title: title.into(), look, out: false, act: std::rc::Rc::new(act) } }
    pub fn out(self) -> Self { Self { out: true, ..self } }
}

#[derive(Clone)]
pub struct Ask {
    pub title: String,
    pub text: String,
    /// 猫探头问一句。删除这类不能反悔的不放猫
    pub cat: bool,
    pub choices: Vec<Choice>,
}

/// 正在新建、还没点“添加”的订阅。dated 是日期定下来没有
#[derive(Clone, PartialEq, Debug)]
pub struct Draft {
    pub sub: Subscription,
    pub dated: bool,
    /// 周期定下来了没有。截图里没写明的，一个都不选
    pub cycled: bool,
    /// 货币定下来了没有。页面上只写了 $、¥，分不出是哪国的，要人选
    pub priced: bool,
    /// 从截图里认出来的。有几个分不清的，列出来让人点
    pub bill: Option<Bill>,
    /// 自己在菜单里选的货币。截图里的金额没写是哪种货币时，只认这个
    pub chosen: Option<String>,
    /// 是单子上的第几个
    pub row: Option<usize>,
}
impl Draft {
    pub fn new(sub: Subscription, dated: bool) -> Self { Self { sub, dated, cycled: true, priced: true, bill: None, chosen: None, row: None } }
}

/// 一张截图里认出来的其中一个
#[derive(Clone, Debug)]
pub struct Found {
    pub bill: Bill,
    pub added: bool,
}
impl Found {
    pub fn new(bill: Bill) -> Self { Self { bill, added: false } }
}

/// 面板收起时还没填完的
struct Kept {
    pages: Vec<Sheet>,
    draft: Option<Draft>,
    card: Option<Card>,
    payer: Option<Page>,
    query: String,
    found: Vec<Found>,
    /// 只在搜索框里写了几个字的，留十分钟；别的一直留着
    until: f64,
}

#[derive(Default)]
pub struct Nav {
    pub pages: Vec<Sheet>,
    pub draft: Option<Draft>,
    /// 正在新建、还没点“添加”的卡，和是在哪一页点的“＋”：加好了就选给那一页的订阅
    pub card: Option<Card>,
    pub payer: Option<Page>,
    /// 添加页里写的字
    pub query: String,
    pub found: Vec<Found>,
    pub toast: Option<Toast>,
    pub ask: Option<Ask>,
    /// 点开着的菜单或日历
    pub menu: Option<u64>,
    /// 摆好之后把光标放到这一格
    pub focus: Option<u64>,
    /// 摆好之后卷到看得见这一条
    pub reveal: Option<u64>,
    kept: Vec<Kept>,
}

/// 给菜单、输入框、列表里的一条起的名字
pub fn key(x: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

impl Nav {
    pub fn top(&self) -> Option<Page> { self.pages.last().map(|s| s.page) }
    pub fn sheet(&self, page: Page) -> Option<&Sheet> { self.pages.iter().find(|s| s.page == page) }
    pub fn sheet_mut(&mut self, page: Page) -> Option<&mut Sheet> { self.pages.iter_mut().find(|s| s.page == page) }

    /// 已经在下面的，退回到那一页，不再叠一层
    pub(super) fn go(&mut self, sheet: Sheet) {
        self.menu = None;
        if let Some(i) = self.pages.iter().position(|s| s.page == sheet.page) { self.pages.truncate(i + 1); } else { self.pages.push(sheet); }
    }

    /// 退回上一页。退到底就是不要了
    pub fn pop(&mut self) {
        self.menu = None;
        let left = self.pages.pop();
        if self.pages.is_empty() { self.wipe(); }
        if left.is_some_and(|s| s.page == Page::Card(None)) { self.card = None; }
    }

    pub fn wipe(&mut self) {
        self.pages.clear();
        self.query.clear();
        self.found.clear();
        (self.draft, self.card, self.menu) = (None, None, None);
    }

    /// 这几页的东西没了。收着的那几份里也去掉
    pub fn forget(&mut self, gone: impl Fn(Page) -> bool) {
        self.pages.retain(|s| !gone(s.page));
        for k in &mut self.kept { k.pages.retain(|s| !gone(s.page)); }
        for p in self.kept.iter_mut().map(|k| &mut k.payer).chain([&mut self.payer]) { *p = p.filter(|p| !gone(*p)); }
        self.kept.retain(|k| !k.pages.is_empty());
    }

    /// 有没填完的东西。它上面随改随存的那几页不用留
    fn unfinished(&self, page: Page) -> bool {
        match page {
            Page::New => self.draft.is_some(),
            Page::Found => true,
            Page::Card(None) => self.card.as_ref().is_some_and(|c| c.kind != Some(Kind::Credit) || !(c.brand().is_empty() && c.last4().is_empty() && c.group().is_empty())),
            _ => false,
        }
    }

    /// 收起面板：点到外面、切去别的窗口都会走到这里。编辑是随改随存的，不用留
    pub fn rest(&mut self) {
        if let Some(i) = self.pages.iter().rposition(|s| self.unfinished(s.page)) {
            self.pages.truncate(i + 1);
            self.kept.push(Kept { pages: std::mem::take(&mut self.pages), draft: self.draft.take(), card: self.card.take(), payer: self.payer, query: std::mem::take(&mut self.query), found: std::mem::take(&mut self.found), until: f64::INFINITY });
        } else if self.top() == Some(Page::Add) && !self.query.trim().is_empty() {
            let query = std::mem::take(&mut self.query);
            self.set_aside(query);
        }
        self.reset();
    }
    /// 搜到一半的字，十分钟里回来还在
    pub(super) fn set_aside(&mut self, query: String) {
        if query.trim().is_empty() { return; }
        self.kept.retain(|k| !(k.pages.len() == 1 && k.pages[0].page == Page::Add));
        self.kept.push(Kept { pages: vec![Sheet::new(Page::Add, false)], draft: None, card: None, payer: None, query, found: vec![], until: now() + 600.0 });
    }

    /// 人不在的时候替他填好的，等他回来
    pub(super) fn keep(&mut self, page: Page, draft: Option<Draft>, found: Vec<Found>) {
        let custom = draft.as_ref().is_some_and(|d| !Cycle::PRESETS.contains(&d.sub.cycle));
        self.kept.push(Kept { pages: vec![Sheet::new(Page::Add, false), Sheet::new(page, custom)], draft, card: None, payer: None, query: String::new(), found, until: f64::INFINITY });
    }

    pub fn has_kept(&self) -> bool { self.kept.iter().any(|k| !(k.pages.len() == 1 && k.pages[0].page == Page::Add)) }

    /// 接着填上次没填完的，后放下的先拿起来。没有就返回假
    pub fn resume(&mut self) -> bool {
        self.kept.retain(|k| k.until > now());
        let Some(k) = self.kept.pop() else { return false };
        (self.pages, self.draft, self.card, self.payer, self.query, self.found) = (k.pages, k.draft, k.card, k.payer, k.query, k.found);
        true
    }

    pub fn reset(&mut self) {
        self.wipe();
        (self.toast, self.ask, self.focus, self.reveal) = (None, None, None, None);
    }
}
