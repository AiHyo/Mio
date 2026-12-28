//! 邮件的题目和答案
use super::{Dice, or_nil};
use mio_core::mail::body::{Block, Body, Kind, Picture, Rank, Source, plain};
use mio_core::mail::imap::{Part, PicturePart, Reader, Shape};
use mio_core::mail::picture::{Order, Size, site};
use mio_core::mail::web::Url;
use mio_core::mail::{Letter, html, mime, track};
use mio_core::day::Day;
use mio_core::money;
use mio_core::subscription::{Cycle, Subscription};

const SAY: &[&str] = &[
    "你好", "账单已出", "Invoice #42", "Pay now", "Total", "$10.90", "￥3,482.15", "续费失败", "a", "-----", "------------", "=====", "|", "·", "•", "—", "🎂", "🇨🇳🇯🇵🇺🇸", "👨‍👩‍👧", "❤️", "★★★★☆", "→", "&nbsp;", "&amp;", " &zwnj;", "&#8203;", "&#x4F60;", "&copy;", "&unknown;", "&#146;", "& ", " \u{200C}\u{34F}", "\u{3000}", "\u{A0}", "\u{AD}", "\n", "  ", "\t",
    "https://example.com/a?b=1", "www.example.com/x", "https://docs.example.com/a/very/long/path/that/goes/on/and/on?t=0123456789", "paypal.com", "PayPal.com", "README.md", "amazon.com.py", "(https://e.com/a_(b)).", " https://例子.com/账单 ", "e\u{301}", "ß", "İ", "日本語", "한국어", "字", "很长的一句话，写着这个月的账单已经出来了，请在月底之前付清，不然就停掉", "Thanks for being a customer, your plan renews next month.", "[image: logo]", "[cid:a@x]", "1.", "2)", "- ", "* ", "> ", "x_____y", "www. ", "<", ">", "a < b",
];
const LINKS: &[&str] = &["https://example.com/x", "http://paypa1.example.net/x", "https://www.paypal.com", " https://e.com/a b ", "javascript:alert(1)", "mailto:a@b.com", "//e.com/x", "https://bob.github.io", "https://accounts.google.com/a?b=1&amp;c=2", "HTTPS://Example.COM", "#top", "", "https://e.com:8443/x", "https://a.very.long.name.of.a.site.that.goes.on.and.on.example.org/"];
const PICS: &[&str] = &[
    "https://e.com/a.png", "https://e.com/b.jpg?w=600", "http://e.com/c.gif", "//cdn.e.com/d.png", "cid:a@x", "CID:b%40x", "cid:none", "cid:", "a.jpg", "data:image/png;base64,AAAA", "https://e.com/wf/open?u=1", "https://e.com/pixel.gif", "https://t.e.com/beacon/a", "https://e.com/spacer.gif", "https://192.168.1.1/a.png", "https://e.com/imp?e=me@example.com", "https://e.com/a b.png",
    "https://e.com/open/9f8e7d6c-1234-5678-9abc-def012345678.gif", "https://avatars.githubusercontent.com/u/9919?s=40&amp;v=4", "https://e.com/t/AbC12dEfGh34IjKlMn.gif",
];
const STYLES: &[&str] = &[
    "display:none", "display:block", "display:inline-block", "padding:0", "padding:8px", "padding:20px 0 10px", "padding:10px 24px", "padding-top:32px", "margin:0", "margin:16px 0", "margin-bottom:1em", "margin: 0 auto", "background:#000", "background-color:#4184F3", "background:url(x) #fff", "background-color:rgb(1, 2,3)", "background:rgba(1,2,3,0)", "background:white",
    "border:1px solid #ccc", "border:none", "font-size:24px", "font-size:11px", "font-size:0", "font-size:2em", "font-size:80%", "font-size:large", "font-size:12pt", "font:bold 14px/20px Arial", "font-weight:bold", "font-weight:600", "font-weight:normal", "white-space:pre-wrap", "white-space:normal", "visibility:hidden", "mso-hide:all", "opacity:0", "opacity:0.5", "max-height:0",
    "max-height:80px", "max-width:200px", "max-width:100%", "width:300px", "width:50%", "height:auto", "height:20px", "width:1px", "list-style:none", "color:red !important", "DISPLAY: NONE", "display:none!important", ":x", "a:b:c",
];
const TAGS: &[&str] = &["div", "div", "p", "p", "span", "b", "strong", "i", "font", "h1", "h3", "h6", "center", "ul", "ol", "li", "blockquote", "pre", "code", "small", "section", "a", "a", "table", "tr", "td", "th", "tbody", "dl", "dd", "svg", "select", "x-y", "DIV", "article", "title"];
const SPLIT: &[&str] = &["<table>", "<tr>", "<td", "<div", "<a href=https://e.com/?", "<img src=https://e.com/", "<img src=cid:a", "<img", "<li>", "<ol start=", "</td>", "</table>", "</div>", "</a>", "<b>", "<style>.a{", "display:none", "}", "</style>", " class=a", " style=\"", " width=", " height=", " alt=", "width:", "font-size:", "padding:", "1e400", "-1px", "nan", " 50% ", "600", "0", "\"", "'", ">", " ", "\n", "render?auto", "open", "a.png", "&", "&#xD800;", "&nbsp;", "\0", "🐱", "字", "https://e.com/", "<!--", "-->", "logo", "</p>", "<br>", "<hr/>", "<script>", "</script>", "<title>", "=", "/"];
const PATH: &[&str] = &[
    "a.png", "hero.png", "logo@2x.png", "open", "track", "pixel.gif", "o.gif", "wf", "beacon", "images", "9f8e7d6c-1234-5678-9abc-def012345678.png", "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d", "gAAx7Kq2mTzR9wVbYc4LhPnQe8sJdFuXo3iWkZr6HvMtBy1CaNfE5GjUlSpD0", "me@example.com", "me%2540example.com", "photo.jpg!small", "photo.jpg@640w_400h_1c.webp", "width=600,format=auto", "uid=4711", "4711",
    "open-9f8e7d6c-abcd.gif", "email_open_log.php", "Newsletter-December-2026-Header.png", "%E5%9B%BE.png", "%zz", "x6ZC1VfwQSczKhp5fkRu_newbg_07.gif", "qr", "spacer.gif", "render", "image", "u", "s", "1x1.gif", "a.PNG", "3o7TKSjRrfIPjeiVyM", "e", "t", "%2F", "½", "图",
];
const QUERY: &[&str] = &["w=600", "width=alice", "h=1234567", "v=1700000000", "v=dQw4w9WgXcQ", "t=1a2b3c", "utm_source=mail", "auto=compress,format", "format=webp", "fm=png", "f=4711", "s=40", "s=ab12cd34ef56", "id=5", "u=1", "name=small", "name=a.png", "name=Alice", "itok=AbCd1234", "itok=1a2b3c4d5e6f", "x-oss-process=image/resize,m_lfit,w_600/format,webp", "imageView2/1/w/200/h/200", "auto", "1700000000", "alice", "ssl=1", "rdr=true", "_=", "resize=600%2C400", "=", "size=me@example.com", "q=½", "%zz=1", "cb=", "e=me%40example.com", "dpr=2", "ext"];
const HOSTS: &[&str] = &["e.com", "track.e.com", "www.e.com", "mmbiz.qpic.cn", "lh3.googleusercontent.com", "ci3.googleusercontent.com", "i.scdn.co", "images.unsplash.com", "avatars.githubusercontent.com", "files.stripe.com", "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d1a2b3c4d.e.com", "pub-1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d.r2.dev", "E.Com", "xn--fsqu00a.com", "例子.com"];
const HEADERS: &[&str] = &["=?utf-8?B?5L2g5aW9?=", "=?UTF-8?q?Caf=C3=A9_au?=", "=?gb2312?B?xOO6ww==?=", "=?iso-2022-jp?B?GyRCRnxLXBsoQg==?=", "=?big5?B?p0GmbQ==?=", "=?euc-kr?B?vsiz5w==?=", "=?x-unknown?Q?abc?=", "=?utf-8?B?5L2g", "=?utf-8?B?5L2?=", "=?utf-8?Q?=E4=BD?=", "=?iso-8859-1?Q?=A35?=", "=?a b?Q?x?=", "=?utf-8?X?x?=", "=?", "?=", "Re:", "Hello", "\"", "\"Chase, Inc.\"", "<a@b.com>", "<A@B.com", "a@b.com", ",", "(Bob)", "(", ")", "\\", "\\\"", " ", " ", "\r\n ", "\r\n\t", "\t", "你好", "'x'", "<", ">", "<a b@c>", "\u{A0}", "é"];

