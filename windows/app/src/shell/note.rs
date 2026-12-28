//! 猫送来的卡片。窗口本身是透明的，不抢焦点，关掉就整个拆掉。
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::tray::Tray;
use super::window::{Frame, create};
use crate::App;
use crate::gfx::Gfx;
use crate::ui::host::Host;
use crate::views::WIDTH;
use crate::views::note::{ROOM, full, view};

pub struct Card {
    pub host: Host,
    /// 是哪一张。内容换了就整个重开
    pub id: u32,
}

impl Card {
    /// 开在托盘图标所在的屏幕。同时回答图标在卡片里的横坐标，珠子从那里升起来
    pub fn open(app: &App, id: u32) -> Result<(Self, f32)> {
        let gfx = Gfx::shared()?;
        let mut all = full(app);
        all.number(1);
        let high = all.measure(&gfx, WIDTH).1;
        let hwnd = create(Frame::Note, app.look)?;
        let dock = Tray::dock();
        let (k, area) = (dock.scale, dock.area);
        let px = |v: f32| (v * k).round() as i32;
        let (w, h) = (px(ROOM.0 + WIDTH + ROOM.2), px(ROOM.1 + high + ROOM.3));
        let x = if dock.left { area.left + px(16.0 - ROOM.0) } else { area.right - w };
        unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), x, area.bottom - h, w, h, SWP_NOACTIVATE)?; }
        let mut host = Host::new(hwnd, (w as f32 / k, h as f32 / k), view, app.look)?;
        host.render(app, false)?;
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        // 收在小箭头里时不知道在哪，就从右边一点的地方升起来
        let icon = dock.icon.map_or(WIDTH - 110.0, |i| (i - x) as f32 / k - ROOM.0).clamp(24.0, WIDTH - 24.0);
        Ok((Self { host, id }, icon))
    }
}

impl Drop for Card {
    fn drop(&mut self) { let _ = unsafe { DestroyWindow(self.host.hwnd) }; }
}
