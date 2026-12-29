//! 邮箱：连着没有、有哪些信、开着哪一封。收发在另一条线程上，这里只和它传话；要系统做的事记成吩咐。
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use mio_core::T;
use mio_core::day::Moment;
use mio_core::mail::body::Body;
use mio_core::mail::imap::{PicturePart, Refusal};
use mio_core::mail::man::{self, Line, Mark, News};
use mio_core::mail::picture::{Answer, Order as Want};
use mio_core::mail::shelf::Shelf;
use mio_core::mail::{Letter, inbox};
use mio_core::subscription::Subscription;

use super::album::{Album, Reach, Room};
use super::alarm::{Scene, Sight};
use super::nav::{Ask, Choice, Page, Where, key};
use super::note::Note;
use super::{App, Order, Tag};
use crate::ui::parts::Look as Style;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Tab {
    #[default]
    Subs,
    Mail,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Off,
    Connecting,
    Live,
    Offline,
    /// 密码失效了，要人处理了才能接着收信
    Broken,
}

/// 请外壳开一条收信的线程。password 空着就用存下的那个
pub struct Job {
    pub term: usize,
    pub account: String,
    pub password: Option<String>,
    pub shelf: Shelf,
    pub primary_only: bool,
}

/// 用户正在手动连接的那一次
struct Manual {
    address: String,
    password: String,
    /// 点“连接”的那个窗口关掉了。照样连完，再打开时表单从头填
    left: bool,
}

/// 请取图的小进程做的事
#[derive(Clone, PartialEq, Debug)]
pub enum Errand {
    Start,
    /// 要哪张、画多大。信里自己带着的，后面跟着内容
    Ask(Want, Option<Vec<u8>>),
    /// 都说完了，做完就走
    Done,
    /// 不要了，马上关掉
    Stop,
}

/// 开着的那封信
pub struct Reading {
    pub letter: Letter,
    pub body: Option<Arc<Body>>,
    pub failed: bool,
    /// 等了一会儿还没来，占位的灰条该露面了
    pub slow: bool,
    /// 说的是付款的事
    pub pays: bool,
    /// 问了正文，回话时凭这个号对上
    ticket: Option<usize>,
    live: bool,
    /// 这一封点过了，网上的图取到哪一步
    asked: Reach,
    /// 这几步该去取了
    want: [bool; 3],
    /// 每一步取完了，各有几张没取到
    lost: [usize; 3],
    /// 断过线。连上以后，这几步没取到的自己再取一次
    fell: [bool; 3],
    runs: Vec<Run>,
    visible: bool,
}
impl Reading {
    /// 有几张要紧的图没取到
    pub fn missed(&self) -> usize { self.lost.iter().sum() }
}

/// 一步用一个小进程，后答应的不打断先取的
struct Run {
    id: usize,
    step: Reach,
    /// 信里自己带着的，一张一张从邮箱里取。一次最多取这么多字节，剩下的点“再试一次”接着取
    own: VecDeque<(Want, PicturePart)>,
    room: usize,
    waiting: Option<(usize, Want, usize)>,
}

#[derive(Default)]
pub struct MailBox {
    pub state: State,
    pub letters: Vec<Letter>,
    /// 进度和摘要存在哪
    pub file: PathBuf,
    pub job: Option<Job>,
    /// 没连成的原因
    pub problem: Option<String>,
    account: Option<String>,
    pub(super) primary_only: bool,
    shelf: Shelf,
    /// 提前取好的正文，不写进硬盘
    bodies: HashMap<u32, Arc<Body>>,
    /// 这几封信里的图，最近看的在最后
    albums: Vec<(u32, Album)>,
    line: Option<Line>,
    /// 现在这一任连的是哪个邮箱
    serving: String,
    /// 还没连上时标过的已读、未读，是哪个邮箱的。连上后补给 Gmail
    owed: Vec<(String, Mark)>,
    /// 上次核对是什么时候
    checked: Moment,
    /// 第几任。已经换掉的那一任，晚到的消息不再理会
    term: usize,
    manual: Option<Manual>,
    tickets: usize,
    /// 刚到、还没说的。锁着屏、开着全屏时先留着；刚解锁时等核对完再说
    fresh: Vec<Letter>,
    hold: bool,
}

