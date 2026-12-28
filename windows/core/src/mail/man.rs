//! 和 Gmail 保持一条连接，平时只是挂着等它通知（IMAP IDLE），不定时去问。
//! 断了自动重连，并补上中间到的邮件。自己占一个线程，所有事情排成一队，一件件做；没事时一直睡着。
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::Letter;
use super::body::Body;
use super::imap::{Fetched, Part, PicturePart, Reader, Refusal, Reply, Shape, Token, Trouble};
use super::mime;
use super::shelf::Shelf;
use crate::day::{Day, GMT, Moment};

/// 怎么连、怎么等，由各个系统自己实现
pub trait Wire {
    /// 连上，加密的话握好手。会等，最多这么久；中途有人叫醒它，就问一声还要不要连
    fn open(&mut self, within: Duration, over: &dyn Fn() -> bool) -> bool;
    fn send(&mut self, bytes: &[u8]) -> bool;
    fn close(&mut self);
    /// 一直睡到有事，或者到时间。没连着的时候也能睡
    fn wait(&mut self, until: Option<Instant>) -> Event;
    /// 有没有网。拿不准就说有
    fn is_online(&self) -> bool;
}

pub enum Event {
    Data(Vec<u8>),
    /// 有人叫醒它
    Poke,
    /// 网络变了：断了、恢复了、换了一个
    Road,
    Late,
    Closed,
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Connecting,
    Live,
    Offline,
    Refused(Refusal),
}

/// 标成已读或未读。validity 是编号属于哪一套，邮件重新编过号，同一个编号就是别的信了
#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    pub ids: Vec<u32>,
    pub read: bool,
    pub validity: u32,
}

/// 告诉外面的事
pub enum News {
    State(State),
    Shelf(Shelf, Vec<Letter>),
    /// 取好的正文，只在内存里
    Bodies(HashMap<u32, Arc<Body>>),
    /// 有人点开了等着的。没取到就是空
    Body(usize, Option<Arc<Body>>),
    Picture(usize, Option<Vec<u8>>),
}

// MARK: 外面能做的

enum Order {
    Check,
    Mark(Mark),
    Read { id: u32, validity: u32, reader: usize },
    Picture { id: u32, validity: u32, part: PicturePart, reader: usize },
    Leave(usize),
    Eye(u32),
    Primary(bool),
}

#[derive(Default)]
struct Desk {
    orders: VecDeque<Order>,
    /// 还没告诉服务器的标记
    marks: VecDeque<Mark>,
    over: bool,
}

/// 外面拿着它说话。poke 把睡着的线程叫醒
#[derive(Clone)]
pub struct Line {
    desk: Arc<Mutex<Desk>>,
    poke: Arc<dyn Fn() + Send + Sync>,
}

impl Line {
    pub fn new(poke: impl Fn() + Send + Sync + 'static) -> Self { Self { desk: Arc::default(), poke: Arc::new(poke) } }

    fn post(&self, order: Order) {
        let mut desk = self.desk.lock().unwrap();
        if desk.over {
            // 已经停下的不会再去办。标记留着，交给下一任
            if let Order::Mark(m) = order { desk.marks.push_back(m); }
            return;
        }
        desk.orders.push_back(order);
        drop(desk);
        (self.poke)();
    }

    /// 刚唤醒、打开了面板：看看连接还通不通，顺便核对一遍。人要看，就算正歇着也马上去
    pub fn check(&self) { self.post(Order::Check) }
    pub fn mark(&self, ids: Vec<u32>, read: bool, validity: u32) { self.post(Order::Mark(Mark { ids, read, validity })) }
    /// 取一封信的正文。不改变已读状态，也不存下来
    pub fn read(&self, id: u32, validity: u32, reader: usize) { self.post(Order::Read { id, validity, reader }) }
    /// 取信里带着的一张图
    pub fn picture(&self, part: PicturePart, id: u32, validity: u32, reader: usize) { self.post(Order::Picture { id, validity, part, reader }) }
    /// 不想等了
    pub fn leave(&self, reader: usize) { self.post(Order::Leave(reader)) }
    /// 鼠标停在这封上，先取起来
    pub fn eye(&self, id: u32) { self.post(Order::Eye(id)) }
    pub fn primary_only(&self, on: bool) { self.post(Order::Primary(on)) }

    /// 停下来就不能再开始。交出还没告诉服务器的标记，给下一任接着办
    pub fn stop(&self) -> Vec<Mark> {
        let mut desk = self.desk.lock().unwrap();
        desk.over = true;
        let late: Vec<_> = desk.orders.drain(..).filter_map(|o| if let Order::Mark(m) = o { Some(m) } else { None }).collect();
        let all = desk.marks.drain(..).chain(late).collect();
        drop(desk);
        (self.poke)();
        all
    }
}

// MARK: 线程里的

/// 隔这么久续一次。协议要求不超过 29 分钟
const RENEW: Duration = Duration::from_secs(24 * 60);
/// 只留 30 天；第一次最多列 200 封未读，其中最新的 50 封带一行摘要
const KEEP_DAYS: i64 = 30;
const MOST: usize = 300;
const FIRST_MOST: usize = 200;
const SNIPPETS: usize = 50;
/// 一条命令最多收这么多字节，超过说明不对劲
const FLOOD: usize = 24_000_000;
/// Gmail 说来了新邮件，搜索有时要过几秒才搜得到，所以隔一会儿再找两次
const AGAIN: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(25)];
/// 一分钟最多核对这么多次，再多就歇一分钟，免得服务器一直说有变化、我们一直问
const MOST_ROUNDS: usize = 20;
/// 面板里不用滚动就能看到的这几封，正文提前取好，点开不用等。连同刚看过的，最多留这么多封
const FRONT: usize = 10;
const MOST_BODIES: usize = 14;
/// 提前取好的，一封最多占这么多内存
const HEAVY: usize = 500_000;

