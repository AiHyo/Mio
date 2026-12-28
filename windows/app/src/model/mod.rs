//! 全部数据和操作，不碰系统：在 Mac 上也能编译、测试。界面只读它、调它；要系统做的事记成一条条“吩咐”，由外壳去办。
pub mod acts;
pub mod alarm;
pub mod album;
pub mod keys;
pub mod mail;
pub mod nav;
pub mod note;
pub mod scan;
#[cfg(test)]
mod tests;
pub mod update;

use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use mio_core::T;
use mio_core::brands::{self, Brand};
use mio_core::card::Card;
use mio_core::database::{Database, Settings, Theme};
use mio_core::day::{Day, Moment, Zone};
use mio_core::id::Id;
use mio_core::language as say;
use mio_core::mail::Letter;
use mio_core::reminders::Plan;
use mio_core::store::{Source, Store};
use mio_core::subscription::{Status, Subscription};

use crate::art::motion::{now, slow};
use crate::ui::node::Act;
use crate::ui::parts::Look as Style;
use crate::ui::{ACCENT, Look};
use mail::{Errand, MailBox, Reading, Tab};
use nav::{Ask, Choice, Nav, Where};
use note::Show;
use scan::Scanner;
use update::Update;

/// 管理窗口左边的目录
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Pane {
    #[default]
    Subs,
    Cards,
    Mail,
    Remind,
    Look,
    General,
}
impl Pane {
    pub const ALL: [Self; 6] = [Self::Subs, Self::Cards, Self::Mail, Self::Remind, Self::Look, Self::General];
}

/// 管理窗口里翻到哪了
#[derive(Default)]
pub struct Manage {
    pub pane: Pane,
    pub ended: bool,
    pub search: String,
    /// 正在改名的分组：是不是银行卡的分组、原名、写到哪了
    pub renaming: Option<(bool, String, String)>,
    /// 正在等人按哪一个快捷键
    pub recording: Option<Shortcut>,
    /// 连接 Gmail 时填的
    pub address: String,
    pub password: String,
}

/// 两个快捷键：打开面板、截图
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shortcut {
    Open,
    Snip,
}

/// 要外壳去办的事
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    Open,
    /// 打开面板的首页
    Home,
    /// 打开面板，直接到“添加”
    Add,
    Close,
    /// 打开管理窗口；空着是回到上次看的那一项
    Manage(Option<Pane>),
    Visit(String),
    Copy(String),
    /// 打开面板的邮件页，直接看这一封
    Mail(Option<Letter>),
    /// 开一条收信的线程、存好登录成功的密码、忘掉这个邮箱的密码
    Hire,
    Keep,
    Forget(String),
    /// 几号取图的小进程，去做什么
    Errand(usize, Errand),
    Export,
    Import,
    Login(bool),
    /// 去系统的任务栏设置，把图标放出来
    Pin,
    /// 来一条试试
    Try,
    TryMail,
    /// 卡片停够时间了：人在就收起来，不在就等人回来
    Expire,
    /// 换快捷键
    Hotkey(Shortcut, Option<String>),
    /// 看看剪贴板里有没有图
    Peek,
    /// 从快捷键、右键菜单来的截图；从哪边点的截图；看剪贴板里的图
    Snap,
    Snip(Where),
    Paste(Where),
    /// 第几张不用看了
    Halt(usize),
    /// 查新版，或者装新版；换好了，让新的那份来
    Update(bool),
    Renew,
    Quit,
}

/// 猫盖的章：知道了、已付
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paw {
    Seen,
    Paid,
}

/// 同一件事只排一次，后来的顶掉前面的
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tag {
    Save,
    Saved,
    Trouble,
    Joy,
    Stamp,
    Note,
    Seen,
    Expire,
    Toast(Where),
    Focus(Where),
    /// 邮件：存列表、连太久了、正文来得慢、看到了、鼠标停着、刚解锁
    Mail,
    Link,
    Slow,
    Read,
    Eye,
    Greet,
    /// 收拾换下来的旧版
    Tidy,
    /// 截图：看完了、填好的几格亮一会儿
    Scan,
    Lit,
}

