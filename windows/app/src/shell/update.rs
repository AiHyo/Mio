//! 查新版、装新版。另开一个小进程去办，办完就走；它一行一行地说，Mio 听着：
//!   check    found 版本号 | none | fail 几号
//!   install  progress 0～1 | installing | swapped | none | fail 几号。说完 installing，等 Mio 点了头才动手换
//! 换好以后等 Mio 退出，再打开新的那份；新的开不起来，就把旧的换回来。
use std::fs::{self, File};
use std::io::{BufRead, BufReader, PipeWriter, Read, Write, pipe};
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use mio_core::mail::picture::site;
use mio_core::update::{FEED, MOST, Release, bytes, is_newer};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::Threading::*;
use windows::core::*;

use super::event::{Far, send};
use super::system::home_words;
use super::web::{self, Line, Miss, Want};
use super::window;
use super::worker::{end, late, launch};
use crate::model::update::VERSION;

pub const UPDATE: &str = "--update";
/// 换下来的旧的那份。它自己删不掉自己，下次打开时再收拾
pub const OLD: &str = "Mio.old.exe";
/// 刚下载来、还没换上去的
pub const FRESH: &str = "Mio.new.exe";
/// 验签名用的公钥。私钥只在做安装包的那台电脑上，见 scripts/release.sh
const KEY: &str = "b654fc48fb9ed6f480bb8a7fc2e86ab33d56fb1ea990d6eb14277c952a6ceadafce0b368baef57c49d071c5c4b3b9f64eef70c3b5099adc9663c4436ced096f3";

late! { "bcrypt.dll";
    BCryptHash(way: BCRYPT_ALG_HANDLE, secret: *const u8, secrets: u32, data: *const u8, size: u32, into: *mut u8, room: u32) -> NTSTATUS;
    BCryptImportKeyPair(way: BCRYPT_ALG_HANDLE, with: BCRYPT_KEY_HANDLE, kind: PCWSTR, key: *mut BCRYPT_KEY_HANDLE, data: *const u8, size: u32, flags: u32) -> NTSTATUS;
    BCryptVerifySignature(key: BCRYPT_KEY_HANDLE, padding: *const std::ffi::c_void, hash: *const u8, size: u32, sign: *const u8, signs: u32, flags: BCRYPT_FLAGS) -> NTSTATUS;
}

// ---- Mio 这边 ----

/// 去办的那个，和对它点头用的
pub type Worker = (OwnedHandle, PipeWriter);

/// 开一个去办，它说的话送回主线程
pub fn start(install: bool) -> Result<Worker> {
    let ((theirs, mine), (from, out)) = (pipe()?, pipe()?);
    let worker = launch(&if install { format!("{UPDATE} install {}", std::process::id()) } else { format!("{UPDATE} check") }, &theirs, &out, None, false)?;
    drop((theirs, out));
    thread::spawn(move || {
        for l in BufReader::new(from).lines().map_while(std::io::Result::ok) { send(Far::Update(l)); }
        send(Far::Update(String::new()));
    });
    Ok((worker, mine))
}
/// 让它停下。没点过头的，还没动手，停在哪都不会坏
pub fn halt((worker, _): &Worker) { let _ = unsafe { TerminateProcess(HANDLE(worker.as_raw_handle()), 0) }; }

/// 装、换、卸，一次只办一样。等这么多毫秒还轮不到，回答假
pub fn alone(patience: u32) -> bool { unsafe { CreateMutexW(None, false, w!("Mio.Changing")).is_ok_and(|m| WaitForSingleObject(m, patience) != WAIT_TIMEOUT) } }

/// 收拾上次换下来的、下载到一半的。刚换好时旧的还没走干净，删不掉就回答假
pub fn tidy() -> bool {
    let Ok(here) = std::env::current_exe() else { return true };
    [OLD, FRESH].iter().fold(true, |all, n| {
        let f = here.with_file_name(n);
        (!f.exists() || fs::remove_file(f).is_ok()) && all
    })
}

// ---- 小进程这边 ----

type Word = &'static str;
const NONE: Word = "none";
const LOST: Word = "fail 2001";
const STUCK: Word = "fail 1005";
const BAD: Word = "fail 4005";

/// 已经在换了，Mio 走了也要接着办完，所以说不出去不算错
fn say(line: &str) -> bool { writeln!(end(STD_OUTPUT_HANDLE), "{line}").is_ok() }

pub fn run() -> std::io::Result<()> {
    let mut args = std::env::args().skip(2);
    let (install, owner) = (args.next().as_deref() == Some("install"), args.next().and_then(|n| n.parse().ok()));
    #[cfg(feature = "rehearse")]
    if let Some(lines) = super::play::update(install) { return lines; }
    let done = if install { renew(owner).err().map(str::to_owned) } else { Some(look().map_or_else(str::to_owned, |(_, new)| format!("found {}", new.version))) };
    if let Some(w) = done { say(&w); }
    Ok(())
}

/// 只去 GitHub。安装包放在它的另一个网站上，由它自己转过去
fn known(url: &mio_core::mail::web::Url) -> bool { url.host() == "github.com" || url.host().ends_with(".githubusercontent.com") }

fn look() -> std::result::Result<(Line, Release), Word> {
    let net = web::open().ok_or(LOST)?;
    let mut data = vec![];
    let want = Want { accept: "*/*", allow: &known, until: Instant::now() + Duration::from_secs(40) };
    match web::fetch(&net, &site(FEED).ok_or(BAD)?, &want, &mut |_, piece| {
        data.extend_from_slice(piece);
        data.len() < 1 << 16
    }) {
        Ok(()) => {}
        // 最新那次发布里没有 Windows 版的
        Err(Miss::Said(404)) => return Err(NONE),
        Err(_) => return Err(LOST),
    }
    let new = Release::read(&data, signed).ok_or(BAD)?;
    if is_newer(&new.version, VERSION) { Ok((net, new)) } else { Err(NONE) }
}

