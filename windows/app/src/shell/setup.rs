//! 安装和卸载。Mio 只有一个文件：双击下载来的那份，它把自己放进当前用户的程序文件夹；卸载时把自己留在系统里的都收走。
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use mio_core::T;
use mio_core::database::Settings;
use mio_core::language as say;
use mio_core::update::{PAGE, is_newer};
use windows::Win32::Foundation::ERROR_BUSY;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::*;

use super::system::{Ask, ask, cache, folder, home_words, known, languages};
use super::{schedule, secrets, service, toast, update, window, worker};
use crate::model::update::VERSION;

/// 系统设置里点“卸载”时带的参数
pub const REMOVE: &str = "--uninstall";
/// 系统设置的“已安装的应用”照这里列
const ENTRY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Mio");

fn place() -> PathBuf { known(&FOLDERID_UserProgramFiles).join("Mio").join("Mio.exe") }
fn link() -> PathBuf { known(&FOLDERID_Programs).join("Mio.lnk") }
/// 现在跑的是不是装好的那份
fn is_home() -> bool { std::env::current_exe().is_ok_and(|e| e.as_os_str().eq_ignore_ascii_case(place().as_os_str())) }

/// 双击的是下载来的那份，就问一句要不要装。办完了回答真，这份就不往下走了
pub fn greet() -> bool {
    if !home_words().is_empty() || std::env::args().len() > 1 || is_home() { return false; }
    let Ok(mine) = std::env::current_exe().and_then(fs::read) else { return false };
    let there = fs::read(place()).ok();
    if there.as_ref() == Some(&mine) {
        // 上次可能装到一半就断了，补齐。正在更新、卸载的，不去添乱
        if update::alone(0) { let _ = register(&place(), mine.len()); }
        let _ = open(&place());
        return true;
    }
    say::choose(&Settings::default(), &languages());
    let old = there.map(|_| service::words(ENTRY, w!("DisplayVersion")).unwrap_or_default());
    let keep = T!("订阅和设置都留着。");
    let (title, text, go) = match old {
        None => (T!("安装 Mio？").into(), T!("放在你自己的程序文件夹里，不需要管理员密码。以后能自动更新，也能在系统设置里卸载。").into(), T!("安装")),
        Some(o) if o == VERSION => (T!("重新安装 Mio？").into(), keep.into(), T!("重新安装")),
        Some(o) if is_newer(&o, VERSION) => (T!("换回旧版 %@？", VERSION), T!("现在装着的是 %@。新版存的数据，旧版可能打不开。", &o), T!("换回旧版")),
        Some(o) => (T!("更新到 %@？", VERSION), if o.is_empty() { keep.into() } else { format!("{}{keep}", T!("现在装着的是 %@。", &o)) }, T!("更新")),
    };
    if !ask(&Ask { title: &title, text: &text, buttons: &[go, T!("取消")], tick: None }).is_some_and(|a| a.0 == 0) { return true; }
    if let Err(e) = install(&mine) { ask(&Ask { title: T!("没有装成"), text: &e.to_string(), buttons: &[T!("知道了")], tick: None }); }
    true
}

/// 请开着的退出，再等正在更新的办完。更新完会打开新的，也请它退出
fn clear() -> Result<()> {
    window::dismiss(None, 5_000);
    if !update::alone(40_000) { return Err(ERROR_BUSY.to_hresult().into()); }
    window::dismiss(None, 5_000);
    Ok(())
}

/// 打开装好的那份，让它的面板能到最前面来
fn open(exe: &Path) -> Result<()> {
    let new = Command::new(exe).spawn()?;
    let _ = unsafe { AllowSetForegroundWindow(new.id()) };
    Ok(())
}

fn install(mine: &[u8]) -> Result<()> {
    clear()?;
    let (exe, fresh) = (place(), place().with_file_name(update::FRESH));
    if let Some(p) = exe.parent() { fs::create_dir_all(p)?; }
    // 照内容写一份，不照文件复制：复制会把“从网上下载”的记号也带过去，每次打开都要问
    fs::write(&fresh, mine)?;
    if exe.exists() { update::swap(&exe, &fresh)?; } else { fs::rename(&fresh, &exe)?; }
    register(&exe, mine.len())?;
    service::rehome(&exe);
    open(&exe)
}

