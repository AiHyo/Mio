//! 上网取图的小进程。不带也不收 Cookie，不存硬盘，不说自己是谁；取来的不拆，原样交给关在箱子里的那个。
use std::ffi::c_void;
use std::io::pipe;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use mio_core::mail::picture::{Parcel, What, follow, site};
use mio_core::mail::web::Url;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::Console::*;
use windows::core::*;

use super::super::worker::{self, late};

/// 一张最多这么多字节，一封信加起来最多这么多
const HEAVIEST: usize = 12_000_000;
const MOST: usize = 60_000_000;
/// 开头这么多里还没写着多大的，就不猜了
const HEAD: usize = 300_000;

type Net = *mut c_void;
late! { "winhttp.dll";
    WinHttpOpen(agent: PCWSTR, access: u32, proxy: PCWSTR, bypass: PCWSTR, flags: u32) -> Net;
    WinHttpSetTimeouts(net: Net, resolve: i32, connect: i32, send: i32, receive: i32) -> BOOL;
    WinHttpSetOption(net: Net, option: u32, value: *const c_void, size: u32) -> BOOL;
    WinHttpConnect(session: Net, host: PCWSTR, port: u16, reserved: u32) -> Net;
    WinHttpOpenRequest(connect: Net, verb: PCWSTR, path: PCWSTR, version: PCWSTR, referrer: PCWSTR, accept: *const PCWSTR, flags: u32) -> Net;
    WinHttpSendRequest(request: Net, headers: PCWSTR, length: u32, extra: *const c_void, size: u32, total: u32, context: usize) -> BOOL;
    WinHttpReceiveResponse(request: Net, reserved: *mut c_void) -> BOOL;
    WinHttpQueryHeaders(request: Net, what: u32, name: PCWSTR, into: *mut c_void, size: *mut u32, index: *mut u32) -> BOOL;
    WinHttpQueryDataAvailable(request: Net, size: *mut u32) -> BOOL;
    WinHttpReadData(request: Net, into: *mut c_void, size: u32, got: *mut u32) -> BOOL;
    WinHttpCloseHandle(net: Net) -> BOOL;
}

struct Line(Net);
unsafe impl Sync for Line {}
impl Line { fn new(n: Net) -> Option<Self> { (!n.is_null()).then_some(Self(n)) } }
impl Drop for Line { fn drop(&mut self) { let _ = unsafe { WinHttpCloseHandle(self.0) }; } }

/// 演练时去本机的假网站取，网址里写着本来要去哪
fn stage(url: &Url) -> (String, u16, String, bool) {
    #[cfg(feature = "rehearse")]
    if let Some((host, port)) = std::env::var("MIO_PICS").ok().as_deref().and_then(|s| s.split_once(':')).and_then(|(h, p)| Some((h.to_string(), p.parse().ok()?))) { return (host, port, format!("/{}", &url.as_str()[8..]), false); }
    let query = url.query().map_or(String::new(), |q| format!("?{q}"));
    (url.host().into(), 443, format!("{}{}{query}", if url.path().is_empty() { "/" } else { "" }, url.path()), true)
}

pub fn run() -> std::io::Result<()> {
    let (theirs, mine) = pipe()?;
    let worker = worker::enclose(super::DRAW, &theirs, &*worker::end(STD_OUTPUT_HANDLE), None)?;
    drop(theirs);
    // 拆图的走了，Mio 才听得出来
    drop(std::mem::ManuallyDrop::into_inner(worker::end(STD_OUTPUT_HANDLE)));
    let desk = Mutex::new(mine);
    let hand = |p: Parcel| if p.write(&mut *desk.lock().unwrap()).is_err() { std::process::exit(worker::result(&worker) as i32) };
    let session = open();
    let eaten = AtomicUsize::new(0);
    let (ask, asked) = channel();
    let asked = Mutex::new(asked);
    thread::scope(|s| {
        // 上面的先取
        for _ in 0..8 {
            s.spawn(|| loop {
                let Ok(order) = asked.lock().unwrap().recv() else { return };
                let order: mio_core::mail::picture::Order = order;
                let data = session.as_ref().and_then(|s| fetch(s, &site(&order.from)?, &eaten, &|head| hand(Parcel { what: What::Head, order: order.clone(), data: head.into() })));
                hand(Parcel { what: if data.is_some() { What::Whole } else { What::Lost }, order, data: data.unwrap_or_default() });
            });
        }
        let mut from = worker::end(STD_INPUT_HANDLE);
        while let Ok(p) = Parcel::read(&mut *from) { if p.what == What::Ask && !(cfg!(feature = "rehearse") && p.order.from.contains(' ')) { let _ = ask.send(p.order); } else { hand(p); } }
        drop(ask);
    });
    drop(desk);
    std::process::exit(worker::result(&worker) as i32)
}

