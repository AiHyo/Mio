//! 上网取东西，只给用完就走的小进程用。不带也不收 Cookie，不存硬盘，不说自己是谁。
use std::ffi::c_void;
use std::time::Instant;

use mio_core::mail::picture::follow;
use mio_core::mail::web::Url;
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

use super::worker::late;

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

/// 一条连接
pub struct Line(Net);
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

pub fn open() -> Option<Line> {
    unsafe {
        let s = Line::new(WinHttpOpen(w!("Mozilla/5.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY.0, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 20_000, 20_000, 20_000, 20_000);
        let new = WINHTTP_PROTOCOL_FLAG_HTTP2;
        let _ = WinHttpSetOption(s.0, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, (&raw const new).cast(), 4);
        Some(s)
    }
}

/// 要什么、哪些地方去得、最晚到什么时候
pub struct Want<'a> {
    pub accept: &'a str,
    pub allow: &'a dyn Fn(&Url) -> bool,
    pub until: Instant,
}
/// 没取到：没连上、断了、不去的地方，或者对方回了别的状态
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Miss {
    Lost,
    Said(u32),
}

/// 来一段就交给 more：一共多大（对方不一定说）、这一段。它回答假就不取了
pub fn fetch(session: &Line, from: &Url, want: &Want, more: &mut dyn FnMut(Option<u32>, &[u8]) -> bool) -> std::result::Result<(), Miss> {
    let mut url = from.clone();
    for _ in 0..10 {
        if !(want.allow)(&url) { return Err(Miss::Lost); }
        let (ask, _there) = call(session, &url, want.accept).ok_or(Miss::Lost)?;
        match number(&ask, WINHTTP_QUERY_STATUS_CODE).ok_or(Miss::Lost)? {
            200 => return read(&ask, want.until, more).ok_or(Miss::Lost),
            301 | 302 | 303 | 307 | 308 => url = words(&ask, WINHTTP_QUERY_LOCATION).and_then(|to| follow(&url, &to)).ok_or(Miss::Lost)?,
            n => return Err(Miss::Said(n)),
        }
    }
    Err(Miss::Lost)
}

fn call(session: &Line, url: &Url, accept: &str) -> Option<(Line, Line)> {
    let (host, port, path, secure) = stage(url);
    let (host, path) = (HSTRING::from(host), HSTRING::from(path));
    unsafe {
        let there = Line::new(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), port, 0))?;
        let flags = WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY | if secure { WINHTTP_FLAG_SECURE } else { Default::default() };
        let ask = Line::new(WinHttpOpenRequest(there.0, w!("GET"), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags.0))?;
        // 转去哪儿自己看过再去；对方要登录、要证书，都不理
        let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        WinHttpSetOption(ask.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const off).cast(), 4).ok().ok()?;
        if secure { let _ = WinHttpSetOption(ask.0, WINHTTP_OPTION_CLIENT_CERT_CONTEXT, std::ptr::null(), 0); }
        let about = HSTRING::from(format!("Accept: {accept}\r\nAccept-Language: *"));
        WinHttpSendRequest(ask.0, PCWSTR(about.as_ptr()), about.len() as u32, std::ptr::null(), 0, 0, 0).ok().ok()?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut()).ok().ok()?;
        Some((ask, there))
    }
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

fn read(ask: &Line, until: Instant, more: &mut dyn FnMut(Option<u32>, &[u8]) -> bool) -> Option<()> {
    let whole = number(ask, WINHTTP_QUERY_CONTENT_LENGTH);
    let (mut got, mut room) = (0u32, vec![0u8; 1 << 16]);
    loop {
        let (mut there, mut n) = (0, 0);
        unsafe { WinHttpQueryDataAvailable(ask.0, &mut there) }.ok().ok()?;
        if there == 0 { break; }
        unsafe { WinHttpReadData(ask.0, room.as_mut_ptr().cast(), there.min(1 << 16), &mut n) }.ok().ok()?;
        got += n;
        if n == 0 || !more(whole, &room[..n as usize]) || Instant::now() > until { return None; }
    }
    // 中途断了的不算
    whole.is_none_or(|n| n == got).then_some(())
}
