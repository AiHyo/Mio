//! 把网页写的邮件变成一段段文字和图。不联网，也不执行任何东西；写坏的、后面被截掉的也照样读。
use std::collections::HashSet;
use std::sync::Arc;

use super::body::{Block, Body, Kind, MOST_BLOCKS, MOST_PICTURES, Picture, Rank, Run, Source, link, unruled, whole};
use super::picture::{Size, site};
use super::text::{self, count, cut_prefix, is_word};
use super::web::{Url, decode};
use super::{mime, track};
use crate::icu;

#[derive(Clone)]
struct Style {
    hidden: bool,
    bold: bool,
    code: bool,
    pre: bool,
    quoted: bool,
    link: Option<Arc<Url>>,
    lists: usize,
    size: f64,
    backdrop: Option<u32>,
}
impl Default for Style {
    fn default() -> Self { Self { hidden: false, bold: false, code: false, pre: false, quoted: false, link: None, lists: 0, size: 16.0, backdrop: None } }
}

/// 开着的标签。below 是关上时下面要空多高，tall 是写明的高度，里面什么都没有时才算；pad 是表格给每一格留的边，wide 是左右留着边，above 是进这一格之前已经空了多高
#[derive(Default)]
struct Open {
    name: String,
    style: Style,
    count: i64,
    own: bool,
    button: bool,
    below: f64,
    tall: f64,
    pad: f64,
    above: f64,
    wide: bool,
    made: usize,
}

/// 一行有哪几格。air 是有东西的格子下面还空着多高，bare 是空格子撑开的高度，spread 是格子之间隔着空
#[derive(Default)]
struct Row {
    cells: Vec<Vec<Block>>,
    air: f64,
    bare: f64,
    spread: bool,
}

struct Attrs(Vec<(String, String)>);
impl Attrs {
    fn get(&self, key: &str) -> Option<&str> { self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()) }
}

struct Reader<'a> {
    s: &'a str,
    most: usize,
    i: usize,
    open: Vec<Open>,
    total: usize,
    made: usize,
    cut: bool,
    runs: Vec<Run>,
    first: Style,
    space: bool,
    mark: Option<String>,
    apart: bool,
    /// 这一段里有字，不只是标点
    worded: bool,
    /// 这一行里已经有的图；一共有几张；上一段之后已经空了多高
    shots: Vec<Picture>,
    photos: usize,
    air: f64,
    /// 每进一个格子就另起一叠，出来时交给它所在的那一行
    pile: Vec<Vec<Block>>,
    rows: Vec<Row>,
    /// 样式表里写着不显示的类，写成 .a 或 span.a
    gone: HashSet<String>,
    /// 已经知道后面再也找不到结尾的标签，免得每次都从头找到尾
    endless: HashSet<String>,
    named: HashSet<String>,
    trackers: Vec<String>,
}

/// 只要前面这么多字
pub fn read(html: &str, most: usize) -> Body {
    let mut t = Reader {
        s: html, most, i: 0, open: vec![], total: 0, made: 0, cut: false, runs: vec![], first: Style::default(), space: false, mark: None, apart: true, worded: false, shots: vec![], photos: 0, air: 0.0,
        pile: vec![vec![]], rows: vec![], gone: HashSet::new(), endless: HashSet::new(), named: HashSet::new(), trackers: vec![],
    };
    t.walk();
    Body { blocks: rank(t.pile.swap_remove(0)), cut: t.cut, named: t.named, trackers: t.trackers, ..Body::default() }
}

/// 字比正文大不少的是标题，小不少的是页脚。正文多大，看哪种字号的字最多
fn rank(mut blocks: Vec<Block>) -> Vec<Block> {
    let mut weight: Vec<(f64, usize)> = vec![];
    for b in blocks.iter().filter(|b| b.kind != Kind::Image) {
        let n = count(&b.text());
        if let Some(w) = weight.iter_mut().find(|w| w.0 == b.size) { w.1 += n } else { weight.push((b.size, n)) }
    }
    let usual = weight.iter().max_by(|a, b| a.1.cmp(&b.1).then(a.0.total_cmp(&b.0))).map_or(16.0, |w| w.0).max(14.0);
    for b in blocks.iter_mut().filter(|b| b.kind != Kind::Image) {
        if b.kind == Kind::Text && b.size >= 17.0 && b.size >= usual * 1.25 && count(&b.text()) <= 90 { b.kind = Kind::Title; }
        b.small = b.size < 14.0 && b.size <= usual * 0.87;
    }
    blocks
}