pub struct App {
    pub db: Database,
    pub today: Day,
    pub panel: Nav,
    pub window: Nav,
    pub manage: Manage,
    pub tab: Tab,
    pub mail: MailBox,
    pub scan: Scanner,
    pub update: Update,
    /// 开着的那封信；和收起面板前看着的那封，记到什么时候
    pub reading: Option<Reading>,
    glance: Option<(Letter, Moment)>,
    pub look: Look,
    /// 面板所在的屏幕，一个点有几个像素
    pub scale: f64,
    /// 猫正在开心
    pub joyful: bool,
    /// 刚写进硬盘
    pub saved: bool,
    /// 鼠标停在列表的哪一条上
    pub over: Option<Id>,
    /// 和邮件的哪一封上
    pub eyed: Option<u32>,
    pub stamp: Option<(Id, Paw)>,
    /// 开机时打开、图标有没有露在任务栏上。空着是还不知道
    pub login: Option<bool>,
    pub pinned: Option<bool>,
    /// 存着的快捷键被别的应用占了
    pub blocked: [bool; 2],
    /// 锁着屏，画面上有什么都没人看见
    pub covered: bool,
    /// 系统允不允许发通知
    pub notes: Option<bool>,
    /// 猫送来的卡片
    pub show: Option<Show>,
    shows: u32,
    /// 占了多少内存，打开“通用”时量一次
    pub memory: Option<usize>,
    /// 第一次打开，什么都还没有
    pub fresh: bool,
    pub orders: Vec<Order>,
    /// 订阅或设置改过了：提醒要重新安排
    pub edited: bool,
    /// 系统的语言，按用户排的先后
    pub languages: Vec<String>,
    pub zone: Rc<dyn Zone>,
    /// 演练时把时间整个挪动多少秒
    pub shift: i64,
    store: Store,
    timers: Vec<(f64, Tag, Act)>,
    toasts: u32,
}

impl App {
    /// 数据不能动时返回原因：是更新版本写的，或者坏了又挪不开
    pub fn load(store: Store, zone: Rc<dyn Zone>, shift: i64, languages: Vec<String>) -> Result<Self, Source> {
        let (db, from) = store.load();
        if matches!(from, Source::Newer | Source::Stuck) {
            say::choose(&db.settings, &languages);
            return Err(from);
        }
        let mut a = Self {
            db,
            today: Day(0),
            panel: Nav::default(),
            window: Nav::default(),
            manage: Manage::default(),
            tab: Tab::default(),
            mail: MailBox::default(),
            scan: Scanner::default(),
            update: Update::default(),
            reading: None,
            glance: None,
            scale: 1.0,
            look: Look { dark: false, bar: false, calm: false, glass: false, accent: ACCENT },
            joyful: false,
            saved: false,
            over: None,
            eyed: None,
            stamp: None,
            blocked: [false; 2],
            covered: false,
            login: None,
            pinned: None,
            notes: None,
            show: None,
            shows: 0,
            memory: None,
            fresh: from == Source::Fresh,
            orders: vec![],
            edited: true,
            languages,
            zone,
            shift,
            store,
            timers: vec![],
            toasts: 0,
        };
        a.today = Day::of(a.now(), &*a.zone);
        say::choose(&a.db.settings, &a.languages);
        // 下次打开面板时告诉用户，数据是从备份里找回来的
        if let Source::Backup(name) = &from
            && let Some(day) = name.strip_prefix("mio-").and_then(|n| n.strip_suffix(".json")).and_then(Day::parse)
        {
            let text = T!("用的是%@那份，之后改过的内容要再看一眼。坏的文件也留着。", &say::date(day, a.today));
            a.panel.ask = Some(Ask { title: T!("数据文件坏了，已用备份恢复").into(), text, cat: false, choices: vec![Choice::new(T!("知道了"), Style::Primary, |_| {})] });
        }
        Ok(a)
    }

    pub fn now(&self) -> Moment { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + self.shift }

    pub fn nav(&self, at: Where) -> &Nav { if at == Where::Panel { &self.panel } else { &self.window } }
    pub fn nav_mut(&mut self, at: Where) -> &mut Nav { if at == Where::Panel { &mut self.panel } else { &mut self.window } }

    // ---- 读 ----

    pub fn subs(&self) -> &[Subscription] { &self.db.subscriptions }
    pub fn settings(&self) -> &Settings { &self.db.settings }
    pub fn dark(&self) -> bool { match self.settings().theme { Theme::Light => false, Theme::Dark => true, Theme::Auto => self.look.dark } }

    /// 过期没处理的排在前面，其余按下一次扣款日
    pub fn active(&self) -> Vec<&Subscription> {
        let mut all: Vec<_> = self.subs().iter().filter(|s| s.ended.is_none()).collect();
        all.sort_by_cached_key(|s| (if let Status::Passed(c, _) = s.status(self.today) { c.day } else { s.coming(self.today).day }, s.name.clone()));
        all
    }
    pub fn ended(&self) -> Vec<&Subscription> {
        let mut all: Vec<_> = self.subs().iter().filter(|s| s.ended.is_some()).collect();
        all.sort_by(|a, b| (b.ended, &b.name).cmp(&(a.ended, &a.name)));
        all
    }
    pub fn is_due(&self, s: &Subscription) -> bool { s.status(self.today).is_due() }
    pub fn due_count(&self) -> usize { self.subs().iter().filter(|s| s.ended.is_none() && self.is_due(s)).count() }

