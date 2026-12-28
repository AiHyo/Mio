//! 一封信的正文：文字、粗体、链接和图。图在这里只记下在哪、多大，点开信才去取。
use std::collections::HashSet;
use std::sync::Arc;

use super::imap::{Part, PicturePart, Shape};
use super::picture::Size;
use super::text::{self, count, cut_prefix, is_word};
use super::web::Url;
use super::{html, mime, track};
use crate::{brands, icu};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub code: bool,
    pub link: Option<Arc<Url>>,
}

impl Run {
    pub fn new(text: impl Into<String>) -> Self { Self { text: text.into(), ..Self::default() } }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Kind {
    #[default]
    Text,
    Title,
    Item(String),
    Row,
    Button,
    Code,
    Image,
}

/// 几张图怎么排：放不下就换行；同一行的几格，隔着空；同一行的几格，原本就是一张图切开的，要接上
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Rank {
    #[default]
    Flow,
    Spread,
    Joined,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Block {
    pub kind: Kind,
    /// 表格的一行有几格，挨着的几个按钮各占一格，图没有，其余都是一格
    pub cells: Vec<Vec<Run>>,
    /// 几张图。写在文字上的只有一张，是放在前面的小图标
    pub pictures: Vec<Picture>,
    pub rank: Rank,
    /// 和上一段之间要空开。地址那样连着的几行不空
    pub apart: bool,
    pub indent: usize,
    pub quoted: bool,
    /// 比正文小的字，多半是页脚
    pub small: bool,
    /// 原本和上面隔着多高。切成几条的大图之间是零，要严丝合缝接上
    pub air: f64,
    pub(super) size: f64,
}

impl Default for Block {
    fn default() -> Self { Self { kind: Kind::Text, cells: vec![], pictures: vec![], rank: Rank::Flow, apart: true, indent: 0, quoted: false, small: false, air: 0.0, size: 16.0 } }
}

/// 并排的图之间隔这么多
pub const GAP: f64 = 8.0;

impl Block {
    pub fn text(&self) -> String {
        if self.kind == Kind::Image { return self.pictures.iter().map(|p| p.alt.as_str()).filter(|a| !a.is_empty()).collect::<Vec<_>>().join("  "); }
        self.cells.iter().map(|c| c.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("  ")
    }
    pub fn is_blank(&self) -> bool { self.text().is_empty() }

    /// 图的说明只是发件人的名字，或者写明了是商标
    pub fn names(&self, sender: &str) -> bool {
        let text = self.text().to_lowercase();
        let own = sender.to_lowercase();
        let known: HashSet<&str> = text::bits(&own).collect();
        text == own || text::bits(&text).any(|w| w == "logo") && text::bits(&text).all(|w| w == "logo" || known.contains(w))
    }

    /// 这一段里的链接实际去哪些网站
    pub fn hosts(&self) -> Vec<&str> {
        let mut seen: Vec<&str> = vec![];
        for link in self.cells.iter().flatten().map(|r| &r.link).chain(self.pictures.iter().map(|p| &p.link)).flatten() { if !seen.contains(&link.host()) { seen.push(link.host()); } }
        seen
    }

    /// 这几张图各能放多宽，和字对齐又是多宽。card 是整张卡片，inner 是和字对齐的宽度：单独一张大图占满卡片，一行好几格的一起按比例缩
    pub fn rooms(&self, card: f64, inner: f64) -> Vec<(f64, f64)> {
        if self.kind != Kind::Image { return vec![(40.0, 40.0); self.pictures.len()]; }
        let aside = self.indent.min(5) as f64 * 17.0 + if self.quoted { 12.0 } else { 0.0 };
        let inner = inner - aside;
        let card = if aside > 0.0 { inner } else { card };
        let n = self.pictures.len();
        if self.rank == Rank::Flow || n == 1 { return vec![(if n == 1 { card } else { inner }, inner); n]; }
        let known: Vec<f64> = self.pictures.iter().filter_map(|p| p.size.width.map(|w| w.min(p.size.most.unwrap_or(w)).max(1.0))).collect();
        let widths = if known.len() == n { known } else { vec![600.0; n] };
        let total: f64 = widths.iter().sum();
        let room = if self.rank == Rank::Spread { inner - GAP * (n as f64 - 1.0) } else if total < card { inner } else { card };
        let k = (room / total).min(1.0);
        // 每一条边都落在整数上，加起来才不多不少，接缝处也不会糊
        let mut edge = 0.0f64;
        widths
            .iter()
            .map(|w| {
                let from = edge.round();
                edge += w * k;
                let w = edge.round() - from;
                (w, w)
            })
            .collect()
    }
}

/// 图在哪：在网上的；信里自己带着的，先只有名字，对上号才知道是哪一块
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Web(Arc<Url>),
    Cid(String),
    Part(PicturePart),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    pub source: Source,
    pub alt: String,
    pub link: Option<Arc<Url>>,
    /// 在这封信里排第几
    pub id: usize,
    pub size: Size,
    /// 图后面原本垫着什么颜色。透明的图少了它可能看不见
    pub backdrop: Option<u32>,
}

impl Picture {
    pub fn new(source: Source) -> Self { Self { source, alt: String::new(), link: None, id: 0, size: Size::default(), backdrop: None } }
    /// 小图标，跟着字走，不单独占一行
    pub fn is_small(&self) -> bool {
        match (self.size.width, self.size.height) {
            (Some(w), h) => w <= 48.0 && h.unwrap_or(0.0) <= 64.0,
            (None, h) => h.is_some_and(|h| h <= 24.0),
        }
    }
    /// 谁来取都一样的地址。在网上、又没有这个的，取了发信人就可能知道是你
    pub fn common(&self) -> Option<Url> {
        let Source::Web(url) = &self.source else { return None };
        track::common(url, self.size.width.is_none() && self.size.height.is_none() && self.alt.is_empty() && self.link.is_none())
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Body {
    pub blocks: Vec<Block>,
    pub files: Vec<String>,
    /// 太长，后面的没拿
    pub cut: bool,
    /// 拦下的、用来知道你看没看的小图，各是哪个网站的
    pub trackers: Vec<String>,
    /// 网页里提到过的、信里自己带着的图，藏起来不显示的也算
    pub(super) named: HashSet<String>,
}

impl Body {
    /// 大约占多少内存。同一条链接只算一次
    pub fn weight(&self) -> usize {
        let mut seen = HashSet::new();
        let mut url = |u: &Arc<Url>| if seen.insert(Arc::as_ptr(u)) { u.as_str().len() } else { 0 };
        let mut sum = 0;
        for b in &self.blocks {
            for r in b.cells.iter().flatten() { sum += size_of::<Run>() + r.text.len() + r.link.as_ref().map_or(0, &mut url); }
            for p in &b.pictures { sum += size_of::<Picture>() + p.alt.len() + p.link.as_ref().map_or(0, &mut url) + match &p.source { Source::Web(u) => url(u), Source::Part(p) => p.name.len() + p.id.len(), Source::Cid(id) => id.len() }; }
        }
        sum + self.files.iter().chain(&self.trackers).chain(&self.named).map(String::len).sum::<usize>()
    }
}

/// 最多显示这么多字、这么多段、这么多张图
pub const MOST: usize = 30_000;
pub(super) const MOST_BLOCKS: usize = 800;
pub(super) const MOST_PICTURES: usize = 80;

impl Body {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for b in &self.blocks {
            let text = b.text();
            if text.is_empty() { continue; }
            if !out.is_empty() { out += if b.apart { "\n\n" } else { "\n" }; }
            if let Kind::Item(m) = &b.kind { out = out + m + " "; }
            out += &text;
        }
        out
    }

    pub fn pictures(&self) -> impl Iterator<Item = &Picture> { self.blocks.iter().flat_map(|b| &b.pictures) }
    /// 要紧的图。跟着字走的小图标不算，除非整封信只有它们
    pub fn telling(&self) -> Vec<&Picture> {
        let big: Vec<_> = self.pictures().filter(|p| !p.is_small()).collect();
        if big.is_empty() && self.blocks.iter().all(Block::is_blank) { self.pictures().collect() } else { big }
    }
    /// 要说的话主要在图里：除了页脚和按钮，没写什么字
    pub fn is_pictorial(&self) -> bool { !self.telling().is_empty() && !self.blocks.iter().any(|b| !b.small && !matches!(b.kind, Kind::Image | Kind::Button)) }

    fn letters(&self) -> usize { self.blocks.iter().filter(|b| b.kind != Kind::Image).map(|b| b.text().chars().count()).sum() }

    /// 同一段话有网页写的就用它，那才是发信人想让人看到的样子；里面几乎没有字的，才用纯文本那份
    pub fn read(shape: &Shape, body: impl Fn(&Part) -> Option<Vec<u8>>) -> Self {
        let mine: HashSet<&str> = shape.pictures.iter().filter(|p| p.size <= PicturePart::MOST).map(|p| p.id.as_str()).collect();
        let real = |p: &Picture| !p.is_small() && if let Source::Cid(id) = &p.source { mine.contains(id.as_str()) } else { true };
        let read = |parts: &[Part], room: usize| {
            let mut all = Self::default();
            for p in parts {
                let Some(bytes) = body(p) else { continue };
                let s = mime::text(&mime::decode(&bytes, &p.encoding), p.charset.as_deref());
                let left = room.saturating_sub(all.letters());
                let r = if p.html { html::read(&s, left) } else { plain(&s, p.flowed, left) };
                all.blocks.extend(r.blocks);
                all.named.extend(r.named);
                all.trackers.extend(r.trackers);
                all.cut |= r.cut || bytes.len() >= p.room();
            }
            all
        };
        let (mut me, mut room) = (Self::default(), MOST);
        for piece in &shape.pieces {
            if let Some(p) = &piece.picture { me.blocks.push(Block { kind: Kind::Image, pictures: vec![Picture::new(Source::Part(p.clone()))], air: 12.0, ..Block::default() }); continue; }
            let mut r = read(&piece.html, room);
            me.named.extend(r.named.iter().cloned());
            me.trackers.append(&mut r.trackers);
            if r.letters() < 40 && !r.pictures().any(real) {
                let other = read(&piece.plain, room);
                if other.letters() > r.letters() { r = other } else { r.cut |= other.cut }
            }
            me.cut |= r.cut;
            room = room.saturating_sub(r.letters());
            me.blocks.append(&mut r.blocks);
        }
        me.files = shape.files.clone();
        me.place(&shape.pictures);
        if me.blocks.len() > MOST_BLOCKS { me.blocks.truncate(MOST_BLOCKS); me.cut = true; }
        me
    }

    /// 网页里写着“用信里带的哪一张”，对上号。没提到过的，留在它自己的位置；当附件寄又用在正文里的，不再算附件。最后排好号，太多的不要
    fn place(&mut self, parts: &[PicturePart]) {
        let (mut used, mut n) = (HashSet::new(), 0);
        for b in &mut self.blocks {
            b.pictures.retain_mut(|p| match &p.source {
                Source::Web(_) => true,
                Source::Part(mine) => !self.named.contains(&mine.id),
                Source::Cid(id) => {
                    let Some(part) = parts.iter().find(|x| x.id == *id) else { return false };
                    used.insert(&part.number);
                    p.source = Source::Part(part.clone());
                    true
                }
            });
        }
        for p in parts.iter().filter(|p| p.attached && used.contains(&p.number)) { if let Some(i) = self.files.iter().position(|f| *f == p.name) { self.files.remove(i); } }
        for b in &mut self.blocks {
            if n + b.pictures.len() > MOST_PICTURES { b.pictures.truncate(MOST_PICTURES - n); self.cut = true; }
            for p in &mut b.pictures { p.id = n; n += 1; }
        }
        self.named = HashSet::new();
        self.blocks.retain(|b| b.kind != Kind::Image || !b.pictures.is_empty());
    }
}

// MARK: 整理文字

/// 拿一长排横线、等号当分隔的，去掉。夹在网址和单词中间的不动
pub(super) fn unruled(s: &str) -> String {
    let marks = ['-', '=', '_', '*', '~', '─', '━', '—', '#'];
    let long = |c: char| s.contains(&c.to_string().repeat(5));
    if !marks.into_iter().any(long) { return s.into(); }
    let bare = |mut w: &str| {
        if w.contains("://") || w.starts_with("www.") { return w.to_owned(); }
        for c in marks {
            let rest = w.trim_start_matches(c);
            if (w.len() - rest.len()) / c.len_utf8() > 4 { w = rest; }
            let rest = w.trim_end_matches(c);
            if (w.len() - rest.len()) / c.len_utf8() > 4 { w = rest; }
        }
        w.to_owned()
    };
    text::pieces(s).map(bare).collect::<Vec<_>>().join(" ")
}

/// 从中间断开时，最后可能是半个单词、半截网址，不要了
pub(super) fn whole(s: &str) -> &str {
    let from = s.char_indices().rev().nth(299).map_or(0, |(i, _)| i);
    s[from..].rfind(char::is_whitespace).map_or(s, |i| &s[..from + i])
}

// MARK: 链接

/// 没写成链接的网址也能点；网址太长只留网站名；写着一个网站、实际去另一个的，把实际的写出来
pub(super) fn link(runs: Vec<Run>) -> Vec<Run> {
    let (mut out, mut i) = (vec![], 0);
    while i < runs.len() {
        let Some(url) = runs[i].link.clone() else { out.extend(link_one(&runs[i])); i += 1; continue };
        // 一个链接里有粗有细，是分成几截的，合起来看才知道写的是哪个网站
        let end = runs[i..].iter().position(|r| r.link.as_ref() != Some(&url)).map_or(runs.len(), |k| i + k);
        let shown: String = runs[i..end].iter().map(|r| r.text.as_str()).collect();
        let bare = icu::trim(&shown);
        let mut some = runs[i..end].to_vec();
        let words = text::plain_words(&shown);
        let alone = words == [bare];
        if some.len() == 1 && alone && host(bare, true).is_some() { some[0].text = shown.replace(bare, &short(bare)); }
        let real = url.host();
        if words.iter().any(|w| host(w, alone).is_some_and(|h| !same(&h, real))) {
            // 是谁家的看结尾
            let tail = if real.chars().count() > 44 { format!("…{}", &real[real.char_indices().rev().nth(39).unwrap().0..]) } else { real.into() };
            some.last_mut().unwrap().text += &format!(" ({tail})");
        }
        out.append(&mut some);
        i = end;
    }
    out
}

/// 同一家的网站：一样，或者只有前半截不同。谁都能去开一个的那种，要完全一样
fn same(a: &str, b: &str) -> bool {
    let shared = ["github.io", "gitlab.io", "vercel.app", "netlify.app", "pages.dev", "workers.dev", "web.app", "firebaseapp.com", "herokuapp.com", "onrender.com", "fly.dev", "azurewebsites.net", "cloudfront.net", "amazonaws.com", "blogspot.com", "wordpress.com", "webflow.io", "notion.site", "myshopify.com", "substack.com"];
    let base = brands::base(a);
    a == b || base == brands::base(b) && !shared.contains(&base.as_str())
}

/// 从这里开始的一个网址到哪为止，连着前后的尖括号
fn address(s: &str) -> Option<(usize, usize)> {
    let head = s.starts_with('<') as usize;
    let rest = &s[head..];
    let tail = ["https://", "http://", "www."].iter().find_map(|p| cut_prefix(rest, p))?;
    let n = tail.find(|c: char| c.is_whitespace() || "<>\"'，。；！？、）】》".contains(c)).unwrap_or(tail.len());
    (n > 0).then_some((head, s.len() - tail.len() + n))
}

fn link_one(run: &Run) -> Vec<Run> {
    let s = run.text.as_str();
    if run.code || !(s.contains("://") || s.contains("www.")) { return vec![run.clone()]; }
    let plain = |t: &str| Run { text: t.into(), bold: run.bold, ..Run::default() };
    let (mut out, mut from, mut i) = (vec![], 0, 0);
    while let Some(k) = s[i..].find(|c: char| matches!(c, '<' | 'h' | 'H' | 'w' | 'W')) {
        i += k;
        let Some((head, end)) = address(&s[i..]) else { i += 1; continue };
        let (start, full) = (i, &s[i + head..i + end]);
        let after = i + end + s[i + end..].starts_with('>') as usize;
        i = after;
        // 后面跟着的标点不算网址；括号要成对的才算
        let mut site = full;
        let mut extra = site.matches(')').count() as isize - site.matches('(').count() as isize;
        while let Some(c) = site.chars().next_back().filter(|&c| ".,;:!?)]*_".contains(c) && (c != ')' || extra > 0)) {
            if c == ')' { extra -= 1; }
            site = &site[..site.len() - 1];
        }
        let Some(url) = Url::web(&if cut_prefix(site, "www.").is_some() { format!("https://{site}") } else { site.into() }) else { continue };
        if from < start { out.push(plain(&s[from..start])); }
        out.push(Run { link: Some(Arc::new(url)), ..plain(&short(site)) });
        if site.len() < full.len() { out.push(plain(&full[site.len()..])); }
        from = after;
    }
    if from < s.len() { out.push(plain(&s[from..])); }
    if out.is_empty() { vec![run.clone()] } else { out }
}

/// 这个词是个网址时，它写的是哪个网站。没写 https:// 的，单独写着就算，只要不是文件名；夹在句子里的只认常见的结尾，README.md 不是网址
pub(super) fn host(word: &str, alone: bool) -> Option<String> {
    const ENDINGS: &[&str] = &["com", "net", "org", "io", "ai", "app", "dev", "co", "me", "tv", "cn", "hk", "tw", "jp", "kr", "uk", "de", "fr", "it", "es", "eu", "us", "ca", "au", "in", "ru", "tr", "br", "ch", "nl", "se", "pl", "sg", "nz", "gov", "edu", "info", "biz", "xyz", "top", "site", "online", "shop", "store", "club", "vip", "link", "live"];
    // 只会是文件名，没有网站用它结尾
    const FILES: &[&str] = &["pdf", "txt", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv", "png", "jpg", "jpeg", "gif", "svg", "html", "htm", "js", "json", "xml", "yml", "yaml", "css", "swift", "eml", "ics", "dmg", "exe"];
    if word.len() >= 2000 || !word.contains('.') { return None; }
    let low = word.to_lowercase();
    let w = low.trim_matches(|c| !is_word(c));
    let bare = w.strip_prefix("https://").or_else(|| w.strip_prefix("http://"));
    let name = bare.unwrap_or(w).split(['/', '?', '#', ':']).next().unwrap_or("");
    let parts: Vec<&str> = name.split('.').collect();
    let last = *parts.last()?;
    if parts.len() < 2 || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b == b'-' || b.is_ascii_alphanumeric())) || last.len() < 2 || !last.bytes().all(|b| b.is_ascii_alphabetic()) { return None; }
    let known = bare.is_some() || name.starts_with("www.") || ENDINGS.contains(&last) || parts.len() > 2 && ENDINGS.contains(&parts[parts.len() - 2]);
    (known || alone && !FILES.contains(&last)).then(|| name.into())
}

pub(super) fn short(s: &str) -> String {
    let bare = cut_prefix(s, "https://").or_else(|| cut_prefix(s, "http://")).unwrap_or(s);
    let bare = cut_prefix(bare, "www.").unwrap_or(bare);
    let site = bare.split(['/', '?', '#']).next().unwrap_or("");
    let page = bare.split(['?', '#']).next().unwrap_or("");
    if count(bare) <= 42 { bare.strip_suffix('/').unwrap_or(bare).into() } else if count(page) <= 42 && count(page) > count(site) + 1 { format!("{page}…") } else { format!("{site}/…") }
}

// MARK: 纯文本

/// 有的软件在纯文本里写着“这里有张图”，去掉
fn without_pictures(s: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find('[') {
        out += &rest[..i];
        rest = &rest[i..];
        let inside = rest.strip_prefix("[image:").or_else(|| rest.strip_prefix("[cid:"));
        let end = inside.and_then(|t| t.char_indices().take(301).find(|(_, c)| matches!(c, ']' | '\n')).filter(|(_, c)| *c == ']').map(|(e, _)| rest.len() - t.len() + e + 1));
        if let Some(e) = end { rest = &rest[e..]; } else { out.push('['); rest = &rest[1..]; }
    }
    out + rest
}

/// 一条列表的开头：圆点或者编号，后面跟着空。返回开头的标记和它一共多长
fn mark(line: &str) -> Option<(&str, usize)> {
    let body = line.trim_start();
    let digits = body.chars().take_while(|c| c.is_numeric()).count();
    let n = if body.starts_with(['-', '*', '•', '–', '·']) { body.chars().next()?.len_utf8() } else {
        let d: usize = body.chars().take(digits).map(char::len_utf8).sum();
        if !(1..=2).contains(&digits) || !body[d..].starts_with(['.', ')']) { return None; }
        d + 1
    };
    let rest = body[n..].trim_start();
    (rest.len() < body.len() - n).then(|| (&body[..n], line.len() - rest.len()))
}

pub fn plain(s: &str, flowed: bool, most: usize) -> Body {
    let s = s.replace("\r\n", "\n");
    let end = s.char_indices().nth(most).map(|(i, _)| i);
    let s = without_pictures(end.map_or(s.as_str(), |i| whole(&s[..i])));
    let lines: Vec<&str> = s.split('\n').collect();
    // 很多软件把一段话按七十多格硬拆成几行，面板比那还窄，要先接回去
    let widest = lines.iter().filter(|l| !l.contains("://")).map(|l| width(l)).max().unwrap_or(0);
    let wrapped = (60..=80).contains(&widest);

    let (mut out, mut now, mut quoted, mut apart, mut before, mut sign) = (Vec::<Block>::new(), String::new(), false, true, String::new(), String::new());
    let flush = |out: &mut Vec<Block>, now: &mut String, sign: &mut String, apart: &mut bool, quoted: bool| {
        let (all, mark) = (std::mem::take(now), std::mem::take(sign));
        let text = icu::trim(&all);
        if !text.contains(|c: char| is_word(c) || text::is_symbol(c) && !"=~+|<>^`".contains(c)) { *apart |= !text.is_empty(); return; }
        out.push(Block { indent: !mark.is_empty() as usize, kind: if mark.is_empty() { Kind::Text } else { Kind::Item(mark) }, cells: vec![link(vec![Run::new(text)])], apart: *apart, quoted, ..Block::default() });
        *apart = false;
    };
    for raw in lines {
        let (mut line, mut q) = (raw, false);
        while let Some(rest) = line.strip_prefix('>') { line = rest.strip_prefix(' ').unwrap_or(rest); q = true; }
        let soft = flowed && line.ends_with(' ') && line != "-- ";
        let clean = if line == "-- " { String::new() } else { unruled(line) };
        let full = text::trim_end(&clean);
        if full.is_empty() || q != quoted { flush(&mut out, &mut now, &mut sign, &mut apart, quoted); apart = true; before.clear(); }
        quoted = q;
        if full.is_empty() { continue; }
        let mut line = full;
        if let Some((m, n)) = mark(line) { flush(&mut out, &mut now, &mut sign, &mut apart, quoted); sign = m.into(); line = &line[n..]; }
        // 整行只有一个标记，后面什么都没有
        if line.is_empty() { before = full.into(); continue; }
        if !now.is_empty() && !now.ends_with(' ') {
            let first = text::first(line, 1);
            let word = if first.is_ascii() { &line[..line.find(char::is_whitespace).unwrap_or(line.len())] } else { first };
            let joins = wrapped && width(&before) + width(word) + first.is_ascii() as usize > widest && (!first.starts_with(char::is_whitespace) || !sign.is_empty());
            now += if !joins { "\n" } else if before.chars().next_back().is_some_and(|c| c.is_ascii()) || first.is_ascii() { " " } else { "" };
        }
        now += line;
        if soft { now.push(' '); }
        before = full.into();
    }
    flush(&mut out, &mut now, &mut sign, &mut apart, quoted);
    let more = out.len() > MOST_BLOCKS;
    out.truncate(MOST_BLOCKS);
    // 单独一行“- 安娜”是署名，不是列表
    let dots: Vec<bool> = out.iter().map(|b| matches!(&b.kind, Kind::Item(m) if !m.starts_with(char::is_numeric))).collect();
    for i in 0..out.len() {
        if !dots[i] { continue; }
        let lone = out[i].kind == Kind::Item("-".into()) && !(i > 0 && dots[i - 1]) && !dots.get(i + 1).is_some_and(|d| *d);
        if lone { out[i].kind = Kind::Text; out[i].indent = 0; out[i].cells[0].insert(0, Run::new("- ")); } else { out[i].kind = Kind::Item("•".into()); }
    }
    Body { blocks: out, cut: end.is_some() || more, ..Body::default() }
}

/// 汉字占两格
fn width(s: &str) -> usize { s.chars().map(|c| if (c as u32) < 0x1100 { 1 } else { 2 }).sum() }
