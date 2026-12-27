//! 托盘上面的面板。打开时才搭界面，关掉就整个拆掉，不在后台占内存。
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::tray::Tray;
use super::window::{Frame, create};
use crate::App;
use crate::art::motion::{BASE, How, Track, now};
use crate::ui::Look;
use crate::ui::host::Host;
use crate::ui::node::Node;

pub const WIDTH: f32 = 384.0;
const HEIGHT: f32 = 706.0;
/// 离屏幕边、离任务栏多远
const GAP: f32 = 12.0;
/// 从多低的地方升上来
const RISE: f32 = 40.0;

pub struct Panel {
    pub host: Host,
    /// 停下来时在哪
    spot: POINT,
    low: Track<f32>,
    closing: bool,
}

impl Panel {
    pub fn open(app: &App, view: fn(&App) -> Node, look: Look) -> Result<Self> {
        let hwnd = create(Frame::Panel, look)?;
        unsafe {
            // 图标在哪个屏幕，就开在哪个屏幕
            let at = Tray::place().map_or(POINT::default(), |r| POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
            let screen = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(screen, &mut info);
            let (mut dpi, mut same) = (96, 96);
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let k = dpi as f32 / 96.0;
            let (work, all) = (info.rcWork, info.rcMonitor);
            // 任务栏自动隐藏时，工作区就是整个屏幕，自己给它留出地方
            let bottom = if work.bottom == all.bottom && work.top == all.top && work.left == all.left && work.right == all.right { work.bottom - (48.0 * k) as i32 } else { work.bottom };
            let height = HEIGHT.min((bottom - work.top) as f32 / k - GAP * 2.0);
            let (w, h) = ((WIDTH * k).round() as i32, (height * k).round() as i32);
            let gap = (GAP * k).round() as i32;
            // 任务栏在左边、上边的，就靠着那个角
            let x = if work.left > all.left { work.left + gap } else { work.right - w - gap };
            let y = if work.top > all.top { work.top + gap } else { bottom - h - gap };
            // 先放到那个屏幕上，缩放才是对的
            SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE)?;
            let mut host = Host::new(hwnd, (w as f32 / k, h as f32 / k), view, look)?;
            host.render(app, false)?;
            let mut me = Self { host, spot: POINT { x, y }, low: Track::new(if look.calm { 0.0 } else { RISE * k }), closing: false };
            let t = now();
            me.low.go(0.0, Some(How::Spring(BASE)), t, 0.0);
            me.glide(t);
            let root = me.host.stage.root.clone();
            root.SetOpacity(0.0)?;
            me.host.stage.fade(&root, 1.0, 0.14, 0.0)?;
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            me.host.beat()?;
            Ok(me)
        }
    }

    /// 挪到这一刻该在的地方；到了就停
    fn glide(&mut self, t: f64) {
        let y = self.spot.y + self.low.now(t).round() as i32;
        let _ = unsafe { SetWindowPos(self.host.hwnd, None, self.spot.x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
        self.host.gliding = t < self.low.end();
    }

    pub fn close(&mut self) -> Result<()> {
        if self.closing { return Ok(()); }
        self.closing = true;
        let root = self.host.stage.root.clone();
        self.host.stage.fade(&root, 0.0, 0.1, 0.0)?;
        let calm = self.host.stage.calm;
        self.low.go(if calm { 0.0 } else { RISE * self.host.stage.scale }, Some(How::Even(0.1)), now(), 0.0);
        self.host.gliding = true;
        self.host.beat()
    }

    /// 一帧。收完了返回 true，该拆了
    pub fn pulsed(&mut self) -> Result<bool> {
        let t = now();
        if self.host.gliding { self.glide(t); }
        if self.closing && !self.host.gliding { return Ok(true); }
        self.host.pulsed()?;
        Ok(false)
    }

    pub fn is_closing(&self) -> bool { self.closing }
}

impl Drop for Panel {
    fn drop(&mut self) { let _ = unsafe { DestroyWindow(self.host.hwnd) }; }
}
