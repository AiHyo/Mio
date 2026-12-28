//! 向系统打听的事：深浅、强调色、时区、语言、数据放哪；还有请系统开网页、开文件夹。
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mio_core::T;
use mio_core::day::{Moment, Zone};
use mio_core::store::Source;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::System::Time::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::event::HOME;
use crate::ui::node::Color;
use crate::ui::{ACCENT, Look};

/// 数据放在当前用户自己的文件夹里
pub fn folder() -> PathBuf {
    #[cfg(feature = "rehearse")]
    if let Some(p) = argument("--home").or_else(|| std::env::var("MIO_HOME").ok()) { return p.into(); }
    known(&FOLDERID_RoamingAppData).join("Mio")
}
/// 丢了也能再生成的小东西放这里
pub fn cache() -> PathBuf {
    #[cfg(feature = "rehearse")]
    if !home_words().is_empty() { return folder().join("cache"); }
    known(&FOLDERID_LocalAppData).join("Mio")
}
/// 演练时，由系统起动的 Mio 也要用同一份数据
pub fn home_words() -> String {
    if !cfg!(feature = "rehearse") { return String::new(); }
    argument("--home").or_else(|| std::env::var("MIO_HOME").ok()).map_or(String::new(), |h| format!(" --home \"{h}\""))
}
/// 启动时带的参数，后面跟着的那个值
pub fn argument(name: &str) -> Option<String> { std::env::args().skip_while(|a| a != name).nth(1) }
/// 系统的某个文件夹。新电脑上可能还没建过，就建一个。真问不到只好退出：路径不全，会写错、删错地方
pub fn known(id: &GUID) -> PathBuf {
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(id, KF_FLAG_CREATE | KF_FLAG_DONT_VERIFY, None) else { std::process::exit(1) };
        let path: PathBuf = p.to_hstring().to_os_string().into();
        CoTaskMemFree(Some(p.0 as _));
        path
    }
}

/// 演练时假装现在是别的时候
pub fn shift() -> i64 {
    #[cfg(feature = "rehearse")]
    if let Some(at) = std::env::var("MIO_NOW").ok().and_then(|s| s.parse::<i64>().ok()) { return at - std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64); }
    0
}

/// 当地的钟比格林尼治快几秒。夏令时只在整刻上换，所以一刻钟记一个就够；系统改了时区，要重新拿一份
pub fn zone() -> Rc<dyn Zone> {
    let known = RefCell::new(BTreeMap::new());
    Rc::new(move |at: Moment| *known.borrow_mut().entry(at.div_euclid(900)).or_insert_with(|| offset(at).unwrap_or(0)))
}
fn offset(at: Moment) -> Result<i64> {
    // 系统从 1601 年数起，每一格是千万分之一秒
    let ticks = (at + 11_644_473_600) * 10_000_000;
    let (utc, mut a, mut b, mut local) = (FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        FileTimeToSystemTime(&utc, &mut a)?;
        SystemTimeToTzSpecificLocalTimeEx(None, &a, &mut b)?;
        SystemTimeToFileTime(&b, &mut local)?;
    }
    let there = i64::from(local.dwHighDateTime) << 32 | i64::from(local.dwLowDateTime);
    Ok((there.div_euclid(10_000_000)) - at - 11_644_473_600)
}

/// 系统的显示语言，按用户排的先后
pub fn languages() -> Vec<String> {
    let (mut count, mut size) = (0, 0);
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut size).is_err() { return vec![]; }
        let mut words = vec![0u16; size as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(words.as_mut_ptr())), &mut size).is_err() { return vec![]; }
        words.split(|c| *c == 0).filter(|w| !w.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// 照剧本演的时候，同时开着好几份，互不相干
pub fn crowd() -> bool { cfg!(feature = "rehearse") && std::env::var_os("MIO_PLAY").is_some() }

/// 用浏览器打开网页，或者打开系统设置里的一页
pub fn visit(link: &str) {
    #[cfg(feature = "rehearse")]
    if crowd() { return super::play::went(link); }
    let _ = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(link), None, None, SW_SHOWNORMAL) };
}

