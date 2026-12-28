//! 托盘上面的面板。打开时才搭界面，关掉就整个拆掉，不在后台占内存。
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::tray::{Dock, Tray};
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
/// 该收完了的定时器
pub const LATE: usize = 2;

pub struct Panel {
    pub host: Host,
    /// 停下来时在哪
    spot: POINT,
    low: Track<f32>,
    closing: bool,
}

impl Panel {
    pub fn open(app: &App, view: fn(&App) -> Node, look: Look) -> Result<Self> {
        let own = create(Frame::Panel, look)?;
        let hwnd = own.0;
        let Dock { area, scale: k, left, top, .. } = Tray::dock();
        unsafe {
            let height = HEIGHT.min((area.bottom - area.top) as f32 / k - GAP * 2.0);
            let (w, h) = ((WIDTH * k).round() as i32, (height * k).round() as i32);
            let gap = (GAP * k).round() as i32;
            let x = if left { area.left + gap } else { area.right - w - gap };
            let y = if top { area.top + gap } else { area.bottom - h - gap };
            // 先放到那个屏幕上，缩放才是对的
            SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE)?;
            let mut host = Host::new(own, (w as f32 / k, h as f32 / k), view, look)?;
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
        // 动画没走完也得拆
        unsafe { SetTimer(Some(self.host.hwnd), LATE, 500, None) };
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
