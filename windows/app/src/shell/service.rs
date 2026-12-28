//! 和系统打交道的几个设置：开机时打开、图标露没露在任务栏上、打开面板的快捷键、占了多少内存。
use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::core::*;

use super::event::HOME;
use crate::model::keys::Combo;

/// 开机时系统起动 Mio 带的参数：安静地待着，不打开面板
pub const BACKGROUND: &str = "--background";
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// 用户在系统的“启动应用”里关掉过的，记在这里
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("Mio");
const TRAY: &str = r"Control Panel\NotifyIconSettings";

fn me() -> String { std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned() }
fn command() -> String { format!("\"{}\" {BACKGROUND}", me()) }

pub fn words(path: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut size = 0;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_SZ, None, None, Some(&mut size)).ok().ok()?;
        let mut b = vec![0u16; size as usize / 2];
        RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)).ok().ok()?;
        Some(String::from_utf16_lossy(&b).trim_end_matches('\0').to_owned())
    }
}
pub fn write(path: PCWSTR, name: PCWSTR, words: &str) -> Result<()> {
    let wide: Vec<u16> = words.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, path, name, REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2) }.ok()
}

/// 单数是用户关掉了
fn is_barred() -> bool {
    let (mut b, mut size) = ([0u8; 12], 12);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) }.is_ok() && b[0] & 1 == 1
}

pub fn login() -> bool { words(RUN, NAME).is_some() && !is_barred() }
/// 回答成没成。写进去了、却被用户在系统里关着的，不算成
pub fn set_login(on: bool) -> Result<bool> {
    if on {
        write(RUN, NAME, &command())?;
        return Ok(!is_barred());
    }
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) } {
        ERROR_FILE_NOT_FOUND => Ok(true),
        e => e.ok().map(|()| true),
    }
}
/// 程序挪了地方，开机时要打开的也跟着改。原来那个还在的不动它
pub fn follow() {
    let Some(old) = words(RUN, NAME).filter(|w| *w != command()) else { return };
    if old.split('"').nth(1).is_some_and(|p| !Path::new(p).exists()) { let _ = write(RUN, NAME, &command()); }
}

/// 装到了新地方：开着“开机时打开”的，以后打开装好的那份
pub fn rehome(exe: &Path) { if words(RUN, NAME).is_some() { let _ = write(RUN, NAME, &format!("\"{}\" {BACKGROUND}", exe.display())); } }
/// 卸载时删掉系统替它记着的：开机启动、图标露不露出来
pub fn erase() {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
        for path in icons() { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &path); }
    }
}

/// 图标是不是一直露在任务栏上。系统还没记下它，或者是 Windows 10，就答不上来
pub fn pinned() -> Option<bool> { icons().iter().map(|path| super::system::number(PCWSTR(path.as_ptr()), w!("IsPromoted")) == Some(1)).reduce(|a, b| a || b) }

/// 系统给这个程序的图标记在哪几处
fn icons() -> Vec<HSTRING> {
    let me = me().to_lowercase();
    // 系统记的路径，开头可能换成了一串编号
    let same = |p: String| { let p = p.to_lowercase(); if p.starts_with('{') { p.split_once('}').is_some_and(|x| me.ends_with(x.1)) } else { p == me } };
    let (mut key, mut all) = (HKEY::default(), vec![]);
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(TRAY), None, KEY_READ, &mut key) }.is_err() { return all; }
    for i in 0.. {
        let (mut name, mut size) = ([0u16; 64], 64);
        if unsafe { RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut size, None, None, None, None) }.is_err() { break; }
        let path = HSTRING::from(format!(r"{TRAY}\{}", String::from_utf16_lossy(&name[..size as usize])));
        if words(PCWSTR(path.as_ptr()), w!("ExecutablePath")).is_some_and(same) { all.push(path); }
    }
    let _ = unsafe { RegCloseKey(key) };
    all
}

/// 换成这个快捷键；空着是不要了。被别的应用占着就回答假
pub fn hook(which: usize, combo: Option<Combo>) -> bool {
    unsafe {
        let id = which as i32;
        let _ = UnregisterHotKey(Some(HOME.get()), id);
        combo.is_none_or(|c| RegisterHotKey(Some(HOME.get()), id, HOT_KEY_MODIFIERS(c.mods) | MOD_NOREPEAT, c.key).is_ok())
    }
}

/// 和任务管理器里看到的是同一个数，单位 MB
pub fn memory() -> usize {
    let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &raw mut m as _, m.cb) };
    (if m.PrivateWorkingSetSize > 0 { m.PrivateWorkingSetSize } else { m.PrivateUsage }).div_ceil(1 << 20)
}
