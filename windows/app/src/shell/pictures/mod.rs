//! 取信里的图。分给两个小进程，看完那封信就走，常驻的 Mio 不会因此变重：
//! 一个上网去取，取来的不拆；另一个拆开、缩好，但关在箱子里，没有网，也读不到用户的文件。图是别人寄来的，拆它最容易出事。
mod draw;
mod fetch;

use std::ffi::c_void;
use std::fs::File;
use std::io::{PipeReader, PipeWriter, Read, pipe};
use std::mem::{ManuallyDrop, size_of, size_of_val};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use mio_core::mail::picture::{Answer, Order, Parcel, What};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::*;
use windows::core::*;

use super::event::{Far, send};

/// 用到才载入：写成平常的样子，常驻的 Mio 一开起来就得背上它们
macro_rules! late {
    ($dll:literal; $($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {
        #[allow(non_snake_case)]
        struct Table { $($name: unsafe extern "system" fn($($ty),*) -> $ret),* }
        static TABLE: std::sync::LazyLock<Table> = std::sync::LazyLock::new(|| unsafe {
            use windows::Win32::System::LibraryLoader::*;
            let dll = LoadLibraryExW(w!($dll), None, LOAD_LIBRARY_SEARCH_SYSTEM32).unwrap();
            Table { $($name: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn($($ty),*) -> $ret>(GetProcAddress(dll, PCSTR(concat!(stringify!($name), "\0").as_ptr())).unwrap())),* }
        });
        $(#[allow(non_snake_case)] unsafe fn $name($($arg: $ty),*) -> $ret { unsafe { (TABLE.$name)($($arg),*) } })*
    };
}
use late;
late! { "userenv.dll";
    CreateAppContainerProfile(name: PCWSTR, title: PCWSTR, about: PCWSTR, abilities: *const c_void, count: u32, sid: *mut PSID) -> HRESULT;
    DeriveAppContainerSidFromAppContainerName(name: PCWSTR, sid: *mut PSID) -> HRESULT;
}

/// 箱子在系统里登记的名字。什么本事都不给，上网、读文件都没有
const CAGE: PCWSTR = w!("AiHyo.Mio.Pictures");
fn cage() -> Result<PSID> {
    let mut sid = PSID::default();
    unsafe { DeriveAppContainerSidFromAppContainerName(CAGE, &mut sid) }.ok()?;
    Ok(sid)
}

/// 开那个关在箱子里的。头一次要先登记；几趟同时登记会互相打断，所以开不起来才登记，隔一会儿再试
fn enclose(input: &impl AsRawHandle, output: &impl AsRawHandle) -> Result<OwnedHandle> {
    let mut tries = 0;
    loop {
        let done = launch(DRAW, input, output, None);
        if done.is_ok() || tries == 5 { return done; }
        let _ = unsafe { CreateAppContainerProfile(CAGE, w!("Mio"), w!("Mio"), std::ptr::null(), 0, &mut PSID::default()) };
        thread::sleep(Duration::from_millis(20 << tries));
        tries += 1;
    }
}

const FETCH: &str = "--fetch";
const DRAW: &str = "--draw";

/// 是来当小进程的，就办它的事
pub fn run() -> bool {
    let work = match std::env::args().nth(1).as_deref() {
        Some(FETCH) => fetch::run,
        Some(DRAW) => draw::run,
        _ => return false,
    };
    // 平时由 Mio 来关。万一它没了、这边又卡住了，到点也得走
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(120));
        std::process::exit(0);
    });
    // 说不出口，标准输出是交图用的
    std::process::exit(work().err().and_then(|e| e.raw_os_error()).unwrap_or(0))
}

/// 标准输入、标准输出，不经过缓冲
fn end(which: STD_HANDLE) -> ManuallyDrop<File> { ManuallyDrop::new(unsafe { File::from_raw_handle(GetStdHandle(which).unwrap_or_default().0) }) }

/// 两个小进程装在一个袋子里：袋子一丢，里面的都关掉
struct Bag {
    job: HANDLE,
    gone: AtomicBool,
}
unsafe impl Send for Bag {}
unsafe impl Sync for Bag {}
impl Bag {
    fn new() -> Result<Self> {
        unsafe {
            let me = Self { job: CreateJobObjectW(None, None)?, gone: AtomicBool::new(false) };
            let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
                BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION { LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, ActiveProcessLimit: 2, ..Default::default() },
                ProcessMemoryLimit: 640 << 20,
                ..Default::default()
            };
            SetInformationJobObject(me.job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32)?;
            // 碰不到剪贴板、别的窗口和系统设置
            let screen = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: JOB_OBJECT_UILIMIT(0xff) };
            SetInformationJobObject(me.job, JobObjectBasicUIRestrictions, (&raw const screen).cast(), size_of_val(&screen) as u32)?;
            Ok(me)
        }
    }
    fn empty(&self) {
        self.gone.store(true, Ordering::SeqCst);
        let _ = unsafe { TerminateJobObject(self.job, 0) };
    }
    #[cfg(feature = "rehearse")]
    fn is_busy(&self) -> bool {
        let mut n = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        unsafe { QueryInformationJobObject(Some(self.job), JobObjectBasicAccountingInformation, (&raw mut n).cast(), size_of_val(&n) as u32, None) }.is_ok() && n.ActiveProcesses > 0
    }
}
impl Drop for Bag { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.job) }; } }

/// 一趟取图。丢掉它，小进程马上就没了
pub struct Courier {
    pub id: usize,
    bag: Option<Arc<Bag>>,
    say: Option<Sender<Parcel>>,
    #[cfg(feature = "rehearse")]
    pid: Arc<std::sync::atomic::AtomicU32>,
}