/// 用各种老字符集写的话
const OLD: &[(&str, &str)] = &[
    ("gb18030", "c4fab5c4d5cbb5a5d2d1b3f6a3acc7ebb0b4cab1b8b6bfee20a3a4333030"), ("gb18030", "b06cc6b1a2e39534b235"),
    ("big5", "b162b3e6a477b2a3a5cda141bdd0a662a4eba9b3ab65a549b24d204e5424333030"), ("big5", "b17aaabab56fb2bc"),
    ("shift_jis", "82b290bf8b818be08a7a82cc82a8926d82e782b920c3bdc4"), ("shift_jis", "93fa967b20414243208c888dcf"),
    ("euc-jp", "a4b4c0c1b5e1b6e2b3dba4cea4aac3cea4e9a4bb208ec38ebd8ec4"), ("euc-jp", "c6fccbdc2041424320b7e8bad1"),
    ("euc-kr", "bec8b3e7c7cfbcbcbfe420c3bbb1b8bcad20313030"), ("euc-kr", "b0e1c1a620bdc7c6d0"),
    ("iso-2022-jp", "1b24422434404135613662335b244e242a434e2469243b1b2842"), ("iso-2022-jp", "1b2442467c4b5c1b284220414243201b244237683a511b2842"),
    ("windows-1251", "d1f7b8f220b93432209720eeefebe0f2e0"),
    ("koi8-r", "f3dea3d420dac120cdc5d3d1c3"),
    ("iso-8859-1", "436166e920a33520fc626572"),
    ("windows-1252", "93436166e9942080352096206f6b"),
];