const VOID: &[&str] = &["img", "br", "hr", "input", "meta", "link", "area", "base", "col", "embed", "source", "track", "wbr", "param"];
const BLOCKS: &[&str] = &[
    "address", "article", "aside", "blockquote", "body", "caption", "center", "dd", "div", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "html", "li", "main", "nav", "ol", "p", "pre", "section", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "ul",
];
/// 没写外边距时，上下默认空着一行的
const SPACED: &[&str] = &["blockquote", "dl", "figure", "h1", "h2", "h3", "h4", "h5", "h6", "ol", "p", "pre", "ul"];
const WALLS: &[&str] = &["td", "th", "table"];
fn is_loose(name: &str) -> bool { SPACED.contains(&name) || matches!(name, "section" | "table") }
fn is_cell(name: &str) -> bool { matches!(name, "td" | "th") }
fn heading(name: &str) -> Option<f64> { [("h1", 32.0), ("h2", 24.0), ("h3", 18.7), ("h4", 16.0), ("h5", 14.0), ("h6", 13.0)].iter().find(|(n, _)| *n == name).map(|(_, s)| *s) }
/// 要给人看的。只有一条竖线、一排横杠的，是用来隔开的
fn is_telling(c: char) -> bool { is_word(c) || text::is_symbol(c) && !"=~+|<>^`".contains(c) }