const fn secs(n: u64) -> Duration { Duration::from_secs(n) }
fn now() -> Instant { Instant::now() }

enum Signal {
    Reply(Reply),
    Nudge,
    Work,
    Road,
    Late,
    Closed,
}

pub struct Mailman<W: Wire> {
    wire: W,
    line: Line,
    tell: Box<dyn Fn(News)>,
    clock: fn() -> Moment,
    /// 给测试用，把等的时间缩短
    pace: u32,
    account: String,
    password: String,
    /// 这个密码以前登录成功过
    trusted: bool,
    shelf: Shelf,
    primary_only: bool,

    replies: VecDeque<Reply>,
    reader: Reader,
    linked: bool,
    /// 网络断了，到这时还没恢复就重新连
    shaky: Option<Instant>,
    tag: usize,
    intake: usize,

    /// 点开了等着看正文的：哪封、是谁在等
    asks: VecDeque<(u32, usize)>,
    /// 已经知道由哪几块组成的邮件，再取正文就少问一次
    shapes: HashMap<u32, Shape>,
    /// 等着看的图，和取到一半的
    photos: VecDeque<Photo>,
    /// 信里带的图一口一口取，中间让得开新邮件和刚点开的信。一口多少字节，看上一口取得快不快
    bite: usize,
    /// 取好的正文；最近取的排在后面
    bodies: HashMap<u32, Arc<Body>>,
    order: Vec<u32>,
    /// 鼠标停着的那封，多半马上要点。提前取不到的不反复取
    eyed: Option<u32>,
    missing: HashSet<u32>,
    /// 提前取的时候断了几次，中间一封都没取到。网太慢就不提前取了，免得一直断线、收不到新邮件
    slips: usize,
    /// 收件箱打开了，可以取信；正在给点开的人取
    inside: bool,
    serving: bool,

    arrived: bool,
    changed: bool,
    stale: bool,
    /// 收件箱里有几封
    count: u32,
    upcoming: u32,
    /// 还要再找几次新邮件，各隔多久。从 waited 数起，中途去忙别的也不从头数
    looks: Vec<Duration>,
    waited: Option<Instant>,
    /// 换过几次筛选条件；换之前问到的结果不要
    era: usize,
    /// 核对期间，服务器又单独说过哪封没读、哪封读了，以后说的为准
    noted: HashMap<u32, bool>,
    /// 列表变了，还没告诉界面。攒到手头的消息都看完再说，一次标很多封也只更新一次
    dirty: bool,
    state: Option<State>,
    /// 最近一分钟里核对的时刻
    rounds: Vec<Instant>,
    /// 回答太长，收不下；从那以后一封封问，好知道是哪封。这几封不再问
    flooded: bool,
    single: bool,
    giants: HashSet<u32>,
    /// Gmail 单独也不给的，下次排到最后再问，别挡着后面的
    denied: HashSet<u32>,
}

struct Photo {
    id: u32,
    part: PicturePart,
    reader: usize,
    half: Vec<u8>,
}

type Outcome<T> = Result<T, Trouble>;

fn uid(f: &Fetched) -> Option<u32> { f.get("UID")?.string()?.parse().ok() }
fn is_seen(flags: &[Token]) -> bool { flags.iter().any(|t| t.string().is_some_and(|s| s.eq_ignore_ascii_case("\\seen"))) }
fn list(ids: &[u32]) -> String { ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",") }
fn fetched(replies: &[Reply]) -> impl Iterator<Item = Fetched> { replies.iter().filter_map(Reply::fetched) }

