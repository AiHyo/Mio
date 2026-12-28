//! 把邮件里的编码还原成文字：标题、发件人、正文开头的一行。看不懂就原样显示，绝不崩溃。
use super::text::{self, trim};
use crate::icu;

// MARK: 字符集

pub fn text(bytes: &[u8], charset: Option<&str>) -> String {
    let name = charset.unwrap_or("utf-8").to_lowercase();
    let name = name.split('*').find(|p| !p.is_empty()).unwrap_or("utf-8");
    let lossy = || String::from_utf8_lossy(bytes).into_owned();
    if ["utf-8", "utf8", "us-ascii", "ascii", ""].contains(&name) {
        // 正文只取开头一段，最后一个字可能被切断
        return whole(bytes, |b| std::str::from_utf8(b).ok().map(str::to_owned)).or_else(|| whole(bytes, |b| icu::decode(b, "gb18030"))).unwrap_or_else(lossy);
    }
    // 写着 gb2312 的邮件常常混着更大的字符集
    let wide = match name {
        "gb2312" | "gbk" | "x-gbk" => "gb18030",
        "ks_c_5601-1987" | "cp949" => "windows-949",
        "x-sjis" => "shift_jis",
        "iso-8859-1" => "windows-1252",
        n => n,
    };
    whole(bytes, |b| icu::decode(b, wide)).unwrap_or_else(lossy)
}

/// 末尾缺几个字节也能解
fn whole(bytes: &[u8], read: impl Fn(&[u8]) -> Option<String>) -> Option<String> { (0..=bytes.len().min(3)).find_map(|cut| read(&bytes[..bytes.len() - cut])) }

// MARK: 传输编码

pub fn base64(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for &b in bytes {
        let v = match b {
            b'A'..=b'Z' => b - 65,
            b'a'..=b'z' => b - 71,
            b'0'..=b'9' => b + 4,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    out
}

pub fn to_base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0, |n, b| n << 8 | *b as usize) << (8 * (3 - c.len()));
        for k in 0..4 { out.push(if k <= c.len() { LETTERS[n >> (18 - 6 * k) & 63] as char } else { '=' }); }
    }
    out
}

/// 标题里用下划线代替空格，正文里没有这条
pub fn quoted(b: &[u8], header: bool) -> Vec<u8> {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'=' {
            if i + 2 < b.len() && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) { out.push(h << 4 | l); i += 3; continue; }
            if b.get(i + 1) == Some(&10) { i += 2; continue; }
            if b.get(i + 1..i + 3) == Some(b"\r\n") { i += 3; continue; }
            if i + 2 >= b.len() { break; }
        }
        out.push(if header && b[i] == b'_' { b' ' } else { b[i] });
        i += 1;
    }
    out
}

pub fn decode(bytes: &[u8], encoding: &str) -> Vec<u8> {
    match encoding.to_ascii_lowercase().as_str() {
        "base64" => base64(bytes),
        "quoted-printable" => quoted(bytes, false),
        _ => bytes.to_vec(),
    }
}
pub fn percent(bytes: &[u8]) -> Vec<u8> { quoted(&bytes.iter().map(|&b| if b == b'%' { b'=' } else { b }).collect::<Vec<_>>(), false) }

// MARK: 标题和发件人

/// 折成几行的接回一行
fn unfold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, line) in s.replace("\r\n", "\n").split('\n').enumerate() {
        if i > 0 { out.push(' '); }
        out += if i > 0 { line.trim_start_matches([' ', '\t']) } else { line };
    }
    out
}

/// 从这里开始的一段 =?字符集?写法?内容?=，返回三样和它有多长
fn coded(s: &str) -> Option<(&str, u8, &str, usize)> {
    let rest = s.strip_prefix("=?")?;
    let a = rest.find('?').filter(|&a| a > 0 && !rest[..a].contains(char::is_whitespace))?;
    let kind = *rest.as_bytes().get(a + 1)?;
    let data = rest.get(a + 2..)?.strip_prefix('?')?;
    let end = data.find('?')?;
    (b"bBqQ".contains(&kind) && data[end..].starts_with("?=")).then(|| (&rest[..a], kind, &data[..end], 2 + a + 3 + end + 2))
}

/// 还原 =?utf-8?B?…?= 这种写法。相邻的几段先拼字节再解码，因为有的软件会把一个字切成两段。
pub fn header(raw: &str) -> String {
    let s = unfold(raw);
    let (mut out, mut run, mut set, mut end, mut i) = (String::new(), vec![], String::new(), 0, 0);
    let flush = |out: &mut String, run: &mut Vec<u8>, set: &str| if !run.is_empty() { *out += &text(run, Some(set)); run.clear(); };
    while let Some(k) = s[i..].find("=?") {
        let from = i + k;
        let Some((charset, kind, data, length)) = coded(&s[from..]) else { i = from + 1; continue };
        let (gap, name) = (&s[end..from], charset.to_lowercase());
        let blank = gap.chars().all(char::is_whitespace);
        if run.is_empty() || name != set || !blank {
            flush(&mut out, &mut run, &set);
            if out.is_empty() || !blank || set.is_empty() { out += gap; }
        }
        set = name;
        run.extend(if kind | 32 == b'b' { base64(data.as_bytes()) } else { quoted(data.as_bytes(), true) });
        i = from + length;
        end = i;
    }
    flush(&mut out, &mut run, &set);
    out += &s[end..];
    trim(&out).into()
}

