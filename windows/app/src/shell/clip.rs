//! 剪贴板里、拖进来的图。只在要用的时候碰，平时不盯着剪贴板。
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;
use windows::core::*;

use super::event::{Event, HOME, post};
use super::scan::Shot;

/// 别的软件放进来的 PNG。比系统的位图小，颜色也不走样
fn png() -> u32 { unsafe { RegisterClipboardFormatW(w!("PNG")) } }
const DIB: u32 = CF_DIB.0 as u32;
const DROP: u32 = CF_HDROP.0 as u32;
const TEXT: u32 = CF_UNICODETEXT.0 as u32;

/// 里面有什么，按放进来的先后。系统自己换算出来的排在最后
fn formats() -> Vec<u32> {
    let (mut all, mut last) = (vec![], 0);
    unsafe {
        if OpenClipboard(Some(HOME.get())).is_err() { return all; }
        loop {
            last = EnumClipboardFormats(last);
            if last == 0 { break; }
            all.push(last);
        }
        let _ = CloseClipboard();
    }
    all
}

/// 有没有图：截的图，或者复制的图片文件。只看有哪几种格式，不读内容
pub fn has_picture() -> bool {
    #[cfg(feature = "rehearse")]
    if super::system::crowd() { return super::play::clip().is_some(); }
    unsafe { [png(), DIB].iter().any(|f| IsClipboardFormatAvailable(*f).is_ok()) || IsClipboardFormatAvailable(DROP).is_ok() && file().is_some() }
}
/// 主要是图。从表格里复制的会顺带一张图，排在文字后面，那还算文字
pub fn is_picture() -> bool {
    if !has_picture() { return false; }
    let all = formats();
    let first = |f: &dyn Fn(u32) -> bool| all.iter().position(|x| f(*x));
    let (png, text) = (png(), first(&|x| x == TEXT));
    text.is_none_or(|t| first(&|x| x == png || x == DIB).is_some_and(|p| p < t))
}
/// 换过几次内容了。拿来认出“还是刚才那张”
pub fn turn() -> u32 { unsafe { GetClipboardSequenceNumber() } }

pub fn picture() -> Option<Shot> {
    #[cfg(feature = "rehearse")]
    if super::system::crowd() { return super::play::clip().map(Shot::File); }
    if let Some(f) = file() { return Some(Shot::File(f)); }
    [png(), DIB].into_iter().find_map(|f| with(f, |h| unsafe { bytes(HGLOBAL(h.0)) })).map(Shot::Data)
}
fn file() -> Option<PathBuf> { with(DROP, |h| first(HDROP(h.0))) }

fn with<T>(format: u32, read: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        IsClipboardFormatAvailable(format).ok()?;
        // 刚放进去的软件可能还没松手
        (0..10).any(|i| OpenClipboard(Some(HOME.get())).is_ok() || { if i < 9 { std::thread::sleep(std::time::Duration::from_millis(20)); } false }).then_some(())?;
        let out = GetClipboardData(format).ok().and_then(read);
        let _ = CloseClipboard();
        out
    }
}
unsafe fn bytes(h: HGLOBAL) -> Option<Vec<u8>> {
    unsafe {
        let (at, n) = (GlobalLock(h), GlobalSize(h));
        if at.is_null() { return None; }
        if n as u64 > super::scan::MOST {
            let _ = GlobalUnlock(h);
            return None;
        }
        let out = std::slice::from_raw_parts(at.cast::<u8>(), n).to_vec();
        let _ = GlobalUnlock(h);
        (!out.is_empty()).then_some(out)
    }
}

/// 第一个图片文件
fn first(h: HDROP) -> Option<PathBuf> {
    unsafe {
        let n = DragQueryFileW(h, u32::MAX, None);
        (0..n.min(50)).find_map(|i| {
            let mut name = vec![0; DragQueryFileW(h, i, None) as usize + 1];
            let n = DragQueryFileW(h, i, Some(&mut name)) as usize;
            let path = PathBuf::from(HSTRING::from_wide(&name[..n]).to_os_string());
            pictured(&path).then_some(path)
        })
    }
}
fn pictured(p: &Path) -> bool { p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "jfif", "webp", "heic", "heif", "bmp", "gif"].contains(&&*e.to_lowercase())) }

// ---- 拖进来 ----

/// 窗口上接东西的那扇门。拖着的是图，而且这会儿用得上，才接
#[implement(IDropTarget)]
struct Door {
    /// 窗口的句柄
    home: isize,
    open: AtomicBool,
}

fn ask(data: &IDataObject, format: u32) -> Option<STGMEDIUM> {
    let want = FORMATETC { cfFormat: format as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe { data.GetData(&want) }.ok()
}
fn carried(data: &IDataObject) -> Option<Shot> {
    let read = |format: u32, f: &dyn Fn(HGLOBAL) -> Option<Shot>| {
        let mut m = ask(data, format)?;
        let out = f(unsafe { m.u.hGlobal });
        unsafe { ReleaseStgMedium(&mut m) };
        out
    };
    read(DROP, &|h| first(HDROP(h.0)).map(Shot::File)).or_else(|| [png(), DIB].into_iter().find_map(|f| read(f, &|h| unsafe { bytes(h) }.map(Shot::Data))))
}

impl Door_Impl {
    fn home(&self) -> HWND { HWND(self.home as _) }
    fn say(&self, effect: *mut DROPEFFECT) { unsafe { *effect = if self.open.load(Relaxed) { DROPEFFECT_COPY } else { DROPEFFECT_NONE } } }
}
impl IDropTarget_Impl for Door_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // 这时只看拖的是什么，图等放下了再取
        let has = |f: u32| data.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&FORMATETC { cfFormat: f as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }) }.is_ok());
        let fits = if has(DROP) { data.as_ref().and_then(carried).is_some_and(|s| matches!(s, Shot::File(_))) } else { has(png()) || has(DIB) };
        self.open.store(fits && super::welcomes(self.home()), Relaxed);
        if self.open.load(Relaxed) { post(Event::Drag(self.home(), true)); }
        self.say(effect);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.say(effect);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if self.open.swap(false, Relaxed) { post(Event::Drag(self.home(), false)); }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.say(effect);
        if !self.open.swap(false, Relaxed) { return Ok(()); }
        if let Some(s) = data.as_ref().and_then(carried) { post(Event::Dropped(self.home(), s)); }
        post(Event::Drag(self.home(), false));
        Ok(())
    }
}

/// 这个窗口收得下拖来的图。窗口拆掉时要关上
pub fn welcome(home: HWND) {
    let door: IDropTarget = Door { home: home.0 as isize, open: AtomicBool::new(false) }.into();
    let _ = unsafe { RegisterDragDrop(home, &door) };
}
pub fn shut(home: HWND) { let _ = unsafe { RevokeDragDrop(home) }; }
