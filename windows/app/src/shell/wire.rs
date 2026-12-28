//! 收信用的连接：加密用系统自带的，证书由系统核对，密码只会发给对得上名字的服务器。
//! 系统设了代理就从代理走，代理不通再直接连。线程睡着等，不占处理器。
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mio_core::mail::man::{self, Event};
use mio_core::mail::web;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::*;
use windows::Win32::Security::Authentication::Identity::*;
use windows::Win32::Security::Credentials::SecHandle;
use windows::Win32::System::IO::OVERLAPPED;
use windows::Win32::System::Threading::*;
use windows::core::*;

use super::{service, system};

pub struct Signal(HANDLE);
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}
impl Signal {
    pub fn new() -> Result<Self> { Ok(Self(unsafe { CreateEventW(None, false, false, None) }?)) }
    pub fn set(&self) { let _ = unsafe { SetEvent(self.0) }; }
}
impl Drop for Signal { fn drop(&mut self) { let _ = unsafe { CloseHandle(self.0) }; } }

unsafe extern "system" fn changed(road: *const c_void, _: NL_NETWORK_CONNECTIVITY_HINT) { unsafe { &*road.cast::<Signal>() }.set(); }

pub struct Server {
    pub host: String,
    pub port: u16,
    pub secure: bool,
}

struct Lock {
    pass: SecHandle,
    talk: SecHandle,
    sizes: SecPkgContext_StreamSizes,
    /// 收到了、还没解开的
    held: Vec<u8>,
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            if self.talk != SecHandle::default() { let _ = DeleteSecurityContext(&self.talk); }
            let _ = FreeCredentialsHandle(&self.pass);
        }
    }
}

pub struct Wire {
    server: Server,
    wake: Arc<Signal>,
    road: Box<Signal>,
    watch: HANDLE,
    /// 连接上有动静
    stir: WSAEVENT,
    line: Option<SOCKET>,
    lock: Option<Lock>,
}

enum Nap {
    Ready,
    Over,
    Late,
}
type Over<'a> = &'a dyn Fn() -> bool;

fn left(until: Option<Instant>) -> u32 {
    let Some(t) = until else { return INFINITE };
    // 不足一毫秒的也算一毫秒，不然到点前会空转
    t.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000).min(u128::from(INFINITE - 1)) as u32
}

impl Wire {
    pub fn new(server: Server, wake: Arc<Signal>) -> Result<Self> {
        let mut me = Self { server, wake, road: Box::new(Signal::new()?), watch: HANDLE::default(), stir: WSAEVENT::default(), line: None, lock: None };
        unsafe {
            let mut about = WSADATA::default();
            if WSAStartup(0x202, &mut about) != 0 { return Err(Error::from_thread()); }
            me.stir = WSACreateEvent()?;
            let _ = NotifyNetworkConnectivityHintChange(Some(changed), Some(&raw const *me.road as _), 0, &mut me.watch);
        }
        Ok(me)
    }

    fn stirred(&self) -> HANDLE { HANDLE(self.stir.0 as _) }

    /// 等这一样，或者到点。有人叫醒就问一声还要不要接着等
    fn nap(&self, what: HANDLE, until: Instant, over: Over) -> Nap {
        loop {
            match unsafe { WaitForMultipleObjects(&[what, self.wake.0], false, left(Some(until))) } {
                WAIT_OBJECT_0 => return Nap::Ready,
                WAIT_TIMEOUT => return Nap::Late,
                _ => if over() { return Nap::Over; },
            }
        }
    }

    // MARK: 连上

