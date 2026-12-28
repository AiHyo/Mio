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
/// 内容多高就多高，最高到这里，再多的在里面滚
const MOST: f32 = 566.0;
/// 离屏幕边、离任务栏多远
const GAP: f32 = 12.0;
/// 从多低的地方升上来
const RISE: f32 = 40.0;
/// 该收完了的定时器
pub const LATE: usize = 2;

pub struct Panel {
    pub host: Host,
    /// 靠任务栏的那条边在哪：任务栏在下面时是底边，在上面时是顶边
    spot: POINT,
    up: bool,
    wide: i32,
    low: Track<f32>,
    /// 现在多高
    tall: Track<f32>,
    closing: bool,
}

impl Panel {
    pub fn open(app: &App, view: fn(&App) -> Node, look: Look) -> Result<Self> {
        let own = create(Frame::Panel, look)?;
        let hwnd = own.0;
        let Dock { area, scale: k, left, top, .. } = Tray::dock();
        unsafe {
            let most = MOST.min((area.bottom - area.top) as f32 / k - GAP * 2.0);
            let (wide, gap) = ((WIDTH * k).round() as i32, (GAP * k).round() as i32);
            let x = if left { area.left + gap } else { area.right - wide - gap };
            let y = if top { area.top + gap } else { area.bottom - gap };
            // 先放到那个屏幕上，缩放才是对的
            SetWindowPos(hwnd, Some(HWND_TOPMOST), x, if top { y } else { y - 100 }, wide, 100, SWP_NOACTIVATE)?;
            let mut host = Host::new(own, (wide as f32 / k, most), view, look)?;
            host.most = Some(most);
            host.render(app, false)?;
            let tall = Track::new(host.size.1);
            let mut me = Self { host, spot: POINT { x, y }, up: !top, wide, low: Track::new(if look.calm { 0.0 } else { RISE * k }), tall, closing: false };
            let t = now();
            me.low.go(0.0, Some(How::Spring(BASE)), t, 0.0);
            me.glide(t)?;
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
    fn glide(&mut self, t: f64) -> Result<()> {
        let k = self.host.stage.scale;
        let high = (self.tall.now(t) * k).round() as i32;
        let y = self.spot.y - if self.up { high } else { 0 } + self.low.now(t).round() as i32;
        self.host.rise(high as f32 / k)?;
        let _ = unsafe { SetWindowPos(self.host.hwnd, None, self.spot.x, y, self.wide, high, SWP_NOZORDER | SWP_NOACTIVATE) };
        self.host.gliding = t < self.low.end().max(self.tall.end());
        Ok(())
    }

    /// 照现在的数据重新摆一遍，内容长高变矮了，窗口也跟着
    pub fn render(&mut self, app: &App) -> Result<()> {
        let before = self.host.size.1;
        self.host.render(app, true)?;
        if self.host.size.1 != before && !self.closing {
            let t = now();
            self.tall.go(self.host.size.1, (!self.host.stage.calm).then_some(How::Spring(BASE)), t, 0.0);
            self.glide(t)?;
            self.host.beat()?;
        }
        Ok(())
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
        if self.host.gliding { self.glide(t)?; }
        if self.closing && !self.host.gliding { return Ok(true); }
        self.host.pulsed()?;
        Ok(false)
    }

    pub fn is_closing(&self) -> bool { self.closing }
}