impl MailBox {
    pub fn is_stuck(&self) -> bool { self.state == State::Broken }
    pub fn is_linking(&self) -> bool { self.manual.as_ref().is_some_and(|m| !m.left) }
    pub fn leave_form(&mut self) {
        self.problem = None;
        if let Some(m) = &mut self.manual { m.left = true; }
    }
    pub fn unread(&self) -> Vec<&Letter> { if self.state == State::Off { vec![] } else { self.letters.iter().filter(|l| l.unread).collect() } }
    /// 这封信现在的样子
    pub fn now(&self, l: &Letter) -> Option<&Letter> { self.letters.iter().find(|m| m.is_same(l)) }
    pub fn album(&self, l: &Letter) -> Option<&Album> { self.albums.iter().find(|a| a.0 == l.id).map(|a| &a.1) }
    fn album_mut(&mut self, id: u32) -> Option<&mut Album> { self.albums.iter_mut().find(|a| a.0 == id).map(|a| &mut a.1) }
    /// 已经取好的正文，点开当场就有
    fn ready(&self, l: &Letter) -> Option<Arc<Body>> { self.shelf.letters.iter().any(|m| m.is_same(l)).then(|| self.bodies.get(&l.id).cloned())? }

    /// 当作很久没核对过了
    #[cfg(feature = "rehearse")]
    pub fn age(&mut self) { self.checked = 0; }
    #[cfg(feature = "rehearse")]
    pub fn ready_ids(&self) -> Vec<u32> { self.letters.iter().filter(|l| self.ready(l).is_some()).map(|l| l.id).collect() }

    fn ticket(&mut self) -> usize {
        self.tickets += 1;
        self.tickets
    }

    fn dismiss(&mut self) {
        self.term += 1;
        if let Some(line) = self.line.take() { self.owed.extend(line.stop().into_iter().map(|m| (self.serving.clone(), m))); }
        self.job = None;
        self.bodies.clear();
    }
    /// 换一任新的
    fn hire(&mut self, account: &str, password: Option<&str>) {
        self.dismiss();
        self.serving = account.into();
        self.job = Some(Job { term: self.term, account: account.into(), password: password.map(Into::into), shelf: self.shelf.clone(), primary_only: self.primary_only });
    }
    /// 别的邮箱的信不留着
    fn clear(&mut self, except: Option<&str>) {
        if Some(&*self.shelf.account) == except { return; }
        (self.shelf, self.letters) = (Shelf::default(), vec![]);
        self.fresh.clear();
        self.albums.clear();
    }

    fn mark(&mut self, ids: &[u32], unread: bool) {
        for l in self.letters.iter_mut().filter(|l| ids.contains(&l.id)) { l.unread = unread; }
        let mark = Mark { ids: ids.to_vec(), read: !unread, validity: self.shelf.validity };
        if let Some(line) = &self.line { line.mark(mark.ids, mark.read, mark.validity); } else { self.owed.push((self.shelf.account.clone(), mark)); }
    }

    /// 一封信里的图。退回去再点开还在；以前看的攒多了，先放掉最早的
    fn open_album(&mut self, l: &Letter, body: &Body) {
        let old = self.albums.iter().position(|a| a.0 == l.id).map(|i| self.albums.remove(i).1);
        let new = Album::new(body, l.is_personal());
        let album = old.filter(|a| a.is_like(&new)).unwrap_or(new);
        self.albums.retain(|a| self.bodies.contains_key(&a.0));
        let mut room = 12_000_000usize;
        for (_, a) in self.albums.iter_mut().rev() {
            match room.checked_sub(a.weight()) { Some(left) => room = left, None => { room = 0; a.rest(); } }
        }
        self.albums.push((l.id, album));
    }

    /// 要走了
    pub fn close(&mut self) { if let Some(line) = self.line.take() { line.stop(); } }

    /// 写全了才换上去
    fn save(&self) -> std::io::Result<()> {
        if self.account.is_none() || self.account.as_ref() != Some(&self.shelf.account) { return Ok(()); }
        if let Some(d) = self.file.parent() { std::fs::create_dir_all(d)?; }
        let temp = self.file.with_extension("new");
        std::fs::write(&temp, Shelf { untold: self.fresh.iter().map(|l| l.id).collect(), ..self.shelf.clone() }.to_json())?;
        std::fs::rename(&temp, &self.file)
    }
}

/// 拒绝的原因变成能照着做的提示
fn explain(why: &Refusal) -> String {
    match why {
        Refusal::NeedsAppPassword => T!("这里要填 16 位的应用专用密码，不是 Google 登录密码").into(),
        Refusal::NeedsBrowser => T!("Google 要你先在浏览器里登录一次这个账号，再回来连接").into(),
        Refusal::WrongPassword => T!("邮箱或密码不对。密码是 Google 生成的那 16 位，不是登录密码").into(),
        Refusal::Other(text) => T!("Google 没有接受：%@", text),
    }
}

