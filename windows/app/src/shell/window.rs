//! 建窗口，把系统的消息翻译成自己的事。
use std::cell::Cell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject};
use windows::Win32::UI::Accessibility::UiaRootObjectId;
use windows::Win32::UI::Controls::{EM_GETCUEBANNER, EM_GETRECT, EM_GETSEL, EM_POSFROMCHAR, EM_REPLACESEL, MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::Ime::{CPS_COMPLETE, GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR, IME_COMPOSITION_STRING, ImmGetCompositionStringW, ImmGetContext, ImmNotifyIME, ImmReleaseContext, NI_COMPOSITIONSTR};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::event::{Event, HOME, Keys, WM_BEAT, WM_LEFT, WM_PUMP, WM_TRAY, post};
use crate::ui::node::Color;
use crate::ui::{Look, palette};
use crate::views::BAR;

thread_local! {
    /// 任务栏重启时系统群发的消息，编号是临时定的
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
    static AGAIN: Cell<u32> = const { Cell::new(0) };
    static LEAVE: Cell<u32> = const { Cell::new(0) };
    /// 鼠标现在该是什么样：平常的空着，别的是系统里的编号
    pub static SHAPE: Cell<Option<PCWSTR>> = const { Cell::new(None) };
    /// 输入法正在拼字，还没选词
    static SPELLING: Cell<bool> = const { Cell::new(false) };
    /// 已经在退出了
    static LEAVING: Cell<bool> = const { Cell::new(false) };
}

/// 开着的那个 Mio 的进程号
pub fn home() -> Option<u32> {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(FindWindowW(w!("Mio"), w!("Mio.Home")).ok()?, Some(&mut id)) };
    Some(id)
}

fn again_message() -> u32 { unsafe { RegisterWindowMessageW(w!("Mio.Again")) } }
/// 告诉已经开着的那个 Mio：又有人点开了。它收下了才返回真
pub fn knock() -> bool {
    unsafe {
        let Ok(home) = FindWindowW(w!("Mio"), w!("Mio.Home")) else { return false };
        // 系统不一定让它到最前面来，不让也得把话带到
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut heard = 0;
        SendMessageTimeoutW(home, again_message(), WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1_000, Some(&mut heard));
        heard == 1
    }
}
fn leave_message() -> u32 { unsafe { RegisterWindowMessageW(w!("Mio.Leave")) } }
/// 请已经开着的那个退出，等它走完。等了这么多毫秒还不走，就强制退出。写了 only，就只管这个进程
pub fn dismiss(only: Option<u32>, patience: u32) {
    unsafe {
        let Ok(home) = FindWindowW(w!("Mio"), w!("Mio.Home")) else { return };
        let mut id = 0;
        GetWindowThreadProcessId(home, Some(&mut id));
        if only.is_some_and(|o| o != id) { return; }
        let Ok(other) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, id) else { return };
        let _ = PostMessageW(Some(home), leave_message(), WPARAM(0), LPARAM(0));
        // 听不懂这句话的旧版、卡住的，只好直接关掉。数据都是写全了才换上去的，断在哪都不会坏
        if WaitForSingleObject(other, patience) == WAIT_TIMEOUT {
            let _ = TerminateProcess(other, 0);
            WaitForSingleObject(other, 2_000);
        }
        let _ = CloseHandle(other);
    }
}
/// 退出。刚答应了要出来的，就不走了
pub fn leave() {
    if !super::event::is_called() { go(); }
}
/// 不管怎样都退出：要换新版了，再点开的会等着，打开的就是新的
pub fn go() {
    LEAVING.set(true);
    unsafe { PostQuitMessage(0) };
}