impl Reader<'_> {
    // MARK: 逐个标签读

    fn walk(&mut self) {
        let s = self.s;
        let b = s.as_bytes();
        while self.i < b.len() && !self.cut {
            let i = self.i;
            let next = b.get(i + 1).copied().unwrap_or(0);
            if b[i] != b'<' {
                self.i = s[i..].find('<').map_or(b.len(), |k| i + k);
                self.write(&mime::entities(&s[i..self.i]));
            } else if b[i..].starts_with(b"<!--") {
                self.i = s[i + 4..].find("-->").map_or(b.len(), |k| i + k + 7);
            } else if next == b'!' || next == b'?' {
                self.i = s[i..].find('>').map_or(b.len(), |k| i + k + 1);
            } else if next == b'/' || next.is_ascii_alphabetic() {
                let Some((name, a)) = self.tag() else { break };
                if next == b'/' { self.end(&name) } else { self.begin(&name, &a) }
            } else { self.write("<"); self.i += 1; }
        }
        while !self.open.is_empty() { self.pop(); }
        self.flush(false);
    }

    /// 从 from 往后找结束的标签，不分大小写
    fn find(&self, name: &str, from: usize) -> Option<usize> {
        let b = self.s.as_bytes();
        let mut i = from;
        while let Some(k) = self.s[i..].find("</") {
            i += k;
            if b.get(i + 2..i + 2 + name.len()).is_some_and(|h| h.eq_ignore_ascii_case(name.as_bytes())) { return Some(i); }
            i += 2;
        }
        None
    }

    /// 读一个标签，停在它后面。没写完就断了的，返回空
    fn tag(&mut self) -> Option<(String, Attrs)> {
        let (s, b) = (self.s, self.s.as_bytes());
        let skip = |i: &mut usize, more: u8| while *i < b.len() && (b[*i] <= 32 || b[*i] == more) { *i += 1 };
        let word = |i: &mut usize, stops: &[u8]| { let from = *i; while *i < b.len() && b[*i] > 32 && !stops.contains(&b[*i]) { *i += 1; } &s[from..*i] };
        let mut i = self.i + if b[self.i + 1] == b'/' { 2 } else { 1 };
        // 没有这么长的标签；不截短，后面拿它和一堆名字比来比去会很慢
        let name: String = word(&mut i, b"/>").chars().take(20).collect::<String>().to_lowercase();
        let mut a: Vec<(String, String)> = vec![];
        let found = loop {
            skip(&mut i, b'/');
            if i >= b.len() { break None; }
            if b[i] == b'>' { i += 1; break Some(()); }
            let key = word(&mut i, b"=>/").to_lowercase();
            skip(&mut i, 0);
            if i >= b.len() { break None; }
            let mut value = "";
            if b[i] == b'=' {
                i += 1;
                skip(&mut i, 0);
                if i >= b.len() { break None; }
                if b[i] == b'"' || b[i] == b'\'' {
                    let Some(n) = s[i + 1..].find(b[i] as char) else { i = b.len(); break None };
                    value = &s[i + 1..i + 1 + n];
                    i += n + 2;
                } else { value = word(&mut i, b">"); }
                if a.iter().any(|(k, _)| *k == key) { continue; }
            } else if key.is_empty() { i += 1; continue; } else if let Some(old) = a.iter_mut().find(|(k, _)| *k == key) { old.1.clear(); continue; }
            if a.len() < MOST_KEYS || USED.contains(&key.as_str()) { a.push((key, value.into())); }
        };
        self.i = i;
        found.map(|()| (name, Attrs(a)))
    }

    fn begin(&mut self, name: &str, a: &Attrs) {
        match name {
            "br" => return self.newline(),
            "hr" => { self.flush(false); self.apart = true; return; }
            "img" => return self.picture(a),
            "script" | "style" | "title" => {
                let e = self.find(name, self.i).unwrap_or(self.s.len());
                if name == "style" { self.learn(&self.s[self.i..e]); }
                self.i = e;
                return;
            }
            "svg" | "math" | "template" | "select" | "textarea" if !self.endless.contains(name) => {
                if let Some(e) = self.find(name, self.i) { self.i = e; return; }
                self.endless.insert(name.into());
            }
            "li" => self.close(&["li"], &["ul", "ol", "table"]),
            "dt" | "dd" => self.close(&["dt", "dd"], &["dl", "table"]),
            "tr" => self.close(&["tr"], &["table"]),
            "td" | "th" => self.close(&["td", "th"], &["tr", "table"]),
            "a" => self.close(&["a"], WALLS),
            _ => {}
        }
        if VOID.contains(&name) || self.open.len() >= 300 { return; }

        let css = Css::new(a.get("style"));
        let mut st = self.style().clone();
        st.hidden = st.hidden || self.hides(name, a, &css);
        if let Some(h) = heading(name) { st.size = h; st.bold = true; }
        match name {
            "b" | "strong" | "th" => st.bold = true,
            "code" | "tt" | "kbd" | "samp" => st.code = true,
            "pre" => { st.pre = true; st.code = true; }
            "blockquote" => st.quoted = true,
            "ul" | "ol" => st.lists += 1,
            "small" => st.size *= 0.83,
            "font" => if let Some(n) = a.get("size").and_then(|s| s.parse::<usize>().ok()).filter(|n| (1..=7).contains(n)) { st.size = [10.0, 13.0, 16.0, 18.0, 24.0, 32.0, 48.0][n - 1]; },
            "a" => st.link = a.get("href").and_then(|h| Url::web(&mime::entities(h))).map(Arc::new),
            _ => {}
        }
        if let Some(w) = css.get("font-weight") { st.bold = w == "bold" || w == "bolder" || w.parse::<i64>().unwrap_or(0) >= 600; }
        if let Some(f) = css.get("font-size").or_else(|| css.get("font").and_then(size_in_font)) { st.size = size(f, st.size); }
        if let Some(w) = css.get("white-space") { st.pre = w.starts_with("pre"); }
        if let Some(c) = css.color().or_else(|| color(a.get("bgcolor"))) { st.backdrop = Some(c); }

        let shown = css.get("display").unwrap_or("");
        let is_block = BLOCKS.contains(&name);
        let button = name == "a" && st.link.is_some() && css.is_padded() as u8 + css.is_filled() as u8 + shown.ends_with("block") as u8 > 1;
        let own = is_block || button || shown == "block" || shown == "table";
        if own {
            if is_block && name != "table" { self.close(&["p"], WALLS); }
            self.flush(false);
            if is_loose(name) || button { self.apart |= st.lists < 2; }
        }
        // 不在表格里的格子，当普通的一段
        let real = if self.rows.is_empty() && (is_cell(name) || name == "tr") { "div" } else { name };
        let mut o = Open { name: real.into(), style: st, own, button, ..Open::default() };
        match real {
            "ol" => o.count = a.get("start").and_then(|s| s.parse::<i64>().ok()).map_or(1, |n| n.clamp(0, 9999)) - 1,
            "li" => if let Some(list) = self.open.iter_mut().rfind(|o| o.name == "ul" || o.name == "ol") {
                list.count += 1;
                self.mark = if css.is_bare() { None } else if list.name == "ol" { Some(format!("{}.", list.count)) } else { Some("•".into()) };
            },
            "table" => { self.rows.push(Row::default()); o.pad = px(a.get("cellpadding")).unwrap_or(0.0); }
            "td" | "th" => { self.pile.push(vec![]); self.apart = true; o.above = self.air; }
            _ => {}
        }
        if own {
            // 没写内边距的格子，用表格统一给的；没写外边距的段落，默认空一行
            let pad = if is_cell(real) && !css.has_padding() { self.open.iter().rfind(|o| o.name == "table").map_or(0.0, |o| o.pad) } else { 0.0 };
            let usual = if SPACED.contains(&name) { 14.0 } else { 0.0 };
            self.air += css.edge(0, usual) + pad;
            o.below = css.edge(2, usual) + pad;
            o.wide = pad + css.edge(1, 0.0) + css.edge(3, 0.0) > 0.0;
            o.tall = css.px("height").or_else(|| px(a.get("height"))).unwrap_or(0.0);
            o.made = self.made;
        }
        self.open.push(o);
    }

    /// 图只记下在哪、多大。小得看不见的，是用来追踪的，或者只是撑个空当，都不要
    fn picture(&mut self, a: &Attrs) {
        let (css, st) = (Css::new(a.get("style")), self.style().clone());
        let src = mime::entities(a.get("src").unwrap_or(""));
        let src = icu::trim(&src);
        let own = cut_prefix(src, "cid:").filter(|t| !t.is_empty()).map(|t| decode(t).unwrap_or_else(|| t.into()));
        if let Some(own) = &own { self.named.insert(own.clone()); }
        // 宽度写成百分之几的，按邮件通常的 600 宽来算
        let w = css.px("width").or_else(|| px(a.get("width"))).or_else(|| share(css.get("width").or_else(|| a.get("width"))).map(|k| k * 600.0));
        let h = css.px("height").or_else(|| px(a.get("height")));
        let (most, tallest) = (css.px("max-width"), css.px("max-height"));
        let alt = icu::words(&mime::entities(a.get("alt").unwrap_or("")));
        let alt = text::first(&alt, 200);
        let tiny = [w, most, h, tallest].into_iter().flatten().any(|v| v <= 2.0);
        let vague = w.is_none() && h.is_none() && st.link.is_none();
        let mute = vague && alt.is_empty();
        let unseen = st.hidden || self.hides("img", a, &css);
        if (tiny || unseen || vague && self.photos <= MOST_PICTURES) && let Some(url) = site(src) && track::spies(&url, tiny || unseen && mute, !alt.is_empty()) {
            self.trackers.push(url.host().into());
            if !tiny { return; }
        }
        if unseen || self.photos > MOST_PICTURES { return; }
        if tiny { if let Some(h) = h && h > 2.0 { self.air += h; } return; }
        // 又细又长的，是用图拼的边框
        if let (Some(w), Some(h)) = (w, h) && w <= 12.0 && h > w * 3.0 { return; }
        // 网页邮箱把表情换成了小图，换回来
        if !alt.is_empty() && count(alt) <= 3 && alt.chars().all(|c| c as u32 > 0xFF) && alt.contains(text::is_emoji) { return self.write(alt); }
        let source = if let Some(own) = own { Source::Cid(own) } else if let Some(url) = site(src) { Source::Web(Arc::new(url)) } else {
            // 地址不能用的，和浏览器一样显示它自带的说明
            if alt.contains(char::is_alphabetic) && !alt.contains('.') { self.flush(false); self.write(alt); self.flush(false); }
            return;
        };
        let p = Picture {
            alt: if alt.contains(is_word) { alt.into() } else { String::new() },
            link: st.link.clone(),
            size: Size { width: w, height: h, most, tallest, free: css.get("height") == Some("auto") },
            backdrop: st.backdrop,
            ..Picture::new(source)
        };
        if !self.runs.is_empty() {
            // 前面只有一条竖线、一个点的，是用来隔开的；夹在一行字中间的小图标不要，别把话断开
            if !self.worded { self.runs.clear(); self.space = false; } else if p.is_small() { return; } else { self.flush(false); }
        }
        if self.shots.is_empty() { self.first = st; }
        self.photos += 1;
        self.shots.push(p);
    }

    fn hides(&self, name: &str, a: &Attrs, css: &Css) -> bool {
        a.get("hidden").is_some() || css.get("display") == Some("none") || css.get("visibility") == Some("hidden") || css.get("mso-hide") == Some("all") || css.get("opacity") == Some("0") || css.get("max-height").is_some_and(is_zero)
            || !self.gone.is_empty() && a.get("class").is_some_and(|c| c.split_whitespace().any(|c| self.gone.contains(&format!(".{c}")) || self.gone.contains(&format!("{name}.{c}"))))
    }

    /// 只看最外层的规则。写在 @media 里的是给手机的，不算
    fn learn(&mut self, css: &str) {
        let b = css.as_bytes();
        let (mut depth, mut head, mut body, mut k) = (0, vec![], vec![], 0);
        while k < b.len() {
            let c = b[k];
            k += 1;
            if c == b'/' && b.get(k) == Some(&b'*') {
                while k + 1 < b.len() && &b[k..k + 2] != b"*/" { k += 1; }
                k = (k + 2).min(b.len());
            } else if c == b'{' { depth += 1 } else if c == b'}' {
                depth = if depth > 0 { depth - 1 } else { 0 };
                if depth > 0 { continue; }
                if Css::new(Some(&String::from_utf8_lossy(&body))).get("display") == Some("none") {
                    for one in String::from_utf8_lossy(&head).split(',') {
                        if let Some((tag, class)) = icu::trim(one).split_once('.') && tag.chars().all(char::is_alphabetic) && class.chars().all(|c| is_word(c) || c == '-' || c == '_') { self.gone.insert(format!("{}.{class}", tag.to_lowercase())); }
                    }
                }
                head.clear();
                body.clear();
            } else if depth == 0 { head.push(c) } else if depth == 1 { body.push(c) }
        }
    }

    fn end(&mut self, name: &str) {
        if name == "p" && !self.open.iter().any(|o| o.name == "p") { self.flush(false); self.apart = true; return; }
        self.close(&[name], if name == "table" { &[] } else if is_cell(name) || name == "tr" || name == "tbody" { &["table"] } else { WALLS });
    }

    fn close(&mut self, names: &[&str], stop: &[&str]) {
        for k in (0..self.open.len()).rev() {
            let name = self.open[k].name.as_str();
            if names.contains(&name) { while self.open.len() > k { self.pop(); } return; }
            if stop.contains(&name) { return; }
        }
    }

    fn pop(&mut self) {
        let e = self.open.pop().unwrap();
        if e.own {
            self.flush(e.button);
            if is_loose(&e.name) || e.button { self.apart |= e.style.lists < 2; }
            self.air += if e.made == self.made { e.below.max(e.tall) } else { e.below };
        }
        match e.name.as_str() {
            "td" | "th" => {
                let cell = self.pile.pop().unwrap();
                let row = self.rows.last_mut().unwrap();
                row.spread |= cell.is_empty() || e.wide;
                if cell.is_empty() { row.bare = row.bare.max(self.air); } else { row.cells.push(cell); row.air = row.air.max(self.air); }
                self.air = e.above;
            }
            "tr" => self.lay_row(),
            "table" => { self.lay_row(); self.rows.pop(); self.apart = true; }
            "li" => self.mark = None,
            _ => {}
        }
    }

    /// 每格都只有一句短话的，是账单明细那样的数据；其余的表格只是用来排版，拆开按顺序放
    fn lay_row(&mut self) {
        let row = std::mem::take(self.rows.last_mut().unwrap());
        let mut cells = row.cells;
        if cells.is_empty() { self.air = self.air.max(row.bare); return; }
        self.air = row.air;
        self.apart = true;
        let art: Vec<bool> = cells.iter().map(|c| c.iter().all(|b| b.kind == Kind::Image)).collect();
        let Some(words) = art.iter().position(|a| !a) else {
            // 一格一张图的，几张并排；一格里有好几张的，一格一格往下排
            if !cells.iter().all(|c| c.len() == 1 && c[0].pictures.len() == 1) { return self.stack(cells); }
            let n = cells.len();
            let mut all = cells.into_iter().flatten();
            let mut b = all.next().unwrap();
            b.pictures.extend(all.flat_map(|c| c.pictures));
            if n > 1 { b.rank = if !row.spread { Rank::Joined } else if n > 12 { Rank::Flow } else { Rank::Spread }; }
            return self.put(b);
        };
        // 文字左边的小图标跟着那段文字，别处的小图标不要，大图放在文字前面或后面。这样去掉图以后，剩下的还能看出是不是账单明细
        let (mut icon, mut before, mut after) = (None, vec![], vec![]);
        let mut texts = vec![];
        for (k, cell) in cells.drain(..).enumerate() {
            if !art[k] { texts.push(cell); continue; }
            let one = if cell[0].pictures.len() == 1 { Some(cell[0].pictures[0].clone()) } else { None };
            let big: Vec<Block> = cell.into_iter().filter(|b| !b.pictures.iter().all(Picture::is_small)).collect();
            if !big.is_empty() { if k < words { before.extend(big) } else { after.extend(big) } } else if k < words && one.is_some() { icon = one; }
        }
        let mut cells = texts;
        for b in before { self.put(b); }
        if icon.is_some() && cells[0][0].pictures.is_empty() && cells[0][0].kind == Kind::Text { cells[0][0].pictures = icon.into_iter().collect(); }
        let size = |c: &[Block]| count(&c[0].text());
        let plain = cells.iter().all(|c| c.len() == 1 && c[0].kind == Kind::Text && !c[0].text().contains('\n'));
        let top = self.pile.last_mut().unwrap();
        if cells.len() == 2 && cells[0].len() == 1 && size(&cells[0]) <= 3 && cells[1][0].kind == Kind::Text && size(&cells[1]) > 20 {
            let mark = cells[0][0].text();
            let mut list = cells.pop().unwrap();
            list[0].kind = Kind::Item(mark);
            list[0].pictures.clear();
            for b in &mut list { b.indent += 1; }
            top.append(&mut list);
        } else if plain && (2..=4).contains(&cells.len()) && cells[1..].iter().all(|c| size(c) <= 40) && size(&cells[0]) <= 90 {
            let largest = cells.iter().map(|c| c[0].size).fold(0.0, f64::max);
            let mut all = cells.into_iter().flatten();
            let mut b = all.next().unwrap();
            b.cells.extend(all.map(|c| c.cells.into_iter().next().unwrap()));
            b.kind = Kind::Row;
            b.size = largest;
            b.apart = top.last().is_none_or(|l| l.kind != Kind::Row);
            top.push(b);
        } else { self.stack(cells); }
        for b in after { self.put(b); }
    }

    /// 并排的几格改成从上往下放，格与格之间空开
    fn stack(&mut self, cells: Vec<Vec<Block>>) {
        for (k, cell) in cells.into_iter().enumerate() { for (j, mut b) in cell.into_iter().enumerate() { if k > 0 && j == 0 { b.air = b.air.max(10.0); } self.put(b); } }
    }

    /// 放到最后。挨着的几个按钮、几个小图标，并成一排
    fn put(&mut self, b: Block) {
        let top = self.pile.last_mut().unwrap();
        if let Some(last) = top.last_mut().filter(|l| l.kind == b.kind && l.quoted == b.quoted && l.indent == b.indent) {
            if b.kind == Kind::Button && last.cells.len() < 9 { last.cells.extend(b.cells); return; }
            if b.kind == Kind::Image && b.pictures.iter().chain(&last.pictures).all(Picture::is_small) { last.pictures.extend(b.pictures); last.rank = Rank::Flow; return; }
        }
        top.push(b);
    }

    // MARK: 写字

    fn style(&self) -> &Style {
        static PLAIN: std::sync::LazyLock<Style> = std::sync::LazyLock::new(Style::default);
        self.open.last().map_or(&PLAIN, |o| &o.style)
    }

    fn write(&mut self, text: &str) {
        let st = self.style().clone();
        if st.hidden || st.size < 3.0 { return; }
        let clean = if st.pre { text.to_owned() } else { unruled(text) };
        let mut out = String::new();
        for c in clean.chars() {
            if self.total + self.space as usize >= self.most { self.cut = true; out.truncate(whole(&out).len()); break; }
            if st.pre && matches!(c, '\n' | ' ' | '\t') { if !out.is_empty() || !self.runs.is_empty() { out.push(c); self.total += 1; } continue; }
            if c.is_whitespace() || c.is_control() { self.space = true; continue; }
            // 广告邮件用一串看不见的字符占位。表情里连接几个图形的那几个字符要留着
            if text::is_ignorable(c) || matches!(c, '\u{2800}' | '\u{FFFC}' | '\u{FFFD}') { if matches!(c, '\u{200D}' | '\u{FE0F}' | '\u{FE0E}') && !self.space && !out.is_empty() { out.push(c); self.total += 1; } continue; }
            if self.space {
                self.total += 1;
                if !out.is_empty() { out.push(' '); } else if let Some(last) = self.runs.last_mut().filter(|l| !l.text.ends_with('\n')) { if last.link.is_none() { last.text.push(' '); } else if st.link.is_none() { out = " ".into(); } else { self.runs.push(Run::new(" ")); } }
                self.space = false;
            }
            out.push(c);
            self.total += 1;
        }
        if out.is_empty() { return; }
        // 前面有大图，或者有一排图标的，图自成一段；只有一个小图标的，跟着这段字
        if self.runs.is_empty() { if self.shots.len() > 1 || self.shots.first().is_some_and(|p| !p.is_small()) { self.flush(false); } self.first = st.clone(); }
        self.worded |= out.contains(is_telling);
        if let Some(last) = self.runs.last_mut().filter(|l| l.bold == st.bold && l.code == st.code && l.link == st.link) { last.text += &out; } else { self.runs.push(Run { text: out, bold: st.bold, code: st.code, link: st.link }); }
    }

    fn newline(&mut self) {
        if self.style().hidden { return; }
        let pre = self.style().pre;
        match self.runs.last_mut() {
            None if self.shots.is_empty() => { self.apart = true; self.air += 14.0; }
            None => self.flush(false),
            Some(last) if !pre && last.text.ends_with('\n') => { self.flush(false); self.apart = true; }
            Some(last) => { last.text.push('\n'); self.space = false; self.total += 1; }
        }
    }

    fn flush(&mut self, button: bool) {
        let (mut runs, shots) = (std::mem::take(&mut self.runs), std::mem::take(&mut self.shots));
        self.space = false;
        self.worded = false;
        while let Some(last) = runs.last_mut() {
            last.text.truncate(last.text.trim_end().len());
            if !last.text.is_empty() { break; }
            runs.pop();
        }
        let first = &self.first;
        let mut b = Block { apart: self.apart, indent: first.lists, quoted: first.quoted, air: self.air, ..Block::default() };
        if !runs.iter().any(|r| r.text.contains(is_telling)) {
            if shots.is_empty() { self.cut |= self.made >= MOST_BLOCKS; return; }
            b.kind = Kind::Image;
            b.pictures = shots;
        } else {
            let short = count(&runs.iter().map(|r| r.text.as_str()).collect::<String>()) <= 40 && !runs.iter().any(|r| r.text.contains('\n'));
            b.kind = if first.pre && first.code { Kind::Code } else if button { if short { Kind::Button } else { Kind::Text } } else if let Some(m) = &self.mark { Kind::Item(m.clone()) } else { Kind::Text };
            b.size = first.size;
            b.cells = vec![link(runs)];
            if b.kind == Kind::Text { b.pictures = shots; }
            self.mark = None;
        }
        self.put(b);
        self.apart = false;
        self.air = 0.0;
        self.made += 1;
        self.cut |= self.made >= MOST_BLOCKS;
    }
}