/// 收到的头部字节：正常是 ASCII，也有直接写 UTF-8 或国标的
pub fn header_bytes(b: &[u8]) -> String { header(&text(b, None)) }

/// “"名字" <a@b.com>” 拆成名字和地址。没有名字的用地址。
pub fn sender(raw: &str) -> (String, String) {
    let s: Vec<char> = unfold(raw).chars().collect();
    let (mut name, mut address, mut note) = (String::new(), String::new(), String::new());
    let (mut quote, mut angle, mut depth, mut i) = (false, false, 0, 0);
    while i < s.len() {
        let c = s[i];
        if c == '\\' && i + 1 < s.len() && (quote || depth > 0) {
            i += 1;
            if depth > 0 { note.push(s[i]) } else { name.push(s[i]) }
        } else if quote {
            if c == '"' { quote = false } else { name.push(c) }
        } else if depth > 0 {
            match c { ')' => depth -= 1, '(' => depth += 1, _ => note.push(c) }
        } else if angle {
            if c == '>' { break } else { address.push(c) }
        } else {
            match c {
                '"' => quote = true,
                '(' => depth = 1,
                '<' => angle = true,
                ',' => if !trim(&name).is_empty() { break },
                _ => name.push(c),
            }
        }
        i += 1;
    }
    let (mut address, mut name) = (trim(&address).to_owned(), trim(&name).to_owned());
    // 引号没关上之类的坏格式，直接找尖括号里的地址
    if address.is_empty() && let Some((from, inside)) = angled(&name) { address = inside.into(); name.truncate(from); }
    if address.is_empty() && name.contains('@') { address = name; name = note; }
    let name = header(&name);
    let name = trim(name.trim_matches(|c: char| matches!(c, '"' | '\'' | ' ' | '\t') || !matches!(c, '\n'..='\r') && c.is_whitespace()));
    (if name.is_empty() { address.clone() } else { name.into() }, address.to_lowercase())
}

/// 第一处 <a@b>，返回它从哪开始、里面写了什么
fn angled(s: &str) -> Option<(usize, &str)> {
    s.match_indices('<').find_map(|(i, _)| {
        let rest = &s[i + 1..];
        let inside = &rest[..rest.find(|c: char| c == '<' || c == '>' || c.is_whitespace())?];
        let at = inside.char_indices().skip(1).any(|(k, c)| c == '@' && k + 1 < inside.len());
        (at && rest[inside.len()..].starts_with('>')).then_some((i, inside))
    })
}

/// 从一组头部字段里取一个
pub fn field(name: &str, head: &[u8]) -> Option<Vec<u8>> {
    let mut out: Option<Vec<u8>> = None;
    for line in head.split_inclusive(|&b| b == b'\n') {
        if matches!(line[0], b' ' | b'\t') { if let Some(o) = &mut out { o.extend(line); } continue; }
        if out.is_some() { break; }
        if let Some(c) = line.iter().position(|&b| b == b':') && line[..c].eq_ignore_ascii_case(name.as_bytes()) { out = Some(line[c + 1..].to_vec()); }
    }
    out
}

// MARK: 一行摘要

pub fn snippet(bytes: &[u8], encoding: &str, charset: Option<&str>, html: bool) -> String {
    let mut s = text(&decode(bytes, encoding), charset);
    if html { s = strip(&s); }
    let (mut out, mut space, mut length, mut before) = (String::new(), false, 0, None);
    let mut skip = 0;
    for (i, c) in s.char_indices() {
        if i < skip { continue; }
        // 网址占地方，又说明不了什么
        if matches!(c, '[' | 'h' | 'w') && let Some(n) = address(&s[i..]) { skip = i + n; space = !out.is_empty(); continue; }
        // 广告邮件用一串看不见的字符占位
        if text::is_ignorable(c) || matches!(c, '\u{FFFD}' | '\u{2800}') { continue; }
        if c.is_whitespace() || c.is_control() { space = !out.is_empty(); continue; }
        if space { out.push(' '); space = false; length += 1; before = Some(' '); }
        out.push(c);
        if !text::follows(c, before.replace(c)) { length += 1; }
        if length >= 160 { break; }
    }
    out.trim_start_matches(|c: char| "-=_*>|•·".contains(c) || c.is_whitespace()).into()
}

/// 从这里开始的一个网址有多长，前面的方括号也算
fn address(s: &str) -> Option<usize> {
    let rest = s.strip_prefix('[').unwrap_or(s);
    let tail = ["https://", "http://", "www."].iter().find_map(|p| rest.strip_prefix(p))?;
    let n = tail.find(char::is_whitespace).unwrap_or(tail.len());
    (n > 0).then_some(s.len() - tail.len() + n)
}