pub fn register() -> Result<()> {
    unsafe {
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        AGAIN.set(again_message());
        LEAVE.set(leave_message());
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: w!("Mio"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        if RegisterClassW(&class) == 0 { return Err(Error::from_thread()); }
        // 普通的隐藏窗口，不是“只收消息”的那种：群发的消息只有它收得到
        let home = CreateWindowExW(WS_EX_TOOLWINDOW, w!("Mio"), w!("Mio.Home"), WS_POPUP, 0, 0, 0, 0, None, None, Some(class.hInstance), None)?;
        HOME.set(home);
        super::event::HOUSE.store(home.0 as isize, std::sync::atomic::Ordering::Relaxed);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// 托盘上面的面板
    Panel,
    /// 管理窗口：有标题栏，能拖、能缩放
    Window,
    /// 猫送来的卡片：窗口透明，点了也不抢焦点
    Note,
}

/// 窗口归谁管，谁没了它就跟着拆
pub struct Own(pub HWND);
impl Drop for Own {
    fn drop(&mut self) { let _ = unsafe { DestroyWindow(self.0) }; }
}

pub fn create(frame: Frame, look: Look) -> Result<Own> {
    #[cfg(feature = "rehearse")]
    super::rehearse::broken(match frame { Frame::Panel => "panel", Frame::Window => "window", Frame::Note => "note" })?;
    let (ex, style, back) = match frame {
        // 没有 WS_CAPTION，系统只给一块灰，不给毛玻璃
        Frame::Panel => (WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP, WS_POPUP | WS_CAPTION | WS_CLIPCHILDREN, DWMSBT_TRANSIENTWINDOW),
        Frame::Window => (WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, DWMSBT_MAINWINDOW),
        Frame::Note => (WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, WS_POPUP, DWMSBT_NONE),
    };
    unsafe {
        let own = Own(CreateWindowExW(ex, w!("Mio"), w!("Mio"), style, 0, 0, 0, 0, None, None, Some(GetModuleHandleW(None)?.into()), None)?);
        let h = own.0;
        if frame == Frame::Note {
            // 自己拿窗口后面的画面来做毛玻璃
            attribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, 1);
            return Ok(own);
        }
        DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 })?;
        attribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        attribute(h, DWMWA_SYSTEMBACKDROP_TYPE, back.0);
        dress(h, look);
        Ok(own)
    }
}

/// 系统画的那部分跟着深浅走。没有毛玻璃时，标题栏和窗口用同一种底色
pub fn dress(h: HWND, look: Look) {
    let p = palette();
    attribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(p.dark));
    if framed(h) { attribute(h, DWMWA_CAPTION_COLOR, if look.glass { DWMWA_COLOR_DEFAULT as i32 } else { turn(p.win).0 as i32 }); }
}

/// 有标题栏的那种
fn framed(h: HWND) -> bool { unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 } }
pub fn turn(c: Color) -> COLORREF { COLORREF((c.0 & 0xFF) << 16 | c.0 & 0xFF00 | c.0 >> 16 & 0xFF) }

/// 拖着改大小的那一圈有多厚
pub fn edge(dpi: u32) -> i32 { unsafe { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) } }
/// 最大化时窗口比屏幕大一圈，上面有多少看不见
pub fn brim(h: HWND) -> i32 { unsafe { if IsZoomed(h).as_bool() { edge(GetDpiForWindow(h)) } else { 0 } } }

/// 标题栏让给自己画，只有最小化、最大化、关闭还是系统的，贴边布局那些照样能用
unsafe fn frame(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    unsafe {
        let mut done = LRESULT(0);
        if DwmDefWindowProc(h, m, w, l, &mut done).as_bool() { return Some(done); }
        let dpi = GetDpiForWindow(h);
        let k = dpi as f32 / 96.0;
        match m {
            WM_NCCALCSIZE if w.0 != 0 => {
                let area = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = area.top;
                DefWindowProcW(h, m, w, l);
                area.top = top;
                Some(LRESULT(0))
            }
            WM_NCHITTEST => {
                let hit = DefWindowProcW(h, m, w, l);
                if hit.0 != HTCLIENT as isize { return Some(hit); }
                let mut p = POINT { x: i32::from(l.0 as i16), y: i32::from((l.0 >> 16) as i16) };
                let _ = ScreenToClient(h, &mut p);
                let over = brim(h);
                Some(LRESULT(if over == 0 && p.y < edge(dpi) { HTTOP } else if ((p.y - over) as f32) < BAR * k { HTCAPTION } else { HTCLIENT } as isize))
            }
            WM_GETMINMAXINFO => {
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (680.0 * k) as i32, y: (440.0 * k) as i32 };
                Some(LRESULT(0))
            }
            WM_SIZE => {
                post(Event::Size(h, w.0 as u32 == SIZE_MINIMIZED));
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                None
            }
            _ => None,
        }
    }
}