/// 一个标签上写了这么多项以后，只留用得到的。没有谁会写这么多，全留着只会拖慢
const MOST_KEYS: usize = 300;
const USED: [&str; 41] = [
    "alt", "background", "background-color", "bgcolor", "border", "border-bottom", "border-left", "border-right", "border-top", "cellpadding", "class", "display", "font", "font-size", "font-weight", "height", "hidden", "href", "list-style", "list-style-type", "margin", "margin-bottom", "margin-left", "margin-right", "margin-top",
    "max-height", "max-width", "mso-hide", "opacity", "padding", "padding-bottom", "padding-left", "padding-right", "padding-top", "size", "src", "start", "style", "visibility", "white-space", "width",
];

/// 写在标签上的样式，只看用得到的几项
struct Css(Vec<(String, String)>);

impl Css {
    fn new(s: Option<&str>) -> Self {
        let mut all: Vec<(String, String)> = vec![];
        for d in mime::entities(s.unwrap_or("")).to_lowercase().split(';').filter(|d| !d.is_empty()) {
            // 开头就是冒号的，冒号不算
            let Some((k, v)) = d.trim_start_matches(':').split_once(':').filter(|(k, v)| !k.is_empty() && !v.is_empty()) else { continue };
            let (k, v) = (icu::trim(k), icu::trim(&v.replace("!important", "")).to_owned());
            if let Some(old) = all.iter_mut().find(|(o, _)| o == k) { old.1 = v } else if all.len() < MOST_KEYS || USED.contains(&k) { all.push((k.into(), v)) }
        }
        Self(all)
    }