    /// 查地址，再挨个试。慢的不干等，隔一会儿就同时试下一个，先通的那个算数
    fn dial(&self, host: &str, port: u16, until: Instant, over: Over) -> Option<SOCKET> {
        let addresses = self.look_up(host, port, until, over)?;
        let mut trying: Vec<SOCKET> = vec![];
        let mut rest = addresses.into_iter();
        let mut next = Instant::now();
        let won = 'all: loop {
            if Instant::now() >= next && let Some(a) = rest.next() {
                if let Some(s) = self.knock(&a) { trying.push(s); }
                next = Instant::now() + Duration::from_millis(250);
                continue;
            }
            if trying.is_empty() && rest.len() == 0 { break None; }
            let soon = if rest.len() > 0 { until.min(next) } else { until };
            match self.nap(self.stirred(), soon, over) {
                Nap::Over => break None,
                Nap::Late => if Instant::now() >= until { break None; },
                Nap::Ready => {
                    let _ = unsafe { WSAResetEvent(self.stir) };
                    for i in (0..trying.len()).rev() {
                        let mut e = WSANETWORKEVENTS::default();
                        if unsafe { WSAEnumNetworkEvents(trying[i], WSAEVENT::default(), &mut e) } != 0 || e.lNetworkEvents & FD_CONNECT as i32 == 0 { continue; }
                        let s = trying.remove(i);
                        if e.iErrorCode[FD_CONNECT_BIT as usize] == 0 { break 'all Some(s); }
                        unsafe { closesocket(s) };
                        next = Instant::now();
                    }
                }
            }
        };
        for s in trying { unsafe { closesocket(s) }; }
        won
    }

    fn look_up(&self, host: &str, port: u16, until: Instant, over: Over) -> Option<Vec<Vec<u8>>> {
        let done = Signal::new().ok()?;
        let hints = ADDRINFOEXW { ai_family: AF_UNSPEC.0.into(), ai_socktype: SOCK_STREAM.0, ai_protocol: IPPROTO_TCP.0, ..Default::default() };
        let mut found: *mut ADDRINFOEXW = null_mut();
        let (work, mut handle) = (OVERLAPPED { hEvent: done.0, ..Default::default() }, HANDLE::default());
        unsafe {
            let mut status = GetAddrInfoExW(&HSTRING::from(host), &HSTRING::from(port.to_string()), NS_DNS, None, Some(&hints), &mut found, None, Some(&work), None, Some(&mut handle));
            if status == WSA_IO_PENDING.0 {
                if !matches!(self.nap(done.0, until, over), Nap::Ready) {
                    GetAddrInfoExCancel(&handle);
                    WaitForSingleObject(done.0, INFINITE);
                }
                status = GetAddrInfoExOverlappedResult(&work);
            }
            let (mut list, mut at) = (vec![], found);
            while status == 0 && let Some(a) = at.as_ref() {
                list.push(std::slice::from_raw_parts(a.ai_addr.cast::<u8>(), a.ai_addrlen).to_vec());
                at = a.ai_next;
            }
            if !found.is_null() { FreeAddrInfoExW(Some(found)); }
            Some(list).filter(|l| !l.is_empty())
        }
    }

    fn knock(&self, address: &[u8]) -> Option<SOCKET> {
        unsafe {
            let family = i32::from(u16::from_ne_bytes([address[0], address[1]]));
            let s = WSASocketW(family, SOCK_STREAM.0, IPPROTO_TCP.0, None, 0, WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT).ok()?;
            let set = |level: i32, name: i32, value: i32| setsockopt(s, level, name, Some(&value.to_ne_bytes()));
            // 平时一句话也不说，隔四分钟碰一下对方还在不在；路由器也不会把闲着的连接掐掉
            for (level, name, value) in [(SOL_SOCKET, SO_KEEPALIVE, 1), (IPPROTO_TCP.0, TCP_KEEPIDLE, 240), (IPPROTO_TCP.0, TCP_KEEPINTVL, 30), (IPPROTO_TCP.0, TCP_KEEPCNT, 4), (IPPROTO_TCP.0, TCP_NODELAY, 1)] { set(level, name, value); }
            let started = WSAEventSelect(s, Some(self.stir), (FD_CONNECT | FD_READ | FD_CLOSE) as i32) == 0 && (connect(s, address.as_ptr().cast(), address.len() as i32) == 0 || WSAGetLastError() == WSAEWOULDBLOCK);
            if started { return Some(s); }
            closesocket(s);
            None
        }
    }