/// 放进剪贴板
pub fn copy(words: &str) -> Result<()> {
    #[cfg(feature = "rehearse")]
    if crowd() { super::play::copied(words); return Ok(()); }
    let all: Vec<u16> = words.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(Some(HOME.get()))?;
        let done = (|| {
            EmptyClipboard()?;
            let m = GlobalAlloc(GMEM_MOVEABLE, all.len() * 2)?;
            std::ptr::copy_nonoverlapping(all.as_ptr(), GlobalLock(m).cast(), all.len());
            let _ = GlobalUnlock(m);
            // 放成了，这块内存就归系统管
            SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(m.0))).map(|_| ()).inspect_err(|_| { let _ = GlobalFree(Some(m)); })
        })();
        let _ = CloseClipboard();
        done
    }
}

/// 打开文件夹并选中这个文件
pub fn reveal(file: &Path) {
    let wide: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let mut item: *mut ITEMIDLIST = std::ptr::null_mut();
        if SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut item, 0, None).is_ok() {
            let _ = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
        }
    }
}

/// 数据动不得时说清楚就退出，不冒险覆盖
pub fn refuse(why: &Source, file: &Path) {
    let (title, text) = if *why == Source::Newer {
        (T!("数据来自更新版本的 Mio"), T!("这一版读不全，怕弄丢内容，所以没有动它。请打开新版的 Mio。"))
    } else {
        (T!("数据文件读不出来"), T!("文件坏了，又没法改名保留，所以没有动它。检查一下这个文件夹的权限，再打开 Mio。"))
    };
    #[cfg(feature = "rehearse")]
    if crowd() { return println!("打不开：{title}"); }
    if ask(&Ask { title, text, buttons: &[T!("退出"), T!("在文件夹中显示")], tick: None }).is_some_and(|a| a.0 == 1) { reveal(file); }
}

/// 系统自带的那种对话框：标题、说明、几个按钮，有时下面还有一格能勾
pub struct Ask<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub buttons: &'a [&'a str],
    pub tick: Option<&'a str>,
}
/// 点了第几个按钮、勾没勾。关掉、按 Esc 是空的
pub fn ask(a: &Ask) -> Option<(usize, bool)> {
    let wide = |s: &str| HSTRING::from(s);
    let (title, text, tick, words) = (wide(a.title), wide(a.text), a.tick.map(wide), a.buttons.iter().map(|b| wide(b)).collect::<Vec<_>>());
    let buttons: Vec<_> = words.iter().zip(100..).map(|(w, id)| TASKDIALOG_BUTTON { nButtonID: id, pszButtonText: PCWSTR(w.as_ptr()) }).collect();
    let (mut chosen, mut on) = (0, BOOL(0));
    unsafe {
        let me = GetModuleHandleW(None).ok()?;
        let icon = LoadIconWithScaleDown(Some(me.into()), PCWSTR(1 as _), 48, 48).unwrap_or_default();
        let with = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32, hInstance: me.into(), dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT | TDF_USE_HICON_MAIN, pszWindowTitle: w!("Mio"),
            Anonymous1: TASKDIALOGCONFIG_0 { hMainIcon: icon }, pszMainInstruction: PCWSTR(title.as_ptr()), pszContent: PCWSTR(text.as_ptr()), pszVerificationText: tick.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr())),
            cButtons: buttons.len() as u32, pButtons: buttons.as_ptr(), nDefaultButton: 100, ..Default::default()
        };
        let done = TaskDialogIndirect(&with, Some(&mut chosen), None, Some(&mut on));
        let _ = DestroyIcon(icon);
        done.ok()?;
    }
    usize::try_from(chosen - 100).ok().map(|n| (n, on.as_bool()))
}

