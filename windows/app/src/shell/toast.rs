//! 系统通知：交给 Windows 弹。点了以后系统经 COM 叫回来；Mio 没开着，系统会先把它开起来。
use std::path::PathBuf;

use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
use windows::Win32::UI::Notifications::*;
use windows::core::*;

use super::event::{Far, send};
use super::service::write;
use super::system::crowd;
use crate::App;
use crate::model::note::Note;

/// 系统凭它认出是哪个应用的通知
const APP: &HSTRING = h!("AiHyo.Mio");
/// 系统凭它找到该叫谁
const CLASS: GUID = GUID::from_u128(0x6E445766_0061_4480_9BC0_5C48A55794B4);
/// 点了通知，系统起动 Mio 时带的参数
pub const CALLED: &str = "--toast";
/// 扣款的和邮件的分开放，各清各的
const DUE: &HSTRING = h!("due");
const MAIL: &HSTRING = h!("mail");

/// 登记过以后，通知点了什么都会送到这里
#[derive(Default)]
pub struct Toasts {
    door: Option<u32>,
    /// 登记不上。等用户换一次设置再试，不要每件事都试一遍
    refused: bool,
    /// 通知中心里可能还留着几条：扣款的、邮件的
    due: bool,
    mail: bool,
}

impl Toasts {
    pub fn is_ready(&self) -> bool { self.door.is_some() }
    pub fn is_settled(&self) -> bool { self.is_ready() || self.refused }

    /// 选了“系统通知”才登记，用猫的时候什么都不留
    pub fn begin(&mut self) -> Result<()> {
        if self.is_ready() { return Ok(()); }
        #[cfg(feature = "rehearse")]
        if crowd() { self.door = Some(0); return Ok(()); }
        self.refused = true;
        enroll()?;
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            self.door = Some(CoRegisterClassObject(&CLASS, &IClassFactory::from(Factory), CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE).inspect_err(|_| CoUninitialize())?);
        }
        self.refused = false;
        (self.due, self.mail) = (true, true);
        Ok(())
    }
    pub fn end(&mut self) {
        self.refused = false;
        let Some(door) = self.door else { return };
        self.clear();
        self.clear_mail();
        self.door = None;
        if crowd() { return; }
        unsafe {
            let _ = CoRevokeClassObject(door);
            CoUninitialize();
        }
    }
    /// 退出时关上门，通知中心里的留着，以后点了还能把 Mio 叫起来
    pub fn close(&mut self) {
        (self.due, self.mail) = (false, false);
        self.end();
    }

    /// 交给系统。它收下了才返回真
    pub fn show(&mut self, app: &App, note: &Note) -> Result<()> {
        *(if note.is_mail() { &mut self.mail } else { &mut self.due }) = true;
        #[cfg(feature = "rehearse")]
        if crowd() { super::play::told(note.is_mail(), &note.title, app.toast_words(note), app.toast_acts(note)); return Ok(()); }
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml(app, note)))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        toast.SetGroup(if note.is_mail() { MAIL } else { DUE })?;
        // 同一天的几批各留各的，内容一样的才顶掉旧的
        toast.SetTag(&HSTRING::from(note.letters.first().map(|l| l.id.to_string()).or_else(|| note.charges.first().map(|r| format!("{}-{}", note.day.0, r.subscription))).unwrap_or_default()))?;
        ToastNotificationManager::CreateToastNotifierWithId(APP)?.Show(&toast)
    }

    /// 在面板里看过了，通知中心里就不用再留
    pub fn clear(&mut self) { if std::mem::take(&mut self.due) { sweep(DUE); } }
    pub fn clear_mail(&mut self) { if std::mem::take(&mut self.mail) { sweep(MAIL); } }
}

fn sweep(group: &HSTRING) {
    #[cfg(feature = "rehearse")]
    if crowd() { return super::play::sweep(group == MAIL); }
    let _ = ToastNotificationManager::History().and_then(|h| h.RemoveGroupWithId(group, APP));
}

/// 系统让不让弹。头一次还没弹过时它答不上来
pub fn allowed() -> Option<bool> { if crowd() { return Some(true); } ToastNotificationManager::CreateToastNotifierWithId(APP).and_then(|n| n.Setting()).ok().map(|s| s == NotificationSetting::Enabled) }

fn xml(app: &App, note: &Note) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let acts: String = app.toast_acts(note).iter().map(|(words, what)| format!(r#"<action content="{}" arguments="{}" activationType="background"/>"#, safe(words), safe(what))).collect();
    format!(r#"<toast launch="{}"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual><actions>{acts}</actions></toast>"#, safe(&app.toast_words(note)), safe(&note.title), safe(&note.lines.join("\n")))
}

/// 卸载时把登记过的、还留在通知中心里的都删掉
pub fn erase() {
    let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(APP));
    let app = APP.to_string_lossy();
    for path in [format!(r"Software\Classes\AppUserModelId\{app}"), format!(r"Software\Classes\CLSID\{{{CLASS:?}}}"), format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{app}")] {
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(path)); }
    }
}

/// 告诉系统：这个应用叫什么、图标在哪、点了通知该起动谁
fn enroll() -> Result<()> {
    let icon: PathBuf = super::system::cache().join("icon.png");
    let picture = include_bytes!("../../mio.png");
    if std::fs::metadata(&icon).map_or(true, |m| m.len() != picture.len() as u64) {
        let _ = std::fs::create_dir_all(super::system::cache());
        let _ = std::fs::write(&icon, picture);
    }
    let class = format!("{{{CLASS:?}}}");
    let put = |path: String, name, words: &str| write(PCWSTR(HSTRING::from(path).as_ptr()), name, words);
    let app = || format!(r"Software\Classes\AppUserModelId\{}", APP.to_string_lossy());
    put(app(), w!("DisplayName"), "Mio")?;
    put(app(), w!("IconUri"), &icon.to_string_lossy())?;
    put(app(), w!("CustomActivator"), &class)?;
    let exe = std::env::current_exe().unwrap_or_default();
    put(format!(r"Software\Classes\CLSID\{class}\LocalServer32"), PCWSTR::null(), &format!("\"{}\" {CALLED}{}", exe.display(), super::system::home_words()))
}

#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, id: *const GUID, to: *mut *mut core::ffi::c_void) -> Result<()> {
        if outer.is_some() { return Err(CLASS_E_NOAGGREGATION.into()); }
        unsafe { INotificationActivationCallback::from(Clicked).query(id, to).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> { Ok(()) }
}

#[implement(INotificationActivationCallback)]
struct Clicked;
impl INotificationActivationCallback_Impl for Clicked_Impl {
    fn Activate(&self, _: &PCWSTR, words: &PCWSTR, _: *const NOTIFICATION_USER_INPUT_DATA, _: u32) -> Result<()> {
        // 系统是在另一条线程上叫的
        send(Far::Clicked(unsafe { words.to_string() }.unwrap_or_default()));
        Ok(())
    }
}
