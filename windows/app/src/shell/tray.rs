//! 托盘上的猫。
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::event::{HOME, WM_TRAY};
use crate::art::tray::{Look, draw};

#[derive(Default)]
pub struct Tray {
    shown: Option<(Look, String)>,
    icon: HICON,
}

const ID: u32 = 1;

fn data(flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: HOME.get(), uID: ID, uFlags: flags, ..Default::default() } }

/// 主屏的小图标该有多少像素宽
pub fn size() -> u32 {
    unsafe {
        let screen = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let (mut dpi, mut same) = (96, 96);
        let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        GetSystemMetricsForDpi(SM_CXSMICON, dpi) as u32
    }
}

impl Tray {
    /// 换了猫就回答真，窗口的图标也要跟着换
    pub fn show(&mut self, look: Look, tip: &str) -> bool {
        if self.shown.as_ref().is_some_and(|(l, t)| *l == look && t == tip) { return false; }
        let (fresh, other) = (self.shown.is_none(), self.shown.as_ref().is_some_and(|(l, _)| l.coat != look.coat));
        let Ok(icon) = make(look) else { return false };
        let mut d = data(NIF_ICON | NIF_TIP | NIF_SHOWTIP | NIF_MESSAGE);
        (d.hIcon, d.uCallbackMessage) = (icon, WM_TRAY);
        for (to, c) in d.szTip.iter_mut().take(127).zip(tip.encode_utf16()) { *to = c; }
        unsafe {
            if !fresh && Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() {
                let _ = DestroyIcon(self.icon);
            } else {
                // 任务栏还没起来时会放不上，等它起来会来叫
                let _ = Shell_NotifyIconW(NIM_ADD, &d);
                let mut v = data(NOTIFY_ICON_DATA_FLAGS(0));
                v.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &v);
            }
        }
        (self.icon, self.shown) = (icon, Some((look, tip.into())));
        other
    }

    /// 任务栏重新启动后，再放一次
    pub fn again(&mut self) { if let Some((look, tip)) = self.shown.take() { let _ = self.show(look, &tip); } }

    /// 图标在屏幕上的位置；收在小箭头里时为空
    pub fn place() -> Option<RECT> {
        let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: HOME.get(), uID: ID, ..Default::default() };
        unsafe { Shell_NotifyIconGetRect(&id) }.ok()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data(NOTIFY_ICON_DATA_FLAGS(0)));
            let _ = DestroyIcon(self.icon);
        }
    }
}

pub fn make(look: Look) -> Result<HICON> {
    let c = draw(look);
    let size = look.size as i32;
    unsafe {
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &head, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dots = c.bgra();
        std::ptr::copy_nonoverlapping(dots.as_ptr(), bits.cast(), dots.len());
        let mask = CreateBitmap(size, size, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}