/// 通知里不写地址，只留一个认得出是不是同一个邮箱的号
fn mask(account: &str) -> u32 { account.bytes().fold(0x811C_9DC5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) }

impl App {
    // ---- 连接 ----

    /// 以前连过的，用存下的密码接着连
    pub fn start_mail(&mut self) {
        let Some(account) = self.settings().mail_account.clone() else { return };
        self.mail.primary_only = self.settings().primary_only;
        let m = &mut self.mail;
        m.account = Some(account.clone());
        // 已经读进来的不再读一遍，免得刚标的已读又变回去
        if m.shelf.account != account && let Some(s) = std::fs::read_to_string(&m.file).ok().and_then(|t| Shelf::from_json(&t)).filter(|s| s.account == account) {
            m.letters.clone_from(&s.letters);
            m.fresh = s.letters.iter().filter(|l| s.untold.contains(&l.id)).cloned().collect();
            m.shelf = s;
        }
        m.state = State::Connecting;
        m.hire(&account, None);
        self.orders.push(Order::Hire);
        self.greet_in(10.0);
    }

    /// 线程开好了。没给的，是密码不在了
    pub fn mail_hired(&mut self, term: usize, line: Option<Line>) {
        let m = &mut self.mail;
        if term != m.term {
            if let Some(l) = line { l.stop(); }
            return;
        }
        let Some(line) = line else { return self.mail_state(if self.mail.manual.is_some() { man::State::Offline } else { man::State::Refused(Refusal::WrongPassword) }) };
        for (_, o) in m.owed.extract_if(.., |o| o.0 == m.serving) { line.mark(o.ids, o.read, o.validity); }
        m.line = Some(line);
    }

    /// 连接一个邮箱。连上了，密码也存好了，才记下地址。还没连完又点了一次的，前一次作废
    pub fn link(&mut self) {
        let address = self.manage.address.trim().to_owned();
        let password: String = self.manage.password.chars().filter(|c| !c.is_whitespace()).collect();
        if !self.can_link() { return; }
        self.mail.primary_only = self.settings().primary_only;
        let m = &mut self.mail;
        m.problem = None;
        m.clear(Some(&address));
        m.hire(&address, Some(&password));
        m.manual = Some(Manual { address, password, left: false });
        self.orders.push(Order::Hire);
        self.after(30.0, Tag::Link, |a| a.unlinked(T!("连不上 Google，检查一下网络再试").into()));
    }
    pub fn can_link(&self) -> bool { !self.mail.is_linking() && self.manage.address.contains('@') && self.manage.password.chars().filter(|c| !c.is_whitespace()).count() == 16 }

    /// 登录成功了，要存的地址和密码
    pub fn to_keep(&self) -> Option<(&str, &str)> { self.mail.manual.as_ref().map(|m| (&*m.address, &*m.password)) }
    pub fn linked(&mut self, saved: bool) {
        if !saved { return self.unlinked(T!("密码没能存进凭据管理器").into()); }
        let Some(m) = self.mail.manual.take() else { return };
        self.cancel(Tag::Link);
        let old = self.settings().mail_account.clone();
        (self.mail.account, self.mail.state) = (Some(m.address.clone()), State::Live);
        self.set(|s| s.mail_account = Some(m.address.clone()));
        if let Some(old) = old.filter(|o| *o != m.address) { self.leave_account(old); }
        self.after(1.0, Tag::Mail, Self::save_mail);
        self.manage.password.clear();
        self.greet_in(1.0);
        self.smile(1.9);
        self.say(Some(Where::Window), T!("连上了，新邮件一到就提醒你"), None);
    }
    fn unlinked(&mut self, why: String) {
        self.cancel(Tag::Link);
        let m = &mut self.mail;
        m.manual = None;
        m.dismiss();
        let account = m.account.clone();
        m.clear(account.as_deref());
        if m.state != State::Off && account.is_some() { m.state = State::Broken; }
        m.problem = Some(why);
    }