/// 从 i 开始是不是写着这几个词之一，后面没有别的字母
fn word(b: &[u8], i: usize, names: &[&'static str]) -> Option<&'static str> { names.iter().copied().find(|n| b.get(i..i + n.len()).is_some_and(|h| h.eq_ignore_ascii_case(n.as_bytes())) && !b.get(i + n.len()).is_some_and(|&c| c.is_ascii_alphanumeric() || c == b'_' || c >= 128)) }

/// </style > 这样的结尾在哪，返回它后面的位置
fn ending(b: &[u8], from: usize, name: &str) -> Option<usize> {
    (from..b.len()).find_map(|k| {
        let after = b[k..].strip_prefix(b"</").filter(|t| t.get(..name.len()).is_some_and(|h| h.eq_ignore_ascii_case(name.as_bytes()))).map(|t| &t[name.len()..])?;
        let gap = after.iter().take_while(|c| c.is_ascii_whitespace()).count();
        (after.get(gap) == Some(&b'>')).then(|| k + 2 + name.len() + gap + 1)
    })
}

/// 每遇到一处要去掉的，换成一个空格。find 返回这一处到哪为止
fn without(s: &str, mut find: impl FnMut(&str, usize) -> Option<usize>) -> String {
    let (mut out, mut from) = (String::with_capacity(s.len()), 0);
    let mut i = 0;
    while let Some(k) = s[i..].find('<') {
        i += k;
        let Some(end) = find(s, i) else { i += 1; continue };
        out = out + &s[from..i] + " ";
        (i, from) = (end, end);
    }
    out + &s[from..]
}

/// 去掉网页的标签和不显示的部分，只求一行摘要，不讲究。正文只拿了开头一段，后面断在哪都有可能
fn strip(html: &str) -> String {
    let mut endless = vec![];
    let s = without(html, |s, i| {
        let name = word(s.as_bytes(), i + 1, &["head", "style", "script", "title"]).filter(|n| !endless.contains(n))?;
        let end = ending(s.as_bytes(), i, name);
        if end.is_none() { endless.push(name); }
        end
    });
    let mut open = false;
    let s = without(&s, |s, i| {
        let rest = s[i..].strip_prefix("<!--").filter(|_| !open)?;
        let end = rest.find("-->").map(|k| i + 4 + k + 3);
        open = end.is_none();
        end
    });
    let s = without(&s, |s, i| word(s.as_bytes(), i + 1, &["style", "script", "head"]).map(|_| s.len()));
    entities(&without(&s, |s, i| Some(s[i..].find('>').map_or(s.len(), |k| i + k + 1))))
}

const NAMED: &[(&str, &str)] = &[
    ("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("trade", "™"), ("hellip", "…"), ("mdash", "—"), ("ndash", "–"), ("lsquo", "‘"), ("rsquo", "’"), ("sbquo", "‚"), ("ldquo", "“"), ("rdquo", "”"), ("bdquo", "„"), ("bull", "•"), ("euro", "€"), ("zwnj", "\u{200C}"), ("zwj", "\u{200D}"),
    ("ensp", " "), ("emsp", " "), ("thinsp", " "), ("larr", "←"), ("rarr", "→"), ("uarr", "↑"), ("darr", "↓"), ("lsaquo", "‹"), ("rsaquo", "›"), ("check", "✓"), ("minus", "−"), ("ne", "≠"), ("le", "≤"), ("ge", "≥"), ("infin", "∞"), ("hearts", "♥"), ("oelig", "œ"), ("OElig", "Œ"), ("scaron", "š"), ("Scaron", "Š"),
];
/// 从 160 号字符开始，一个挨一个
const LATIN: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml";
/// 128 到 159 号，标准里没有字，浏览器都按 Windows 的老编码显示，邮件里的引号常这样写
const OLD: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ'];

fn letter(n: Option<u32>) -> Option<char> { n.and_then(|n| if (128..160).contains(&n) { Some(OLD[n as usize - 128]) } else { char::from_u32(n) }) }
fn named(key: &str) -> Option<char> { NAMED.iter().find(|(k, _)| *k == key).and_then(|(_, v)| v.chars().next()).or_else(|| LATIN.split(' ').position(|k| k == key).and_then(|i| char::from_u32(160 + i as u32))) }

pub fn entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out += &rest[..amp];
        rest = &rest[amp + 1..];
        let key = text::first(rest, 11).split_once(';').map(|(k, _)| k);
        let value = key.and_then(|key| match key.strip_prefix('#') {
            Some(n) => letter(n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())),
            None => named(key).or_else(|| named(&key.to_lowercase())),
        });
        if let Some(c) = value { out.push(c); rest = &rest[key.unwrap().len() + 1..]; } else { out.push('&'); }
    }
    out + rest
}