    fn get(&self, key: &str) -> Option<&str> { self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()) }
    fn px(&self, key: &str) -> Option<f64> { px(self.get(key)) }
    fn has_padding(&self) -> bool { self.0.iter().any(|(k, _)| k.starts_with("padding")) }
    fn is_padded(&self) -> bool { self.0.iter().any(|(k, v)| k.starts_with("padding") && !is_zero(v)) }
    fn is_filled(&self) -> bool { self.0.iter().any(|(k, v)| (k == "background" || k == "background-color" || k.starts_with("border")) && !["none", "0", "transparent", "inherit", "0px"].contains(&v.as_str())) }
    fn is_bare(&self) -> bool { ["list-style", "list-style-type"].iter().any(|k| self.get(k).is_some_and(|v| v.starts_with("none"))) }
    /// 背景色。写成一张图加一个颜色的，只要颜色
    fn color(&self) -> Option<u32> { color(self.get("background-color").or_else(|| self.get("background"))) }

    /// 一边空着多少：内边距加外边距，没写外边距就按 usual。side 照样式里的写法，0 到 3 是上、右、下、左
    fn edge(&self, side: usize, usual: f64) -> f64 {
        let one = |kind: &str| {
            if let Some(v) = self.get(&format!("{kind}{}", ["-top", "-right", "-bottom", "-left"][side])) { return Some(px(Some(v)).unwrap_or(0.0)); }
            let v: Vec<&str> = self.get(kind)?.split(' ').filter(|p| !p.is_empty()).collect();
            // 少写的，和对面那边一样
            let k = if side < v.len() { side } else if side == 3 && v.len() > 1 { 1 } else { 0 };
            v.get(k).map(|p| px(Some(p)).unwrap_or(0.0))
        };
        one("padding").unwrap_or(0.0) + one("margin").unwrap_or(usual)
    }
}

