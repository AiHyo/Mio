//! 看懂邮件服务器说的话。
use super::mime;
use super::text::trim;

/// 服务器回复里的一个成分
#[derive(Clone, PartialEq, Debug)]
pub enum Token {
    Atom(String),
    Bytes(Vec<u8>),
    List(Vec<Token>),
}

impl Token {
    pub fn string(&self) -> Option<String> { self.data().map(|b| String::from_utf8_lossy(b).into_owned()) }
    pub fn data(&self) -> Option<&[u8]> {
        match self {
            Self::Atom(s) => (!s.eq_ignore_ascii_case("NIL")).then_some(s.as_bytes()),
            Self::Bytes(b) => Some(b),
            Self::List(_) => None,
        }
    }
    pub fn items(&self) -> Option<&[Self]> { if let Self::List(l) = self { Some(l) } else { None } }
    fn is(&self, word: &str) -> bool { self.data().is_some_and(|d| d.eq_ignore_ascii_case(word.as_bytes())) }
    fn number(&self) -> Option<u32> { self.string()?.parse().ok() }
}

/// 服务器的一条完整回复
#[derive(Clone, PartialEq, Debug)]
pub enum Reply {
    /// 对某条命令的答复：OK、NO 或 BAD
    Done { tag: String, status: String, code: String, text: String },
    /// 主动告诉我们的事情，例如 “* 12 EXISTS”
    Note(Vec<Token>),
    /// “+”，表示可以继续了
    Ready,
}

/// 登录为什么被拒绝
#[derive(Clone, PartialEq, Debug)]
pub enum Refusal {
    WrongPassword,
    NeedsAppPassword,
    NeedsBrowser,
    /// 其他原因，附带服务器的原话
    Other(String),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Trouble {
    Refused(Refusal),
    Closed,
    Timeout,
    Garbled,
    /// 服务器对一条命令说不行
    Failed { code: String, text: String },
}

/// 把陆续到达的字节切成一条条完整回复
#[derive(Default)]
pub struct Reader {
    buffer: Vec<u8>,
    /// 前面这么多字节已经找过，没有行尾
    seen: usize,
    /// 正在等的一条，前面这么长已经齐了
    from: usize,
}

impl Reader {
    /// 一条回复最多这么长，超过说明不对劲
    pub const LIMIT: usize = 2_000_000;

    pub fn feed(&mut self, data: &[u8]) { self.buffer.extend_from_slice(data); }

