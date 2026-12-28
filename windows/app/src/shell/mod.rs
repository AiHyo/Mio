//! 外壳：收系统的事，交给应用去改数据，再把窗口重新摆一遍；应用要系统办的事也在这里办。
pub mod clip;
pub mod event;
mod files;
mod imaging;
mod manager;
mod menu;
mod note;
pub mod panel;
pub mod pictures;
#[cfg(feature = "rehearse")]
mod play;
mod post;
#[cfg(feature = "rehearse")]
pub mod rehearse;
pub mod scan;
mod schedule;
mod secrets;
mod service;
pub mod setup;
pub mod speak;
pub mod system;
mod toast;
pub mod tray;
pub mod update;
mod web;
pub mod window;
pub mod worker;
mod wire;

use std::cell::RefCell;
use std::io::Write;

use mio_core::T;
use mio_core::database::NoteStyle;
use mio_core::store::Store;
use windows::Win32::Foundation::*;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use crate::App;
use crate::art::motion::now;
use crate::art::tray::Dot;
use crate::model::keys::{self, Combo};
use crate::model::nav::{Page, Where, key};
use crate::model::alarm::{Scene, Sight};
use crate::model::mail::{Errand, State, Tab};
use crate::model::note::Note;
use crate::model::{Order, Pane, Shortcut, Tag};
use crate::ui::host::{Do, Host};
use crate::ui::{self, Look, Palette};
use crate::views;
use event::{Event, Far, HOME, Keys};
use manager::Manager;
use menu::Menu;
use note::Card;
use panel::Panel;
use pictures::Courier;
use post::Post;
use scan::{Reader, Shot};
use schedule::{REMIND, Schedule};
use service::BACKGROUND;
use toast::{CALLED, Toasts};
use tray::Tray;

/// 样子上用到的设置。变了才重新摆
#[derive(Clone, PartialEq)]
struct Worn {
    palette: Palette,
    look: Look,
    language: String,
}

pub struct Shell {
    pub app: App,
    tray: Tray,
    panel: Option<Panel>,
    window: Option<Manager>,
    card: Option<Card>,
    menu: Option<Menu>,
    /// 已经登记的快捷键
    hooked: [Option<Combo>; 2],
    /// 上次看时面板露出来的是什么
    sight: Sight,
    locked: bool,
    schedule: Schedule,
    toasts: Toasts,
    post: Post,
    couriers: Vec<Courier>,
    /// 正在看截图的小进程，和是第几张
    reader: Option<(usize, Reader)>,
    /// 剪贴板里看过的那张，是它第几次换内容时的
    looked: u32,
    /// 等系统的截图：看见过它的界面没有、又有几次没看见了
    snip: (bool, u32, f64),
    /// 正在查新版、装新版的小进程
    updater: Option<update::Worker>,
    /// 是系统叫起来的：不放图标，办完事就走
    brief: bool,
    /// 因为点了通知被叫起来，还没听到点的是什么
    called: bool,
    held: bool,
    worn: Option<Worn>,
    /// 点图标之前面板刚因为失去焦点收起，这一下就不该再弹开
    left: f64,
    /// 应用自己排的事，已经约好的下一次
    next: Option<f64>,
    /// 面板没能到最前面时，最前面的是谁、面板什么时候打开的
    stray: (HWND, f64),
    /// 上次画面出错重来是什么时候
    mended: f64,
    /// 数据动过，窗口要重新摆
    stale: bool,
    /// 读屏软件已经念过的提示条、卡片
    said: (u32, u32),
    queue: Option<windows::System::DispatcherQueueController>,
}

/// 应用自己排的事，到点了
const TICK: usize = 2;
/// 下一次该看看有没有要提醒的
const ALARM: usize = 3;
/// 系统叫了起来，却迟迟没说点了什么
const SILENT: usize = 4;
/// 截图框好了没有，看一眼
const SNIP: usize = 6;
/// 面板丢了焦点，鼠标还按着：可能是去拖图来的，松手再决定收不收
const HOLD: usize = 7;
/// 面板是自己打开的，系统没让它到最前面，也就不会有“丢了焦点”：自己看着人有没有去点别处
const STRAY: usize = 8;

thread_local! { static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) }; }

/// 把排着队的事做完。手上正忙时先不管，忙完的那一趟会接着做
pub fn pump() {
    SHELL.with(|s| {
        let Ok(mut shell) = s.try_borrow_mut() else { return };
        let Some(shell) = shell.as_mut() else { return };
        while let Some(e) = event::next() {
            if let Err(e) = shell.take(e) {
                log(&e);
                shell.mend();
            }
        }
    });
}

fn log(e: &Error) {
    #[cfg(feature = "rehearse")]
    println!("error {e:?}");
    let _ = e;
}

pub fn run() {
    if let Err(e) = start() { log(&e); }
}

/// 读屏软件来问这个窗口了，马上抄一份清单给它
pub fn hear(h: HWND) { SHELL.with(|s| if let Ok(mut s) = s.try_borrow_mut() && let Some(s) = s.as_mut() { s.speak(Some(h)); }) }

/// 拖着的图能不能放在这个窗口上
pub fn welcomes(h: HWND) -> bool { SHELL.with(|s| s.try_borrow().is_ok_and(|s| s.as_ref().is_some_and(|s| s.at(h).is_some_and(|at| s.app.takes_picture(at))))) }

/// 要关机、注销了
pub fn ending() { SHELL.with(|s| if let Ok(mut s) = s.try_borrow_mut() && let Some(s) = s.as_mut() { s.leave(); }) }