    pub fn ask_unlink(&mut self) {
        let text = T!("不再收到邮件提醒，这台电脑上保存的密码和邮件摘要会一起删掉。");
        self.ask(Where::Window, Ask { title: T!("断开 Gmail？").into(), text: text.into(), cat: false, choices: vec![Choice::new(T!("取消"), Style::Plain, |_| {}), Choice::new(T!("断开"), Style::Kill, Self::unlink)] });
    }
    pub fn unlink(&mut self) {
        let old = self.settings().mail_account.clone();
        let m = &mut self.mail;
        m.dismiss();
        m.clear(None);
        (m.manual, m.account, m.state, m.problem) = (None, None, State::Off, None);
        m.owed.clear();
        for f in [&m.file, &m.file.with_extension("new")] { let _ = std::fs::remove_file(f); }
        self.cancel(Tag::Mail);
        self.cancel(Tag::Link);
        self.set(|s| s.mail_account = None);
        if let Some(old) = old { self.leave_account(old); }
    }
    /// 不再用这个邮箱了：它的信和密码都不留
    fn leave_account(&mut self, old: String) {
        self.panel.forget(|p| matches!(p, Page::Letter(_)));
        self.close_letter();
        self.glance = None;
        self.mail.owed.retain(|o| o.0 != old);
        self.orders.push(Order::Forget(old));
    }

    pub fn save_mail(&mut self) {
        self.cancel(Tag::Mail);
        // 存不下也不要紧，下次重新列一遍
        let _ = self.mail.save();
    }

    /// 收信那边说了什么
    pub fn mail_news(&mut self, term: usize, news: News) {
        if term != self.mail.term { return; }
        match news {
            News::State(s) => self.mail_state(s),
            News::Shelf(shelf, fresh) => {
                // 邮件编号全换了，记着旧编号的都不能再用
                if self.mail.shelf.validity != shelf.validity { self.mail.fresh.clear(); self.mail.albums.clear(); }
                self.mail.letters.clone_from(&shelf.letters);
                self.mail.shelf = shelf;
                self.edited |= !fresh.is_empty();
                self.mail.fresh.retain(|l| !fresh.iter().any(|f| f.id == l.id));
                self.mail.fresh.splice(0..0, fresh);
                // 攒一秒再写，来一批邮件只写一次
                self.after(1.0, Tag::Mail, Self::save_mail);
            }
            News::Bodies(all) => self.mail.bodies = all,
            News::Body(ticket, body) => self.body_came(ticket, body),
            News::Picture(ticket, data) => self.picture_came(ticket, data),
        }
        self.follow();
    }
    fn mail_state(&mut self, s: man::State) {
        if self.mail.manual.is_some() {
            return match s {
                man::State::Connecting => {}
                man::State::Live => self.orders.push(Order::Keep),
                man::State::Refused(why) => self.unlinked(explain(&why)),
                man::State::Offline => self.unlinked(T!("连不上 Google，检查一下网络再试").into()),
            };
        }
        if self.mail.state == State::Off { return; }
        self.mail.state = match s {
            man::State::Connecting => State::Connecting,
            man::State::Live => State::Live,
            man::State::Offline => State::Offline,
            man::State::Refused(_) => State::Broken,
        };
        if self.mail.state == State::Broken { self.mail.checked = self.now(); }
        if self.mail.state == State::Live && self.mail.hold { self.greet_in(1.0); }
        self.follow();
    }

    /// 唤醒、解锁、打开面板时核对一遍；太频繁就跳过。
    /// 停下来说过密码失效的，也趁这时用存着的密码再试一次，最多十分钟一次
    pub fn check_mail(&mut self, force: bool) {
        let now = self.now();
        let m = &mut self.mail;
        if m.manual.is_some() || m.state == State::Off { return; }
        let quiet = now - m.checked;
        if m.state == State::Broken {
            if quiet > 600 {
                m.checked = now;
                self.start_mail();
            }
        } else if let Some(line) = m.line.as_ref().filter(|_| force || quiet > 45) {
            m.checked = now;
            line.check();
        }
    }

    // ---- 列表 ----

    pub fn turn_to(&mut self, tab: Tab) {
        if self.tab == tab { return; }
        (self.tab, self.over, self.eyed) = (tab, None, None);
        self.panel.menu = None;
        // 从头看起，不留在上一边卷到的地方
        self.panel.reveal = Some(key("hero"));
    }

