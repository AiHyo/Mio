//! 文字规则用系统自带的 ICU：Windows 的 icu.dll 和 macOS 的 libicucore 是同一套，正则的写法和 Mac 版逐字一样。
//! Windows 上第一次用到才载入，平时不占内存。
use std::ffi::{c_char, c_void};
use std::sync::{LazyLock, Mutex};

type Code = i32;
type Unit = u16;
/// 遇到解不了的字节时问一声
type Stop = unsafe extern "C" fn(*const c_void, *mut c_void, *const c_char, i32, i32, *mut Code);

macro_rules! icu {
    ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        #[cfg(not(windows))]
        mod link {
            use super::*;
            #[link(name = "icucore")]
            unsafe extern "C" { $(pub fn $name($($arg: $ty),*) $(-> $ret)?;)* }
        }
        #[cfg(not(windows))]
        use link::*;

        #[cfg(windows)]
        #[allow(non_snake_case)]
        struct Table { $($name: unsafe extern "C" fn($($ty),*) $(-> $ret)?),* }
        #[cfg(windows)]
        static TABLE: LazyLock<Table> = LazyLock::new(|| unsafe {
            unsafe extern "system" {
                fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
                fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
            }
            let name: Vec<u16> = "icu.dll\0".encode_utf16().collect();
            let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), 0x800);
            Table { $($name: {
                let f = GetProcAddress(module, concat!(stringify!($name), "\0").as_ptr());
                assert!(!f.is_null(), "这个 Windows 没有 {}", stringify!($name));
                std::mem::transmute::<*const c_void, unsafe extern "C" fn($($ty),*) $(-> $ret)?>(f)
            }),* }
        });
        $(#[cfg(windows)] #[allow(non_snake_case)] unsafe fn $name($($arg: $ty),*) $(-> $ret)? { unsafe { (TABLE.$name)($($arg),*) } })*
    };
}

icu! {
    uregex_open(pattern: *const Unit, length: i32, flags: u32, error: *mut c_void, code: *mut Code) -> *mut c_void;
    uregex_setText(re: *mut c_void, text: *const Unit, length: i32, code: *mut Code);
    uregex_findNext(re: *mut c_void, code: *mut Code) -> i8;
    uregex_groupCount(re: *mut c_void, code: *mut Code) -> i32;
    uregex_start(re: *mut c_void, group: i32, code: *mut Code) -> i32;
    uregex_end(re: *mut c_void, group: i32, code: *mut Code) -> i32;
    uregex_close(re: *mut c_void);
    u_charDigitValue(c: i32) -> i32;
    u_getNumericValue(c: i32) -> f64;
    unorm2_getNFKCInstance(code: *mut Code) -> *const c_void;
    unorm2_getNFDInstance(code: *mut Code) -> *const c_void;
    unorm2_getNFCInstance(code: *mut Code) -> *const c_void;
    unorm2_normalize(form: *const c_void, src: *const Unit, length: i32, dest: *mut Unit, capacity: i32, code: *mut Code) -> i32;
    utrans_openU(id: *const Unit, length: i32, direction: i32, rules: *const Unit, count: i32, error: *mut c_void, code: *mut Code) -> *mut c_void;
    utrans_transUChars(t: *const c_void, text: *mut Unit, length: *mut i32, capacity: i32, start: i32, limit: *mut i32, code: *mut Code);
    ucnv_open(name: *const c_char, code: *mut Code) -> *mut c_void;
    ucnv_setToUCallBack(c: *mut c_void, new: Stop, context: *const c_void, old: *mut Stop, before: *mut *const c_void, code: *mut Code);
    ucnv_toUChars(c: *mut c_void, dest: *mut Unit, capacity: i32, src: *const c_char, length: i32, code: *mut Code) -> i32;
    ucnv_close(c: *mut c_void);
    uidna_openUTS46(options: u32, code: *mut Code) -> *mut c_void;
    uidna_nameToASCII(idna: *const c_void, name: *const Unit, length: i32, dest: *mut Unit, capacity: i32, info: *mut c_void, code: *mut Code) -> i32;
    uidna_close(idna: *mut c_void);
}

fn wide(s: &str) -> Vec<Unit> { s.encode_utf16().collect() }

/// 别的文字里的数字，例如全角、阿拉伯文的，是几
pub fn digit(c: char) -> Option<u8> {
    if c.is_ascii() { return c.to_digit(10).map(|d| d as u8); }
    u8::try_from(unsafe { u_charDigitValue(c as i32) }).ok()
}