/// 老一点的系统不认识的样式，不影响用
pub fn attribute(h: HWND, a: DWMWINDOWATTRIBUTE, v: i32) { let _ = unsafe { DwmSetWindowAttribute(h, a, &raw const v as _, 4) }; }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if framed(h) && let Some(done) = unsafe { frame(h, m, w, l) } { return done; }
    let (x, y) = (i32::from(l.0 as i16), i32::from((l.0 >> 16) as i16));
    match m {
        // 走到这里的都没有标题栏，整个窗口都是自己画
        WM_NCCALCSIZE if w.0 != 0 => {}
        WM_PUMP => {
            super::event::answered();
            super::pump();
        }
        WM_BEAT => post(Event::Beat(h)),
        WM_TIMER => post(Event::Timer(h, w.0)),
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            post(Event::Move(h, x, y));
        }
        WM_MOUSELEAVE => post(Event::Leave(h)),
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            if m == WM_LBUTTONDOWN { unsafe { SetCapture(h) }; }
            post(Event::Down(h, x, y, m == WM_RBUTTONDOWN));
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            if m == WM_LBUTTONUP { let _ = unsafe { ReleaseCapture() }; }
            post(Event::Up(h, x, y, m == WM_RBUTTONUP));
        }
        WM_MOUSEWHEEL => post(Event::Wheel(h, i32::from((w.0 >> 16) as i16), x, y)),
        // 鼠标侧面的后退键
        WM_XBUTTONUP if (w.0 >> 16) as u16 == XBUTTON1 => post(Event::Key(h, VK_BROWSER_BACK, Keys::default())),
        WM_KEYDOWN => post(Event::Key(h, VIRTUAL_KEY(w.0 as u16), Keys::now())),
        // 和 Alt 一起按的。Alt+F4、Alt+空格还是系统的
        WM_SYSKEYDOWN if !matches!(VIRTUAL_KEY(w.0 as u16), VK_F4 | VK_SPACE | VK_MENU | VK_F10) => post(Event::Key(h, VIRTUAL_KEY(w.0 as u16), Keys::now())),
        WM_SETCURSOR if l.0 & 0xFFFF == HTCLIENT as isize && SHAPE.get().is_some() => {
            unsafe { SetCursor(LoadCursorW(None, SHAPE.get().unwrap()).ok()) };
            return LRESULT(1);
        }
        WM_COMMAND if l.0 != 0 && (w.0 >> 16) as u32 == EN_CHANGE => post(Event::Typed(h)),
        #[cfg(feature = "rehearse")]
        super::event::WM_LINE => post(Event::Line(*unsafe { Box::from_raw(l.0 as *mut String) })),
        super::event::WM_FAR => super::event::collect(),
        WM_HOTKEY if h == HOME.get() => post(Event::Hotkey(w.0)),
        WM_CLIPBOARDUPDATE if h == HOME.get() => post(Event::Clip),
        WM_GETOBJECT if l.0 as i32 == UiaRootObjectId => return super::speak::answer(h, w, l),
        WM_DESTROY => {
            super::clip::shut(h);
            super::speak::forget(h);
        }
        WM_LEFT => post(Event::Left(h, HWND(w.0 as _))),
        // 输入框的底色和字色
        WM_CTLCOLOREDIT => unsafe {
            let (dc, p) = (HDC(w.0 as _), palette());
            SetBkColor(dc, turn(p.paper));
            SetTextColor(dc, turn(p.fg.mix(p.paper, p.fg.a())));
            SetDCBrushColor(dc, turn(p.paper));
            return LRESULT(GetStockObject(DC_BRUSH).0 as _);
        },
        WM_ERASEBKGND => return LRESULT(1),
        WM_ACTIVATE => post(Event::Active(h, w.0 & 0xFFFF != WA_INACTIVE as usize)),
        WM_DPICHANGED => post(Event::Scale(h, w.0 as u32 & 0xFFFF)),
        WM_CLOSE => {
            post(Event::Close(h));
            return LRESULT(0);
        }
        WM_TRAY => post(Event::Tray(l.0 as u32 & 0xFFFF, i32::from(w.0 as i16), i32::from((w.0 >> 16) as i16))),
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED if h == HOME.get() => {
            if m == WM_DISPLAYCHANGE || m == WM_SETTINGCHANGE && w.0 as u32 == SPI_SETWORKAREA.0 { post(Event::Screen); }
            post(Event::Look);
        }
        // 要关机了，返回以后随时会被结束，得当场办完
        WM_ENDSESSION if h == HOME.get() && w.0 != 0 => super::ending(),
        WM_WTSSESSION_CHANGE if h == HOME.get() => post(Event::Session(w.0 as u32)),
        WM_INPUT if h == HOME.get() => {
            post(Event::Stirred);
            return unsafe { DefWindowProcW(h, m, w, l) };
        }
        WM_TIMECHANGE if h == HOME.get() => post(Event::Clock),
        WM_POWERBROADCAST if h == HOME.get() && matches!(w.0 as u32, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) => post(Event::Woke),
        _ if m == TASKBAR.get() && h == HOME.get() => post(Event::Taskbar),
        _ if m == LEAVE.get() && h == HOME.get() => go(),
        // 回答收没收下：正要退出时收下也没用，让来的那个自己开
        _ if m == AGAIN.get() && h == HOME.get() => {
            if LEAVING.get() { return LRESULT(0); }
            post(Event::Again);
            return LRESULT(1);
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

/// 输入框里按的这几个键归我们管：回车、换格、退出。别的都是它自己的
unsafe extern "system" fn edit(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let parent = GetParent(h).unwrap_or_default();
        let key = VIRTUAL_KEY(w.0 as u16);
        match m {
            WM_PAINT => {
                let done = DefSubclassProc(h, m, w, l);
                if SPELLING.get() { spell(h); } else if GetWindowTextLengthW(h) == 0 { hint(h); }
                return done;
            }
            WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION => {
                SPELLING.set(m == WM_IME_STARTCOMPOSITION);
                let _ = InvalidateRect(Some(h), None, true);
                // 往下传，输入法就会自己画
                if SPELLING.get() { return LRESULT(0); }
            }
            _ => {}
        }
        match m {
            // 粘贴的是图：框里放不下，交给应用去认
            WM_KEYDOWN if (key == VK_V && Keys::now().ctrl || key == VK_INSERT && Keys::now().shift) && super::clip::is_picture() => {
                post(Event::Key(parent, VK_V, Keys { ctrl: true, ..Keys::default() }));
                return LRESULT(0);
            }
            WM_KEYDOWN if matches!(key, VK_RETURN | VK_TAB | VK_ESCAPE | VK_UP | VK_DOWN) || Keys::now().ctrl && !matches!(key.0 as u8, b'A' | b'C' | b'V' | b'X' | b'Z' | b'Y') && key.0 >= 0x30 => {
                post(Event::Key(parent, key, Keys::now()));
                return LRESULT(0);
            }
            // 不拦的话系统会“叮”一声
            WM_CHAR if matches!(w.0, 9 | 13 | 27) => return LRESULT(0),
            WM_MOUSEWHEEL => return SendMessageW(parent, m, Some(w), Some(l)),
            // 正在拼字时点别处，输入法只顾着收尾，把“按下”吞了，只剩下“松开”。替它补上
            WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION if GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0 && GetCapture() != parent => {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == parent && ScreenToClient(parent, &mut p).as_bool() {
                    SetCapture(parent);
                    post(Event::Down(parent, p.x, p.y, false));
                }
            }
            WM_KILLFOCUS => {
                // 拼到一半就走，让输入法把已经打的交出来，不然整个没了
                if SPELLING.get() {
                    let ime = ImmGetContext(h);
                    let _ = ImmNotifyIME(ime, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
                    let _ = ImmReleaseContext(h, ime);
                }
                let _ = PostMessageW(Some(parent), WM_LEFT, WPARAM(h.0 as _), LPARAM(0));
            }
            _ => {}
        }
        if m == WM_IME_COMPOSITION {
            // 整格重画，删短了才不留下旧的
            let _ = InvalidateRect(Some(h), None, true);
            // 选好的词当场放进去，还在拼的自己画。交给系统放会晚一步，那时可能已经换到别的格了
            if l.0 as u32 & GCS_RESULTSTR.0 != 0 {
                let words: Vec<u16> = spelt(h, GCS_RESULTSTR).into_iter().chain([0]).collect();
                SendMessageW(h, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(words.as_ptr() as isize)));
            }
            return LRESULT(0);
        }
        DefSubclassProc(h, m, w, l)
    }
}