fn style(d: &mut Dice) -> String {
    let n = d.to(4);
    if n == 0 { return String::new(); }
    let q = d.pick(&["\"", "'"]);
    format!(" style={q}{}{q}", (0..n).map(|_| d.pick(STYLES)).collect::<Vec<_>>().join(d.pick(&[";", "; "])))
}
fn image(d: &mut Dice) -> String {
    let mut s = format!("<img src='{}'", d.pick(PICS));
    if d.one_in(2) { s += d.pick(&[" width=600", " width=200", " width=24 height=24", " width=1 height=1", " width='50%'", " width=\"100%\"", " height=40", " width=600 height=200", " width=8 height=300", " width=2", " width=140px height=40", " height=20 width=1", " width=1e9", " width=.5"]); }
    if d.one_in(3) { s += d.pick(&[" alt='全场五折'", " alt='logo.png'", " alt=''", " alt='🎂'", " alt='🇨🇳🇯🇵🇺🇸'", " alt='Acme Logo'", " alt='&nbsp;a  b&amp;'", " alt=★", " alt=❤️"]); }
    if d.one_in(20) { s += " hidden"; }
    s + &if d.one_in(3) { style(d) } else { String::new() } + ">"
}
fn node(d: &mut Dice, depth: i64, out: &mut String) {
    if out.len() > 6000 { return; }
    match d.to(if depth > 6 { 4 } else { 12 }) {
        0 | 1 => for _ in 0..1 + d.to(3) { *out += d.pick(SAY); if d.one_in(2) { out.push(' '); } },
        2 => *out += &image(d),
        3 => *out += d.pick(&["<br>", "<br/>", "<hr>", "<!-- 注 -->", "<!--[if mso]><p>x</p><![endif]-->", "\n", "</p>", "</div>", "</td>", "<wbr>", "<td>", "<li>", "<script>var a='<b>';</script>", "<style>.g{display:none} b.g2 , .g3{color:red;display : none} @media x{.a{display:none}}</style>", "<p>", "</a>"]),
        4 | 5 => {
            // 表格：一行几格，每格放些东西
            *out += "<table";
            if d.one_in(3) { *out += d.pick(&[" cellpadding=0", " cellpadding=5", " width=700", " bgcolor=#ffffff"]); }
            *out += ">";
            for _ in 0..1 + d.to(3) {
                *out += "<tr>";
                for _ in 0..1 + d.to(4) { *out += d.pick(&["<td", "<td", "<td", "<th"]); *out += &if d.one_in(2) { style(d) } else { String::new() }; if d.one_in(8) { *out += " height=30"; } *out += ">"; for _ in 0..d.to(3) { node(d, depth + 2, out); } if !d.one_in(8) { *out += "</td>"; } }
                if !d.one_in(6) { *out += "</tr>"; }
            }
            if !d.one_in(10) { *out += "</table>"; }
        }
        6 => {
            *out += &format!("<a href=\"{}\"{}>", d.pick(LINKS), style(d));
            for _ in 0..1 + d.to(2) { node(d, depth + 1, out); }
            if !d.one_in(12) { *out += "</a>"; }
        }
        _ => {
            let tag = d.pick(TAGS);
            *out += &format!("<{tag}{}", style(d));
            if d.one_in(6) { *out += d.pick(&[" class=g", " class='x g2'", " class=g3", " hidden", " size=4", " size=1", " start=3", " start=-5", " height=20", " bgcolor=red", " bgcolor=\"#abc\"", " a = b", " x='", " class"]); }
            *out += ">";
            for _ in 0..d.to(4) { node(d, depth + 1, out); }
            if !d.one_in(10) { *out += &format!("</{tag}>"); }
        }
    }
}
fn page(d: &mut Dice) -> String {
    let mut s = String::new();
    if d.one_in(4) { for _ in 0..d.to(50) { s += d.pick(SPLIT); } } else { for _ in 0..1 + d.to(6) { node(d, 0, &mut s); } }
    s
}
fn letter(d: &mut Dice) -> String {
    let n = 1 + d.to(12);
    (0..n).map(|_| format!("{}{}", d.say(SAY, 8, &["", " ", " "]), d.pick(&["\n", "\n", "\r\n", "\n\n", " \n"]))).collect::<String>()
        // Mac 把跟在空格后面看不见的字符和空格算作一个字，有的地方会多去掉一点，看上去没有分别
        .replace("\u{200C}\u{34F}", "\u{200B}")
}
fn address(d: &mut Dice) -> String {
    let mut s = format!("{}{}", d.pick(&["https://", "https://", "https://", "http://", "//", "ftp://", " https://"]), d.pick(HOSTS));
    if d.one_in(20) { s += d.pick(&[":443", ":8443", "@x"]); }
    for _ in 0..d.to(5) { let most = d.pick(&[1, 1, 1, 2]); s = s + "/" + &d.say(PATH, most, &["-", "_", ".", ""]); }
    for i in 0..d.to(4) { s = s + d.pick(if i == 0 { &["?"] } else { &["&", "&", "&&", ";"] }) + d.pick(QUERY); }
    if d.one_in(12) { s += d.pick(&["#top", "#", "#a?b"]); }
    // 又有转写过的、又有没转写的，Mac 会把转写过的再转一遍，和浏览器不同，不出这种题
    if s.is_ascii() && !s.contains("%zz") { s } else { s.replace("%zz", "¿").replace('%', "").replace('¿', "%zz") }
}
/// 服务器说的一封信由哪几块组成
fn structure(d: &mut Dice, depth: i64, out: &mut String) {
    let params = |d: &mut Dice| d.pick(&["NIL", "(\"CHARSET\" \"UTF-8\")", "(\"charset\" \"gb2312\")", "(\"CHARSET\" \"utf-8\" \"FORMAT\" \"flowed\")", "(\"NAME\" \"a.png\")", "(\"name\" \"=?utf-8?B?5Y+R56WoLnBkZg==?=\")", "(\"NAME*0*\" \"utf-8''%E8%B4%A6\" \"NAME*1*\" \"%E5%8D%95.pdf\")", "(\"name*1\" \"b\" \"name*0\" \"a\")", "(\"NAME*\" \"gb18030'zh'%C4%E3\")", "(\"NAME\")", "()"]);
    if depth < 5 && !d.one_in(3) {
        out.push('(');
        for _ in 0..1 + d.to(3) { structure(d, depth + 1, out); }
        *out += d.pick(&[" \"ALTERNATIVE\"", " \"ALTERNATIVE\"", " \"MIXED\"", " \"RELATED\"", " \"alternative\" NIL", ""]);
        return out.push(')');
    }
    let kind = d.pick(&["\"TEXT\" \"PLAIN\"", "\"TEXT\" \"HTML\"", "\"text\" \"html\"", "\"IMAGE\" \"PNG\"", "\"IMAGE\" \"JPEG\"", "\"IMAGE\" \"TIFF\"", "\"APPLICATION\" \"PDF\"", "\"APPLICATION\" \"PKCS7-SIGNATURE\"", "\"MESSAGE\" \"RFC822\"", "\"TEXT\" \"CALENDAR\"", "NIL NIL"]);
    *out += &format!("({kind} {} {} NIL {} {}", params(d), d.pick(&["NIL", "\"<a@x>\"", "\"<b@x>\""]), d.pick(&["\"BASE64\"", "\"7BIT\"", "\"QUOTED-PRINTABLE\"", "NIL"]), d.pick(&["100", "900", "20000000", "-5", "NIL"]));
    if kind.contains("RFC822") { *out += " (NIL)"; structure(d, depth + 1, out); *out += " 20"; }
    if d.one_in(2) { *out += d.pick(&[" 2 NIL NIL NIL", " NIL (\"ATTACHMENT\" (\"FILENAME\" \"c.png\")) NIL", " NIL (\"INLINE\" NIL) NIL", " NIL (\"attachment\" NIL)", " 9 NIL (\"INLINE\" (\"FILENAME*\" \"utf-8''%E5%9B%BE.png\"))"]); }
    out.push(')');
}
fn reply(d: &mut Dice) -> Vec<u8> {
    if d.one_in(5) { return d.say(&["* ", "A1 ", "OK ", "NO ", "[UIDNEXT 5] ", "[UIDVALIDITY 4294967296]", "12 ", "EXISTS", "SEARCH 1 2 x 3", "FETCH ", "(", ")", "UID 5 ", "\"a\\\"b\" ", "{3}\r\nabc", "{0}\r\n", "FLAGS (\\Seen)", "BODY[HEADER.FIELDS (FROM)] ", "NIL ", "BYE ", "+", "\r\n", "\r\n", " ", "[", "]", "{x}", "你"], 12, &[""]).into_bytes(); }
    let head = format!("From: {}\r\nSubject: {}\r\n\r\n", d.say(HEADERS, 5, &["", " "]), d.say(HEADERS, 5, &["", " "]));
    let mut s = format!("* 12 FETCH (UID 4392 X-GM-THRID {} INTERNALDATE \"{}\" FLAGS ({}) BODYSTRUCTURE ", d.pick(&["1278455344230334865", "99999999999999999999", "NIL"]), d.pick(&["17-Jul-2026 02:44:25 -0700", " 1-Jan-2027 00:00:00 +0000", "31-Feb-2027 23:59:60 +0530", "1-xyz-2027 00:00:00 +0000", "05-dec-2026 1:2:3", "05-Dec-2026 01:02:03 Z"]), d.pick(&["\\Seen", "\\seen \\Flagged", "", "$X"]));
    structure(d, 0, &mut s);
    s += &format!(" BODY[HEADER.FIELDS (FROM SUBJECT)] {{{}}}\r\n{head})\r\n", head.len());
    s.into_bytes()
}

