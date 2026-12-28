//! 系统的“任务计划”：Mio 没开着时，到点由它叫起来送一张卡片。每个用户一条，时间总是下一次提醒。
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use mio_core::T;
use mio_core::day::{Day, GMT, Moment, Zone};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::*;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;
use windows::core::*;

/// 任务计划起动 Mio 时带的参数
pub const REMIND: &str = "--remind";
/// 过了这么多天还没机会起动，就不要了
const STALE: i64 = 400 * 86_400;

#[derive(Default)]
pub struct Schedule {
    /// 上次交代的话。外面空着是这次开起来还没交代过，里面空着是不用叫
    told: Option<Option<String>>,
    /// 交代到第几回，系统收下的是第几回。对不上就是没办成，下次有机会再说一遍
    count: u32,
    heard: Arc<AtomicU32>,
    /// 旁边那条线程办完就会断开
    busy: Option<Receiver<()>>,
}

impl Schedule {
    /// 换成这个时间。wait 是等它办完，要退出时用
    pub fn set(&mut self, at: Option<Moment>, zone: &dyn Zone, wait: bool) {
        #[cfg(feature = "rehearse")]
        if std::env::var_os("MIO_SPARE").is_none() && super::system::argument("--home").is_none() { return; }
        let words = at.map(|m| xml(m, zone));
        let idle = self.busy.as_ref().is_none_or(|b| b.try_recv() == Err(TryRecvError::Disconnected));
        if self.told.as_ref() != Some(&words) || idle && self.heard.load(Ordering::Relaxed) != self.count {
            self.told = Some(words.clone());
            self.count += 1;
            let (done, busy) = channel::<()>();
            let (before, count, heard) = (self.busy.replace(busy), self.count, self.heard.clone());
            // 连系统的服务要几十毫秒，放到旁边去做；前一次没办完的先等它
            let _ = std::thread::Builder::new().stack_size(1 << 18).spawn(move || {
                let _done = done;
                if let Some(b) = before { let _ = b.recv(); }
                match tell(words) { Ok(()) => heard.store(count, Ordering::Relaxed), Err(e) => super::log(&e) }
            });
        }
        // 系统的服务卡住时不能跟着卡住，关机还在等
        if wait && let Some(b) = self.busy.take() { let _ = b.recv_timeout(Duration::from_secs(4)); }
    }
}

/// 所有用户的任务放在一起，名字里带上是谁的
fn name() -> BSTR { format!("Mio ({})", std::env::var("USERNAME").unwrap_or_default()).into() }

/// 卸载时把留在系统里的那条删掉
pub fn erase() { let _ = tell(None); }

fn tell(words: Option<String>) -> Result<()> {
    unsafe {
        let ready = CoInitializeEx(None, COINIT_MULTITHREADED);
        if ready.is_err() && ready != RPC_E_CHANGED_MODE { return ready.ok(); }
        let done = (|| {
            let none = VARIANT::default();
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            service.Connect(&none, &none, &none, &none)?;
            let root = service.GetFolder(&BSTR::from("\\"))?;
            match words {
                Some(w) => root.RegisterTask(&name(), &w.into(), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none).map(|_| ()),
                // 本来就没有，不算出错
                None => root.DeleteTask(&name(), 0).or_else(|e| if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() { Ok(()) } else { Err(e) }),
            }
        })();
        if ready.is_ok() { CoUninitialize(); }
        done
    }
}

fn xml(at: Moment, zone: &dyn Zone) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    // 写当地的钟点，不带时区：人换了时区，还是在当地那个钟点叫
    let when = |m: Moment| {
        let m = m + zone.offset(m);
        let s = m.rem_euclid(86_400);
        format!("{}T{:02}:{:02}:{:02}", Day::of(m, &GMT).iso(), s / 3600, s / 60 % 60, s % 60)
    };
    let exe = std::env::current_exe().unwrap_or_default();
    // 错过的开机后补上；用电池时也照样；开着就一直等到卡片收完
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><RegistrationInfo><Author>Mio</Author><Description>{}</Description></RegistrationInfo><Triggers><TimeTrigger><StartBoundary>{}</StartBoundary><EndBoundary>{}</EndBoundary></TimeTrigger></Triggers><Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><StartWhenAvailable>true</StartWhenAvailable><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><DeleteExpiredTaskAfter>PT0S</DeleteExpiredTaskAfter><Priority>5</Priority></Settings><Actions Context="Author"><Exec><Command>{}</Command><Arguments>{REMIND}{}</Arguments></Exec></Actions></Task>"#,
        safe(T!("Mio 没开着时，到点提醒扣款")), when(at), when(at + STALE), safe(&exe.to_string_lossy()), safe(&super::system::home_words())
    )
}