fn open() -> Option<Line> {
    unsafe {
        let s = Line::new(WinHttpOpen(w!("Mozilla/5.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY.0, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 20_000, 20_000, 20_000, 20_000);
        let new = WINHTTP_PROTOCOL_FLAG_HTTP2;
        let _ = WinHttpSetOption(s.0, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, (&raw const new).cast(), 4);
        Some(s)
    }
}

fn fetch(session: &Line, from: &Url, eaten: &AtomicUsize, early: &dyn Fn(&[u8])) -> Option<Vec<u8>> {
    let until = Instant::now() + Duration::from_secs(60);
    let mut url = from.clone();
    for _ in 0..10 {
        let (host, port, path, secure) = stage(&url);
        let (host, path) = (HSTRING::from(host), HSTRING::from(path));
        unsafe {
            let there = Line::new(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), port, 0))?;
            let flags = WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY | if secure { WINHTTP_FLAG_SECURE } else { Default::default() };
            let ask = Line::new(WinHttpOpenRequest(there.0, w!("GET"), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags.0))?;
            // 转去哪儿自己看过再去；对方要登录、要证书，都不理
            let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
            WinHttpSetOption(ask.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const off).cast(), 4).ok().ok()?;
            if secure { let _ = WinHttpSetOption(ask.0, WINHTTP_OPTION_CLIENT_CERT_CONTEXT, std::ptr::null(), 0); }
            let about = HSTRING::from("Accept: image/webp,image/png,image/jpeg,image/gif,*/*;q=0.5\r\nAccept-Language: *");
            WinHttpSendRequest(ask.0, PCWSTR(about.as_ptr()), about.len() as u32, std::ptr::null(), 0, 0, 0).ok().ok()?;
            WinHttpReceiveResponse(ask.0, std::ptr::null_mut()).ok().ok()?;
            match number(&ask, WINHTTP_QUERY_STATUS_CODE)? {
                200 => return read(&ask, until, eaten, early),
                301 | 302 | 303 | 307 | 308 => url = follow(&url, &words(&ask, WINHTTP_QUERY_LOCATION)?)?,
                _ => return None,
            }
        }
    }
    None
}

fn number(ask: &Line, what: u32) -> Option<u32> {
    let (mut n, mut size) = (0u32, 4);
    unsafe { WinHttpQueryHeaders(ask.0, what | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), (&raw mut n).cast(), &mut size, std::ptr::null_mut()) }.as_bool().then_some(n)
}
fn words(ask: &Line, what: u32) -> Option<String> {
    let mut b = [0u16; 8192];
    let mut size = size_of_val(&b) as u32;
    unsafe { WinHttpQueryHeaders(ask.0, what, PCWSTR::null(), b.as_mut_ptr().cast(), &mut size, std::ptr::null_mut()) }.as_bool().then(|| String::from_utf16_lossy(&b[..size as usize / 2]))
}

fn read(ask: &Line, until: Instant, eaten: &AtomicUsize, early: &dyn Fn(&[u8])) -> Option<Vec<u8>> {
    let whole = number(ask, WINHTTP_QUERY_CONTENT_LENGTH);
    if whole.is_some_and(|n| n > HEAVIEST as u32) { return None; }
    let (mut data, mut told) = (vec![], 0);
    loop {
        let (mut there, mut got) = (0, 0);
        unsafe { WinHttpQueryDataAvailable(ask.0, &mut there) }.ok().ok()?;
        if there == 0 { break; }
        let from = data.len();
        data.resize(from + there.min(1 << 16) as usize, 0);
        unsafe { WinHttpReadData(ask.0, data[from..].as_mut_ptr().cast(), (data.len() - from) as u32, &mut got) }.ok().ok()?;
        data.truncate(from + got as usize);
        if got == 0 || data.len() > HEAVIEST || eaten.fetch_add(got as usize, Ordering::Relaxed) > MOST || Instant::now() > until { return None; }
        // 图还在路上，开头那点已经写着多大了，先递过去看看
        if data.len() < HEAD && data.len() > told * 4 {
            told = data.len();
            early(&data);
        }
    }
    // 中途断了的不算
    whole.is_none_or(|n| n == data.len() as u32).then_some(data)
}
