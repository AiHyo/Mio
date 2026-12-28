//! 管理窗口。普通的窗口：能拖、能缩放、能最大化。关掉就整个拆掉，不在后台占内存。
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::tray;
use super::window::{Frame, brim, create, edge};
use crate::App;
use crate::art::tray::{Dot, Look as Face};
use crate::ui::host::Host;
use crate::views;

const SIZE: (f32, f32) = (780.0, 600.0);

pub struct Manager {
    pub host: Host,
    /// 收成了最小化，不用画
    pub away: bool,
    icons: [HICON; 2],
}

fn client(h: HWND, k: f32) -> (f32, f32) {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(h, &mut r) };
    (r.right as f32 / k, r.bottom as f32 / k)
}

impl Manager {
    /// 开在鼠标所在的那个屏幕正中
    pub fn open(app: &App) -> Result<Self> {
        let hwnd = create(Frame::Window, app.look)?;
        unsafe {
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let screen = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(screen, &mut info);
            let (mut dpi, mut same) = (96, 96);
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let (k, work) = (dpi as f32 / 96.0, info.rcWork);
            // 左、右、下三边各有一圈看不见的，是给鼠标拖的
            let (w, h) = (((SIZE.0 * k) as i32 + edge(dpi) * 2).min(work.right - work.left), ((SIZE.1 * k) as i32 + edge(dpi)).min(work.bottom - work.top));
            // 先放到那个屏幕上，缩放才是对的。换了缩放系统会把它再放大一遍，所以要放两次
            for _ in 0..2 { let _ = SetWindowPos(hwnd, None, (work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED); }
            let mut me = Self { host: Host::new(hwnd, client(hwnd, k), views::window, app.look)?, away: false, icons: [HICON::default(); 2] };
            me.wear(app);
            me.host.render(app, false)?;
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            me.host.beat()?;
            Ok(me)
        }
    }

    /// 任务栏和切换窗口时看到的图标，用选的那只猫
    pub fn wear(&mut self, app: &App) {
        let scale = self.host.stage.scale;
        for (i, size) in [16.0, 32.0].into_iter().enumerate() {
            let Ok(icon) = tray::make(Face { coat: app.settings().coat, dot: Dot::None, count: 0, size: (size * scale) as u32 }) else { continue };
            unsafe {
                SendMessageW(self.host.hwnd, WM_SETICON, Some(WPARAM(i)), Some(LPARAM(icon.0 as isize)));
                let _ = DestroyIcon(std::mem::replace(&mut self.icons[i], icon));
            }
        }
    }

    /// 已经开着的，拿到最前面
    pub fn front(&self) {
        let h = self.host.hwnd;
        unsafe {
            if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
            let _ = SetForegroundWindow(h);
        }
    }

    /// 窗口大小变了
    pub fn fit(&mut self, app: &App, away: bool) -> Result<()> {
        self.away = away;
        if away { return Ok(()); }
        let (h, k) = (self.host.hwnd, self.host.stage.scale);
        (self.host.size, self.host.top) = (client(h, k), brim(h) as f32 / k);
        self.host.render(app, false)
    }

    /// 换到了缩放不一样的屏幕
    pub fn rescale(&mut self, app: &App) -> Result<()> {
        self.host.rescale()?;
        self.wear(app);
        self.fit(app, self.away)
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.host.hwnd);
            for i in self.icons { let _ = DestroyIcon(i); }
        }
    }
}