    /// 太长时报错，由上层断开重连
    pub fn next(&mut self) -> Result<Option<Reply>, Trouble> {
        loop {
            if self.buffer.len() < self.from { return Ok(None); }
            let start = self.seen.max(self.from);
            let Some(end) = self.buffer[start..].windows(2).position(|w| w == b"\r\n").map(|k| start + k) else {
                self.seen = self.buffer.len().saturating_sub(1).max(self.from);
                return if self.buffer.len() > Self::LIMIT { Err(Trouble::Garbled) } else { Ok(None) };
            };
            // 行尾是 {123} 的，后面还跟着 123 个字节的内容
            if let Some(n) = literal(&self.buffer[..end]) {
                self.from = end + 2 + n;
                if self.from > Self::LIMIT { return Err(Trouble::Garbled); }
                continue;
            }
            let line: Vec<u8> = self.buffer.drain(..end + 2).take(end).collect();
            // 收过大信以后，不一直占着那么多内存
            if self.buffer.is_empty() { self.buffer = vec![]; }
            (self.seen, self.from) = (0, 0);
            return Ok(Some(Reply::read(&line)));
        }
    }
}

fn literal(line: &[u8]) -> Option<usize> {
    let body = line.strip_suffix(b"}")?;
    let n = body.iter().rev().take_while(|b| b.is_ascii_digit()).count().min(9);
    let (head, digits) = body.split_at(body.len() - n);
    if n > 0 && head.ends_with(b"{") { std::str::from_utf8(digits).ok()?.parse().ok() } else { None }
}

impl Refusal {
    /// 明确是账号或密码的问题才算拒绝。服务器忙、限流、连接太多，返回空，过一会儿再试
    pub fn judge(code: &str, text: &str) -> Option<Self> {
        let (code, s) = (code.to_uppercase(), text.to_lowercase());
        let says = |w: &[&str]| w.iter().any(|w| s.contains(w));
        let coded = |w: &[&str]| w.iter().any(|w| code.starts_with(w));
        if coded(&["UNAVAILABLE", "INUSE", "LIMIT", "OVERQUOTA", "THROTTLED", "SERVERBUG"]) { return None; }
        if says(&["application-specific"]) { return Some(Self::NeedsAppPassword); }
        if coded(&["WEBALERT"]) || says(&["web browser", "web login"]) { return Some(Self::NeedsBrowser); }
        if coded(&["AUTHENTICATIONFAILED"]) || says(&["invalid credentials", "not accepted"]) { return Some(Self::WrongPassword); }
        if coded(&["AUTHORIZATIONFAILED", "EXPIRED", "CONTACTADMIN", "PRIVACYREQUIRED"]) || says(&["not enabled", "disabled"]) { return Some(Self::Other(text.into())); }
        None
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn skip(&mut self) { while self.b.get(self.i) == Some(&b' ') { self.i += 1; } }
    fn text(&self, from: usize, to: usize) -> String { String::from_utf8_lossy(&self.b[from..to]).into_owned() }
    fn word(&mut self) -> String {
        self.skip();
        let from = self.i;
        while self.i < self.b.len() && self.b[self.i] != b' ' { self.i += 1; }
        self.text(from, self.i)
    }

    /// 剩下的是 [代码] 加说明文字
    fn rest(&mut self) -> (String, String) {
        self.skip();
        let s = self.text(self.i.min(self.b.len()), self.b.len());
        match s.strip_prefix('[').and_then(|r| r.split_once(']')) {
            Some((code, text)) => (code.into(), trim(text).into()),
            None => (String::new(), s),
        }
    }

    fn all(&mut self) -> Vec<Token> {
        let start = self.i;
        let first = self.word().to_uppercase();
        // “* OK [UIDNEXT 5] …” 和 “* BYE …” 后面是人话，不拆
        if ["OK", "NO", "BAD", "BYE", "PREAUTH"].contains(&first.as_str()) {
            let (code, text) = self.rest();
            return vec![Token::Atom(first), Token::Atom(code), Token::Bytes(text.into_bytes())];
        }
        self.i = start;
        std::iter::from_fn(|| self.token(0)).collect()
    }

    fn token(&mut self, depth: usize) -> Option<Token> {
        self.skip();
        let b = self.b;
        if self.i >= b.len() || depth >= 60 { return None; }
        match b[self.i] {
            b')' => return None,
            b'(' => {
                self.i += 1;
                let items = std::iter::from_fn(|| self.token(depth + 1)).collect();
                self.skip();
                if b.get(self.i) == Some(&b')') { self.i += 1; } else if depth + 1 >= 60 { self.i = b.len(); }
                return Some(Token::List(items));
            }
            b'"' => {
                self.i += 1;
                let mut s = vec![];
                while self.i < b.len() && b[self.i] != b'"' {
                    if b[self.i] == b'\\' && self.i + 1 < b.len() { self.i += 1; }
                    s.push(b[self.i]);
                    self.i += 1;
                }
                self.i = (self.i + 1).min(b.len());
                return Some(Token::Bytes(s));
            }
            b'{' => {
                let end = b[self.i..].iter().position(|&c| c == b'}').map(|k| self.i + k);
                if let Some(end) = end && let Some(n) = literal(&b[..=end]) && let Some(data) = b.get(end + 3..end + 3 + n) {
                    self.i = end + 3 + n;
                    return Some(Token::Bytes(data.to_vec()));
                }
            }
            _ => {}
        }
        // BODY[HEADER.FIELDS (FROM)] 方括号里可以有空格和括号
        let from = self.i;
        while self.i < b.len() && !matches!(b[self.i], b' ' | b')') && (b[self.i] != b'(' || self.i == from) {
            if b[self.i] == b'[' { while self.i < b.len() && b[self.i] != b']' { self.i += 1; } }
            if self.i < b.len() { self.i += 1; }
        }
        Some(Token::Atom(self.text(from, self.i)))
    }
}

/// FETCH 回来的各项。键一律大写
pub struct Fetched(pub Vec<(String, Token)>);
impl Fetched {
    pub fn get(&self, key: &str) -> Option<&Token> { self.0.iter().rfind(|(k, _)| k == key).map(|(_, v)| v) }
    /// 键后面还跟着别的，例如 BODY[HEADER.FIELDS (FROM)]
    pub fn starting(&self, key: &str) -> Option<&Token> { self.0.iter().find(|(k, _)| k.starts_with(key)).map(|(_, v)| v) }
}

impl Reply {
    pub fn read(line: &[u8]) -> Self {
        let mut p = Parser { b: line, i: 0 };
        match p.word().as_str() {
            "+" => Self::Ready,
            "*" => Self::Note(p.all()),
            tag => {
                let status = p.word().to_uppercase();
                let (code, text) = p.rest();
                Self::Done { tag: tag.into(), status, code, text }
            }
        }
    }