fn renew(owner: Option<u32>) -> std::result::Result<(), Word> {
    // 先拿住这个进程，它走了以后，号码会给别人用
    let boss = owner.and_then(|id| unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }.ok());
    // 正在装别的，或者 Mio 已经走了，就不换了：现在放在那儿的不一定还是这一版
    if !alone(0) || boss.is_none_or(|b| unsafe { WaitForSingleObject(b, 0) } != WAIT_TIMEOUT) { return Err(BAD); }
    let (net, new) = look()?;
    let here = std::env::current_exe().map_err(|_| BAD)?;
    let (fresh, old) = (here.with_file_name(FRESH), here.with_file_name(OLD));
    // 放不进去的话，不用先下载
    let mut file = File::create(&fresh).map_err(|_| STUCK)?;
    let done = download(&net, &new).and_then(|data| {
        file.write_all(&data).and_then(|()| file.sync_all()).map_err(|_| STUCK)?;
        drop(file);
        if !say("installing") || end(STD_INPUT_HANDLE).read(&mut [0]).unwrap_or(0) == 0 { return Err(BAD); }
        swap(&here, &fresh).map_err(|_| BAD)
    });
    if let Err(w) = done {
        let _ = fs::remove_file(&fresh);
        return Err(w);
    }
    say("swapped");
    // 它卡住了走不掉。新的已经放好，下次打开就是
    if boss.is_some_and(|b| unsafe { WaitForSingleObject(b, 60_000) } == WAIT_TIMEOUT) { return Ok(()); }
    if !stands(&here) {
        let _ = patient(200, || fs::remove_file(&here).or_else(|_| fs::rename(&here, &fresh)));
        let _ = patient(200, || fs::rename(&old, &here));
        let _ = wake(&here);
    }
    Ok(())
}

fn download(net: &Line, new: &Release) -> std::result::Result<Vec<u8>, Word> {
    let (mut data, mut told) = (Vec::with_capacity(new.size.min(MOST)), 0);
    if !say("progress 0") { return Err(LOST); }
    let want = Want { accept: "*/*", allow: &known, until: Instant::now() + Duration::from_secs(1500) };
    web::fetch(net, &site(&new.url).ok_or(BAD)?, &want, &mut |_, piece| {
        data.extend_from_slice(piece);
        let part = data.len() * 100 / new.size.max(1);
        // Mio 没了，就不用下载了
        let heard = part == told || say(&format!("progress {}", part.min(100) as f64 / 100.0));
        told = part;
        heard && data.len() <= new.size
    })
    .map_err(|_| LOST)?;
    if data.len() == new.size && hash(&data) == Some(new.print) { Ok(data) } else { Err(BAD) }
}

/// 开着的程序可以改名，不能覆盖。新文件刚写好时，杀毒软件可能正拿着看，等一等
pub fn swap(here: &Path, fresh: &Path) -> std::io::Result<()> {
    let old = here.with_file_name(OLD);
    let _ = fs::remove_file(&old);
    patient(20, || fs::rename(here, &old))?;
    patient(20, || fs::rename(fresh, here)).inspect_err(|_| { let _ = patient(200, || fs::rename(&old, here)); })
}
fn patient(times: usize, act: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..times {
        if act().is_ok() { return Ok(()); }
        thread::sleep(Duration::from_millis(150));
    }
    act()
}

fn wake(exe: &Path) -> std::io::Result<Child> { Command::new(exe).raw_arg(home_words()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() }

/// 打开新的，看它三秒：被系统拦下的、一开就倒的、半天没准备好的，都不算
fn stands(exe: &Path) -> bool {
    let Ok(mut new) = wake(exe) else { return false };
    let start = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(100));
        let gone = matches!(new.try_wait(), Ok(Some(_)));
        if !gone && start.elapsed() < Duration::from_secs(3) { continue; }
        // 人自己先点开了这一份，刚打开的会让给它，自己走掉。别处的旧版开着不算
        if window::home().is_some_and(|id| id == new.id() || runs(id, exe)) { return true; }
        if gone || start.elapsed() > Duration::from_secs(30) {
            let _ = new.kill();
            return false;
        }
    }
}

/// 这个进程跑的是不是这个文件
fn runs(id: u32, exe: &Path) -> bool {
    let (mut path, mut n) = ([0; 1024], 1024);
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return false };
        let told = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        told.is_ok() && fs::canonicalize(String::from_utf16_lossy(&path[..n as usize])).is_ok_and(|p| fs::canonicalize(exe).is_ok_and(|e| p == e))
    }
}

fn hash(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) }.is_ok().then_some(out)
}
fn signed(words: &[u8], sign: &[u8; 64]) -> bool {
    #[cfg(feature = "rehearse")]
    let own = std::env::var("MIO_KEY").ok();
    #[cfg(not(feature = "rehearse"))]
    let own: Option<String> = None;
    let (Some(key), Some(print)) = (bytes::<64>(own.as_deref().unwrap_or(KEY)), hash(words)) else { return false };
    let blob = [&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()[..], &32u32.to_le_bytes(), &key].concat();
    let mut h = BCRYPT_KEY_HANDLE::default();
    unsafe {
        BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_KEY_HANDLE::default(), BCRYPT_ECCPUBLIC_BLOB, &mut h, blob.as_ptr(), blob.len() as u32, 0).is_ok()
            && BCryptVerifySignature(h, std::ptr::null(), print.as_ptr(), 32, sign.as_ptr(), 64, BCRYPT_FLAGS(0)).is_ok()
    }
}
