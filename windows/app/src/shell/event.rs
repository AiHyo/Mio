//! 窗口收到的事先排队，等手上的做完了再一件件做。这样系统在中途又发来消息，也不会打断正在改的数据。
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use mio_core::mail::man::News;
use mio_core::mail::picture::Answer;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::scan::Shot;
use crate::model::scan::Seen;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Keys {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}
impl Keys {
    pub fn now() -> Self {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(k.0)) } < 0;
        Self { ctrl: down(VK_CONTROL), shift: down(VK_SHIFT), alt: down(VK_MENU), win: down(VK_LWIN) || down(VK_RWIN) }
    }
}

pub enum Event {
    Move(HWND, i32, i32),
    Leave(HWND),
    Down(HWND, i32, i32, bool),
    Up(HWND, i32, i32, bool),
    /// 滚轮转了多少，120 是一格；位置是屏幕上的
    Wheel(HWND, i32, i32, i32),
    Key(HWND, VIRTUAL_KEY, Keys),
    /// 输入框里的字变了
    Typed(HWND),
    /// 输入框丢了焦点
    Left(HWND, HWND),
    Active(HWND, bool),
    /// 窗口大小变了，后面是收没收成最小化
    Size(HWND, bool),
    Scale(HWND, u32),
    Beat(HWND),
    Timer(HWND, usize),
    Close(HWND),
    Tray(u32, i32, i32),
    /// 任务栏重新启动了，图标要再放一次
    Taskbar,
    /// 深浅、强调色、动画、屏幕这些系统设置变了
    Look,
    /// 改了时间或时区
    Clock,
    Woke,
    /// 锁屏、解锁、切换用户
    Session(u32),
    /// 人回来了：鼠标动了一下
    Stirred,
    Far(Far),
    /// 按了第几个快捷键
    Hotkey(usize),
    /// 剪贴板换了内容。只在等截图时听
    Clip,
    /// 拖着图到了上面、走开了；放下了一张
    Drag(HWND, bool),
    Dropped(HWND, Shot),
    /// 又开了一个 Mio
    Again,
    /// 屏幕、任务栏换了地方
    Screen,
    #[cfg(feature = "rehearse")]
    Line(String),
}

pub const WM_PUMP: u32 = WM_APP;
pub const WM_BEAT: u32 = WM_APP + 1;
pub const WM_TRAY: u32 = WM_APP + 2;
pub const WM_LEFT: u32 = WM_APP + 3;
pub const WM_FAR: u32 = WM_APP + 4;
#[cfg(feature = "rehearse")]
pub const WM_LINE: u32 = WM_APP + 5;

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    /// 已经叫过主循环来取了
    static CALLED: Cell<bool> = const { Cell::new(false) };
    /// 收消息的那个看不见的窗口
    pub static HOME: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

pub fn post(e: Event) {
    QUEUE.with_borrow_mut(|q| {
        // 鼠标一路划过来的，只留最后一个位置
        if let (Some(Event::Move(a, ..)), Event::Move(b, ..)) = (q.back(), &e) && a == b { q.pop_back(); }
        q.push_back(e);
    });
    // 没叫成的话，下一件事来时再叫
    if !CALLED.get() { CALLED.set(unsafe { PostMessageW(Some(HOME.get()), WM_PUMP, WPARAM(0), LPARAM(0)) }.is_ok()); }
}

/// 别的线程办完了事送来的
pub enum Far {
    /// 第几任收信的线程说了什么
    Mail(usize, News),
    /// 第几趟取图交回来一张；这一趟都完了
    Picture(usize, Answer, Vec<u8>),
    Fetched(usize),
    /// 第几张截图，认出来的
    Seen(usize, Seen),
    /// 演的时候：截好了，或者不截了
    #[cfg(feature = "rehearse")]
    Snipped(bool),
    /// 查新版、装新版的小进程说了一句，空的是说完了
    Update(String),
    /// 点了系统通知，后面是点了什么
    Clicked(String),
    /// 选好了要存到哪、要读哪个
    Save(PathBuf),
    Load(PathBuf),
    /// 读屏软件要点哪个窗口里的哪一样、要把焦点放上去、要填字
    Press(isize, u64),
    Focus(isize, u64),
    Fill(isize, u64, String),
}
/// 先放在这里，再叫主线程来取
static BOX: Mutex<Vec<Far>> = Mutex::new(vec![]);
/// 和 HOME 是同一个窗口，给别的线程看的
pub static HOUSE: AtomicIsize = AtomicIsize::new(0);

pub fn send(f: Far) {
    BOX.lock().unwrap().push(f);
    let _ = unsafe { PostMessageW(Some(HWND(HOUSE.load(Ordering::Relaxed) as _)), WM_FAR, WPARAM(0), LPARAM(0)) };
}
pub fn collect() { for f in std::mem::take(&mut *BOX.lock().unwrap()) { post(Event::Far(f)); } }

/// 又有人点开了 Mio，还没轮到办
pub fn is_called() -> bool { QUEUE.with_borrow(|q| q.iter().any(|e| matches!(e, Event::Again))) }
/// 来取了
pub fn answered() { CALLED.set(false); }
pub fn next() -> Option<Event> { QUEUE.with_borrow_mut(VecDeque::pop_front) }