const KEYS: &[(&str, &[u8])] = &[("\\", b"\\\\"), ("\"", b"\\\""), ("\n", b"\\n"), ("\r", b"\\r"), ("\t", b"\\t")];
fn json(s: &str) -> String { let mut out = String::from("\""); for c in s.chars() { match KEYS.iter().find(|(k, _)| k.starts_with(c)) { Some((_, v)) => out += std::str::from_utf8(v).unwrap(), None if (c as u32) < 32 => out += &format!("\\u{:04x}", c as u32), None => out.push(c) } } out + "\"" }
fn unjson(s: &str) -> String { serde_json::from_str(s).unwrap() }
fn hex(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }
fn unhex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }

pub fn case(d: &mut Dice) -> String {
    match d.to(10) {
        0..=2 => format!("H\t{}", json(&page(d))),
        3 => format!("T\t{}\t{}", d.to(2), json(&letter(d))),
        4 => format!("K\t{}", json(&address(d))),
        5 => format!("R\t{}\t{}\t{}", hex(&reply(d)), json(&page(d)), json(&letter(d))),
        6 => format!("N\t{}", json(&d.say(HEADERS, 7, &["", "", " "]))),
        7 => {
            // 从中间切断，再配上对的、错的写法和字符集
            let web = d.one_in(2);
            let mut b = if web { page(d) } else { letter(d) }.into_bytes();
            if d.one_in(2) { b.truncate(d.to(b.len() as i64 + 1) as usize); }
            if d.one_in(3) {
                let (charset, text) = d.pick(OLD);
                let mut b = unhex(text);
                if d.one_in(2) { b.extend(unhex(text)); }
                b.truncate(b.len() - d.pick(&[0, 0, 0, 1, 2, 3, 4, 5]));
                return format!("E\t{}\t8bit\t{}\t0", hex(&b), if charset == "gb18030" { d.pick(&["gb2312", "GBK", "gb18030"]) } else { charset });
            }
            if d.one_in(6) { b = (0..d.to(40)).map(|_| d.to(256) as u8).collect(); }
            let how = d.pick(&["7bit", "8bit", "BASE64", "quoted-printable"]);
            if how == "BASE64" {
                const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
                b = b.chunks(3).flat_map(|c| { let n = c.iter().fold(0u32, |a, b| a << 8 | *b as u32) << (8 * (3 - c.len())); (0..=c.len()).map(move |k| LETTERS[(n >> (18 - 6 * k) & 63) as usize]) }).collect();
            }
            format!("E\t{}\t{}\t{}\t{}", hex(&b), how, d.pick(&["", "utf-8", "gb2312", "iso-8859-1", "windows-1251", "nope", "us-ascii"]), web as u8)
        }
        8 => {
            let word = |d: &mut Dice| d.say(&["DMIT", "Claude", "健身房", "Pro", "as3-tiny", "Webshare", "Netflix", "Billing", "Apple", "Music", "蓝天云", "VPS", "a", "Inc.", "超级", "Anthropic", "GitHub"], 3, &[" ", " ", ", ", "-"]);
            let at = d.pick(&["billing@dmit.io", "invoice@stripe.com", "a@mail.netflix.com", "x@proxy.webshare.io", "me@Gmail.com", "a@yahoo.co.uk", "a@b.c.co.jp", "a@mail.anthropic.com", "a", "", "a@", "a@as3-tiny.com", "news@email.apple.com", "a@github.com", "a@outlook.jp", "x@claude.ai"]);
            format!("F\t{}\t{}\t{at}\t{}\t{}", word(d), word(d), json(&d.say(&["Automatic renewal", "failed", "invoice", "RECEIPT", "更新", "账单", "ご請求金額", "請求", "hello", "renew", "renew now"], 3, &[" "])), json(&page(d)))
        }
        _ => {
            let side = |d: &mut Dice| d.pick(&["nil", "nil", "600", "20", "0.5", "5000", "300", "1"]);
            let (w, h) = (1 + d.to(3000), 1 + d.to(3000));
            format!("G\t{w}\t{h}\t{}\t{}\t{}\t{}\t{}\t{}", side(d), side(d), side(d), side(d), d.to(2), d.pick(&["1", "1.25", "1.5", "2"]))
        }
    }
}