    /// 请代理接通。成了以后，这条线就和直接连着一样
    fn tunnel(&mut self, until: Instant, over: Over) -> bool {
        let to = format!("{}:{}", self.server.host, self.server.port);
        if !self.push(format!("CONNECT {to} HTTP/1.1\r\nHost: {to}\r\n\r\n").as_bytes()) { return false; }
        let mut answer = vec![];
        while !answer.ends_with(b"\r\n\r\n") { if answer.len() > 8192 || !self.more(&mut answer, until, over) { return false; } }
        answer.starts_with(b"HTTP/1.") && answer.get(9..12) == Some(b"200")
    }

    // MARK: 收发

    /// 手头已经到了的都拿来。断了回答假
    fn pull(&self, into: &mut Vec<u8>) -> bool {
        let Some(s) = self.line else { return false };
        let mut b = [0; 16_384];
        // 一次别拿太多，剩下的下回接着拿
        for _ in 0..16 {
            match unsafe { recv(s, &mut b, SEND_RECV_FLAGS(0)) } {
                n @ 1.. => into.extend_from_slice(&b[..n as usize]),
                0 => return false,
                _ => return unsafe { WSAGetLastError() } == WSAEWOULDBLOCK,
            }
        }
        true
    }
    fn calm(&self) { if let Some(s) = self.line { let mut e = WSANETWORKEVENTS::default(); unsafe { WSAEnumNetworkEvents(s, self.stir, &mut e) }; } }

    /// 等到再来一些
    fn more(&self, into: &mut Vec<u8>, until: Instant, over: Over) -> bool {
        let before = into.len();
        loop {
            let open = self.pull(into);
            if into.len() > before { return true; }
            if !open || !matches!(self.nap(self.stirred(), until, over), Nap::Ready) { return false; }
            self.calm();
        }
    }

    fn push(&self, mut bytes: &[u8]) -> bool {
        let Some(s) = self.line else { return false };
        while !bytes.is_empty() {
            match unsafe { send(s, bytes, SEND_RECV_FLAGS(0)) } {
                n @ 0.. => bytes = &bytes[n as usize..],
                _ => {
                    // 我们说的都很短，平时一次就发完；真堵住了最多等十秒
                    let mut poll = WSAPOLLFD { fd: s, events: POLLOUT, revents: Default::default() };
                    if unsafe { WSAGetLastError() } != WSAEWOULDBLOCK || unsafe { WSAPoll(&mut poll, 1, 10_000) } <= 0 { return false; }
                }
            }
        }
        true
    }

    // MARK: 加密

    /// 握手。握好以后服务器要换钥匙，也走这里
    fn shake(&mut self, until: Instant, over: Over) -> bool {
        let name = HSTRING::from(&self.server.host);
        let Some(mut lock) = self.lock.take() else { return false };
        let ask = ISC_REQ_SEQUENCE_DETECT | ISC_REQ_REPLAY_DETECT | ISC_REQ_CONFIDENTIALITY | ISC_REQ_EXTENDED_ERROR | ISC_REQ_ALLOCATE_MEMORY | ISC_REQ_STREAM | ISC_REQ_USE_SUPPLIED_CREDS;
        loop {
            let first = lock.talk == SecHandle::default();
            let mut heard = [buffer(SECBUFFER_TOKEN, &mut lock.held), SecBuffer { BufferType: SECBUFFER_EMPTY, ..Default::default() }];
            let mut say = [SecBuffer { BufferType: SECBUFFER_TOKEN, ..Default::default() }];
            let (input, mut output, mut told, mut talk) = (list(&mut heard), list(&mut say), 0, lock.talk);
            let status = unsafe { InitializeSecurityContextW(Some(&lock.pass), (!first).then_some(&raw const lock.talk), Some(name.as_ptr()), ask, 0, 0, (!first).then_some(&raw const input), 0, Some(&mut talk), Some(&mut output), &mut told, None) };
            // 头一回就没成的，没有东西要收拾
            if !first || status.is_ok() { lock.talk = talk; }
            if !say[0].pvBuffer.is_null() {
                let words = unsafe { std::slice::from_raw_parts(say[0].pvBuffer.cast::<u8>(), say[0].cbBuffer as usize) }.to_vec();
                unsafe { let _ = FreeContextBuffer(say[0].pvBuffer); }
                if !self.push(&words) { return false; }
            }
            let extra = heard[1].BufferType == SECBUFFER_EXTRA;
            let spare = if extra { heard[1].cbBuffer as usize } else { 0 };
            match status {
                SEC_E_OK | SEC_I_CONTINUE_NEEDED => {
                    let used = lock.held.len() - spare;
                    lock.held.drain(..used);
                    if status == SEC_E_OK { break; }
                    if spare > 0 { continue; }
                }
                // 服务器问有没有客户证书。没有，照样往下走
                SEC_I_INCOMPLETE_CREDENTIALS => continue,
                SEC_E_INCOMPLETE_MESSAGE => {}
                _ => return false,
            }
            if !self.more(&mut lock.held, until, over) { return false; }
        }
        if unsafe { QueryContextAttributesW(&lock.talk, SECPKG_ATTR_STREAM_SIZES, &raw mut lock.sizes as _) }.is_err() { return false; }
        self.lock = Some(lock);
        true
    }