    pub fn mark(&mut self, l: &Letter, unread: bool) { if self.mail.now(l).is_some() { self.mail.mark(&[l.id], unread); } }
    pub fn read_all(&mut self) {
        let ids: Vec<_> = self.mail.unread().iter().map(|l| l.id).collect();
        self.mail.mark(&ids, false);
        self.smile(1.2);
        self.say(Some(Where::Panel), T!("全部标为已读"), Some(Rc::new(move |a| a.mail.mark(&ids, true))));
    }
    pub fn mute(&mut self, l: &Letter, on: bool) {
        let address = l.address.clone();
        self.set(|s| {
            s.muted.retain(|m| *m != address);
            if on { s.muted.push(address); }
        });
        self.say(Some(Where::Panel), if on { T!("%@ 的新邮件不再弹通知", &l.from) } else { T!("%@ 的新邮件会提醒你", &l.from) }, None);
    }
    pub fn is_muted(&self, l: &Letter) -> bool { self.settings().muted.contains(&l.address) }
    pub fn set_primary_only(&mut self, on: bool) {
        self.set(|s| s.primary_only = on);
        self.mail.primary_only = on;
        if let Some(line) = &self.mail.line { line.primary_only(on); }
    }

    /// 鼠标停在这封上了，还没取的先取起来
    pub fn eye(&mut self, l: &Letter, on: bool) {
        self.cancel(Tag::Eye);
        if on { self.eyed = Some(l.id); } else if self.eyed == Some(l.id) { self.eyed = None; }
        if !on || self.mail.ready(l).is_some() { return; }
        let l = l.clone();
        self.after(0.09, Tag::Eye, move |a| if a.mail.now(&l).is_some() && let Some(line) = &a.mail.line { line.eye(l.id); });
    }

    /// 网页打开后 Gmail 自己会标成已读
    pub fn open_in_gmail(&mut self, l: &Letter) {
        for m in self.mail.letters.iter_mut().filter(|m| m.is_same(l)) { m.unread = false; }
        if let Some(u) = self.mail.account.as_ref().and_then(|a| l.url(a)) { self.orders.push(Order::Visit(u.to_string())); }
    }
    pub fn open_inbox(&mut self) { if let Some(u) = self.mail.account.as_ref().and_then(|a| inbox(a)) { self.orders.push(Order::Visit(u.to_string())); } }

    /// 点了邮件的提醒：到邮件这一边，只说了一封的直接看它
    pub fn show_mail(&mut self, letter: Option<&Letter>) {
        self.turn_to(Tab::Mail);
        match letter {
            Some(l) => self.show_letter(l),
            None if matches!(self.panel.top(), Some(Page::Letter(_))) => self.pop(Where::Panel),
            None => {}
        }
    }

    // ---- 看一封信 ----

    pub fn show_letter(&mut self, letter: &Letter) {
        if self.reading.as_ref().is_some_and(|r| r.letter.is_same(letter)) && self.panel.top() == Some(Page::Letter(letter.id)) { return; }
        self.panel.forget(|p| matches!(p, Page::Letter(_)));
        self.close_letter();
        let live = self.mail.state == State::Live;
        self.reading = Some(Reading { letter: letter.clone(), body: None, failed: false, slow: false, pays: letter.is_about_paying(None), ticket: None, live, asked: Reach::None, want: [true; 3], lost: [0; 3], fell: [!live; 3], runs: vec![], visible: false });
        self.push(Where::Panel, Page::Letter(letter.id));
        if let Some(b) = self.mail.ready(letter) { self.put_body(b); }
        if !live { self.check_mail(true); }
        self.after(0.4, Tag::Slow, |a| if let Some(r) = &mut a.reading { r.slow = true; });
        self.follow();
    }

    /// 离开这一页就不取了，小进程马上关掉
    pub(super) fn close_letter(&mut self) -> Option<Letter> {
        let r = self.reading.take()?;
        for t in [Tag::Slow, Tag::Read] { self.cancel(t); }
        if let Some(line) = &self.mail.line { for t in r.runs.iter().filter_map(|r| r.waiting.as_ref().map(|w| w.0)).chain(r.ticket) { line.leave(t); } }
        self.orders.extend(r.runs.iter().map(|r| Order::Errand(r.id, Errand::Stop)));
        Some(r.letter)
    }

    /// 图放到哪一步。设置里可以让谁来取都一样的那些自己显示
    pub fn reach(&self) -> Reach { self.reading.as_ref().map_or(Reach::None, |r| r.asked).max(if self.settings().auto_pictures { Reach::Common } else { Reach::None }) }
    pub fn allow(&mut self, step: Reach) {
        if let Some(r) = &mut self.reading { r.asked = step; }
        self.follow();
    }
    /// 没取到的图再试一次；正文没取到的也是
    pub fn retry(&mut self) {
        let Some(r) = &mut self.reading else { return };
        for i in 0..3 { r.want[i] |= r.lost[i] > 0; }
        r.failed = false;
        self.follow();
    }

    fn put_body(&mut self, body: Arc<Body>) {
        let Some(r) = &mut self.reading else { return };
        r.pays = r.letter.is_about_paying(Some(&body));
        self.mail.open_album(&r.letter, &body);
        r.body = Some(body);
    }