/// 写成一行。看不见的字符写成编号
fn line(s: &str) -> String { s.chars().map(|c| if (c as u32) < 32 || (0x7F..0xA1).contains(&(c as u32)) || matches!(c as u32, 0x2028 | 0x2029) { format!("<{:x}>", c as u32) } else { c.into() }).collect() }
fn side(v: Option<f64>) -> String { v.map_or("nil".into(), |v| format!("{:.3}", v)) }
fn link(u: &Option<std::sync::Arc<Url>>) -> String { u.as_ref().map_or(String::new(), |u| format!("[{}]", u.as_str())) }
fn show_picture(p: &Picture) -> String {
    let from = match &p.source { Source::Web(u) => u.as_str().to_owned(), Source::Cid(id) => format!("cid:{id}"), Source::Part(p) => format!("part:{}", p.number) };
    format!("{{{} {from} {}{} {} {} {} {} {} {} {} {}}}", p.id, p.alt, link(&p.link), side(p.size.width), side(p.size.height), side(p.size.most), side(p.size.tallest), p.size.free, or_nil(p.backdrop), p.is_small(), or_nil(p.common().map(|u| u.as_str().to_owned())))
}
fn show(b: &Body) -> String {
    let block = |b: &Block| {
        let kind = match &b.kind { Kind::Text => "text".into(), Kind::Title => "title".into(), Kind::Item(m) => format!("item {m}"), Kind::Row => "row".into(), Kind::Button => "button".into(), Kind::Code => "code".into(), Kind::Image => "image".to_owned() };
        let cells = b.cells.iter().map(|c| c.iter().map(|r| format!("{}{}<{}>{}", r.bold as u8, r.code as u8, r.text, link(&r.link))).collect::<String>()).collect::<Vec<_>>().join(" / ");
        let rank = match b.rank { Rank::Flow => "flow", Rank::Spread => "spread", Rank::Joined => "joined" };
        let rooms = b.rooms(356.0, 328.0).iter().map(|(a, b)| format!("{a:.3},{b:.3}")).collect::<Vec<_>>().join(";");
        format!("{kind} {} {} {} {} {:.2} {rank} {cells} {} {rooms} {}", b.apart, b.indent, b.quoted, b.small, b.air, b.pictures.iter().map(show_picture).collect::<String>(), b.hosts().join(","))
    };
    line(&format!("{} {} {} {} {}|{}", b.cut, b.trackers.join(","), b.files.join(","), b.telling().len(), b.is_pictorial(), b.blocks.iter().map(block).collect::<Vec<_>>().join("|")))
}
fn show_part(p: &Part) -> String { format!("{}{}{}{}{}", p.number, if p.html { "h" } else { "p" }, p.charset.as_deref().unwrap_or("-"), p.encoding, p.flowed) }
fn show_file(p: &PicturePart) -> String { format!("{}<{}>{}{}{}{}", p.number, p.id, p.encoding, p.size, p.name, p.attached) }