/// 写明了长度的才算，百分之几、auto 都不算
fn px(v: Option<&str>) -> Option<f64> {
    let v = text::trim(v?);
    if !v.starts_with(|c: char| c.is_numeric() || c == '.') || v.ends_with('%') { return None; }
    Some(size(&v.to_lowercase(), 16.0)).filter(|n| n.is_finite()).map(|n| n.min(5000.0))
}
fn share(v: Option<&str>) -> Option<f64> { v?.strip_suffix('%')?.parse::<f64>().ok().map(|n| n.clamp(1.0, 100.0) / 100.0) }

fn color(v: Option<&str>) -> Option<u32> {
    let v = v?.to_lowercase();
    if let Some((_, rest)) = v.split_once('#') {
        let hex: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
        return match hex.len() {
            6 => u32::from_str_radix(&hex, 16).ok(),
            3 => u32::from_str_radix(&hex.chars().flat_map(|c| [c, c]).collect::<String>(), 16).ok(),
            _ => None,
        };
    }
    if let Some((_, rest)) = v.split_once("rgb") {
        let n: Vec<f64> = rest.split(|c: char| !c.is_numeric() && c != '.').filter(|p| !p.is_empty()).take(4).filter_map(|p| p.parse().ok()).collect();
        return if n.len() < 3 || n.len() == 4 && n[3] == 0.0 { None } else { Some(n[..3].iter().fold(0, |all, c| all << 8 | c.min(255.0) as u32)) };
    }
    match &v[..v.find(|c: char| !c.is_alphabetic()).unwrap_or(v.len())] {
        "white" => Some(0xFFFFFF),
        "black" => Some(0),
        _ => None,
    }
}

fn digits(v: &str) -> &str { &v[..v.find(|c: char| !c.is_numeric() && c != '.').unwrap_or(v.len())] }
fn is_zero(v: &str) -> bool { digits(v).chars().all(|c| c == '0' || c == '.') && v.starts_with(char::is_numeric) }

/// “bold 14px/20px Arial” 里的 14px
fn size_in_font(v: &str) -> Option<&str> { v.split([' ', '/']).find(|p| p.starts_with(char::is_numeric) && !p.ends_with(char::is_numeric)) }

fn size(v: &str, base: f64) -> f64 {
    let head = digits(v);
    let unit = &v[head.len()..];
    let Ok(n) = head.parse::<f64>() else {
        return [("xx-small", 9.0), ("x-small", 10.0), ("small", 13.0), ("medium", 16.0), ("large", 18.0), ("x-large", 24.0), ("xx-large", 32.0)].iter().find(|(k, _)| *k == v).map_or(base, |(_, n)| *n);
    };
    if unit.starts_with("pt") { n * 4.0 / 3.0 } else if unit.starts_with("em") { n * base } else if unit.starts_with("rem") { n * 16.0 } else if unit.starts_with('%') { n / 100.0 * base } else { n }
}