    fn secure(&mut self, until: Instant, over: Over) -> bool {
        // 老的加密方式一概不用
        let mut rules = TLS_PARAMETERS { grbitDisabledProtocols: !(SP_PROT_TLS1_2_CLIENT | SP_PROT_TLS1_3_CLIENT), ..Default::default() };
        let how = SCH_CREDENTIALS { dwVersion: SCH_CREDENTIALS_VERSION, dwFlags: (SCH_CRED_AUTO_CRED_VALIDATION | SCH_CRED_NO_DEFAULT_CREDS | SCH_USE_STRONG_CRYPTO).0, cTlsParameters: 1, pTlsParameters: &mut rules, ..Default::default() };
        let mut pass = SecHandle::default();
        if unsafe { AcquireCredentialsHandleW(None, UNISP_NAME_W, SECPKG_CRED_OUTBOUND, None, Some(&raw const how as _), None, None, &mut pass, None) }.is_err() { return false; }
        self.lock = Some(Lock { pass, talk: SecHandle::default(), sizes: Default::default(), held: vec![] });
        self.shake(until, over)
    }

    /// 把到了的都解开。断了回答假
    fn read(&mut self, out: &mut Vec<u8>) -> bool {
        let Some(mut lock) = self.lock.take() else { return !self.server.secure && self.pull(out) };
        let open = self.pull(&mut lock.held);
        while !lock.held.is_empty() {
            let mut parts = [buffer(SECBUFFER_DATA, &mut lock.held), Default::default(), Default::default(), Default::default()];
            let status = unsafe { DecryptMessage(&lock.talk, &list(&mut parts), 0, None) };
            if status == SEC_E_INCOMPLETE_MESSAGE { break; }
            if status != SEC_E_OK && status != SEC_I_RENEGOTIATE { return false; }
            let part = |kind| parts.iter().find(|p| p.BufferType == kind && p.cbBuffer > 0);
            if status == SEC_E_OK && let Some(d) = part(SECBUFFER_DATA) { out.extend_from_slice(unsafe { std::slice::from_raw_parts(d.pvBuffer.cast(), d.cbBuffer as usize) }); }
            let used = lock.held.len() - part(SECBUFFER_EXTRA).map_or(0, |p| p.cbBuffer as usize);
            lock.held.drain(..used);
            if status == SEC_I_RENEGOTIATE {
                self.lock = Some(lock);
                if !self.shake(Instant::now() + Duration::from_secs(10), &|| false) { return false; }
                lock = self.lock.take().unwrap();
            }
        }
        self.lock = Some(lock);
        open
    }
}

fn buffer(kind: u32, bytes: &mut Vec<u8>) -> SecBuffer { SecBuffer { cbBuffer: bytes.len() as u32, BufferType: kind, pvBuffer: bytes.as_mut_ptr().cast() } }
fn list(all: &mut [SecBuffer]) -> SecBufferDesc { SecBufferDesc { ulVersion: SECBUFFER_VERSION, cBuffers: all.len() as u32, pBuffers: all.as_mut_ptr() } }