/// 锁着屏或者开着屏保；正在全屏看片、打游戏、放幻灯
pub fn busy() -> (bool, bool) {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(QUNS_NOT_PRESENT) => (true, false),
        Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) => (false, true),
        _ => (false, false),
    }
}
/// 锁屏、解锁时来说一声
pub fn watch_session(home: HWND) { let _ = unsafe { WTSRegisterSessionNotification(home, NOTIFY_FOR_THIS_SESSION) }; }

/// 鼠标底下是哪个窗口
pub fn under() -> HWND {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
        GetAncestor(WindowFromPoint(p), GA_ROOT)
    }
}
/// 鼠标左键正按着，不管按在哪个窗口上
pub fn is_pressing() -> bool { unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0 } }
/// 上次问过以后，鼠标哪个键按下过没有。触摸板轻点一下只有十几毫秒，光看正按着的会漏掉
pub fn has_pressed() -> bool { [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } != 0).contains(&true) }
/// 系统的截图界面是不是正开着。头一次用时，它会先让 PickerHost 问一句许可
pub fn is_snipping() -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (mut name, mut n) = ([0; 520], 520);
        let known = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        let name = String::from_utf16_lossy(&name[..n as usize]);
        known && ["SnippingTool.exe", "ScreenClippingHost.exe", "PickerHost.exe"].iter().any(|x| name.ends_with(x))
    }
}
/// 剪贴板换了内容就来说一声。只在等截图时听
pub fn watch_clip(home: HWND, on: bool) { let _ = unsafe { if on { AddClipboardFormatListener(home) } else { RemoveClipboardFormatListener(home) } }; }

/// 多少秒没碰键盘鼠标了
pub fn idle() -> f64 {
    if crowd() { return 0.0; }
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    if unsafe { GetLastInputInfo(&mut last) }.as_bool() { f64::from(unsafe { GetTickCount() }.wrapping_sub(last.dwTime)) / 1000.0 } else { 0.0 }
}
/// 等鼠标动一下。只听鼠标，不听键盘；动过一次就不听了
pub fn watch_mouse(home: HWND, on: bool) {
    let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { home } else { HWND::default() } };
    let _ = unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) };
}

pub fn number(path: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut size) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_DWORD, None, Some(&raw mut v as _), Some(&mut size)) }.ok().ok().map(|()| v)
}

/// 系统按强调色配好的八个颜色，从最浅到最深，每个四个字节
fn accent() -> Option<(Color, Color)> {
    let (mut v, mut size) = ([0u8; 32], 32u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), w!("AccentPalette"), RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let one = |i: usize| Color::rgb(u32::from(v[i * 4]) << 16 | u32::from(v[i * 4 + 1]) << 8 | u32::from(v[i * 4 + 2]));
    Some((one(4), one(1)))
}

/// 没有真的显卡时（比如虚拟机），系统不画毛玻璃
fn soft() -> bool {
    // 虚拟机里也能让系统硬画，演练时用来看效果
    #[cfg(feature = "rehearse")]
    if std::env::var_os("MIO_GLASS").is_some() { return false; }
    let first = || -> Result<bool> {
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1()?;
            let d = f.EnumAdapters1(0)?.GetDesc1()?;
            // 排在第一的是微软自带的“基本呈现驱动”
            Ok((d.VendorId, d.DeviceId) == (0x1414, 0x8C))
        }
    };
    first().unwrap_or(true)
}

pub fn look() -> Look {
    let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let on = |name| number(path, name).unwrap_or(1) != 0;
    let mut moving = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&raw mut moving as _), Default::default()) };
    Look { dark: !on(w!("AppsUseLightTheme")), bar: !on(w!("SystemUsesLightTheme")), calm: !moving.as_bool(), glass: on(w!("EnableTransparency")) && !soft(), accent: accent().unwrap_or(ACCENT) }
}