    /// “* 12 FETCH (UID 5 FLAGS (\Seen) …)” 里的各项
    pub fn fetched(&self) -> Option<Fetched> {
        let Self::Note(t) = self else { return None };
        if t.len() < 3 || !t[1].is("FETCH") { return None; }
        Some(Fetched(t[2].items()?.chunks_exact(2).filter_map(|p| Some((p[0].string()?.to_uppercase(), p[1].clone()))).collect()))
    }

    /// “* SEARCH 3 5 8”
    pub fn found(&self) -> Option<Vec<u32>> {
        let Self::Note(t) = self else { return None };
        t.first()?.is("SEARCH").then(|| t[1..].iter().filter_map(Token::number).collect())
    }

    /// “* 12 EXISTS” 的 EXISTS；“* BYE …” 的 BYE
    pub fn event(&self) -> Option<String> {
        let Self::Note(t) = self else { return None };
        t.get(if t.len() >= 2 && t[0].number().is_some() { 1 } else { 0 })?.string().map(|s| s.to_uppercase())
    }

    /// “* OK [UIDNEXT 4392]” 里某个代码的数值
    pub fn code(&self, name: &str) -> Option<u32> {
        let Self::Note(t) = self else { return None };
        if t.len() < 2 || !matches!(&t[0], Token::Atom(a) if a == "OK") { return None; }
        t[1].string()?.to_uppercase().strip_prefix(name)?.strip_prefix(' ')?.parse().ok()
    }
}

/// 邮件里的一段正文，在哪、怎么编码的
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Part {
    pub number: String,
    pub html: bool,
    pub charset: Option<String>,
    pub encoding: String,
    pub flowed: bool,
}

impl Part {
    /// 一段正文最多取这么多字节，再长的去 Gmail 里看
    pub fn room(&self) -> usize { if self.html { 300_000 } else { 100_000 } }
}

/// 信里带着的一张图是第几块、多大。attached 是当附件寄的，正文里也可能用到
#[derive(Clone, PartialEq, Debug)]
pub struct PicturePart {
    pub number: String,
    pub id: String,
    pub encoding: String,
    pub size: usize,
    pub name: String,
    pub attached: bool,
}

impl PicturePart {
    /// 比这还大的不取
    pub const MOST: usize = 16_000_000;
}

/// 一段正文。html 和 plain 是同一段话的两种写法，看一种就够：有网页的那种（里面也可能夹着纯文本），和尽量用纯文本的那种。
/// picture 是直接夹在信里的一张图，手机上发照片就是这样
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Piece {
    pub html: Vec<Part>,
    pub plain: Vec<Part>,
    pub picture: Option<PicturePart>,
}

/// 一封信由哪几块组成，从 BODYSTRUCTURE 里看出来
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shape {
    /// 从前到后的几段，多半只有一段
    pub pieces: Vec<Piece>,
    pub files: Vec<String>,
    pub pictures: Vec<PicturePart>,
}

impl Shape {
    pub fn new(t: &Token) -> Self {
        let mut me = Self::default();
        me.walk(t, "", 0);
        me
    }