/// 请已经开着的那个出来。它可能还没准备好，也可能正要走：不应声就等一会儿，它走了就自己来
unsafe fn take_over(one: HANDLE) -> bool {
    let start = now();
    while now() - start < 8.0 {
        if window::knock() { return false; }
        if unsafe { WaitForSingleObject(one, 100) } != WAIT_TIMEOUT { return true; }
    }
    // 卡死了才强制退出，而且先问过
    mio_core::language::choose(&Default::default(), &system::languages());
    let force = system::Ask { title: T!("之前开着的 Mio 没有反应"), text: T!("可以强制退出它，再打开这一份。最后几秒的改动可能没存上。"), buttons: &[T!("强制退出"), T!("取消")], tick: None };
    let stuck = window::home();
    if system::ask(&force).is_none_or(|a| a.0 != 0) { return false; }
    // 问的工夫里，它可能缓过来了，也可能已经换了一个
    if window::knock() { return false; }
    if stuck.is_some() { window::dismiss(stuck, 0); }
    unsafe { WaitForSingleObject(one, 5_000) != WAIT_TIMEOUT }
}

fn start() -> Result<()> {
    let called = std::env::args().any(|a| a == CALLED);
    let brief = called || std::env::args().any(|a| a == REMIND);
    // 自己点开的要打开面板；系统带起来的，安静待着
    let quiet = brief || std::env::args().any(|a| a == BACKGROUND);
    if setup::greet() { return Ok(()); }
    unsafe {
        let one = CreateMutexW(None, true, w!("Mio.Running"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS && !system::crowd() && (quiet || !take_over(one)) { return Ok(()); }
        window::register()?;
        let folder = system::folder();
        let app = match App::load(Store::new(&folder), system::zone(), system::shift(), system::languages()) {
            Ok(a) => a,
            Err(_) if brief => return Ok(()),
            Err(why) => {
                system::refuse(&why, &folder.join("mio.json"));
                return Ok(());
            }
        };
        let mut shell = Shell { app, tray: Tray::default(), panel: None, window: None, card: None, menu: None, hooked: [None; 2], sight: Sight::Closed, locked: false, schedule: Schedule::default(), toasts: Toasts::default(), post: Post::default(), couriers: vec![], reader: None, looked: 0, snip: (false, 0, 0.0), updater: None, stray: (HWND::default(), 0.0), brief, called, held: false, worn: None, left: -1.0, next: None, mended: f64::MIN, stale: false, said: (0, 0), queue: None };
        shell.app.look = system::look();
        shell.app.mail.file = system::cache().join("mail.json");
        shell.app.recall_update(system::cache().join("update.txt"));
        // 刚更新完，打开面板说一声
        if shell.app.land_update() || !quiet { shell.app.orders.push(Order::Open); }
        #[cfg(feature = "rehearse")]
        play::prepare(&shell.app);
        if !brief && !system::crowd() {
            service::follow();
            setup::follow();
            if !update::tidy() { shell.app.after(5.0, Tag::Tidy, |_| { update::tidy(); }); }
        }
        system::watch_session(HOME.get());
        if called {
            shell.toasts.begin()?;
            SetTimer(Some(HOME.get()), SILENT, 10_000, None);
        }
        if let Err(e) = shell.settle() {
            log(&e);
            shell.mend();
        }
        shell.arm();
        SHELL.set(Some(shell));
        #[cfg(feature = "rehearse")]
        rehearse::listen();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        ending();
        SHELL.with_borrow_mut(|s| if let Some(s) = s { s.toasts.close(); });
        SHELL.set(None);
    }
    Ok(())
}

impl Shell {
    fn take(&mut self, e: Event) -> Result<()> {
        let quiet = matches!(e, Event::Move(..) | Event::Leave(_) | Event::Beat(_));
        // 鼠标动个不停时，系统的定时器一直轮不上。锁屏的事要先记下，再看到点的
        if !matches!(e, Event::Session(_)) && self.app.soonest().is_some_and(|t| t <= now()) { self.stale |= self.app.tick(now()); }
        #[cfg(feature = "rehearse")]
        let line = if let Event::Line(l) = &e { Some(l.clone()) } else { None };
        let done = self.handle(e).and_then(|()| self.settle());
        #[cfg(feature = "rehearse")]
        if let Some(l) = line { println!("好 {l}"); }
        self.arm();
        done?;
        if !quiet { self.speak(None); }
        Ok(())
    }

    /// 应用自己排的事，约好下一次。没变就不动，反复重设会一直往后推
    fn arm(&mut self) {
        let next = self.app.soonest();
        if next == self.next { return; }
        self.next = next;
        unsafe { if let Some(at) = next { SetTimer(Some(HOME.get()), TICK, ((at - now()) * 1000.0).max(0.0) as u32 + 10, None); } else { let _ = KillTimer(Some(HOME.get()), TICK); } }
    }

    /// 画面出了错，多半是图形那一套断了：窗口全拆掉，它跟着放掉，管理窗口重新开一个
    fn mend(&mut self) {
        self.drop_panel();
        (self.menu, self.card) = (None, None);
        // 卡片没画出来不算提醒过，过一会儿再来
        self.app.unsaid();
        self.wait(60.0);
        if let Some(w) = &mut self.window { let _ = w.host.leave_edit(); }
        self.owed();
        // 刚重来过又坏，就不再开了，不然没完没了
        let last = std::mem::replace(&mut self.mended, now());
        if self.window.take().is_none() { return; }
        if now() - last > 10.0 { self.window = Manager::open(&self.app).ok(); }
        if self.window.is_none() { self.app.leave_window(); }
    }
    /// 马上拆掉面板，不等收起的动画。没打完的字先收好
    fn drop_panel(&mut self) {
        if let Some(p) = self.panel.as_mut().filter(|p| !p.is_closing()) {
            let _ = p.host.leave_edit();
            self.owed();
            self.app.rest();
        }
        self.panel = None;
    }
    /// 卡片换个地方、换个样子重新开，说到哪还接着说
    fn drop_card(&mut self) {
        if let Some(c) = &mut self.card { let _ = c.host.gone(); }
        self.owed();
        self.card = None;
    }

    /// 有读屏软件在听的话，把画面上有什么告诉它。fresh 是刚来问的那个窗口
    fn speak(&mut self, fresh: Option<HWND>) {
        let toasts = [Where::Panel, Where::Window].map(|w| self.app.nav(w).toast.as_ref().map(|t| (t.id, t.text.clone())));
        let (panel, window) = (self.panel.as_ref().map(|p| p.host.hwnd), self.window.as_ref().map(|w| w.host.hwnd));
        // 刚露面时读屏软件还没接上，念了也听不到
        let card = self.app.show.as_ref().filter(|s| s.seen).map(|s| (s.id, format!("{}\n{}", s.note.title, s.note.lines.join("\n"))));
        let said = self.said;
        for h in self.hosts().filter(|h| fresh.is_none_or(|f| f == h.hwnd)) {
            let news = if Some(h.hwnd) == panel { &toasts[0] } else if Some(h.hwnd) == window { &toasts[1] } else { &None };
            speak::refresh(h, "Mio", news.as_ref().filter(|t| t.0 > said.0).map(|t| &*t.1));
        }
        if let Some(c) = &self.card { speak::refresh(&c.host, "Mio", card.as_ref().filter(|c| c.0 > said.1).map(|c| &*c.1)); }
        self.said = (toasts.iter().flatten().map(|t| t.0).max().unwrap_or(0).max(said.0), card.map_or(0, |c| c.0).max(said.1));
    }

    fn handle(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Move(h, x, y) => self.host(h, |a| a.moved(x, y)),
            Event::Leave(h) => self.host(h, Host::gone),
            Event::Down(h, x, y, right) => self.host(h, |a| a.down(x, y, right)),
            Event::Up(h, x, y, right) => {
                let act = self.host(h, |a| a.up(x, y, right))?;
                let chosen = act.is_some() && self.is_menu(h);
                self.act(act);
                if chosen { self.menu = None; }
                Ok(())
            }
            Event::Wheel(h, turn, x, y) => self.host(h, |a| a.wheel(turn, x, y)),
            Event::Key(h, key, keys) => self.key(h, key, keys),
            Event::Typed(h) => {
                let act = self.host(h, |a| Ok(a.typed()))?;
                self.act(act);
                Ok(())
            }
            Event::Left(h, edit) => self.host(h, |a| a.left(edit)),
            Event::Active(h, on) => {
                if !on && self.is_menu(h) { self.menu = None; }
                if !on && !system::crowd() && self.at(h) == Some(Where::Panel) { self.leave_panel()?; }
                if !on && self.is_window(h) { self.stale |= self.app.manage.recording.take().is_some(); }
                // 可能刚从系统设置里回来
                if on && self.is_window(h) {
                    self.stale |= self.ask();
                    self.learn();
                    self.peek();
                }
                Ok(())
            }
            Event::Size(h, away) => match &mut self.window {
                Some(w) if w.host.hwnd == h => w.fit(&self.app, away),
                _ => Ok(()),
            },
            Event::Beat(h) => {
                if let Some(c) = self.card.as_mut().filter(|c| c.host.hwnd == h) { return c.host.pulsed(); }
                if let Some(m) = self.menu.as_mut().filter(|m| m.host.hwnd == h) { return m.host.pulsed(); }
                if let Some(w) = self.window.as_mut().filter(|w| w.host.hwnd == h) { return w.host.pulsed(); }
                let done = self.panel.as_mut().filter(|p| p.host.hwnd == h).map_or(Ok(false), Panel::pulsed)?;
                if done { self.panel = None; }
                Ok(())
            }
            Event::Timer(h, TICK) if h == HOME.get() => {
                // 系统的定时器会一直响，先停掉，要不要再约由后面定
                let _ = unsafe { KillTimer(Some(h), TICK) };
                self.next = None;
                Ok(())
            }
            Event::Timer(h, tray::MISSING) if h == HOME.get() => {
                let _ = unsafe { KillTimer(Some(h), tray::MISSING) };
                self.tray.again();
                Ok(())
            }
            Event::Timer(h, ALARM) if h == HOME.get() => self.ring(),
            Event::Timer(h, SILENT) if h == HOME.get() => {
                let _ = unsafe { KillTimer(Some(h), SILENT) };
                self.called = false;
                Ok(())
            }
            Event::Timer(h, SNIP) if h == HOME.get() => self.await_snip(),
            Event::Timer(h, HOLD) if h == HOME.get() => {
                if system::is_pressing() || self.app.scan.over.is_some() { return Ok(()); }
                let _ = unsafe { KillTimer(Some(h), HOLD) };
                let front = unsafe { GetForegroundWindow() };
                if self.panel.as_ref().is_none_or(|p| p.host.hwnd == front) || self.app.scan.reading.is_some() { return Ok(()); }
                self.left = now();
                self.close()
            }
            Event::Timer(h, STRAY) if h == HOME.get() => {
                let (front, over, pressed) = (unsafe { GetForegroundWindow() }, system::under(), system::has_pressed());
                let Some(p) = self.panel.as_ref().filter(|p| !p.is_closing() && p.host.hwnd != front) else {
                    let _ = unsafe { KillTimer(Some(h), STRAY) };
                    return Ok(());
                };
                // 刚打开的那一会儿，系统还在换最前面的窗口
                if front.is_invalid() || now() - self.stray.1 < 1.0 { self.stray.0 = front; }
                if front == self.stray.0 && (over == p.host.hwnd || !pressed) { return Ok(()); }
                let _ = unsafe { KillTimer(Some(h), STRAY) };
                self.leave_panel()
            }
            Event::Clip => {
                if self.app.scan.snip.is_some() && clip::has_picture() { self.snipped(true) } else { Ok(()) }
            }
            Event::Drag(h, on) => {
                self.app.scan.over = self.at(h).filter(|_| on);
                self.stale = true;
                Ok(())
            }
            Event::Dropped(h, shot) => {
                let Some(at) = self.at(h).filter(|at| self.app.takes_picture(*at)) else { return Ok(()) };
                let _ = unsafe { SetForegroundWindow(h) };
                self.study(at, shot);
                Ok(())
            }
            Event::Timer(h, panel::LATE) => {
                if self.panel.as_ref().is_some_and(|p| p.host.hwnd == h) { self.panel = None; }
                Ok(())
            }
            Event::Timer(h, _) => self.host(h, Host::beat),
            Event::Scale(h, dpi) => {
                // 窗口刚放到那个屏幕上时也会来说一声，那时已经是照它画的
                if self.hosts().all(|x| x.hwnd != h || (x.stage.scale * 96.0).round() as u32 == dpi) { return Ok(()); }
                if let Some(w) = self.window.as_mut().filter(|w| w.host.hwnd == h) { return w.rescale(&self.app); }
                if self.card.as_ref().is_some_and(|c| c.host.hwnd == h) {
                    self.drop_card();
                    return Ok(());
                }
                if self.is_menu(h) {
                    self.menu = None;
                    return Ok(());
                }
                self.drop_panel();
                Ok(())
            }
            Event::Close(h) => {
                if self.is_window(h) { return self.shut(); }
                if self.is_menu(h) {
                    self.menu = None;
                    return Ok(());
                }
                if self.card.as_ref().is_some_and(|c| c.host.hwnd == h) {
                    self.app.gone();
                    return Ok(());
                }
                self.close()
            }
            Event::Screen => {
                self.menu = None;
                self.drop_card();
                self.close()
            }
            Event::Tray(WM_CONTEXTMENU, x, y) => {
                self.ready()?;
                self.menu = Some(Menu::open(&self.app, x, y)?);
                Ok(())
            }
            Event::Hotkey(1) => {
                self.app.orders.push(Order::Snap);
                Ok(())
            }
            Event::Tray(NIN_SELECT | NIN_KEYSELECT, ..) | Event::Hotkey(_) => self.turn(),
            Event::Tray(..) => Ok(()),
            Event::Taskbar => {
                self.tray.again();
                Ok(())
            }
            Event::Look => {
                let look = system::look();
                if look != self.app.look {
                    self.stale = true;
                    self.drop_card();
                }
                self.app.look = look;
                Ok(())
            }
            Event::Clock | Event::Woke => {
                self.app.zone = system::zone();
                (self.stale, self.app.edited) = (true, true);
                if let Event::Woke = e {
                    self.app.woke();
                    self.app.glance_update();
                }
                Ok(())
            }
            Event::Session(what) => {
                match what {
                    WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => (self.locked, self.app.covered) = (true, true),
                    // 刚解锁时桌面还没露出来，等一下再看
                    WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => {
                        (self.locked, self.app.covered) = (false, false);
                        self.app.reveal();
                        self.app.woke();
                        self.wait(1.2);
                    }
                    _ => {}
                }
                Ok(())
            }
            Event::Stirred => {
                system::watch_mouse(HOME.get(), false);
                self.app.stay();
                Ok(())
            }
            #[cfg(feature = "rehearse")]
            Event::Far(Far::Snipped(taken)) => self.snipped(taken),
            Event::Far(Far::Press(h, id)) => {
                let act = self.host(HWND(h as _), |a| a.press(id))?;
                let chosen = act.is_some() && self.is_menu(HWND(h as _));
                self.act(act);
                if chosen { self.menu = None; }
                Ok(())
            }
            Event::Far(Far::Fill(h, id, words)) => {
                let act = self.host(HWND(h as _), |a| Ok(a.fill(id, words)))?;
                self.act(act);
                Ok(())
            }
            Event::Far(Far::Focus(h, id)) => self.host(HWND(h as _), |a| a.focus_on(id)),
            Event::Far(f) => {
                self.far(f);
                self.stale = true;
                Ok(())
            }
            Event::Again => self.open(),
            #[cfg(feature = "rehearse")]
            Event::Line(l) => if system::crowd() { play::line(self, &l) } else { rehearse::line(self, &l) },
        }
    }

    fn hosts(&mut self) -> impl Iterator<Item = &mut Host> {
        let panel = self.panel.as_mut().filter(|p| !p.is_closing()).map(|p| &mut p.host);
        let menu = self.menu.as_mut().map(|m| &mut m.host);
        self.card.as_mut().map(|c| &mut c.host).into_iter().chain(menu).chain(panel).chain(self.window.as_mut().map(|w| &mut w.host))
    }
    fn host<T: Default>(&mut self, h: HWND, f: impl FnOnce(&mut Host) -> Result<T>) -> Result<T> { self.hosts().find(|x| x.hwnd == h).map_or(Ok(T::default()), f) }
    /// 演练时看的是最前面的那个
    #[cfg(feature = "rehearse")]
    pub fn top(&mut self) -> Option<&mut Host> { self.hosts().next() }
    fn is_menu(&self, h: HWND) -> bool { self.menu.as_ref().is_some_and(|m| m.host.hwnd == h) }
    /// 是面板还是管理窗口
    fn at(&self, h: HWND) -> Option<Where> { if self.is_window(h) { Some(Where::Window) } else { self.panel.as_ref().filter(|p| p.host.hwnd == h && !p.is_closing()).map(|_| Where::Panel) } }
    fn is_window(&self, h: HWND) -> bool { self.window.as_ref().is_some_and(|w| w.host.hwnd == h) }

    /// 先把输入框收尾的事做了，再做点的这一件
    fn act(&mut self, d: Option<Do>) {
        self.owed();
        match d {
            Some(Do::Act(f)) => f(&mut self.app),
            Some(Do::Type(f, words)) => f(&mut self.app, words),
            Some(Do::Copy(words)) => self.app.orders.push(Order::Copy(words)),
            None => return,
        }
        self.stale = true;
    }

    fn owed(&mut self) {
        let owed: Vec<_> = self.hosts().flat_map(|h| std::mem::take(&mut h.owed)).collect();
        self.stale |= !owed.is_empty();
        for f in owed { f(&mut self.app); }
    }

    /// 每件事做完：办应用吩咐的事，数据动过就把窗口重新摆一遍。重新摆又可能带出新的事
    fn settle(&mut self) -> Result<()> {
        // 被系统叫起来送一趟提醒的，不收信
        if !self.brief && self.app.mail.state == State::Off { self.app.start_mail(); }
        for _ in 0..5 {
            self.owed();
            for o in std::mem::take(&mut self.app.orders) {
                // 面板打不开，图标和提醒还是要有
                if let Err(e) = self.obey(o) {
                    log(&e);
                    self.mend();
                }
            }
            self.dress();
            self.style();
            self.hook();
            let sight = self.sight();
            if std::mem::take(&mut self.app.edited) || sight != self.sight {
                self.sight = sight;
                self.ring()?;
            }
            self.deal()?;
            if std::mem::take(&mut self.stale) { self.render()?; } else if self.app.orders.is_empty() { break; }
        }
        if self.brief && !self.called && self.card.is_none() && !self.held { window::leave(); }
        Ok(())
    }

    // ---- 到点提醒 ----

    fn sight(&self) -> Sight { if self.panel.as_ref().is_none_or(Panel::is_closing) { Sight::Closed } else if self.app.at_home() { Sight::Home } else { Sight::Away } }

    /// 看看有没有该弹的，再排好下一次。平时只挂着一个定时器，没有轮询
    fn ring(&mut self) -> Result<()> {
        let (away, full) = system::busy();
        let day = self.app.today;
        // 屏保关掉时系统不会来说，和全屏一样隔一会儿看一次
        let scene = Scene { locked: self.locked, full: full || away && !self.locked, sight: self.sight };
        let duty = self.app.duty(scene);
        if day != self.app.today {
            self.stale = true;
            self.app.glance_update();
        }
        self.wait((duty.next - self.app.now()) as f64);
        self.held = duty.held;
        if self.sight == Sight::Home && !self.locked { self.toasts.clear(); }
        if let Some(n) = self.app.note(&duty.now, false) { self.send(n); }
        self.stale |= self.app.has_fresh();
        if let Some(n) = self.app.greet(scene) { self.send(n); }
        self.schedule.set(self.app.spare(false).map(|m| m - self.app.shift), &*self.app.zone, false);
        Ok(())
    }
    fn wait(&self, seconds: f64) { unsafe { SetTimer(Some(HOME.get()), ALARM, (seconds.clamp(0.05, 43_200.0) * 1000.0) as u32, None) }; }

    /// 要走了：刚改的写进硬盘，压着没弹的交给任务计划
    fn leave(&mut self) {
        // 还没下载完就要走，就不更新了，免得装完又自己打开
        if !self.app.update.sure && let Some(w) = self.updater.take() { update::halt(&w); }
        self.app.drop_update();
        self.app.flush();
        self.app.mail.close();
        self.schedule.set(self.app.spare(true).map(|m| m - self.app.shift), &*self.app.zone, true);
    }

    /// 用系统通知的话交给系统；它不收，还是由猫来送
    fn send(&mut self, note: Note) {
        if self.toasts.is_ready() {
            self.ask();
            if self.app.notes != Some(false) {
                match self.toasts.show(&self.app, &note) {
                    Ok(()) => {
                        if !note.demo && !note.is_mail() { self.app.reminded(Some(&note.charges), Some(note.day)); }
                        return;
                    }
                    Err(e) => log(&e),
                }
            }
        }
        self.app.present(note);
    }

    /// 跟上“谁来通知”：选了系统通知才去登记
    fn style(&mut self) {
        let want = self.app.settings().note_style == NoteStyle::System;
        if want == self.toasts.is_settled() || self.called { return; }
        if !want { return self.toasts.end(); }
        if let Err(e) = self.toasts.begin() { log(&e); }
        self.ask();
    }
    /// 问问系统让不让弹。和上次不一样就回答真
    fn ask(&mut self) -> bool {
        let notes = if self.toasts.is_ready() { toast::allowed() } else { None };
        std::mem::replace(&mut self.app.notes, notes) != notes
    }

    /// 该亮的卡片还没开窗口就开，换了、收了的就拆
    fn deal(&mut self) -> Result<()> {
        let want = self.app.show.as_ref().map(|s| s.id);
        if self.card.as_ref().map(|c| c.id) == want { return Ok(()); }
        self.card = None;
        system::watch_mouse(HOME.get(), false);
        let Some(id) = want else { return Ok(()) };
        self.ready()?;
        let (card, icon) = Card::open(&self.app, id)?;
        self.card = Some(card);
        self.app.rise(icon);
        self.stale = true;
        Ok(())
    }

    /// 托盘图标、颜色、语言跟上现在的设置
    fn dress(&mut self) {
        let now = Worn { palette: Palette::new(self.app.dark(), self.app.look.accent), look: self.app.look, language: self.app.settings().language.clone() };
        if self.worn.as_ref() != Some(&now) {
            ui::set_palette(now.palette);
            let words = self.worn.as_ref().is_some_and(|w| w.language != now.language);
            for h in self.hosts() {
                if words { h.stage.gfx.forget_texts(); }
                window::dress(h.hwnd, now.look);
                h.stage.hush(now.look.calm);
            }
            self.stale = true;
            self.worn = Some(now);
        }
        let a = &self.app;
        let due = a.due_count();
        let (unread, stuck) = (a.mail.unread().len(), a.mail.is_stuck());
        let look = crate::art::tray::Look { coat: a.settings().coat, dot: if due > 0 { Dot::Red } else if unread > 0 || stuck { Dot::Blue } else { Dot::None }, count: if a.settings().show_count { (due + unread) as u32 } else { 0 }, size: tray::size() };
        let mut tip = match (due, unread) {
            (0, 0) => "Mio".into(),
            (_, 0) => T!("Mio，%d 项快扣款", due),
            (0, _) => T!("Mio，%d 封未读邮件", unread),
            _ => T!("Mio，%d 项快扣款，%d 封未读邮件", due, unread),
        };
        if stuck { tip += &[T!("、"), T!("邮箱停着，等你处理")].concat(); }
        if !self.brief && self.tray.show(look, &tip) && let Some(w) = &mut self.window { w.wear(&self.app); }
    }

    fn render(&mut self) -> Result<()> {
        if self.window.is_some() && self.app.manage.pane == Pane::General && self.app.memory.is_none() { self.app.memory = Some(service::memory()); }
        let (panel, window) = (self.panel.as_mut().filter(|p| !p.is_closing()), self.window.as_mut().filter(|w| !w.host.away));
        if let Some(p) = panel { p.render(&self.app)?; }
        if let Some(w) = window { w.host.render(&self.app, true)?; }
        for (at, host) in [(Where::Panel, self.panel.as_mut().filter(|p| !p.is_closing()).map(|p| &mut p.host)), (Where::Window, self.window.as_mut().filter(|w| !w.host.away).map(|w| &mut w.host))] {
            let Some(host) = host else { continue };
            let nav = self.app.nav_mut(at);
            if let Some(id) = nav.focus.take().and_then(|k| host.tagged(k)) { host.write(id)?; }
            if let Some(id) = nav.reveal.take().and_then(|k| host.tagged(k)) { host.reveal(id)?; }
        }
        if let Some(c) = &mut self.card { c.host.render(&self.app, true)?; }
        if let Some(m) = &mut self.menu { m.host.render(&self.app, true)?; }
        Ok(())
    }

    fn key(&mut self, h: HWND, code: VIRTUAL_KEY, keys: Keys) -> Result<()> {
        let window = self.is_window(h);
        if window && let Some(which) = self.app.manage.recording { return self.record(which, code, keys); }
        let Some(host) = self.hosts().find(|x| x.hwnd == h) else { return Ok(()) };
        let (used, act) = host.key(code, keys)?;
        if self.is_menu(h) {
            if act.is_some() || code == VK_ESCAPE { self.menu = None; }
            self.act(act);
            return Ok(());
        }
        if used {
            self.act(act);
            return Ok(());
        }
        let at = if window { Where::Window } else { Where::Panel };
        self.owed();
        self.stale = true;
        match code {
            VK_ESCAPE | VK_BROWSER_BACK => if !self.app.back(at) && !window { return self.close(); },
            VK_LEFT if keys.alt => { self.app.back(at); }
            // 正在改着别的，不盖上去
            VK_N if keys.ctrl && self.app.nav(at).pages.is_empty() => if window && self.app.manage.pane == Pane::Cards { self.app.add_card(at) } else { self.app.add(at) },
            VK_OEM_COMMA if keys.ctrl => self.app.orders.push(Order::Manage((!window && self.app.tab == Tab::Mail).then_some(Pane::Mail))),
            VK_F if keys.ctrl && window && self.app.manage.pane == Pane::Subs && self.app.window.pages.is_empty() => self.app.window.focus = Some(key("search")),
            VK_V if keys.ctrl => if clip::is_picture() { self.app.paste_picture(at) },
            VK_Z if keys.ctrl => { self.app.undo_last(at); }
            VK_W if keys.ctrl => return if window { self.shut() } else { self.close() },
            _ => {}
        }
        Ok(())
    }

    /// 正在录快捷键：Esc 不改了，退格清掉，只按着 Ctrl、Alt 还没按别的时接着等
    fn record(&mut self, which: Shortcut, code: VIRTUAL_KEY, keys: Keys) -> Result<()> {
        let held = [(keys.alt, keys::ALT), (keys.ctrl, keys::CTRL), (keys.shift, keys::SHIFT), (keys.win, keys::WIN)].into_iter().filter(|x| x.0).map(|x| x.1).sum();
        let new = match code {
            VK_ESCAPE => None,
            VK_BACK | VK_DELETE if held == 0 => Some(None),
            _ => match Combo::new(held, u32::from(code.0)) {
                Some(c) => Some(Some(c.save())),
                None => return Ok(()),
            },
        };
        self.app.manage.recording = None;
        self.app.orders.extend(new.map(|n| Order::Hotkey(which, n)));
        self.stale = true;
        Ok(())
    }

    /// 开着就收，收着就开
    fn turn(&mut self) -> Result<()> { if self.panel.as_ref().is_some_and(|p| !p.is_closing()) { self.close() } else if now() - self.left > 0.35 { self.open() } else { Ok(()) } }

    /// 快捷键跟上设置。正在录新的时先松开，不然按了收不到
    fn hook(&mut self) {
        for which in [Shortcut::Open, Shortcut::Snip] {
            let (i, want) = (which as usize, self.app.shortcut(which).filter(|_| !self.brief && self.app.manage.recording.is_none()));
            if want == self.hooked[i] { continue; }
            self.app.blocked[i] = !service::hook(i, want);
            self.hooked[i] = want;
        }
    }

    /// 别的线程办完的事
    fn far(&mut self, f: Far) {
        let a = &mut self.app;
        match f {
            Far::Update(line) => {
                self.app.hear_update(&line);
                // 点了头，它才动手换；从这里起，要走也不拦它
                if line == "installing" && let Some((_, pen)) = &mut self.updater { let _ = pen.write_all(b"\n"); }
            }
            Far::Seen(turn, seen) => a.seen(turn, seen),
            #[cfg(feature = "rehearse")]
            Far::Snipped(_) => {}
            Far::Clicked(words) => {
                self.called = false;
                a.clicked(&words);
            }
            Far::Save(path) => {
                let words = match a.export_to(&path) { Ok(()) => T!("已导出 %d 个订阅", a.subs().len()), Err(e) => T!("没有存上：%@", &e.to_string()) };
                a.say(Some(Where::Window), words, None);
            }
            Far::Press(..) | Far::Focus(..) | Far::Fill(..) => {}
            Far::Mail(term, news) => a.mail_news(term, news),
            Far::Picture(id, answer, pixels) => a.picture_placed(id, answer, pixels),
            Far::Fetched(id) => {
                self.couriers.retain(|c| c.id != id);
                a.errand_over(id);
            }
            Far::Load(path) => match std::fs::read(path) { Ok(b) => a.offer(&b, Where::Window), Err(e) => a.say(Some(Where::Window), T!("没有导入成功：%@", &e.to_string()), None) },
        }
    }

    /// 开机启动、图标露没露出来，用户可能在系统设置里改了
    fn learn(&mut self) {
        let a = &mut self.app;
        let new = (Some(service::login()), service::pinned());
        self.stale |= new != (a.login, a.pinned);
        (a.login, a.pinned) = new;
    }
    fn login(&mut self, on: bool) {
        let at = if self.sight() == Sight::Closed { Where::Window } else { Where::Panel };
        match service::set_login(on) {
            Ok(true) => {}
            Ok(false) => {
                self.app.say(Some(at), T!("还要在“启动应用”里允许 Mio"), None);
                system::visit("ms-settings:startupapps");
            }
            Err(e) => self.app.say(Some(at), T!("没有设置成功：%@", &e.message()), None),
        }
        self.learn();
    }

    /// 系统合成画面要用的队列，第一次开窗口时才建
    fn ready(&mut self) -> Result<()> {
        if self.queue.is_none() {
            let o = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
            self.queue = Some(unsafe { CreateDispatcherQueueController(o)? });
            // 拖东西进来要用
            let _ = unsafe { OleInitialize(None) };
        }
        Ok(())
    }

    pub fn open(&mut self) -> Result<()> { self.lift(true) }
    /// resume 是接着上次没填完的那一页，不然就从首页开始
    fn lift(&mut self, resume: bool) -> Result<()> {
        if self.panel.as_ref().is_some_and(|p| !p.is_closing()) { return Ok(()); }
        self.panel = None;
        self.ready()?;
        self.app.fold();
        self.learn();
        self.app.refresh_day();
        self.app.scale = f64::from(Tray::dock().scale);
        if resume { self.app.resume(); }
        self.app.check_mail(false);
        self.app.glance_update();
        self.app.drop_fresh();
        self.peek();
        self.toasts.clear_mail();
        // 人来了，就不走了
        self.brief = false;
        let panel = Panel::open(&self.app, views::panel, self.app.look)?;
        clip::welcome(panel.host.hwnd);
        let front = unsafe { GetForegroundWindow() };
        if front != panel.host.hwnd && !system::crowd() {
            self.stray = (front, now());
            system::has_pressed();
            unsafe { SetTimer(Some(HOME.get()), STRAY, 50, None) };
        }
        self.panel = Some(panel);
        self.stale = true;
        Ok(())
    }

    /// 人去别处了，面板收起。可能是去拖图来的，等松手再说；已经在认一张的不等，收起来接着认
    fn leave_panel(&mut self) -> Result<()> {
        if system::is_pressing() && self.app.takes_picture(Where::Panel) && self.app.scan.reading.is_none() {
            unsafe { SetTimer(Some(HOME.get()), HOLD, 40, None) };
            return Ok(());
        }
        self.left = now();
        self.close()
    }

    pub fn close(&mut self) -> Result<()> {
        let Some(p) = self.panel.as_mut().filter(|p| !p.is_closing()) else { return Ok(()) };
        let left = p.host.leave_edit();
        self.owed();
        self.app.rest();
        left.and_then(|()| self.panel.as_mut().map_or(Ok(()), Panel::close))
    }

    /// 打开管理窗口
    fn manage(&mut self, pane: Option<Pane>) -> Result<()> {
        if let Some(x) = pane { self.app.show_pane(x); }
        self.stale = true;
        if let Some(w) = &self.window {
            w.front();
            return Ok(());
        }
        self.brief = false;
        self.app.refresh_day();
        self.ready()?;
        self.window = Some(Manager::open(&self.app)?);
        if let Some(w) = &self.window { clip::welcome(w.host.hwnd); }
        Ok(())
    }
    /// 关掉管理窗口
    fn shut(&mut self) -> Result<()> {
        let Some(w) = &mut self.window else { return Ok(()) };
        w.host.leave_edit()?;
        self.owed();
        self.app.leave_window();
        self.window = None;
        Ok(())
    }

    // ---- 看截图 ----

    /// 开一个小进程去看。看完了由 Far::Seen 送回来
    fn study(&mut self, at: Where, shot: Shot) {
        let turn = self.app.start_scan(at);
        self.reader = Some((turn, Reader::new(turn, shot, self.app.today, Tray::dock().scale)));
        self.stale = true;
    }
    /// 添加页露着的话，看看剪贴板里有没有新的图
    fn peek(&mut self) {
        if ![Where::Panel, Where::Window].iter().any(|w| self.app.nav(*w).top() == Some(Page::Add)) { return; }
        let clip = clip::has_picture() && clip::turn() != self.looked;
        self.stale |= std::mem::replace(&mut self.app.scan.clip, clip) != clip;
    }
    /// 截图的界面还开着没有。开过又没了，剪贴板也没动静，就是不截了
    fn await_snip(&mut self) -> Result<()> {
        let there = system::is_snipping();
        self.snip = if there { (true, 0, self.snip.2) } else { (self.snip.0, self.snip.1 + 1, self.snip.2) };
        // 开着截图工具自己的窗口，也像是在截图，所以最多等三分钟
        if self.snip.1 < if self.snip.0 { 5 } else { 32 } && now() - self.snip.2 < 180.0 { return Ok(()); }
        self.snipped(false)
    }
    /// 截好了，或者不截了
    fn snipped(&mut self, taken: bool) -> Result<()> {
        system::watch_clip(HOME.get(), false);
        let _ = unsafe { KillTimer(Some(HOME.get()), SNIP) };
        let shot = if taken { clip::picture() } else { None };
        self.looked = clip::turn();
        if self.app.scan.snip.as_ref().is_some_and(|s| s.at == Where::Panel && (taken || s.back)) { self.lift(false)?; }
        let Some(at) = self.app.unsnip(taken) else { return Ok(()) };
        if at == Where::Window && let Some(w) = &self.window { w.front(); }
        self.stale = true;
        if let Some(s) = shot { self.study(at, s); }
        Ok(())
    }

    /// 应用吩咐的事
    fn obey(&mut self, o: Order) -> Result<()> {
        match o {
            Order::Open => self.open(),
            Order::Home => {
                if self.sight() == Sight::Away { self.app.rest(); }
                self.stale = true;
                self.lift(false)
            }
            Order::Add => {
                self.lift(false)?;
                self.app.add(Where::Panel);
                self.stale = true;
                Ok(())
            }
            Order::Export => {
                files::choose(self.window.as_ref().map_or_else(HWND::default, |w| w.host.hwnd), Some(format!("Mio {}.json", self.app.today.iso())));
                Ok(())
            }
            Order::Import => {
                files::choose(self.window.as_ref().map_or_else(HWND::default, |w| w.host.hwnd), None);
                Ok(())
            }
            Order::Login(on) => {
                self.login(on);
                self.stale = true;
                Ok(())
            }
            Order::Pin => {
                system::visit("ms-settings:taskbar");
                Ok(())
            }
            Order::Hotkey(which, new) => {
                let (i, combo) = (which as usize, new.as_deref().and_then(Combo::read));
                if !service::hook(i, combo) {
                    self.app.say(Some(Where::Window), T!("这个快捷键被别的应用占用了"), None);
                    self.hooked[i] = None;
                } else {
                    self.app.set(|s| match which { Shortcut::Open => s.hotkey = new.clone(), Shortcut::Snip => s.scan_key = new.clone().unwrap_or_default() });
                    (self.hooked[i], self.app.blocked[i]) = (combo, false);
                }
                self.stale = true;
                Ok(())
            }
            Order::Try => {
                if let Some(n) = self.app.try_note() { self.send(n); }
                Ok(())
            }
            Order::Expire => {
                // 人不在电脑前，等鼠标动了再从头数
                if system::idle() > 20.0 { system::watch_mouse(HOME.get(), true) } else { self.app.fold() }
                self.stale = true;
                Ok(())
            }
            Order::Peek => {
                self.peek();
                Ok(())
            }
            Order::Snap => {
                self.app.snip(Where::Panel);
                Ok(())
            }
            Order::Snip(at) => {
                // 先让开，免得挡着要截的，或者把自己截进去
                if at == Where::Panel { self.drop_panel(); } else if let Some(w) = &self.window { let _ = unsafe { ShowWindow(w.host.hwnd, SW_MINIMIZE) }; }
                self.snip = (false, 0, now());
                #[cfg(feature = "rehearse")]
                if system::crowd() {
                    play::snip();
                    return Ok(());
                }
                system::watch_clip(HOME.get(), true);
                unsafe { SetTimer(Some(HOME.get()), SNIP, 250, None) };
                system::visit("ms-screenclip:");
                Ok(())
            }
            Order::Paste(at) => {
                self.looked = clip::turn();
                match clip::picture() {
                    Some(s) => self.study(at, s),
                    None => self.app.say(Some(at), T!("剪贴板里没有图。先截下账单，再来粘贴"), None),
                }
                self.stale = true;
                Ok(())
            }
            Order::Halt(turn) => {
                if self.reader.as_ref().is_some_and(|r| r.0 == turn) { self.reader = None; }
                Ok(())
            }
            Order::Close => self.close(),
            Order::Manage(pane) => self.manage(pane),
            Order::Mail(letter) => {
                self.stale = true;
                self.lift(false)?;
                self.app.show_mail(letter.as_ref());
                Ok(())
            }
            Order::Hire => {
                let Some(job) = self.app.mail.job.take() else { return Ok(()) };
                let term = job.term;
                let line = self.post.hire(job, self.app.shift);
                self.app.mail_hired(term, line);
                self.stale = true;
                Ok(())
            }
            Order::Keep => {
                let Some(saved) = self.app.to_keep().map(|(a, p)| secrets::save(a, p)) else { return Ok(()) };
                self.app.linked(saved.is_ok());
                self.stale = true;
                Ok(())
            }
            Order::Forget(account) => {
                if !secrets::delete(&account) { self.app.say(Some(Where::Window), T!("密码没删掉，请到“凭据管理器”里删掉“Mio”"), None); }
                self.stale = true;
                Ok(())
            }
            Order::Errand(id, what) => {
                let at = self.couriers.iter().position(|c| c.id == id);
                match (what, at) {
                    (Errand::Start, _) => self.couriers.push(Courier::hire(id)),
                    (Errand::Ask(order, data), Some(i)) => self.couriers[i].ask(order, data),
                    (Errand::Done, Some(i)) => self.couriers[i].done(),
                    (Errand::Stop, Some(i)) => { self.couriers.swap_remove(i); }
                    _ => {}
                }
                Ok(())
            }
            Order::TryMail => {
                self.send(self.app.sample_mail());
                Ok(())
            }
            Order::Copy(words) => system::copy(&words),
            Order::Visit(link) => {
                system::visit(&link);
                Ok(())
            }
            Order::Update(install) => {
                match update::start(install) {
                    Ok(w) => self.updater = Some(w),
                    Err(e) => {
                        log(&e);
                        self.app.hear_update("");
                    }
                }
                self.stale = true;
                Ok(())
            }
            Order::Renew => {
                window::go();
                Ok(())
            }
            Order::Quit => {
                window::leave();
                Ok(())
            }
        }
    }
}

const NIN_SELECT: u32 = WM_USER;
const NIN_KEYSELECT: u32 = WM_USER + 1;