    /// 正文露出来了。话都在图里、图正在取的，出来了才算
    fn is_visible(&self) -> bool {
        let Some((r, body)) = self.reading.as_ref().and_then(|r| Some((r, r.body.as_ref()?))) else { return false };
        !body.blocks.is_empty() && (!body.is_pictorial() || self.mail.album(&r.letter).is_none_or(|a| a.started || !a.is_due(self.reach())))
    }

    /// 开着的信跟上眼下的情形：连上了接着取，答应了的图去取，露出来半秒算读过
    pub(super) fn follow(&mut self) {
        let Some(r) = &mut self.reading else { return };
        let live = self.mail.state == State::Live;
        if live != r.live {
            r.live = live;
            if live { r.failed = false; } else { r.ticket = None; }
        }
        if live {
            for i in 0..3 { if r.fell[i] && r.lost[i] > 0 { (r.fell[i], r.want[i]) = (false, true); } }
            // 邮箱里的图断了线就取不到，连上了再取
            r.want[0] |= r.fell[0] && r.body.is_some() && r.runs.iter().all(|x| x.step != Reach::None);
            if r.want[0] && r.body.is_some() { r.fell[0] = false; }
        } else {
            r.fell = [true; 3];
        }
        if live && r.body.is_none() && !r.failed && r.ticket.is_none() {
            let letter = r.letter.clone();
            let ticket = self.mail.ticket();
            let asked = self.mail.now(&letter).is_some() && self.mail.line.as_ref().map(|l| l.read(letter.id, self.mail.shelf.validity, ticket)).is_some();
            let r = self.reading.as_mut().unwrap();
            if asked { r.ticket = Some(ticket); } else { r.failed = true; }
        }
        let reach = self.reach();
        for step in Reach::ALL { if step <= reach && (step != Reach::None || live) { self.pull(step); } }
        let visible = self.is_visible();
        let r = self.reading.as_mut().unwrap();
        if visible == r.visible { return; }
        r.visible = visible;
        self.cancel(Tag::Read);
        if visible {
            self.after(0.45, Tag::Read, |a| {
                let Some(l) = a.reading.as_ref().filter(|r| r.visible && a.panel.top() == Some(Page::Letter(r.letter.id))).map(|r| r.letter.clone()) else { return };
                if a.mail.now(&l).is_some_and(|m| m.unread) { a.mark(&l, false); }
            });
        }
    }

    fn body_came(&mut self, ticket: usize, body: Option<Arc<Body>>) {
        let live = self.mail.state == State::Live;
        let Some(r) = self.reading.as_mut().filter(|r| r.ticket == Some(ticket)) else { return };
        r.ticket = None;
        match body {
            Some(b) => self.put_body(b),
            None => r.failed = live,
        }
    }

    // ---- 取图 ----

    fn pull(&mut self, step: Reach) {
        let room = Room { scale: self.scale, ..crate::views::LETTER };
        let Some(r) = &mut self.reading else { return };
        let Some(body) = r.body.clone().filter(|_| r.want[step as usize]) else { return };
        (r.want[step as usize], r.lost[step as usize]) = (false, 0);
        let Some((web, own)) = self.mail.album_mut(r.letter.id).map(|a| a.wants(&body, step, room)) else { return };
        if web.is_empty() && own.is_empty() { return; }
        let id = self.mail.ticket();
        self.orders.push(Order::Errand(id, Errand::Start));
        self.orders.extend(web.into_iter().map(|o| Order::Errand(id, Errand::Ask(o, None))));
        r.runs.push(Run { id, step, own: own.into(), room: 32_000_000, waiting: None });
        self.feed(id);
    }

    /// 信里自己带着的，取到一张说一张；都说完了，小进程做完就自己走
    fn feed(&mut self, id: usize) {
        let Some(r) = &mut self.reading else { return };
        let Some(run) = r.runs.iter_mut().find(|x| x.id == id) else { return };
        while let Some((want, part)) = run.own.pop_front() {
            if part.size > run.room.min(PicturePart::MOST) { continue; }
            let ticket = self.mail.ticket();
            let Some(line) = &self.mail.line else { continue };
            run.waiting = Some((ticket, want, part.size));
            return line.picture(part, r.letter.id, self.mail.shelf.validity, ticket);
        }
        self.orders.push(Order::Errand(id, Errand::Done));
    }
    fn picture_came(&mut self, ticket: usize, data: Option<Vec<u8>>) {
        let Some(run) = self.reading.as_mut().and_then(|r| r.runs.iter_mut().find(|x| x.waiting.as_ref().is_some_and(|w| w.0 == ticket))) else { return };
        let (_, want, size) = run.waiting.take().unwrap();
        // 事先说的大小不一定准
        run.room = run.room.saturating_sub(size.max(data.as_ref().map_or(0, Vec::len)));
        let id = run.id;
        if let Some(d) = data { self.orders.push(Order::Errand(id, Errand::Ask(want, Some(d)))); }
        self.feed(id);
    }

