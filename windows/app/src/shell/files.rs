//! 选文件的窗口。它自己有一套收消息的循环，放在另一条线程里，不挡着主线程画画面。
use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::core::*;

use super::event::{Far, send};

/// 选好了由主线程接着办。name 是要存的文件名，空着是挑一个来读
pub fn choose(owner: HWND, name: Option<String>) {
    let owner = owner.0 as isize;
    let _ = std::thread::Builder::new().spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() { return; }
        let save = name.is_some();
        if let Ok(path) = ask(HWND(owner as _), name) { send(if save { Far::Save(path) } else { Far::Load(path) }); }
        CoUninitialize();
    });
}

unsafe fn ask(owner: HWND, name: Option<String>) -> Result<PathBuf> {
    unsafe {
        let box_: IFileDialog = if name.is_some() { CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.cast()? } else { CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.cast()? };
        box_.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("JSON"), pszSpec: w!("*.json") }])?;
        box_.SetDefaultExtension(w!("json"))?;
        // 没存过的话从“文档”开始，存过的系统会记得上次在哪
        if let Ok(home) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_Documents, KF_FLAG_DEFAULT, None) { box_.SetDefaultFolder(&home)?; }
        if let Some(n) = name { box_.SetFileName(&HSTRING::from(n))?; }
        box_.SetOptions(box_.GetOptions()? | FOS_FORCEFILESYSTEM)?;
        box_.Show(Some(owner))?;
        let path = box_.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let out = PathBuf::from(path.to_hstring().to_os_string());
        CoTaskMemFree(Some(path.0 as _));
        Ok(out)
    }
}
