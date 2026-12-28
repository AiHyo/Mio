//! 网址。拆开来看它去哪个网站、要哪一样东西；不能用的字符按浏览器的办法转写。
use std::fmt;

use crate::icu;

#[derive(Clone, Debug)]
pub struct Url {
    text: String,
    host: String,
    /// 路径、参数、锚点在 text 里的位置
    path: (usize, usize),
    query: Option<(usize, usize)>,
    fragment: Option<usize>,
    pub port: Option<u32>,
    pub has_user: bool,
    secure: bool,
}

impl PartialEq for Url {
    fn eq(&self, other: &Self) -> bool { self.text == other.text }
}
impl Eq for Url {}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.text) }
}

fn is_plain(b: u8) -> bool { b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=".contains(&b) }

/// 不能直接写在这里的字符转写成 %XX，已经转写过的不动
fn encode(s: &str, more: &[u8]) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in b.iter().enumerate() {
        let done = c == b'%' && b.get(i + 1..i + 3).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit));
        if done || is_plain(c) || more.contains(&c) { out.push(c as char) } else { out += &format!("%{c:02X}") }
    }
    out
}

impl Url {
    /// 只认网页的网址，别的一律返回空
    pub fn web(s: &str) -> Option<Self> {
        let s = icu::trim(s);
        let secure = super::text::cut_prefix(s, "https:").is_some();
        let rest = if secure { &s[6..] } else { super::text::cut_prefix(s, "http:")? };
        let rest = rest.strip_prefix("//")?;
        let (rest, fragment) = rest.split_once('#').map_or((rest, None), |(a, b)| (a, Some(b)));
        let (rest, query) = rest.split_once('?').map_or((rest, None), |(a, b)| (a, Some(b)));
        let (place, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let (user, place) = place.rsplit_once('@').map_or((None, place), |(a, b)| (Some(a), b));
        let (host, port) = match place.rsplit_once(':') {
            Some((h, p)) if !p.contains(']') => (h, if p.is_empty() { None } else { Some(p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse::<u32>().ok())??) }),
            _ => (place, None),
        };
        let host = site(host)?;
        if !host.contains('.') { return None; }
        let mut text = s[..if secure { 6 } else { 5 }].to_owned() + "//";
        if let Some(u) = user { text = text + &encode(u, b":") + "@"; }
        text += &host;
        if place.len() > place.rfind(':').unwrap_or(place.len()) && !place.ends_with(']') { text += &place[place.rfind(':').unwrap()..]; }
        let from = text.len();
        text += &encode(path, b"/:@");
        let path = (from, text.len());
        let query = query.map(|q| { text.push('?'); let from = text.len(); text += &encode(q, b"/?:@"); (from, text.len()) });
        let fragment = fragment.map(|f| { text.push('#'); let from = text.len(); text += &encode(f, b"/?:@"); from });
        Some(Self { text, host, path, query, fragment, port, has_user: user.is_some(), secure })
    }

    pub fn as_str(&self) -> &str { &self.text }
    pub fn host(&self) -> &str { &self.host }
    pub fn path(&self) -> &str { &self.text[self.path.0..self.path.1] }
    pub fn query(&self) -> Option<&str> { self.query.map(|(a, b)| &self.text[a..b]) }
    pub fn fragment(&self) -> Option<&str> { self.fragment.map(|a| &self.text[a..]) }
    pub fn is_secure(&self) -> bool { self.secure }

    /// 只留这几个参数，锚点去掉
    pub fn keeping(&self, query: &[&str]) -> Option<Self> { Self::web(&format!("{}{}{}", &self.text[..self.path.1], if query.is_empty() { "" } else { "?" }, query.join("&"))) }
}

/// 网站名。写着中文、日文的换成 xn-- 开头的那种
fn site(s: &str) -> Option<String> {
    if s.is_empty() { return None; }
    if s.bytes().all(is_plain) { return Some(s.into()); }
    if s.is_ascii() { return None; }
    let name = icu::ascii_host(s)?;
    name.bytes().all(is_plain).then_some(name)
}

/// 把 %XX 还原成文字。还原出来不是文字的返回空
pub fn decode(s: &str) -> Option<String> {
    if !s.contains('%') { return Some(s.into()); }
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(std::str::from_utf8(b.get(i + 1..i + 3)?).ok().filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?, 16).ok()?);
            i += 3;
        } else { out.push(b[i]); i += 1; }
    }
    String::from_utf8(out).ok()
}

/// 系统里填的代理，地址和端口。写法有“地址:端口”，也有“http=…;https=…”，各管一种
pub fn proxy(text: &str) -> Option<(String, u16)> {
    let all: Vec<&str> = text.split([';', ' ']).filter(|s| !s.is_empty()).collect();
    let one = ["https=", "http="].iter().find_map(|k| all.iter().find_map(|s| s.strip_prefix(k))).or_else(|| all.iter().find(|s| !s.contains('=')).copied())?;
    let (host, port) = one.trim_start_matches("http://").trim_end_matches('/').rsplit_once(':')?;
    Some((host.trim_matches(['[', ']']).into(), port.parse().ok()?))
}