pub fn answer(f: &[&str]) -> String {
    match f[0] {
        "H" => show(&html::read(&unjson(f[1]), 30_000)),
        "T" => show(&plain(&unjson(f[2]), f[1] == "1", 30_000)),
        "K" => or_nil(site(&unjson(f[1])).map(|u| {
            let common = |mute| or_nil(track::common(&u, mute).map(|u| u.as_str().to_owned()));
            format!("{} {} {} {} {} {} {}", u.as_str(), common(false), common(true), track::spies(&u, true, false), track::spies(&u, false, false), track::spies(&u, true, true), track::spies(&u, false, true))
        })),
        "R" => {
            let (mut r, mut out) = (Reader::default(), vec![]);
            r.feed(&unhex(f[1]));
            loop {
                let x = match r.next() { Ok(Some(x)) => x, Ok(None) => break, Err(_) => { out.push("garbled".into()); break; } };
                out.push(format!("{} {} {}", or_nil(x.event()), or_nil(x.found().map(|l| format!("{l:?}"))), or_nil(x.code("UIDNEXT"))));
                let Some(got) = x.fetched() else { continue };
                let m = Letter::read(&got, 1, 0);
                out.push(format!("{} {} {} {} {} {} {}", m.thread, m.from, m.address, m.subject, m.date, m.unread, or_nil(m.url("me+a@example.com").map(|u| u.as_str().to_owned()))));
                let Some(t) = got.get("BODYSTRUCTURE") else { continue };
                let s = Shape::new(t);
                let list = |p: &[Part]| p.iter().map(show_part).collect::<Vec<_>>().join(",");
                out.push(s.pieces.iter().map(|p| format!("{}/{}/{}", list(&p.html), list(&p.plain), p.picture.as_ref().map_or(String::new(), show_file))).collect::<Vec<_>>().join(" "));
                out.push(format!("{} {}", s.files.join(","), s.pictures.iter().map(show_file).collect::<Vec<_>>().join(",")));
                let (web, words) = (unjson(f[2]), unjson(f[3]));
                out.push(show(&Body::read(&Shape { pieces: s.pieces.iter().cloned().map(|mut p| { for x in p.html.iter_mut().chain(&mut p.plain) { x.encoding = "8bit".into(); x.charset = None; } p }).collect(), ..s }, |p| if p.number.ends_with('3') { None } else { Some(if p.html { &web } else { &words }.clone().into_bytes()) })));
            }
            line(&out.join("|"))
        }
        "N" => { let s = unjson(f[1]); let (n, a) = mime::sender(&s); line(&format!("{}|{n}|{a}", mime::header(&s))) }
        "E" => line(&mime::snippet(&unhex(f[1]), f[2], (!f[3].is_empty()).then_some(f[3]), f[4] == "1")),
        "F" => {
            let m = Letter { id: 1, thread: 0, from: f[2].into(), address: f[3].into(), subject: unjson(f[4]), snippet: "".into(), date: 0, unread: true };
            let s = Subscription::new(f[1], money::parse("10").unwrap(), "USD", Cycle::MONTHLY, Day::new(2026, 12, 29), vec![]);
            let b = html::read(&unjson(f[5]), 30_000);
            format!("{} {} {} {} {}", m.comes_from(&s), m.is_personal(), m.is_about_paying(None), m.is_about_paying(Some(&b)), b.blocks.iter().map(|b| b.names(&m.from).to_string()).collect::<Vec<_>>().join(","))
        }
        "G" => {
            let n = |i: usize| f[i].parse::<f64>().ok();
            let o = Order { size: Size { width: n(3), height: n(4), most: n(5), tallest: n(6), free: f[7] == "1" }, room: 356.0, inner: 328.0, scale: n(8).unwrap(), ..Order::default() };
            let (a, b) = o.fit(n(1).unwrap(), n(2).unwrap());
            format!("{a:.4} {b:.4}")
        }
        other => panic!("{other}"),
    }
}