/// 系统设置里填的代理
fn proxy() -> Option<(String, u16)> {
    let at = w!(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
    if system::number(at, w!("ProxyEnable")) != Some(1) { return None; }
    web::proxy(&service::words(at, w!("ProxyServer"))?)
}

impl man::Wire for Wire {
    fn open(&mut self, within: Duration, over: &dyn Fn() -> bool) -> bool {
        self.close();
        let until = Instant::now() + within;
        if self.server.secure && let Some((host, port)) = proxy() {
            // 代理没开着是常事，别把时间都耗在它身上
            self.line = self.dial(&host, port, until.min(Instant::now() + within / 3), over);
            if self.line.is_some() && self.tunnel(until, over) && self.secure(until, over) { return true; }
            self.close();
        }
        self.line = self.dial(&self.server.host, self.server.port, until, over);
        let ok = self.line.is_some() && (!self.server.secure || self.secure(until, over));
        if !ok { self.close(); }
        ok
    }

    fn send(&mut self, bytes: &[u8]) -> bool {
        // 该加密却没有加密的，一个字也不发：密码会露出去
        let Some(lock) = &self.lock else { return !self.server.secure && self.push(bytes) };
        let s = lock.sizes;
        let (head, tail) = (s.cbHeader as usize, s.cbTrailer as usize);
        bytes.chunks(s.cbMaximumMessage as usize).all(|some| {
            let mut all = vec![0; head + some.len() + tail];
            all[head..head + some.len()].copy_from_slice(some);
            let at = all.as_mut_ptr();
            let one = |from: usize, size: usize, kind: u32| SecBuffer { cbBuffer: size as u32, BufferType: kind, pvBuffer: unsafe { at.add(from) }.cast() };
            let mut parts = [one(0, head, SECBUFFER_STREAM_HEADER), one(head, some.len(), SECBUFFER_DATA), one(head + some.len(), tail, SECBUFFER_STREAM_TRAILER), Default::default()];
            if unsafe { EncryptMessage(&lock.talk, 0, &list(&mut parts), 0) } != SEC_E_OK { return false; }
            let size = parts[..3].iter().map(|p| p.cbBuffer as usize).sum::<usize>();
            self.push(&all[..size])
        })
    }

    fn close(&mut self) {
        self.lock = None;
        if let Some(s) = self.line.take() { unsafe { closesocket(s) }; }
        let _ = unsafe { WSAResetEvent(self.stir) };
    }

    fn wait(&mut self, until: Option<Instant>) -> Event {
        loop {
            if self.line.is_some() {
                self.calm();
                let mut got = vec![];
                let open = self.read(&mut got);
                if !got.is_empty() { return Event::Data(got); }
                if !open { return Event::Closed; }
            }
            // 没连着时不听连接的动静：断开那一刻留下的信号没人收，会一直响
            let all = [self.wake.0, self.road.0, self.stirred()];
            match unsafe { WaitForMultipleObjects(&all[..if self.line.is_some() { 3 } else { 2 }], false, left(until)) } {
                WAIT_OBJECT_0 => return Event::Poke,
                WAIT_TIMEOUT => return Event::Late,
                e if e.0 == WAIT_OBJECT_0.0 + 1 => return Event::Road,
                e if e.0 == WAIT_OBJECT_0.0 + 2 => {}
                _ => return Event::Closed,
            }
        }
    }

    fn is_online(&self) -> bool {
        let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
        // 系统说“只有本地网络”时，多半是探测网址打不开，其实能上网
        let known = unsafe { GetNetworkConnectivityHint(&mut hint) } == NO_ERROR;
        !known || hint.ConnectivityLevel != NetworkConnectivityLevelHintNone
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        man::Wire::close(self);
        unsafe {
            if !self.watch.is_invalid() { let _ = CancelMibChangeNotify2(self.watch); }
            let _ = WSACloseEvent(self.stir);
            WSACleanup();
        }
    }
}