    /// 小进程交回来一张
    pub fn picture_placed(&mut self, id: usize, a: Answer, pixels: Vec<u8>) {
        let Some(letter) = self.reading.as_ref().filter(|r| r.runs.iter().any(|x| x.id == id)).map(|r| r.letter.id) else { return };
        if let Some(album) = self.mail.album_mut(letter) { album.place(a, pixels); }
        self.follow();
    }
    /// 小进程走了：这一步取完了
    pub fn errand_over(&mut self, id: usize) {
        let Some(r) = &mut self.reading else { return };
        let Some(i) = r.runs.iter().position(|x| x.id == id) else { return };
        let run = r.runs.remove(i);
        if let (Some(line), Some(w)) = (&self.mail.line, &run.waiting) { line.leave(w.0); }
        if let Some(album) = self.mail.album_mut(r.letter.id) { r.lost[run.step as usize] = album.finish(run.step); }
        self.follow();
    }

    /// 现在不处理，留成未读，退回列表
    pub fn set_aside(&mut self) {
        let Some(l) = self.reading.as_ref().map(|r| r.letter.clone()) else { return };
        self.mark(&l, true);
        self.pop(Where::Panel);
    }

    /// 寄信的商家有哪几个订阅，只要这期能标“已付”的和已经标过的
    pub fn subs_about(&self, l: &Letter) -> Vec<&Subscription> {
        let mut all = self.active();
        all.retain(|s| s.payable(self.today, None).or_else(|| s.settled(self.today)).is_some() && l.comes_from(s));
        all.truncate(3);
        all
    }

    /// 收起面板：图都放掉，正文留着。看到一半的信，两分钟里再打开还在
    pub(super) fn rest_mail(&mut self) {
        let open = matches!(self.panel.top(), Some(Page::Letter(_)));
        self.glance = self.close_letter().filter(|_| open).map(|l| (l, self.now() + 120));
        self.panel.forget(|p| matches!(p, Page::Letter(_)));
        for (_, a) in &mut self.mail.albums { a.rest(); }
        self.cancel(Tag::Eye);
        (self.tab, self.eyed) = (Tab::Subs, None);
    }
    pub(super) fn forget_glance(&mut self) { self.glance = None; }
    /// 打开面板：接着看刚才那封，或者接着填上次没填完的
    pub fn resume(&mut self) {
        if self.resume_scan() { return; }
        match self.glance.take().filter(|g| g.1 > self.now()) {
            Some((l, _)) => {
                self.tab = Tab::Mail;
                self.show_letter(&l);
            }
            None => { self.panel.resume(); }
        }
    }

    // ---- 提醒 ----

    /// 刚唤醒、解锁：先核对一遍，等三秒再说压着的，在手机上读过的就不说了。没连上就核对不了，等连上再说
    pub fn woke(&mut self) {
        self.check_mail(true);
        if self.mail.state != State::Off { self.greet_in(3.0); }
    }
    fn greet_in(&mut self, seconds: f64) {
        self.mail.hold = self.has_fresh();
        if !self.mail.hold { return; }
        self.after(seconds, Tag::Greet, |a| if a.mail.state == State::Live { (a.mail.hold, a.edited) = (false, true); });
    }
    pub fn has_fresh(&self) -> bool { !self.mail.fresh.is_empty() }
    /// 面板打开了，人自己看得见
    pub fn drop_fresh(&mut self) {
        if !self.has_fresh() { return; }
        self.mail.fresh.clear();
        self.after(1.0, Tag::Mail, Self::save_mail);
    }
    /// 说到一半让给扣款的，回头再说
    pub(super) fn requeue(&mut self, list: &[Letter]) {
        let old = list.iter().filter(|l| !self.mail.fresh.iter().any(|f| f.id == l.id)).cloned().collect::<Vec<_>>();
        self.mail.fresh.extend(old);
    }
    /// 还没读、也没设成不提醒的
    pub(super) fn worth(&self, list: Vec<Letter>) -> Vec<Letter> { list.into_iter().filter(|l| !self.is_muted(l) && self.mail.now(l).is_some_and(|m| m.unread)).collect() }