impl Courier {
    pub fn hire(id: usize) -> Self {
        let (say, orders) = channel();
        let bag = Bag::new().ok().map(Arc::new);
        #[cfg(feature = "rehearse")]
        let pid = Arc::<std::sync::atomic::AtomicU32>::default();
        let me = Self { id, bag: bag.clone(), say: Some(say), #[cfg(feature = "rehearse")] pid: pid.clone() };
        thread::spawn(move || {
            let done = bag.ok_or_else(Error::empty).and_then(|bag| {
                let (theirs, mine) = pipe()?;
                let (answers, out) = pipe()?;
                let worker = launch(FETCH, &theirs, &out, Some(&bag))?;
                #[cfg(feature = "rehearse")]
                pid.store(unsafe { GetProcessId(HANDLE(worker.as_raw_handle())) }, Ordering::Relaxed);
                drop((theirs, out));
                // 刚开起来就说不要了
                if bag.gone.load(Ordering::SeqCst) { bag.empty(); }
                thread::spawn(move || pass(orders, mine));
                listen(id, answers);
                // 1 是演练时从外面关掉的
                match result(&worker) { 0 | 1 => {} code => super::log(&Error::from_hresult(HRESULT(code as i32))) }
                Ok(())
            });
            if let Err(e) = done { super::log(&e); }
            send(Far::Fetched(id));
        });
        me
    }

    /// 信里自己带着的，内容一起给；网上的让它去取
    pub fn ask(&self, order: Order, data: Option<Vec<u8>>) {
        let what = if data.is_some() { What::Whole } else { What::Ask };
        if let Some(s) = &self.say { let _ = s.send(Parcel { what, order, data: data.unwrap_or_default() }); }
    }
    pub fn done(&mut self) { self.say = None; }

    #[cfg(feature = "rehearse")]
    pub fn pid(&self) -> Option<u32> { self.bag.as_ref().filter(|b| b.is_busy()).map(|_| self.pid.load(Ordering::Relaxed)) }
}
impl Drop for Courier { fn drop(&mut self) { if let Some(b) = &self.bag { b.empty(); } } }

fn pass(orders: Receiver<Parcel>, mut to: PipeWriter) { for p in orders { if p.write(&mut to).is_err() { return; } } }

fn listen(id: usize, mut from: PipeReader) {
    let mut head = [0; Answer::SIZE];
    while from.read_exact(&mut head).is_ok() {
        let Some(a) = Answer::read(&head) else { return };
        let mut pixels = vec![0; a.across as usize * a.down as usize * 4];
        if from.read_exact(&mut pixels).is_err() { return; }
        send(Far::Picture(id, a, pixels));
    }
}

/// 再开一个自己，只给它这两头。有袋子的装进袋子；没有的跟着我在同一个袋子里，关进箱子
fn launch(mode: &str, input: &impl AsRawHandle, output: &impl AsRawHandle, bag: Option<&Bag>) -> Result<OwnedHandle> {
    let ends = [HANDLE(input.as_raw_handle()), HANDLE(output.as_raw_handle())];
    unsafe {
        for h in ends { SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?; }
        let cage = SECURITY_CAPABILITIES { AppContainerSid: if bag.is_none() { cage()? } else { Default::default() }, ..Default::default() };
        // 不许它再开别的程序
        let alone = 1u32;
        let mut wants: Vec<(u32, *const c_void, usize)> = vec![(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, ends.as_ptr().cast(), size_of_val(&ends))];
        match bag {
            Some(b) => wants.push((PROC_THREAD_ATTRIBUTE_JOB_LIST, (&raw const b.job).cast(), size_of::<HANDLE>())),
            None => wants.extend([(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, (&raw const cage).cast(), size_of_val(&cage)), (PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, (&raw const alone).cast(), 4)]),
        }
        let mut size = 0;
        let _ = InitializeProcThreadAttributeList(None, wants.len() as u32, None, &mut size);
        let mut room = vec![0u64; size.div_ceil(8)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), wants.len() as u32, None, &mut size)?;
        for (kind, at, n) in wants { UpdateProcThreadAttribute(list, 0, kind as usize, Some(at), n, None, None)?; }

        let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
        let mut line: Vec<u16> = format!("Mio {mode}\0").encode_utf16().collect();
        let mut home = [0; 260];
        let n = GetSystemDirectoryW(Some(&mut home)) as usize;
        let with = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW { cb: size_of::<STARTUPINFOEXW>() as u32, dwFlags: STARTF_USESTDHANDLES | STARTF_FORCEOFFFEEDBACK, hStdInput: ends[0], hStdOutput: ends[1], ..Default::default() },
            lpAttributeList: list,
        };
        let mut new = PROCESS_INFORMATION::default();
        // 别的环境变量箱子里的那个用不着。这两样少了开不起来
        let few: Vec<u16> = ["LOCALAPPDATA", "SystemRoot"].iter().map(|k| format!("{k}={}\0", std::env::var(k).unwrap_or_default())).chain(["\0".into()]).collect::<String>().encode_utf16().collect();
        let around = bag.is_none().then_some(few.as_ptr().cast());
        let made = CreateProcessW(&exe, Some(PWSTR(line.as_mut_ptr())), None, None, true, EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT, around, &HSTRING::from_wide(&home[..n]), &raw const with.StartupInfo, &mut new);
        DeleteProcThreadAttributeList(list);
        made?;
        let _ = CloseHandle(new.hThread);
        Ok(OwnedHandle::from_raw_handle(new.hProcess.0))
    }
}

/// 等它走完，看它是怎么走的
fn result(worker: &OwnedHandle) -> u32 {
    let (h, mut code) = (HANDLE(worker.as_raw_handle()), 0);
    unsafe {
        WaitForSingleObject(h, 5000);
        let _ = GetExitCodeProcess(h, &mut code);
    }
    code
}