/// 是不是数字。“三”“百”“①”也算
pub fn numeric(c: char) -> bool { if c.is_ascii() { c.is_ascii_digit() } else { unsafe { u_getNumericValue(c as i32) != -123_456_789. } } }

#[derive(Clone, Copy)]
pub enum Form {
    Nfkc,
    Nfd,
    Nfc,
}

pub fn normalize(s: &str, form: Form) -> String {
    if s.is_ascii() { return s.into(); }
    let src = wide(s);
    let mut out = vec![0; src.len() * 4 + 16];
    let mut code = 0;
    let n = unsafe {
        let f = match form {
            Form::Nfkc => unorm2_getNFKCInstance(&mut code),
            Form::Nfd => unorm2_getNFDInstance(&mut code),
            Form::Nfc => unorm2_getNFCInstance(&mut code),
        };
        unorm2_normalize(f, src.as_ptr(), src.len() as i32, out.as_mut_ptr(), out.len() as i32, &mut code)
    };
    if code > 0 { s.into() } else { String::from_utf16_lossy(&out[..n as usize]) }
}

struct Handle(*mut c_void);
unsafe impl Send for Handle {}

fn converter(id: &str) -> Mutex<Handle> {
    let (id, mut code) = (wide(id), 0);
    Mutex::new(Handle(unsafe { utrans_openU(id.as_ptr(), id.len() as i32, 0, std::ptr::null(), 0, std::ptr::null_mut(), &mut code) }))
}
fn convert(t: &Mutex<Handle>, s: &str) -> String {
    let t = t.lock().unwrap();
    if t.0.is_null() { return s.into(); }
    let mut text = wide(s);
    let (mut length, mut code) = (text.len() as i32, 0);
    let mut limit = length;
    text.resize(text.len() * 2 + 16, 0);
    unsafe { utrans_transUChars(t.0, text.as_mut_ptr(), &mut length, text.len() as i32, 0, &mut limit, &mut code) };
    if code > 0 { s.into() } else { String::from_utf16_lossy(&text[..length as usize]) }
}
/// 繁体换成简体
pub fn simplified(s: &str) -> String {
    static HANT: LazyLock<Mutex<Handle>> = LazyLock::new(|| converter("Hant-Hans"));
    convert(&HANT, s)
}
/// 简体换成繁体
pub fn traditional(s: &str) -> String {
    static HANS: LazyLock<Mutex<Handle>> = LazyLock::new(|| converter("Hans-Hant"));
    convert(&HANS, s)
}

/// 一条写法
pub struct Pattern(Mutex<Handle>);

/// 找到的一处。start 和 end 是字节位置，groups[0] 是整段
#[derive(Clone, Debug)]
pub struct Match {
    pub start: usize,
    pub end: usize,
    pub groups: Vec<String>,
}

impl Pattern {
    pub fn new(source: &str) -> Self { Self::with(source, 0) }
    /// 不分大小写
    pub fn loose(source: &str) -> Self { Self::with(source, 2) }

    /// 拉丁字母的词前后不能再连着字母，中文日文的词不用管
    pub fn words(latin: &str, han: &str) -> Self {
        let han = if han.is_empty() { String::new() } else { format!("|(?:{})", plain(han)) };
        Self::new(&format!("(?<![a-z])(?:{latin})(?![a-z]){han}"))
    }

    fn with(source: &str, flags: u32) -> Self {
        let (src, mut code) = (wide(source), 0);
        let re = unsafe { uregex_open(src.as_ptr(), src.len() as i32, flags, std::ptr::null_mut(), &mut code) };
        assert!(code <= 0, "写法不对（{code}）：{source}");
        Self(Mutex::new(Handle(re)))
    }