    pub fn groups(&self) -> Vec<String> { names(self.subs().iter().map(|s| &*s.group)) }
    pub fn card_groups(&self) -> Vec<String> { names(self.db.cards.iter().map(Card::group)) }
    /// 按分组排好的卡，没分组的在最后
    pub fn cards(&self) -> Vec<&Card> { self.card_groups().iter().map(|g| &**g).chain([""]).flat_map(|g| self.db.cards.iter().filter(move |c| c.group() == g)).collect() }
    pub fn card(&self, id: Option<Id>) -> Option<&Card> { self.db.card(id?) }
    pub fn subs_on(&self, card: Id) -> Vec<&Subscription> { self.active().into_iter().filter(|s| s.card == Some(card)).collect() }

    pub fn plan(&self) -> Plan<'_> { self.plan_in(&*self.zone) }
    fn plan_in<'a>(&self, zone: &'a dyn Zone) -> Plan<'a> { Plan { remind_at: self.settings().remind_at, quiet: self.settings().quiet, zone } }
    /// 面板停在首页，该处理的扣款就摆在最上面
    pub fn at_home(&self) -> bool { self.tab == Tab::Subs && self.panel.pages.is_empty() }

    /// 默认货币用最常用的那个
    pub fn usual_currency(&self) -> String {
        let count = |c: &str| self.subs().iter().filter(|s| s.currency == c).count();
        self.subs().iter().map(|s| &s.currency).max_by(|a, b| count(a).cmp(&count(b)).then_with(|| b.cmp(a))).cloned().unwrap_or_else(|| "USD".into())
    }

    // ---- 过一会儿再做 ----

    /// 目录里点了一项，正翻着的页都收起来
    pub fn show_pane(&mut self, pane: Pane) {
        self.hush(Where::Window);
        self.window.rest();
        self.left_scan(Where::Window);
        self.manage.pane = pane;
        self.manage.recording = None;
        if pane == Pane::Mail && self.manage.address.is_empty() { self.manage.address = self.settings().mail_account.clone().unwrap_or_default(); }
        self.over = None;
    }
    /// 关掉管理窗口：没填完的留着，下次点“添加”接着填
    pub fn leave_window(&mut self) {
        self.finish_rename(true);
        self.hush(Where::Window);
        self.cancel(Tag::Focus(Where::Window));
        self.window.rest();
        self.manage.search.clear();
        self.manage.password.clear();
        self.mail.leave_form();
        (self.manage.recording, self.over, self.memory) = (None, None, None);
        self.flush();
    }
    /// 刚改过、还没落盘的，马上写
    pub fn flush(&mut self) {
        if self.is_waiting(Tag::Save) { self.save(); }
        if self.is_waiting(Tag::Mail) { self.save_mail(); }
    }

    /// 哪个快捷键存着什么
    pub fn shortcut(&self, which: Shortcut) -> Option<keys::Combo> { keys::Combo::read(match which { Shortcut::Open => self.settings().hotkey.as_deref()?, Shortcut::Snip => &self.settings().scan_key }) }

    pub fn after(&mut self, seconds: f64, tag: Tag, act: impl Fn(&mut Self) + 'static) {
        self.cancel(tag);
        self.timers.push((now() + seconds * slow(), tag, Rc::new(act)));
    }
    fn is_waiting(&self, tag: Tag) -> bool { self.timers.iter().any(|t| t.1 == tag) }
    pub fn cancel(&mut self, tag: Tag) { self.timers.retain(|t| t.1 != tag); }
    /// 下一件排着的事在什么时候
    pub fn soonest(&self) -> Option<f64> { self.timers.iter().map(|t| t.0).reduce(f64::min) }
    /// 把到点的做了。做了返回真
    pub fn tick(&mut self, t: f64) -> bool {
        let due: Vec<_> = self.timers.extract_if(.., |x| x.0 <= t).collect();
        for (_, _, act) in &due { act(self); }
        !due.is_empty()
    }
}

/// 没记图标的按名字认，以后图标表变大了，旧数据也能用上
pub fn brand(s: &Subscription) -> Option<&'static Brand> { s.icon.as_deref().and_then(brands::get).or_else(|| brands::matching(&s.name)) }

fn names<'a>(all: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen: Vec<String> = vec![];
    for g in all { if !g.is_empty() && !seen.iter().any(|s| s == g) { seen.push(g.into()); } }
    seen
}

/// 分组名别太长：汉字算两格，最多 24 格
pub fn short(s: &str) -> String {
    let mut room = 24;
    mio_core::card::safe(s).chars().take_while(|c| { room -= if c.is_ascii() { 1 } else { 2 }; room >= 0 }).collect()
}
