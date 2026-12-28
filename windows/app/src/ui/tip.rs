//! 鼠标停在按钮上时冒出来的小字，用系统自带的。
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::host::Id;
use super::node::Rect;
use super::palette;
use crate::shell::window::{attribute, turn};

pub struct Tip {
    hwnd: HWND,
    owner: HWND,
    now: Option<(Id, String, RECT)>,
}

impl Tip {
    pub fn new(owner: HWND) -> Result<Self> {
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, TOOLTIPS_CLASSW, None, WS_POPUP | WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP), 0, 0, 0, 0, Some(owner), None, None, None)?;
            // 系统那套方框和别处不搭，只留文字，圆角和底色照面板的来
            let (p, k) = (palette(), GetDpiForWindow(owner) as f32 / 96.0);
            let _ = SetWindowTheme(hwnd, w!(""), w!(""));
            SetWindowLongW(hwnd, GWL_STYLE, GetWindowLongW(hwnd, GWL_STYLE) & !(WS_BORDER.0 as i32));
            attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL.0);
            attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(p.dark));
            let back = if p.dark { p.win.mix(p.fg, 0.92) } else { p.paper };
            let edge = |v: f32| (v * k).round() as i32;
            let send = |m: u32, w: usize, l: isize| SendMessageW(hwnd, m, Some(WPARAM(w)), Some(LPARAM(l)));
            send(TTM_SETTIPBKCOLOR, turn(back).0 as usize, 0);
            send(TTM_SETTIPTEXTCOLOR, turn(p.fg.mix(back, p.fg.a())).0 as usize, 0);
            send(TTM_SETMARGIN, 0, &raw const *&RECT { left: edge(6.0), top: edge(4.0), right: edge(6.0), bottom: edge(4.0) } as isize);
            // 定了最宽，写成几行的才会换行
            send(TTM_SETMAXTIPWIDTH, 0, edge(320.0) as isize);
            Ok(Self { hwnd, owner, now: None })
        }
    }

    fn tell(&self, message: u32, tool: &TTTOOLINFOW) { unsafe { SendMessageW(self.hwnd, message, None, Some(LPARAM(std::ptr::from_ref(tool) as isize))) }; }

    /// 鼠标现在指着谁。at 是它在窗口里的位置，像素
    pub fn point(&mut self, to: Option<(Id, &str, Rect)>) {
        let to = to.map(|(id, words, at)| (id, words, RECT { left: at.x as i32, top: at.y as i32, right: (at.x + at.w) as i32, bottom: (at.y + at.h) as i32 }));
        if to == self.now.as_ref().map(|(id, words, at)| (*id, &**words, *at)) { return; }
        let tool = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, hwnd: self.owner, uId: 1, ..Default::default() };
        if self.now.is_some() { self.tell(TTM_DELTOOLW, &tool); }
        self.now = to.map(|(id, words, at)| (id, words.into(), at));
        let Some((_, words, rect)) = to else { return };
        let mut words: Vec<u16> = words.encode_utf16().chain([0]).collect();
        self.tell(TTM_ADDTOOLW, &TTTOOLINFOW { rect, lpszText: PWSTR(words.as_mut_ptr()), ..tool });
    }

    /// 鼠标动了、按下了，都要转告它，它才知道停了多久、什么时候该收
    pub fn relay(&self, message: u32, x: i32, y: i32) {
        if self.now.is_none() { return; }
        let m = MSG { hwnd: self.owner, message, lParam: LPARAM(((y as isize & 0xFFFF) << 16) | (x as isize & 0xFFFF)), ..Default::default() };
        unsafe { SendMessageW(self.hwnd, TTM_RELAYEVENT, None, Some(LPARAM(&raw const m as isize))) };
    }
}

impl Drop for Tip {
    fn drop(&mut self) { let _ = unsafe { DestroyWindow(self.hwnd) }; }
}