    fn find(&self, s: &str, limit: usize) -> Vec<Match> {
        let text = wide(s);
        // 每个 UTF-16 单元对应的字节位置
        let mut place = Vec::with_capacity(text.len() + 1);
        for (i, c) in s.char_indices() { place.extend(std::iter::repeat_n(i, c.len_utf16())); }
        place.push(s.len());
        let re = self.0.lock().unwrap();
        let (mut code, mut out) = (0, vec![]);
        unsafe {
            uregex_setText(re.0, text.as_ptr(), text.len() as i32, &mut code);
            let count = uregex_groupCount(re.0, &mut code);
            while out.len() < limit && uregex_findNext(re.0, &mut code) != 0 && code <= 0 {
                let span = |g| (uregex_start(re.0, g, &mut 0), uregex_end(re.0, g, &mut 0));
                let part = |g| {
                    let (a, b) = span(g);
                    if a < 0 { String::new() } else { s[place[a as usize]..place[b as usize]].to_owned() }
                };
                let (a, b) = span(0);
                out.push(Match { start: place[a as usize], end: place[b as usize], groups: (0..=count).map(part).collect() });
            }
            // 不留着指向 text 的指针
            uregex_setText(re.0, [0].as_ptr(), 0, &mut 0);
        }
        out
    }

    pub fn all(&self, s: &str) -> Vec<Match> { self.find(s, usize::MAX) }
    pub fn first(&self, s: &str) -> Option<Match> { self.find(s, 1).pop() }
    pub fn hits(&self, s: &str) -> bool { !self.find(s, 1).is_empty() }
}

impl Drop for Pattern {
    fn drop(&mut self) { unsafe { uregex_close(self.0.lock().unwrap().0) } }
}

/// 全角变半角、繁体变简体、去掉重音、全部小写。页面上的字和规则里的字都这样整理过再比
pub fn plain(s: &str) -> String {
    let mut t = normalize(s, Form::Nfkc);
    if t.chars().any(|c| c as u32 > 0x2E7F) { t = simplified(&t); }
    let lower: String = t.chars().flat_map(char::to_lowercase).collect();
    let bare: String = normalize(&lower, Form::Nfd).chars().filter(|c| !('\u{300}'..='\u{36F}').contains(c)).collect();
    let mut t = normalize(&bare, Form::Nfc);
    for (a, b) in [("ı", "i"), ("ß", "ss"), ("ø", "o"), ("’", "'"), ("−", "-"), ("–", "-"), ("—", "-"), ("\u{A0}", " "), ("\u{202F}", " ")] { t = t.replace(a, b); }
    words(&t)
}

/// 去掉头尾的空白，网页上带来的零宽空格也算
pub fn trim(s: &str) -> &str { s.trim_matches(|c: char| c.is_whitespace() || c == '\u{200B}') }

/// 连着的空白并成一个空格，头尾的去掉
pub fn words(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

/// 按这种字符集还原成文字。不认识这种字符集，或者有一处对不上，返回空
pub fn decode(bytes: &[u8], charset: &str) -> Option<String> {
    // 日文标题分几段寄来，接在一起时中间会有一段空的，那不算错
    unsafe extern "C" fn stop(_: *const c_void, _: *mut c_void, _: *const c_char, _: i32, reason: i32, code: *mut Code) { if reason == 2 { unsafe { *code = 0 } } }
    let (name, mut code) = (std::ffi::CString::new(charset).ok()?, 0);
    unsafe {
        let c = ucnv_open(name.as_ptr(), &mut code);
        if code > 0 || c.is_null() { return None; }
        ucnv_setToUCallBack(c, stop, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), &mut code);
        let mut out = vec![0; bytes.len() * 2 + 16];
        let n = ucnv_toUChars(c, out.as_mut_ptr(), out.len() as i32, bytes.as_ptr().cast(), bytes.len() as i32, &mut code);
        ucnv_close(c);
        // 有几种字符集里空着的位置，会变成没有意义的控制字符，那也是对不上
        if code > 0 || out[..n as usize].iter().any(|u| (0x80..0xA0).contains(u)) { None } else { String::from_utf16(&out[..n as usize]).ok() }
    }
}

/// 网站名里的中文、日文换成 xn-- 开头的写法
pub fn ascii_host(host: &str) -> Option<String> {
    #[repr(C)]
    struct Info(i16, i8, i8, u32, i32, i32);
    let (src, mut out, mut code, mut info) = (wide(host), [0; 256], 0, Info(16, 0, 0, 0, 0, 0));
    unsafe {
        // 和浏览器一样：查写法、查连接符，ß 不拆
        let idna = uidna_openUTS46(0x3C, &mut code);
        if code > 0 { return None; }
        let n = uidna_nameToASCII(idna, src.as_ptr(), src.len() as i32, out.as_mut_ptr(), 256, (&raw mut info).cast(), &mut code);
        uidna_close(idna);
        (code <= 0 && info.3 == 0 && n > 0).then(|| String::from_utf16_lossy(&out[..n as usize]))
    }
}
