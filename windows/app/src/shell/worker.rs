//! 开小进程办重活，办完就走，常驻的 Mio 不会因此变重。装在袋子里的，袋子一丢就都关掉；关在箱子里的，没有网，也读不到用户的文件。
use std::ffi::c_void;
use std::fs::File;
use std::mem::{ManuallyDrop, size_of, size_of_val};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::*;
use windows::core::*;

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
pub(super) use late;
late! { "userenv.dll";
    CreateAppContainerProfile(name: PCWSTR, title: PCWSTR, about: PCWSTR, abilities: *const c_void, count: u32, sid: *mut PSID) -> HRESULT;
    DeleteAppContainerProfile(name: PCWSTR) -> HRESULT;
    DeriveAppContainerSidFromAppContainerName(name: PCWSTR, sid: *mut PSID) -> HRESULT;
}

/// 箱子在系统里登记的名字。什么本事都不给，上网、读文件都没有
const CAGE: PCWSTR = w!("AiHyo.Mio.Pictures");
fn cage() -> Result<PSID> {
    let mut sid = PSID::default();
    unsafe { DeriveAppContainerSidFromAppContainerName(CAGE, &mut sid) }.ok()?;
    Ok(sid)
}

pub fn erase() { let _ = unsafe { DeleteAppContainerProfile(CAGE) }; }

/// 开一个关在箱子里的。头一次要先登记；几趟同时登记会互相打断，所以开不起来才登记，隔一会儿再试
pub fn enclose(mode: &str, input: &impl AsRawHandle, output: &impl AsRawHandle, bag: Option<&Bag>) -> Result<OwnedHandle> {
    let mut tries = 0;
    loop {
        let done = launch(mode, input, output, bag, true);
        if done.is_ok() || tries == 5 { return done; }
        let _ = unsafe { CreateAppContainerProfile(CAGE, w!("Mio"), w!("Mio"), std::ptr::null(), 0, &mut PSID::default()) };
        thread::sleep(Duration::from_millis(20 << tries));
        tries += 1;
    }
}

/// 标准输入、标准输出，不经过缓冲
pub fn end(which: STD_HANDLE) -> ManuallyDrop<File> { ManuallyDrop::new(unsafe { File::from_raw_handle(GetStdHandle(which).unwrap_or_default().0) }) }

/// 小进程装在袋子里：袋子一丢，里面的都关掉
pub struct Bag {
    job: HANDLE,
    pub gone: AtomicBool,
}
unsafe impl Send for Bag {}
unsafe impl Sync for Bag {}
impl Bag {
    /// 最多装几个，每个最多用多少兆内存
    pub fn new(most: u32, room: usize) -> Result<Self> {
        unsafe {
            let me = Self { job: CreateJobObjectW(None, None)?, gone: AtomicBool::new(false) };
            let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
                BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION { LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, ActiveProcessLimit: most, ..Default::default() },
                ProcessMemoryLimit: room << 20,
                ..Default::default()
            };
            SetInformationJobObject(me.job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32)?;
            // 碰不到剪贴板、别的窗口和系统设置
            let screen = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: JOB_OBJECT_UILIMIT(0xff) };
            SetInformationJobObject(me.job, JobObjectBasicUIRestrictions, (&raw const screen).cast(), size_of_val(&screen) as u32)?;
            Ok(me)
        }
    }
    pub fn empty(&self) {
        self.gone.store(true, Ordering::SeqCst);
        let _ = unsafe { TerminateJobObject(self.job, 0) };
    }
    #[cfg(feature = "rehearse")]
    pub fn is_busy(&self) -> bool {
        let mut n = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        unsafe { QueryInformationJobObject(Some(self.job), JobObjectBasicAccountingInformation, (&raw mut n).cast(), size_of_val(&n) as u32, None) }.is_ok() && n.ActiveProcesses > 0
    }
}
impl Drop for Bag { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.job) }; } }

/// 再开一个自己，只给它这两头。不给袋子的，跟着我在同一个袋子里
pub fn launch(mode: &str, input: &impl AsRawHandle, output: &impl AsRawHandle, bag: Option<&Bag>, caged: bool) -> Result<OwnedHandle> {
    let ends = [HANDLE(input.as_raw_handle()), HANDLE(output.as_raw_handle())];
    unsafe {
        for h in ends { SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?; }
        let cage = SECURITY_CAPABILITIES { AppContainerSid: if caged { cage()? } else { Default::default() }, ..Default::default() };
        // 不许它再开别的程序
        let alone = 1u32;
        let mut wants: Vec<(u32, *const c_void, usize)> = vec![(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, ends.as_ptr().cast(), size_of_val(&ends))];
        if let Some(b) = bag { wants.push((PROC_THREAD_ATTRIBUTE_JOB_LIST, (&raw const b.job).cast(), size_of::<HANDLE>())); }
        if caged { wants.extend([(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, (&raw const cage).cast(), size_of_val(&cage)), (PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, (&raw const alone).cast(), 4)]); }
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
        let around = caged.then_some(few.as_ptr().cast());
        let made = CreateProcessW(&exe, Some(PWSTR(line.as_mut_ptr())), None, None, true, EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT, around, &HSTRING::from_wide(&home[..n]), &raw const with.StartupInfo, &mut new);
        DeleteProcThreadAttributeList(list);
        made?;
        let _ = CloseHandle(new.hThread);
        Ok(OwnedHandle::from_raw_handle(new.hProcess.0))
    }
}

/// 等它走完，看它是怎么走的
pub fn result(worker: &OwnedHandle) -> u32 {
    let (h, mut code) = (HANDLE(worker.as_raw_handle()), 0);
    unsafe {
        WaitForSingleObject(h, 5000);
        let _ = GetExitCodeProcess(h, &mut code);
    }
    code
}

/// 是来当小进程的，就办它的事。办完、办不成都不回来
pub fn serve(work: fn() -> std::io::Result<()>, seconds: u64) -> ! {
    // 平时由 Mio 来关。万一它没了、这边又卡住了，到点也得走
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(seconds));
        std::process::exit(0);
    });
    // 说不出口，标准输出是交东西用的
    std::process::exit(work().err().and_then(|e| e.raw_os_error()).unwrap_or(0))
}