/// 用输入框自己的字体，在它上面画点什么
unsafe fn draw(h: HWND, paint: impl FnOnce(HDC)) {
    unsafe {
        let _ = HideCaret(Some(h));
        let dc = GetDC(Some(h));
        let old = SelectObject(dc, HGDIOBJ(SendMessageW(h, WM_GETFONT, None, None).0 as _));
        paint(dc);
        SelectObject(dc, old);
        ReleaseDC(Some(h), dc);
        let _ = ShowCaret(Some(h));
    }
}

/// 输入法手上的字：还在拼的，或者刚选好的
unsafe fn spelt(h: HWND, which: IME_COMPOSITION_STRING) -> Vec<u16> {
    unsafe {
        let ime = ImmGetContext(h);
        let mut words = vec![0u16; ImmGetCompositionStringW(ime, which, None, 0).max(0) as usize / 2];
        ImmGetCompositionStringW(ime, which, Some(words.as_mut_ptr() as _), words.len() as u32 * 2);
        let _ = ImmReleaseContext(h, ime);
        words
    }
}

/// 正在拼的字。不让输入法自己画，它会盖一块白底在上面，深色下很扎眼
unsafe fn spell(h: HWND) {
    unsafe {
        let (words, ime) = (spelt(h, GCS_COMPSTR), ImmGetContext(h));
        let caret = (ImmGetCompositionStringW(ime, GCS_CURSORPOS, None, 0) as usize & 0xFFFF).min(words.len());
        let _ = ImmReleaseContext(h, ime);
        if words.is_empty() { return; }
        let p = palette();
        draw(h, |dc| {
            let wide = |s: &[u16]| { let mut z = SIZE::default(); let _ = GetTextExtentPoint32W(dc, s, &mut z); z.cx };
            let (mut all, mut room, mut start) = (RECT::default(), RECT::default(), 0u32);
            let _ = GetClientRect(h, &mut all);
            SendMessageW(h, EM_GETRECT, None, Some(LPARAM(&raw mut room as _)));
            SendMessageW(h, EM_GETSEL, Some(WPARAM(&raw mut start as _)), None);
            let text: Vec<u16> = crate::ui::host::read(h).encode_utf16().collect();
            // 接在前一个字后面，前面没字就从头开始。放不下时往左让，露出最后面的
            let left = match (start as usize).min(text.len()).checked_sub(1) {
                Some(i) => i32::from(SendMessageW(h, EM_POSFROMCHAR, Some(WPARAM(i)), None).0 as i16) + wide(&text[i..=i]),
                None if GetWindowLongW(h, GWL_STYLE) & ES_RIGHT != 0 => room.right,
                None => room.left,
            };
            let left = left.min(room.right - wide(&words) - 1);
            let line = RECT { left, right: left + wide(&words), ..all };
            SetBkColor(dc, turn(p.paper));
            SetTextColor(dc, turn(p.fg.mix(p.paper, p.fg.a())));
            let _ = ExtTextOutW(dc, left, 0, ETO_OPAQUE | ETO_CLIPPED, Some(&line), PCWSTR(words.as_ptr()), words.len() as u32, None);
            SetDCBrushColor(dc, turn(p.fg2.mix(p.paper, p.fg2.a())));
            FillRect(dc, &RECT { top: line.bottom - 1, ..line }, HBRUSH(GetStockObject(DC_BRUSH).0));
            let _ = SetCaretPos(left + wide(&words[..caret]), 0);
        });
    }
}

/// 框里没字时的提示。系统自己画的在深色下看不清，颜色又改不了
unsafe fn hint(h: HWND) {
    unsafe {
        let (mut words, mut at, p) = ([0u16; 128], RECT::default(), palette());
        SendMessageW(h, EM_GETCUEBANNER, Some(WPARAM(words.as_mut_ptr() as _)), Some(LPARAM(words.len() as _)));
        SendMessageW(h, EM_GETRECT, None, Some(LPARAM(&raw mut at as _)));
        let n = words.iter().position(|c| *c == 0).unwrap_or(words.len());
        let side = match GetWindowLongW(h, GWL_STYLE) & (ES_RIGHT | ES_CENTER) { ES_RIGHT => DT_RIGHT, ES_CENTER => DT_CENTER, _ => DT_LEFT };
        draw(h, |dc| {
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, turn(p.fg2.mix(p.paper, p.fg2.a())));
            DrawTextW(dc, &mut words[..n], &mut at, side | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        });
    }
}

pub fn watch_edit(h: HWND) {
    // 上一格拼到一半就没了的话，记号还留着
    SPELLING.set(false);
    let _ = unsafe { SetWindowSubclass(h, Some(edit), 1, 0) };
}