    fn walk(&mut self, t: &Token, number: &str, depth: usize) {
        let Some(items) = t.items().filter(|i| !i.is_empty() && depth < 20) else { return };
        if items[0].items().is_some() { return self.several(items, number, depth); }
        if items.len() < 6 { return; }
        let (Some(kind), Some(form)) = (items[0].string().map(|s| s.to_uppercase()), items[1].string().map(|s| s.to_uppercase())) else { return };
        let here = || if number.is_empty() { "1".to_owned() } else { number.to_owned() };
        let how = items.iter().skip(7).filter_map(Token::items).find(|l| l.first().is_some_and(|f| f.is("ATTACHMENT") || f.is("INLINE")));
        let attached = how.is_some_and(|h| h[0].is("ATTACHMENT"));
        if kind == "TEXT" && (form == "PLAIN" || form == "HTML") && !attached {
            let part = Part { number: here(), html: form == "HTML", charset: param("CHARSET", &items[2]), encoding: items[5].string().unwrap_or("7bit".into()), flowed: param("FORMAT", &items[2]).is_some_and(|f| f.eq_ignore_ascii_case("flowed")) };
            self.pieces.push(if part.html { Piece { html: vec![part], ..Piece::default() } } else { Piece { plain: vec![part], ..Piece::default() } });
            return;
        }
        // 直接夹在里面转发的信。它只有一段时，那一段也要编号
        if kind == "MESSAGE" && form == "RFC822" && !attached && let Some(inner) = items.get(8).and_then(Token::items) {
            let n = here();
            let whole = inner.first().is_some_and(|f| f.items().is_some());
            return self.walk(&items[8], &if whole { n } else { n + ".1" }, depth + 1);
        }
        let name = how.and_then(|h| h.get(1)).and_then(|p| param("FILENAME", p)).or_else(|| param("NAME", &items[2])).unwrap_or_default();
        if kind == "IMAGE" && ["PNG", "JPEG", "JPG", "PJPEG", "GIF", "WEBP", "HEIC"].contains(&form.as_str()) {
            let id = items[3].string().unwrap_or_default();
            let p = PicturePart { number: here(), id: id.trim_matches(['<', '>', ' ']).into(), encoding: items[5].string().unwrap_or("base64".into()), size: items.get(6).and_then(Token::string).and_then(|s| s.parse().ok()).unwrap_or(0), name: name.clone(), attached };
            self.pictures.push(p.clone());
            if !attached { self.pieces.push(Piece { picture: Some(p), ..Piece::default() }); return; }
        }
        // 电子签名不算附件
        if !name.is_empty() && !form.contains("SIGNATURE") { self.files.push(name); }
    }

    /// 里面还有好几块的
    fn several(&mut self, items: &[Token], number: &str, depth: usize) {
        let n = items.iter().take_while(|t| t.items().is_some()).count();
        let choice = items.get(n).is_some_and(|t| t.is("ALTERNATIVE"));
        let (mut piece, mut inner, mut loose) = (Piece::default(), vec![], vec![]);
        for (i, child) in items[..n].iter().enumerate() {
            let at = if number.is_empty() { format!("{}", i + 1) } else { format!("{number}.{}", i + 1) };
            if !choice { self.walk(child, &at, depth + 1); continue; }
            // 几种写法里，越靠后的越完整
            let mut one = Self::default();
            one.walk(child, &at, depth + 1);
            self.files.append(&mut one.files);
            self.pictures.append(&mut one.pictures);
            loose.extend(one.pieces.iter().filter(|p| p.picture.is_some()).cloned());
            let parts: Vec<Part> = one.pieces.iter().flat_map(|p| if p.html.is_empty() { &p.plain } else { &p.html }).cloned().collect();
            if parts.iter().any(|p| p.html) {
                piece.html = parts;
                let both = one.pieces.iter().any(|p| !p.html.is_empty() && !p.plain.is_empty());
                inner = if both { one.pieces.iter().flat_map(|p| if p.plain.is_empty() { &p.html } else { &p.plain }).cloned().collect() } else { vec![] };
            } else if !parts.is_empty() { piece.plain = parts; }
        }
        // 这一层没有纯文本的，网页那种里面可能还包着一份
        if piece.plain.is_empty() { piece.plain = inner; }
        if piece != Piece::default() { self.pieces.push(piece); }
        self.pieces.append(&mut loose);
    }
}

/// 名字里有中文的，会写成 NAME*，或者切成几段 NAME*0、NAME*1
fn param(key: &str, t: &Token) -> Option<String> {
    let mut pieces: Vec<(u32, bool, String)> = vec![];
    for p in t.items()?.chunks_exact(2) {
        let (Some(k), Some(v)) = (p[0].string(), p[1].string()) else { continue };
        let k = k.to_uppercase();
        if k == key { return Some(mime::header(&v)); }
        if let Some(tail) = k.strip_prefix(key).and_then(|t| t.strip_prefix('*')) { pieces.push((tail[..tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len())].parse().unwrap_or(0), tail.is_empty() || tail.ends_with('*'), v)); }
    }
    // 先后看编号，不看写的顺序。第一段开头写着用的是哪种编码
    pieces.sort_by_key(|p| p.0);
    let first = pieces.first()?;
    let cut: Vec<String> = first.2.splitn(3, '\'').map(str::to_owned).collect();
    if !first.1 || cut.len() < 3 { return Some(pieces.into_iter().map(|p| p.2).collect()); }
    pieces[0].2 = cut[2].clone();
    Some(mime::text(&pieces.iter().flat_map(|(_, coded, t)| if *coded { mime::percent(t.as_bytes()) } else { t.as_bytes().to_vec() }).collect::<Vec<_>>(), Some(&cut[0])))
}