/// 让“已安装的应用”和开始菜单里有它
fn register(exe: &Path, size: usize) -> Result<()> {
    let path = exe.to_string_lossy();
    for (name, words) in [
        (w!("DisplayName"), "Mio"), (w!("DisplayVersion"), VERSION), (w!("Publisher"), "AiHyo"), (w!("DisplayIcon"), &*path), (w!("InstallLocation"), &*exe.parent().unwrap_or(exe).to_string_lossy()),
        (w!("UninstallString"), &*format!("\"{path}\" {REMOVE}")), (w!("URLInfoAbout"), PAGE.trim_end_matches("/releases/latest")),
    ] { service::write(ENTRY, name, words)?; }
    for (name, n) in [(w!("NoModify"), 1u32), (w!("NoRepair"), 1), (w!("EstimatedSize"), size as u32 / 1024)] {
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, ENTRY, name, REG_DWORD.0, Some((&raw const n).cast()), 4) }.ok()?;
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let done = (|| {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(exe.as_os_str()))?;
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(link().as_os_str()), true)
        })();
        CoUninitialize();
        done
    }
}
/// 自己更新过以后，“已安装的应用”里的版本号跟着改
pub fn follow() {
    if is_home() && service::words(ENTRY, w!("DisplayVersion")).is_some_and(|v| v != VERSION) { let _ = service::write(ENTRY, w!("DisplayVersion"), VERSION); }
}

pub fn remove() {
    say::choose(&Settings::default(), &languages());
    let Some((0, all)) = ask(&Ask { title: T!("卸载 Mio？"), text: T!("以后不再提醒，也不再收新邮件。存着的 Gmail 密码会一起删掉。"), buttons: &[T!("卸载"), T!("取消")], tick: Some(T!("订阅和设置也一起删掉")) }) else { return };
    if let Err(e) = clear() {
        ask(&Ask { title: T!("没有卸载成"), text: &e.to_string(), buttons: &[T!("知道了")], tick: None });
        return;
    }
    toast::erase();
    schedule::erase();
    secrets::erase();
    service::erase();
    worker::erase();
    let _ = fs::remove_file(link());
    let (aside, data) = (cache(), folder());
    for f in ["mail.json", "mail.new", "update.txt"] { let _ = fs::remove_file(aside.join(f)); }
    // 有的公司电脑把两处指到同一个文件夹，或者一个套着另一个
    if all || !fs::canonicalize(&data).is_ok_and(|d| fs::canonicalize(&aside).is_ok_and(|a| d.starts_with(a))) { let _ = fs::remove_dir_all(aside); }
    if all { let _ = fs::remove_dir_all(data); }
    unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, ENTRY); }
    if is_home() { vanish(); }
}

/// 正开着的程序删不掉自己：先挪到临时文件夹，等自己走了，再由系统的命令行删掉
fn vanish() {
    let exe = place();
    for n in [update::OLD, update::FRESH] { let _ = fs::remove_file(exe.with_file_name(n)); }
    // 临时文件夹在别的盘上时挪不过去，就挪到上一层
    let Some(gone) = [Some(std::env::temp_dir()), exe.ancestors().nth(2).map(Path::to_path_buf)].into_iter().flatten().map(|d| d.join(format!("Mio-{}.exe", std::process::id()))).find(|to| fs::rename(&exe, to).is_ok()) else { return };
    // 里面要是有别人放的东西，就留着这个文件夹
    let _ = exe.parent().map(fs::remove_dir);
    // 从系统文件夹里跑，不会错拿别处同名的程序
    let tools = known(&FOLDERID_System);
    let _ = Command::new(tools.join("cmd.exe")).raw_arg(r#"/d /c "for /l %i in (1,1,20) do @(ping -n 2 127.0.0.1 >nul & del /f /q "%MIO_GONE%" & if not exist "%MIO_GONE%" exit)""#).env("MIO_GONE", &gone).creation_flags(CREATE_NO_WINDOW.0).current_dir(&tools).spawn();
}
