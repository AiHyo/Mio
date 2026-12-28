//! 右键点托盘图标弹出的菜单。点了别处就收起，收起就整个拆掉。
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::window::{Frame, create};
use crate::App;
use crate::gfx::Gfx;
use crate::ui::host::Host;
use crate::views::tray_menu;

pub struct Menu { pub host: Host }

impl Menu {
    /// 右下角对着点的地方，放不下就往里挪
    pub fn open(app: &App, x: i32, y: i32) -> Result<Self> {
        let gfx = Gfx::shared()?;
        let mut all = tray_menu(app);
        all.number(1);
        let (w, h) = all.measure(&gfx, 320.0);
        let hwnd = create(Frame::Panel, app.look)?;
        unsafe {
            let screen = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let (mut info, mut dpi, mut same) = (MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }, 96, 96);
            let _ = GetMonitorInfoW(screen, &mut info);
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let (k, area) = (dpi as f32 / 96.0, info.rcWork);
            let (pw, ph) = ((w * k).round() as i32, (h * k).round() as i32);
            let gap = (4.0 * k) as i32;
            let (x, y) = ((x - pw).clamp(area.left + gap, (area.right - pw - gap).max(area.left + gap)), (y - ph).clamp(area.top + gap, (area.bottom - ph - gap).max(area.top + gap)));
            SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, pw, ph, SWP_NOACTIVATE)?;
            let mut host = Host::new(hwnd, (pw as f32 / k, ph as f32 / k), tray_menu, app.look)?;
            host.render(app, false)?;
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            Ok(Self { host })
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) { let _ = unsafe { DestroyWindow(self.host.hwnd) }; }
}