/// 服务器不答应，只算这一条没办成；别的错都要断开重来
fn allowed<T>(r: Outcome<T>) -> Outcome<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(Trouble::Failed { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

impl<W: Wire> Mailman<W> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(wire: W, line: Line, account: &str, password: &str, trusted: bool, shelf: Shelf, primary_only: bool, clock: fn() -> Moment, tell: impl Fn(News) + 'static) -> Self {
        let shelf = if shelf.account == account { shelf } else { Shelf { account: account.into(), ..Shelf::default() } };
        Self {
            wire, line, tell: Box::new(tell), clock, pace: 1, account: account.into(), password: password.into(), trusted, shelf, primary_only,
            replies: VecDeque::new(), reader: Reader::default(), linked: false, shaky: None, tag: 0, intake: 0, asks: VecDeque::new(), shapes: HashMap::new(), photos: VecDeque::new(), bite: 200_000, bodies: HashMap::new(), order: vec![], eyed: None, missing: HashSet::new(), slips: 0,
            inside: false, serving: false, arrived: false, changed: false, stale: true, count: 0, upcoming: 0, looks: vec![], waited: None, era: 0, noted: HashMap::new(), dirty: false, state: None, rounds: vec![], flooded: false, single: false, giants: HashSet::new(), denied: HashSet::new(),
        }
    }

    /// 测试时快进：所有的等待都除以这个数
    pub fn hurried(mut self, pace: u32) -> Self { self.pace = pace; self }

    fn is_over(&self) -> bool { self.line.desk.lock().unwrap().over }
    fn report(&mut self, s: State) { if self.state.as_ref() != Some(&s) { self.state = Some(s.clone()); (self.tell)(News::State(s)); } }
    fn show(&mut self, fresh: Vec<Letter>) { self.dirty = false; (self.tell)(News::Shelf(self.shelf.clone(), fresh)); }
    fn after(&self, time: Duration) -> Instant { now() + time / self.pace }

    // MARK: 主循环

    pub fn run(mut self) {
        let (mut tries, mut refusals) = (0u32, 0);
        while !self.is_over() {
            if tries == 0 { self.report(State::Connecting); }
            let mut since = None;
            let Err(end) = self.stay(&mut since, &mut refusals);
            self.hang_up();
            if let Trouble::Refused(why) = end {
                refusals += 1;
                // 以前登录成功过的，Google 偶尔也会误说密码不对，隔几秒再试一次才算数
                if refusals > 1 || !self.trusted {
                    self.line.desk.lock().unwrap().over = true;
                    self.dismiss();
                    return self.report(State::Refused(why));
                }
            }
            if self.is_over() { break; }
            // 连上没多久就断的，越等越久，免得反复登录惹恼 Google
            if since.is_some_and(|s| now() - s > secs(60) / self.pace) { tries = 0; }
            self.report(State::Offline);
            self.dismiss();
            self.stale = true;
            tries += 1;
            self.pause(secs((1 << tries.min(9)).min(300)));
        }
        self.dismiss();
    }

    /// 连上以后一直待着，直到断开
    fn stay(&mut self, since: &mut Option<Instant>, refusals: &mut usize) -> Outcome<std::convert::Infallible> {
        self.open()?;
        self.login()?;
        *refusals = 0;
        self.trusted = true;
        self.select()?;
        loop {
            if self.is_over() { return Err(Trouble::Closed); }
            self.work()?;
            if self.arrived || self.stale || self.changed { self.rounds.push(now()); }
            if self.arrived && self.shelf.next > 0 { self.look()?; self.work()?; }
            if self.stale || self.changed { self.sync()?; }
            self.report(State::Live);
            since.get_or_insert_with(now);
            self.photograph()?;
            self.prepare()?;
            self.idle()?;
        }
    }

    /// 没网时一直等到有网；有网时等一会儿再试
    fn pause(&mut self, time: Duration) {
        let mut until = self.after(time);
        while !self.is_over() {
            let until_now = self.wire.is_online().then_some(until);
            match self.take(until_now) {
                Signal::Late => return,
                Signal::Nudge if self.wire.is_online() => return,
                // 刚连上网，等它稳一稳
                Signal::Road => until = until.min(self.after(Duration::from_millis(1500))),
                _ => {}
            }
        }
    }

    // MARK: 等

    /// 睡到有事为止。外面交代的事，在这里收下
    fn take(&mut self, until: Option<Instant>) -> Signal {
        loop {
            if let Some(r) = self.replies.pop_front() { return Signal::Reply(r); }
            let (order, over) = { let mut desk = self.line.desk.lock().unwrap(); (desk.orders.pop_front(), desk.over) };
            if over { return Signal::Closed; }
            if let Some(o) = order { if let Some(s) = self.obey(o) { return s; } continue; }
            if self.dirty { self.show(vec![]); }
            let nearest = match (until, self.shaky) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) };
            match self.wire.wait(nearest) {
                Event::Data(d) => {
                    self.intake += d.len();
                    self.reader.feed(&d);
                    if self.intake >= FLOOD { self.flooded = true; self.lose(); return Signal::Closed; }
                    loop {
                        match self.reader.next() {
                            Ok(Some(r)) => self.replies.push_back(r),
                            Ok(None) => break,
                            Err(_) => { self.flooded = true; self.lose(); return Signal::Closed; }
                        }
                    }
                }
                Event::Poke => {}
                Event::Road if !self.linked => return Signal::Road,
                // 断了十秒就当断线，重新连；很快恢复的，看看它还通不通
                Event::Road => if !self.wire.is_online() { let at = self.after(secs(10)); self.shaky.get_or_insert(at); } else { self.shaky = None; return Signal::Nudge; },
                Event::Late if self.shaky.is_some_and(|s| s <= now()) => { self.lose(); return Signal::Closed; }
                Event::Late => return Signal::Late,
                Event::Closed => { self.lose(); return Signal::Closed; }
            }
        }
    }

    /// 收下交代的事。需要马上停下手里的等待去做的，返回信号
    fn obey(&mut self, order: Order) -> Option<Signal> {
        match order {
            Order::Check => { self.stale = true; self.rounds.clear(); return Some(Signal::Nudge); }
            Order::Mark(m) => {
                if m.validity != self.shelf.validity { return None; }
                for l in self.shelf.letters.iter_mut().filter(|l| m.ids.contains(&l.id)) { l.unread = !m.read; }
                self.line.desk.lock().unwrap().marks.push_back(m);
                self.show(vec![]);
            }
            Order::Read { id, validity, reader } => {
                if validity != self.shelf.validity { self.hand(reader, None); return None; }
                if let Some(b) = self.bodies.get(&id).cloned() { self.hand(reader, Some(b)); return None; }
                self.asks.push_back((id, reader));
            }
            Order::Picture { id, validity, part, reader } => {
                if validity != self.shelf.validity { (self.tell)(News::Picture(reader, None)); return None; }
                self.photos.push_back(Photo { id, part, reader, half: vec![] });
            }
            Order::Leave(reader) => { self.asks.retain(|a| a.1 != reader); self.photos.retain(|p| p.reader != reader); return None; }
            Order::Eye(id) => {
                if self.bodies.contains_key(&id) || self.missing.contains(&id) || self.slips >= 3 { return None; }
                self.eyed = Some(id);
            }
            Order::Primary(on) => {
                if on == self.primary_only { return None; }
                self.primary_only = on;
                self.era += 1;
                self.shelf.letters.clear();
                self.shelf.next = 0;
                self.set_looks(false);
                self.stale = true;
                self.rounds.clear();
                return Some(Signal::Nudge);
            }
        }
        Some(Signal::Work)
    }

    fn hand(&self, reader: usize, body: Option<Arc<Body>>) { (self.tell)(News::Body(reader, body)); }
    /// 都不用等了
    fn dismiss(&mut self) {
        for (_, reader) in std::mem::take(&mut self.asks) { self.hand(reader, None); }
        for p in std::mem::take(&mut self.photos) { (self.tell)(News::Picture(p.reader, None)); }
    }
    fn set_looks(&mut self, on: bool) { self.looks = if on { AGAIN.to_vec() } else { vec![] }; self.waited = None; }

    // MARK: 连接

    fn open(&mut self) -> Outcome<()> {
        self.hang_up();
        self.reader = Reader::default();
        self.replies.clear();
        self.intake = 0;
        let until = self.after(secs(25));
        let desk = self.line.desk.clone();
        if !self.wire.open(secs(20) / self.pace, &|| desk.lock().unwrap().over) { return Err(Trouble::Closed); }
        self.linked = true;
        // 服务器先打招呼
        loop {
            match self.take(Some(until)) {
                Signal::Reply(Reply::Note(t)) => return if t.first().and_then(Token::string).is_some_and(|s| s == "OK" || s == "PREAUTH") { Ok(()) } else { Err(Trouble::Closed) },
                Signal::Closed => return Err(Trouble::Closed),
                Signal::Late => return Err(Trouble::Timeout),
                _ => {}
            }
        }
    }

    /// 连接没了
    fn lose(&mut self) { self.linked = false; self.shaky = None; self.wire.close(); }
    fn hang_up(&mut self) { self.inside = false; self.serving = false; self.replies.clear(); self.lose(); }

    fn write(&mut self, s: &str) -> Outcome<()> { if self.linked && self.wire.send(s.as_bytes()) { Ok(()) } else { Err(Trouble::Closed) } }

    // MARK: 命令

    /// 发一条命令，等到它的答复。途中服务器说的别的话一并返回
    fn command(&mut self, text: &str) -> Outcome<Vec<Reply>> { self.command_within(text, secs(40)) }
    fn command_within(&mut self, text: &str, limit: Duration) -> Outcome<Vec<Reply>> {
        self.serve()?;
        self.tag += 1;
        self.intake = 0;
        let mine = format!("M{}", self.tag);
        self.write(&format!("{mine} {text}\r\n"))?;
        self.answer(&mine, limit)
    }

    fn answer(&mut self, mine: &str, limit: Duration) -> Outcome<Vec<Reply>> {
        let until = self.after(limit);
        let mut notes = vec![];
        loop {
            match self.take(Some(until)) {
                Signal::Reply(Reply::Done { tag, status, code, text }) if tag == mine => return if status == "OK" { Ok(notes) } else { Err(Trouble::Failed { code, text }) },
                Signal::Reply(r) => { self.notice(&r); notes.push(r); }
                Signal::Closed => return Err(Trouble::Closed),
                Signal::Late => return Err(Trouble::Timeout),
                _ => {}
            }
        }
    }

    /// 服务器随口告诉我们的变化
    fn notice(&mut self, r: &Reply) {
        match r.event().as_deref() {
            Some("EXISTS") => {
                // 同一个数会反复说，变多了才是来了新的
                let Reply::Note(t) = r else { return };
                let Some(n) = t[0].string().and_then(|s| s.parse().ok()) else { return };
                if n > self.count { self.arrived = true; self.set_looks(true); }
                self.count = n;
            }
            Some("EXPUNGE") => { self.changed = true; self.count = self.count.saturating_sub(1); }
            Some("VANISHED") => { self.changed = true; self.count = 0; }
            Some("FETCH") => {
                // 别处读过或标回未读
                let Some(f) = r.fetched() else { return };
                let Some(flags) = f.get("FLAGS").and_then(Token::items) else { return };
                // 连标题一起来的是最新的样子，之前单独说过的不算了
                if f.get("INTERNALDATE").is_some() { if let Some(id) = uid(&f) { self.noted.remove(&id); } return; }
                let Some(id) = uid(&f) else { self.changed = true; return };
                let unread = !is_seen(flags);
                self.noted.insert(id, unread);
                let pending = self.pending();
                if let Some(l) = self.shelf.letters.iter_mut().find(|l| l.id == id && l.unread != unread && !pending.contains(&id)) { l.unread = unread; self.dirty = true; }
            }
            _ => {}
        }
    }

    fn login(&mut self) -> Outcome<()> {
        let secret = mime::to_base64(format!("\0{}\0{}", self.account, self.password).as_bytes());
        match self.command(&format!("AUTHENTICATE PLAIN {secret}")) {
            Ok(_) => Ok(()),
            Err(Trouble::Failed { code, text }) => {
                // 原话万一带着密码，就不往外传
                let safe = if text.contains(&secret) || text.contains(&self.password) { "" } else { &text };
                Err(Refusal::judge(&code, safe).map_or(Trouble::Closed, Trouble::Refused))
            }
            Err(e) => Err(e),
        }
    }

    fn select(&mut self) -> Outcome<()> {
        let r = self.command("SELECT INBOX")?;
        let code = |name| r.iter().find_map(|r| r.code(name)).unwrap_or(0);
        let validity = code("UIDVALIDITY");
        // 邮件编号全部作废了，排着队的标记也不能再用，否则会标到别的邮件上
        if self.shelf.validity != validity {
            self.shelf = Shelf { account: self.shelf.account.clone(), validity, ..Shelf::default() };
            self.line.desk.lock().unwrap().marks.clear();
            self.shapes.clear();
            self.giants.clear();
            self.denied.clear();
            self.bodies.clear();
            self.order.clear();
            self.missing.clear();
            self.eyed = None;
            (self.tell)(News::Bodies(HashMap::new()));
            self.dismiss();
        }
        self.upcoming = code("UIDNEXT");
        // 断开期间可能来过新邮件，先找一遍
        self.changed = false;
        self.stale = true;
        self.arrived = self.shelf.next > 0;
        self.set_looks(true);
        self.inside = true;
        // 重新连上，取不到的再试一次。连着两次一取就断的，可能就是那封弄的，跳过它
        if self.slips < 2 { self.missing.clear(); }
        Ok(())
    }

    fn filter(&self) -> &'static str { if self.primary_only { " X-GM-RAW \"category:primary\"" } else { "" } }

    fn work(&mut self) -> Outcome<()> {
        loop {
            // 有人等着看的先取。取正文的时候收不到新邮件，所以取完一封，有新来的就先去看它
            if !self.asks.is_empty() { self.serve()?; if self.arrived { return Ok(()); } continue; }
            let Some(m) = self.line.desk.lock().unwrap().marks.front().cloned() else { return Ok(()) };
            // 服务器不答应就算了，重新核对一遍；不能卡在这一条上，后面的邮件都收不到
            if !m.ids.is_empty() && allowed(self.command(&format!("UID STORE {} {}FLAGS.SILENT (\\Seen)", list(&m.ids), if m.read { "+" } else { "-" })))?.is_none() { self.stale = true; }
            let mut desk = self.line.desk.lock().unwrap();
            if desk.marks.front() == Some(&m) { desk.marks.pop_front(); }
        }
    }

    /// 有人点开了信正等着看：不管手上在忙什么，下一条命令之前先给他取。一次取一封
    fn serve(&mut self) -> Outcome<()> {
        if !self.inside || self.serving { return Ok(()); }
        let Some((id, reader)) = self.asks.pop_front() else { return Ok(()) };
        if let Some(b) = self.bodies.get(&id).cloned() { self.hand(reader, Some(b)); return Ok(()); }
        self.serving = true;
        let got = allowed(self.body(id, secs(25)));
        self.serving = false;
        let b = got.as_ref().ok().and_then(|b| b.clone().flatten()).map(Arc::new);
        if let Some(b) = &b { self.store(id, b.clone()); }
        self.hand(reader, b);
        got.map(|_| ())
    }

    /// 信里带着的图不急，别的事都做完了才取。取完一口，有新的事就先去做，回头接着取
    fn photograph(&mut self) -> Outcome<()> {
        while !self.photos.is_empty() && !self.is_due() {
            let p = &self.photos[0];
            let (id, reader, from, asked, start) = (p.id, p.reader, p.half.len(), self.bite, now());
            let (text, section) = (format!("UID FETCH {id} (UID BODY.PEEK[{}]<{from}.{asked}>)", p.part.number), format!("BODY[{}]", p.part.number));
            let answer = match allowed(self.command_within(&text, secs(25))) {
                Ok(a) => a.unwrap_or_default(),
                Err(e) => { self.bite = 100_000; return Err(e); }
            };
            let took = start.elapsed();
            self.bite = if took < secs(1) { (asked * 2).min(1_600_000) } else if took > secs(3) { (asked / 2).max(100_000) } else { asked };
            // 等的工夫人走了，就不接着取
            if let Some(i) = self.photos.iter().position(|p| p.reader == reader) {
                // 服务器会顺口说这封刚被读过，那句里没有图
                let more = fetched(&answer).filter(|f| uid(f) == Some(id)).find_map(|f| f.starting(&section).and_then(Token::data).map(<[u8]>::to_vec));
                let p = &mut self.photos[i];
                let whole = match &more {
                    Some(m) => { p.half.extend(m); m.len() < asked || p.half.len() >= FLOOD }
                    None => true,
                };
                if whole {
                    let p = self.photos.remove(i).unwrap();
                    (self.tell)(News::Picture(reader, more.filter(|_| p.half.len() < FLOOD).map(|_| mime::decode(&p.half, &p.part.encoding))));
                }
            }
            if self.arrived || self.stale || self.changed || self.has_jobs() { return Ok(()); }
        }
        Ok(())
    }
    fn has_jobs(&self) -> bool { !self.asks.is_empty() || !self.line.desk.lock().unwrap().marks.is_empty() }

    /// 到了该再找一次新邮件的时候。平时由 idle 定着闹钟，取图的时候自己看表
    fn is_due(&mut self) -> bool {
        let Some(next) = self.looks.first().copied() else { return false };
        let from = *self.waited.get_or_insert_with(now);
        if from.elapsed() < next / self.pace { return false; }
        self.next_look();
        true
    }
    fn next_look(&mut self) { self.looks.remove(0); self.waited = None; self.arrived = true; }

    /// 没别的事了，把前面几封的正文先取好。一封一封来，有要紧的事马上让开；网慢时一回最多取十秒，剩下的等下次核对完再接着
    fn prepare(&mut self) -> Outcome<()> {
        let start = now();
        while !self.has_jobs() && self.photos.is_empty() && !self.arrived && !self.stale && !self.changed && self.slips < 3 && start.elapsed() < secs(10) {
            let Some(id) = self.eyed.into_iter().chain(self.front()).find(|id| !self.bodies.contains_key(id) && !self.missing.contains(id)) else { self.eyed = None; return Ok(()) };
            let before = self.slips;
            self.slips += 1;
            self.missing.insert(id);
            if let Some(Some(b)) = allowed(self.body(id, secs(10)))? && b.weight() < HEAVY { self.store(id, Arc::new(b)); }
            if self.bodies.contains_key(&id) { self.missing.remove(&id); } else { self.slips = before; }
        }
        Ok(())
    }

    /// 列表里排在最前面的：没读的在前，和面板里一样
    fn front(&self) -> Vec<u32> {
        let some = |unread: bool| self.shelf.letters.iter().filter(move |l| l.unread == unread).map(|l| l.id);
        some(true).chain(some(false)).take(FRONT).collect()
    }

    /// 留在内存里。多了就扔掉最早取的，排在前面的不扔
    fn store(&mut self, id: u32, b: Arc<Body>) {
        if !self.shelf.letters.iter().any(|l| l.id == id) { return; }
        self.slips = 0;
        self.bodies.insert(id, b);
        self.order.retain(|o| *o != id);
        self.order.push(id);
        let front = self.front();
        while self.bodies.len() > MOST_BODIES && let Some(i) = self.order.iter().position(|o| !front.contains(o)) { self.bodies.remove(&self.order.remove(i)); }
        (self.tell)(News::Bodies(self.bodies.clone()));
    }

    /// 已经归档或删掉的，取回来是空的
    fn body(&mut self, id: u32, limit: Duration) -> Outcome<Option<Body>> {
        // 先问组成、再取正文，两趟加起来等这么久。超时就得断线，所以每趟至少给五秒：中间可能插队取了一封慢的
        let until = now() + limit;
        let left = || until.saturating_duration_since(now()).max(secs(5));
        if !self.shapes.contains_key(&id) {
            let r = self.command_within(&format!("UID FETCH {id} (UID BODYSTRUCTURE)"), left())?;
            if let Some(s) = fetched(&r).filter(|f| uid(f) == Some(id)).find_map(|f| f.get("BODYSTRUCTURE").map(Shape::new)) { self.shapes.insert(id, s); }
        }
        let Some(shape) = self.shapes.get(&id).cloned() else { return Ok(None) };
        // 提前取的时候，人正好点开了这封，那边已经取来了
        self.serve()?;
        if let Some(b) = self.bodies.get(&id) { return Ok(Some((**b).clone())); }
        // 最多取六段
        let mut parts: Vec<&Part> = vec![];
        for p in shape.pieces.iter().flat_map(|p| p.html.iter().chain(&p.plain)) { if parts.len() > 6 { break; } if !parts.contains(&p) { parts.push(p); } }
        let more = parts.len() > 6;
        parts.truncate(6);
        if parts.is_empty() { return Ok(Some(Body::read(&shape, |_| None))); }
        let what: Vec<String> = parts.iter().map(|p| format!("BODY.PEEK[{}]<0.{}>", p.number, p.room())).collect();
        let r = self.command_within(&format!("UID FETCH {id} (UID {})", what.join(" ")), left())?;
        let Some(f) = fetched(&r).find(|f| uid(f) == Some(id) && f.starting("BODY[").is_some()) else { return Ok(None) };
        let mut got = Body::read(&shape, |p| f.starting(&format!("BODY[{}]", p.number)).and_then(Token::data).map(<[u8]>::to_vec));
        got.cut |= more;
        Ok(Some(got))
    }

    // MARK: 核对

    /// 刚在 Mio 里标过、还没告诉服务器的，以 Mio 为准
    fn pending(&self) -> HashSet<u32> { self.line.desk.lock().unwrap().marks.iter().flat_map(|m| m.ids.iter().copied()).collect() }
    fn known(&self) -> HashSet<u32> { self.shelf.letters.iter().map(|l| l.id).collect() }

    /// 找新来的。最后一次找完，才把起点往后挪；在那之前靠列表里有没有来判断是不是新的
    fn look(&mut self) -> Outcome<()> {
        // 让 Gmail 先刷新一下，不然搜到的可能还是旧结果。它顺口说的变化，接着一搜就都有了
        let mine = self.era;
        self.command("NOOP")?;
        self.arrived = false;
        // 等的工夫换了筛选条件，列表要从头来，那是 sync 的事
        if mine != self.era { return Ok(()); }
        let (from, last) = (self.shelf.next, self.looks.is_empty());
        let top = if last { self.search(&format!("UID {from}:*"))?.into_iter().filter(|n| *n >= from).max() } else { None };
        let mut found = self.search(&format!("UID {from}:* UNSEEN{}", self.filter()))?;
        found.retain(|n| *n >= from);
        let known = self.known();
        let ids: Vec<u32> = found[found.len().saturating_sub(MOST)..].iter().copied().filter(|n| !known.contains(n)).collect();
        let new = self.fetch(&ids)?;
        if mine != self.era { return Ok(()); }
        // 找的时候又来了新的，就还不能挪。有一时取不到的，停在它前面，下次核对时再取、再说
        if let Some(top) = top && self.looks.is_empty() { self.shelf.next = ids.iter().copied().find(|n| !self.giants.contains(n) && !new.iter().any(|l| l.id == *n)).unwrap_or(top.saturating_add(1)); }
        self.keep(new.clone(), new);
        Ok(())
    }

    /// 核对一遍：哪些没读、哪些在别处读过或归档了。不管新来的，那是 look 的事
    fn sync(&mut self) -> Outcome<()> {
        // 它顺口说的变化，接着一搜就都有了
        self.command("NOOP")?;
        self.stale = false;
        self.changed = false;
        self.noted.clear();
        let (mine, first, d) = (self.era, self.shelf.next == 0, (Day::of((self.clock)(), &GMT) + -KEEP_DAYS).parts());
        let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][d.month as usize - 1];
        let unread = self.search(&format!("UNSEEN SINCE {}-{month}-{}{}", d.day, d.year, self.filter()))?;
        let known = self.known();
        let recent = &unread[unread.len().saturating_sub(if first { FIRST_MOST } else { MOST })..];
        let new = self.fetch(&recent.iter().copied().filter(|n| !known.contains(n) && (first || *n < self.shelf.next)).collect::<Vec<_>>())?;
        // 以为没读、但服务器没列出来的，再单独问一次
        let listed: HashSet<u32> = unread.iter().copied().collect();
        let doubt: Vec<u32> = self.shelf.letters.iter().filter(|l| l.unread && !listed.contains(&l.id)).map(|l| l.id).collect();
        let (mut seen, mut here) = (HashSet::new(), HashSet::new());
        if !doubt.is_empty() {
            for f in fetched(&self.command(&format!("UID FETCH {} (UID FLAGS)", list(&doubt)))?) {
                let Some(id) = uid(&f) else { continue };
                here.insert(id);
                if is_seen(f.get("FLAGS").and_then(Token::items).unwrap_or(&[])) { seen.insert(id); }
            }
        }
        if mine != self.era { return Ok(()); }
        self.shelf.letters.retain(|l| !doubt.contains(&l.id) || here.contains(&l.id));
        let pending = self.pending();
        for l in self.shelf.letters.iter_mut().filter(|l| !pending.contains(&l.id) && !self.noted.contains_key(&l.id)) { if seen.contains(&l.id) { l.unread = false } else if listed.contains(&l.id) { l.unread = true } }
        if first { self.shelf.next = self.upcoming.max(unread.iter().max().copied().unwrap_or(0).saturating_add(1)); } else if unread.iter().any(|n| *n >= self.shelf.next && !known.contains(n)) { self.arrived = true; self.set_looks(true); }
        self.keep(new, vec![]);
        Ok(())
    }

    fn keep(&mut self, new: Vec<Letter>, mut fresh: Vec<Letter>) {
        let oldest = (self.clock)() - KEEP_DAYS * 86_400;
        self.shelf.letters.extend(new);
        self.shelf.letters.retain(|l| l.date > oldest);
        self.shelf.letters.sort_by_key(|l| std::cmp::Reverse((l.date, l.id)));
        self.shelf.letters.truncate(MOST);
        let kept = self.known();
        self.shapes.retain(|id, _| kept.contains(id));
        if self.order.iter().any(|id| !kept.contains(id)) { self.order.retain(|id| kept.contains(id)); self.bodies.retain(|id, _| kept.contains(id)); (self.tell)(News::Bodies(self.bodies.clone())); }
        fresh.retain(|l| kept.contains(&l.id));
        fresh.sort_by_key(|l| std::cmp::Reverse(l.id));
        self.show(fresh);
    }

    fn search(&mut self, what: &str) -> Outcome<Vec<u32>> {
        let mut all: Vec<u32> = self.command(&format!("UID SEARCH {what}"))?.iter().filter_map(Reply::found).flatten().collect();
        all.sort_unstable();
        Ok(all)
    }

    fn headers(&mut self, ids: &[u32]) -> Outcome<Vec<Reply>> {
        self.flooded = false;
        let r = self.command(&format!("UID FETCH {} (UID FLAGS INTERNALDATE X-GM-THRID BODYSTRUCTURE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT)])", list(ids)));
        if self.flooded { if let [one] = ids { self.giants.insert(*one); self.single = false; } else { self.single = true; } }
        r
    }

    /// 只取发件人、标题和正文开头一小段。用 PEEK，不会变成已读
    fn fetch(&mut self, ids: &[u32]) -> Outcome<Vec<Letter>> {
        let ids = &ids.iter().copied().filter(|id| !self.giants.contains(id)).collect::<Vec<_>>()[..];
        let mut heads = vec![];
        // 有一封取不了，就改成一封封取，别让它拖累其他的。连着几封都不给，是嫌我们问得多，下次再说
        let mut turned = 0;
        let mut queue = ids.to_vec();
        queue.sort_by_key(|id| self.denied.contains(id));
        for some in queue.chunks(if self.single { 1 } else { 100 }) {
            if turned >= 5 { break; }
            match allowed(self.headers(some))? {
                Some(r) => { heads.extend(r); turned = 0; }
                None if some.len() == 1 => { self.denied.insert(some[0]); turned += 1; }
                None => for id in some {
                    if turned >= 5 { break; }
                    if let Some(r) = allowed(self.headers(&[*id]))? { heads.extend(r); turned = 0; } else { self.denied.insert(*id); turned += 1; }
                },
            }
        }
        let brief = &ids[ids.len().saturating_sub(SNIPPETS)..];
        let (mut letters, mut parts) = (HashMap::<u32, Letter>::new(), Vec::<(Part, Vec<u32>)>::new());
        for f in fetched(&heads) {
            // 途中服务器单独说“这封读过了”，没有标题和日期，不能当成一封信
            let Some(id) = uid(&f).filter(|id| ids.contains(id) && f.starting("BODY[HEADER").is_some()) else { continue };
            letters.insert(id, Letter::read(&f, id, (self.clock)()));
            let Some(shape) = f.get("BODYSTRUCTURE").map(Shape::new) else { continue };
            // 摘要用纯文本那份就够，小得多
            if brief.contains(&id) && let Some(p) = shape.pieces.iter().find(|p| p.picture.is_none()).and_then(|p| p.plain.first().or(p.html.first())) {
                if let Some((_, group)) = parts.iter_mut().find(|(q, _)| q == p) { group.push(id) } else { parts.push((p.clone(), vec![id])) }
            }
            self.shapes.insert(id, shape);
        }
        // 正文位置和编码相同的一起取，少跑几趟。取不到就不显示摘要
        for (part, group) in parts {
            let Some(replies) = allowed(self.command(&format!("UID FETCH {} (UID BODY.PEEK[{}]<0.{}>)", list(&group), part.number, if part.html { 12_000 } else { 2_000 })))? else { continue };
            for f in fetched(&replies) {
                if let Some(l) = uid(&f).and_then(|id| letters.get_mut(&id)) && let Some(b) = f.starting("BODY[").and_then(Token::data) { l.snippet = mime::snippet(b, &part.encoding, part.charset.as_deref(), part.html); }
            }
        }
        // 就在这会儿，在手机上读了
        for (id, unread) in &self.noted { if let Some(l) = letters.get_mut(id) { l.unread = *unread; } }
        Ok(ids.iter().filter_map(|id| letters.remove(id)).collect())
    }

    // MARK: 挂着

    fn idle(&mut self) -> Outcome<()> {
        // 歇着的时候，服务器再说有变化也先记着，本来要再找的也先不找
        let minute = secs(60) / self.pace;
        self.rounds.retain(|r| r.elapsed() <= minute);
        let mut tired = self.rounds.len() >= MOST_ROUNDS;
        if self.has_jobs() || !self.photos.is_empty() || self.stale || !tired && (self.arrived || self.changed) { return Ok(()); }
        self.tag += 1;
        self.intake = 0;
        let mine = format!("M{}", self.tag);
        self.write(&format!("{mine} IDLE\r\n"))?;
        let mut hello = Some(self.after(secs(30)));
        let long = self.after(RENEW);
        let mut next = if tired { Some(now() + minute) } else { self.looks.first().copied().map(|l| *self.waited.get_or_insert_with(now) + l / self.pace) };
        // 要等服务器答应了，才能说“不等了”
        let (mut ready, mut leave) = (false, false);
        while !ready || !leave {
            let until = [hello, Some(long), next].into_iter().flatten().min();
            match self.take(until) {
                Signal::Reply(Reply::Ready) => { ready = true; hello = None; }
                // 没等我们说，它自己就不等了，或者根本不答应：当断线处理，隔一会儿再来
                Signal::Reply(Reply::Done { tag, .. }) if tag == mine => return Err(Trouble::Closed),
                Signal::Reply(r) => {
                    self.notice(&r);
                    if r.event().as_deref() == Some("BYE") { return Err(Trouble::Closed); }
                    leave |= !tired && (self.arrived || self.changed);
                }
                Signal::Closed => return Err(Trouble::Closed),
                Signal::Late => {
                    let now = now();
                    if hello.is_some_and(|h| h <= now) { return Err(Trouble::Timeout); }
                    // 反正要续期，顺便核对一遍：Gmail 不一定会说哪些在手机上读过了
                    if long <= now { self.stale = true; leave = true; }
                    if next.is_some_and(|n| n <= now) {
                        next = None;
                        if tired { tired = false; self.rounds.clear(); leave |= self.arrived || self.changed || !self.looks.is_empty(); } else { if self.waited.is_some() { self.next_look(); } self.arrived = true; leave = true; }
                    }
                }
                Signal::Nudge | Signal::Work => leave = true,
                Signal::Road => {}
            }
        }
        // 一下来好几封、或者在别处批量归档时，等一等一起处理
        if self.arrived || self.changed {
            let until = self.after(Duration::from_millis(900));
            loop {
                match self.take(Some(until)) {
                    Signal::Late | Signal::Work => break,
                    Signal::Closed => return Err(Trouble::Closed),
                    Signal::Reply(r) => self.notice(&r),
                    _ => {}
                }
            }
        }
        self.write("DONE\r\n")?;
        // 唤醒后连接可能已经死了，十秒没回音就当断了；有人等着看信时五秒
        let limit = secs(if self.asks.is_empty() && self.photos.is_empty() { 10 } else { 5 });
        self.answer(&mine, limit).map(|_| ())
    }
}