    /// 刚到的邮件要不要弹。夜里只亮小点；锁着屏、开着全屏时先留着；面板开着就在面板里说一声
    pub fn greet(&mut self, scene: Scene) -> Option<Note> {
        if self.mail.fresh.is_empty() || self.mail.hold { return None; }
        let list = std::mem::take(&mut self.mail.fresh);
        let list = self.worth(list);
        let none = list.is_empty() || self.is_night(self.now());
        // 扣款的先说
        let busy = scene.sight == Sight::Closed && self.show.is_some() && !self.is_telling_mail();
        if !none && (scene.locked || scene.full || busy) {
            self.mail.fresh = list;
            return None;
        }
        self.after(1.0, Tag::Mail, Self::save_mail);
        if none { return None; }
        if scene.sight == Sight::Closed { return Some(self.mail_note(list, false)); }
        if self.tab == Tab::Subs && self.panel.toast.as_ref().is_none_or(|t| t.undo.is_none()) {
            let words = if list.len() > 1 { T!("来了 %d 封新邮件", list.len()) } else if self.settings().mail_details { T!("%@ 发来新邮件", &list[0].from) } else { T!("来了一封新邮件").into() };
            self.say(Some(Where::Panel), words, None);
        }
        None
    }

    /// 写成一张通知。最多点三个名字
    pub fn mail_note(&self, letters: Vec<Letter>, demo: bool) -> Note {
        let full = self.settings().mail_details;
        let (title, lines) = if let [l] = &letters[..] {
            let subject = if l.subject.is_empty() { T!("（没有标题）").to_owned() } else { l.subject.clone() };
            let lines = if full { vec![subject, l.snippet.clone()] } else { vec![T!("点开看看").to_owned()] };
            (if full { l.from.clone() } else { T!("来了一封新邮件").into() }, lines.into_iter().filter(|l| !l.is_empty()).collect())
        } else {
            let mut names: Vec<&str> = vec![];
            for l in &letters { if !names.contains(&&*l.from) { names.push(&l.from); } }
            let who = names[..names.len().min(3)].join(T!("、")) + if names.len() > 3 { T!(" 等") } else { "" };
            (T!("来了 %d 封新邮件", letters.len()), vec![if full { who } else { T!("点开看看").into() }])
        };
        Note { charges: vec![], letters, title, lines, icon: None, day: self.today, demo }
    }
    /// 设置里的“来一封试试”：最新的一封，没有就编一封
    pub fn sample_mail(&self) -> Note {
        let made = || Letter { id: 0, thread: 0, from: "Mio".into(), address: String::new(), subject: T!("新邮件会这样提醒你").into(), snippet: T!("点一下就能打开它").into(), date: self.now(), unread: true };
        self.mail_note(vec![self.mail.letters.first().cloned().unwrap_or_else(made)], true)
    }

    /// 系统通知上带的话，点了会原样送回来：做什么、哪个邮箱、哪几封
    pub(super) fn mail_words(&self, what: &str, list: &[Letter]) -> String {
        let ids = list.iter().map(|l| l.id.to_string()).collect::<Vec<_>>().join(",");
        format!("{what}|{}|{}|{ids}", mask(self.mail.account.as_deref().unwrap_or("")), self.mail.shelf.validity)
    }
    /// 点了邮件的通知。换过邮箱、重新编过号的，只打开列表
    pub(super) fn mail_clicked(&mut self, what: &str, rest: &str) {
        // 被通知叫起来的，先把上次的列表读进来
        let woken = self.mail.state == State::Off;
        if woken { self.start_mail(); }
        let mut parts = rest.split('|').map(|p| p.split(',').filter_map(|n| n.parse::<u32>().ok()).collect::<Vec<_>>());
        let head = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let ids = parts.next().filter(|_| head == (vec![mask(self.mail.account.as_deref().unwrap_or(""))], vec![self.mail.shelf.validity])).unwrap_or_default();
        let list: Vec<_> = self.mail.letters.iter().filter(|l| ids.contains(&l.id)).cloned().collect();
        // 说了好几封的，就算只剩一封也看列表
        let one = ids.len() == 1;
        if what == "read" && !list.is_empty() {
            self.mail.mark(&ids, false);
            if !woken { return; }
            return self.orders.push(Order::Mail(None));
        }
        self.orders.push(Order::Mail(list.into_iter().next().filter(|_| one)));
    }
}
