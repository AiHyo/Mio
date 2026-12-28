//! 和 Mac 版 MailTests、MailBodyTests、TrackingTests、PictureTests 同样的题目
use std::time::{Duration, Instant};

use mio_core::day::Day;
use mio_core::mail::body::{Block, Body, Kind, MOST, Picture, Rank, Source, plain};
use mio_core::mail::imap::{Part, PicturePart, Piece, Reader, Refusal, Reply, Shape, Token, Trouble};
use mio_core::mail::picture::{Answer, Order, Parcel, Size, TALLEST, What, follow, site};
use mio_core::mail::web::Url;
use mio_core::mail::{Letter, html, mime, track};
use mio_core::money;
use mio_core::subscription::{Cycle, Subscription};

const MOST_BLOCKS: usize = 800;
const MOST_PICTURES: usize = 80;

fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }
fn pack(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |a, b| a << 8 | *b as u32) << (8 * (3 - c.len()));
        for k in 0..4 { out.push(if k <= c.len() { LETTERS[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' }); }
    }
    out
}

#[test]
fn 各国的老编码都认得() {
    for (charset, bytes, text) in [("gb18030", "d5cbb5a59439fc36", "账单😀"), ("gbk", "8ea486ced5cbb5a5", "帳單账单"), ("big5", "b162b3e6", "帳單"), ("shift_jis", "90bf8b818f91b1", "請求書ｱ"), ("euc-jp", "c0c1b5e1bdf1", "請求書"), ("iso-2022-jp", "1b2442404135613d71244724391b2842", "請求書です"), ("euc-kr", "c3bbb1b8bcad", "청구서"), ("cp949", "8c63b9e6b0a2c7cf", "똠방각하"), ("windows-1250", "dae86574207ab3", "Účet zł"), ("windows-1251", "d1f7b8f2", "Счёт"), ("windows-1252", "436166e920972080", "Café — €"), ("windows-1253", "cbefe3e1f1e9e1f3ecfcf2", "Λογαριασμός"), ("windows-1254", "46617475726120fdf0fe", "Fatura ığş"), ("windows-1255", "e7f9e1e5ef", "חשבון"), ("windows-1256", "ddc7cae6d1c9", "فاتورة"), ("windows-1257", "73e0736b61697461", "sąskaita"), ("windows-1258", "686f6120f0f56e", "hoa đơn"), ("iso-8859-2", "dae86574", "Účet"), ("iso-8859-5", "c1e7f1e2", "Счёт"), ("iso-8859-9", "fdf0fe", "ığş"), ("iso-8859-15", "3520a4", "5 €"), ("koi8-r", "f3dea3d4", "Счёт")] {
        assert_eq!(mime::text(&hex(bytes), Some(charset)), text, "{charset}");
    }
}

#[test]
fn 系统代理的几种写法() {
    use mio_core::mail::web::proxy;
    let some = |host: &str, port| Some((host.to_string(), port));
    for (text, want) in [("127.0.0.1:7890", some("127.0.0.1", 7890)), ("http=a:1;https=b:2", some("b", 2)), ("http=a:1;ftp=c:3", some("a", 1)), ("http://127.0.0.1:7890/", some("127.0.0.1", 7890)), ("[::1]:8080", some("::1", 8080)), ("socks=127.0.0.1:1080", None), ("", None), ("proxy", None)] {
        assert_eq!(proxy(text), want, "{text}");
    }
}

/// 写成一行一段，方便核对。空一行是和上一段空开；[ ] 是链接，** 是粗体；{ } 是图：在哪、多大、自带的说明
fn show(r: &Body) -> String {
    let one = |(i, b): (usize, &Block)| {
        let kind = match &b.kind {
            Kind::Text => "".into(),
            Kind::Title => "# ".into(),
            Kind::Item(m) => format!("{m} "),
            Kind::Row => "| ".into(),
            Kind::Button => "( ) ".into(),
            Kind::Code => "` ".into(),
            Kind::Image => match b.rank { Rank::Joined => "接 ", Rank::Spread => "并 ", Rank::Flow => "" }.to_owned(),
        };
        let cells: Vec<String> = b.cells.iter().map(|c| c.iter().map(|r| { let mark = if r.bold { "**" } else { "" }; if r.link.is_none() { format!("{mark}{}{mark}", r.text) } else { format!("{mark}[{}]{mark}", r.text) } }).collect()).collect();
        let text = b.pictures.iter().map(picture).collect::<Vec<_>>().join(" ") + if b.kind == Kind::Image || b.pictures.is_empty() { "" } else { " " } + &cells.join(" | ").replace('\n', "⏎");
        format!("{}{}{}{}{kind}{text}", if b.apart && i > 0 { "\n" } else { "" }, "  ".repeat(b.indent.saturating_sub(1)), if b.quoted { "> " } else { "" }, if b.small { "小 " } else { "" })
    };
    r.blocks.iter().enumerate().map(one).collect::<Vec<_>>().join("\n")
}
fn picture(p: &Picture) -> String {
    let from = match &p.source { Source::Web(u) => u.path().rsplit('/').next().unwrap().into(), Source::Cid(id) => format!("cid:{id}"), Source::Part(one) => format!("第{}块", one.number) };
    let side = |v: Option<f64>| v.map_or("?".into(), |v| format!("{}", v as i64));
    let size = if p.size.width.is_none() && p.size.height.is_none() { String::new() } else { format!(" {}×{}", side(p.size.width), side(p.size.height)) };
    let all = from + &size + if p.alt.is_empty() { "" } else { " " } + &p.alt;
    if p.link.is_none() { format!("{{{all}}}") } else { format!("{{[{all}]}}") }
}
fn read(s: &str) -> Body { html::read(s, MOST) }
fn seen(s: &str) -> String { show(&read(s)) }
fn text(s: &str) -> Body { plain(s, false, MOST) }
fn letters(b: &Body) -> usize { b.blocks.iter().filter(|b| b.kind != Kind::Image).map(|b| b.text().chars().count()).sum() }
fn part(number: &str, html: bool) -> Part { Part { number: number.into(), html, charset: None, encoding: "8bit".into(), flowed: false } }
fn web(parts: &[&str]) -> Piece { Piece { html: parts.iter().map(|n| part(n, true)).collect(), ..Piece::default() } }
fn rooms(b: &Block) -> Vec<f64> { b.rooms(356.0, 328.0).iter().map(|r| r.0).collect() }

// MARK: 解码

#[test]
fn 标题() {
    for (raw, want) in [
        ("Hello", "Hello"), ("=?UTF-8?B?5L2g5aW9?=", "你好"), ("=?utf-8?Q?Caf=C3=A9_au_lait?=", "Café au lait"), ("Re: =?utf-8?B?5L2g5aW9?= OK", "Re: 你好 OK"),
        ("=?utf-8?B?5L2g?=\r\n =?utf-8?B?5aW9?=", "你好"), ("=?utf-8?Q?a?= =?utf-8?Q?b?=", "ab"), ("=?utf-8?Q?a?= x =?utf-8?Q?b?=", "a x b"),
        ("=?gb2312?B?xOO6ww==?=", "你好"), ("=?iso-2022-jp?B?GyRCRnxLXBsoQg==?=", "日本"), ("=?Shift_JIS?B?k/qWew==?=", "日本"), ("=?utf-8*en?Q?hi?=", "hi"),
        ("=?iso-8859-1?Q?=A35?=", "£5"), ("=?windows-1252?Q?=8020?=", "€20"), ("=?x-unknown?Q?abc?=", "abc"), ("=?utf-8?B?5L2g5aW9", "=?utf-8?B?5L2g5aW9"), ("", ""),
        ("Long\r\n\tsubject", "Long subject"),
    ] { assert_eq!(mime::header(raw), want); }
    // 一个字被切成两段
    let all = "你好".as_bytes();
    assert_eq!(mime::header(&format!("=?utf-8?B?{}?= =?utf-8?B?{}?=", pack(&all[..4]), pack(&all[4..]))), "你好");
    // 没有声明编码的国标标题
    assert_eq!(mime::header_bytes(&hex("d5cbb5a5d2d1c9fab3c9")), "账单已生成");
}

#[test]
fn 发件人() {
    for (raw, name, address) in [
        ("GitHub <noreply@github.com>", "GitHub", "noreply@github.com"), ("\"Chase, Inc.\" <A@Chase.com>", "Chase, Inc.", "a@chase.com"), ("<a@b.com>", "a@b.com", "a@b.com"), ("a@b.com", "a@b.com", "a@b.com"),
        ("a@b.com (Bob Lee)", "Bob Lee", "a@b.com"), ("=?utf-8?B?5L2g5aW9?= <x@y.cn>", "你好", "x@y.cn"), ("\"=?utf-8?B?5L2g5aW9?=\" <x@y.cn>", "你好", "x@y.cn"), ("One <1@a.com>, Two <2@a.com>", "One", "1@a.com"),
        ("\"O\\\"Neil\" <o@n.com>", "O\"Neil", "o@n.com"), ("", "", ""), ("坏掉 <", "坏掉", ""), ("\"没关上 <a@b.com>", "没关上", "a@b.com"),
    ] { assert_eq!(mime::sender(raw), (name.into(), address.into()), "{raw}"); }
    let h = b"Subject: =?utf-8?B?5L2g?=\r\n =?utf-8?B?5aW9?=\r\nFrom: A <a@b.com>\r\n\r\n";
    assert_eq!(mime::header_bytes(&mime::field("subject", h).unwrap()), "你好");
    assert_eq!(mime::sender(&mime::header_bytes(&mime::field("From", h).unwrap())).1, "a@b.com");
    assert_eq!(mime::field("Date", h), None);
}

#[test]
fn 摘要() {
    assert_eq!(mime::snippet(b"Hi there,\r\n\r\n  your bill is ready.  ", "7bit", None, false), "Hi there, your bill is ready.");
    assert_eq!(mime::snippet(b"=E4=BD=A0=E5=\r\n=A5=BD=EF=BC=8C=E4=B8=96", "QUOTED-PRINTABLE", Some("UTF-8"), false), "你好，世");
    assert_eq!(mime::snippet(pack("你好，世界".as_bytes()).as_bytes(), "BASE64", Some("utf-8"), false), "你好，世界");
    assert_eq!(mime::snippet(&hex("c4fab5c4b7a2c6b1d2d1bfaabedf"), "8bit", Some("gb2312"), false), "您的发票已开具");
    let html = "<html><head><title>x</title><style>.a{color:red}</style></head><body><!-- hi --><div style='display:none'>Pre\u{200C}\u{34F}&zwnj;&nbsp;view</div><p>Tom &amp; Jerry &#39;ok&#x27; &unknown;</p><a href='https://x.com/a?b=c'>Go</a><im";
    assert_eq!(mime::snippet(html.as_bytes(), "7bit", None, true), "Pre view Tom & Jerry 'ok' &unknown; Go");
    assert_eq!(mime::snippet(b"View: https://t.co/abc?x=1 Hello", "7bit", None, false), "View: Hello");
    assert_eq!(mime::snippet(b"<style>.a{", "7bit", None, true), "");
    assert_eq!(mime::snippet(b"", "base64", Some("gbk"), true), "");
}

/// 正文只取开头一段，在任何地方切断都不能崩，也不能出现乱码方块
#[test]
fn 从中间切断() {
    let want = "日本中文大小日本";
    for (charset, whole) in [("utf-8", want.as_bytes().to_vec()), ("gb18030", hex("c8d5b1bed6d0cec4b4f3d0a1c8d5b1be")), ("big5", hex("a4e9a5bba4a4a4e5a46aa470a4e9a5bb")), ("shift_jis", hex("93fa967b928695b691e58fac93fa967b"))] {
        for n in 0..=whole.len() {
            let s = mime::snippet(&whole[..n], "8bit", Some(charset), false);
            assert!(want.starts_with(&s) && !s.contains('\u{FFFD}'), "{charset} {n} {s}");
        }
        assert_eq!(mime::snippet(&whole, "8bit", Some(charset), false), want);
    }
}

// MARK: 协议

fn replies(chunks: &[&[u8]]) -> Result<Vec<Reply>, Trouble> {
    let (mut r, mut out) = (Reader::default(), vec![]);
    for c in chunks { r.feed(c); while let Some(x) = r.next()? { out.push(x); } }
    Ok(out)
}
fn done(tag: &str, status: &str, code: &str, text: &str) -> Reply { Reply::Done { tag: tag.into(), status: status.into(), code: code.into(), text: text.into() } }

#[test]
fn 普通回复() {
    let got = replies(&[b"* OK Gimap ready\r\nA1 OK [CAPABILITY IMAP4rev1 IDLE] done\r\nA2 NO [AUTHENTICATIONFAILED] Invalid credentials (Failure)\r\n+ idling\r\n+\r\n"]).unwrap();
    let hello = Reply::Note(vec![Token::Atom("OK".into()), Token::Atom("".into()), Token::Bytes(b"Gimap ready".to_vec())]);
    assert_eq!(got, [hello, done("A1", "OK", "CAPABILITY IMAP4rev1 IDLE", "done"), done("A2", "NO", "AUTHENTICATIONFAILED", "Invalid credentials (Failure)"), Reply::Ready, Reply::Ready]);
    let r = replies(&[b"* 17 EXISTS\r\n* OK [UIDVALIDITY 6] UIDs valid.\r\n* OK [UIDNEXT 4392] Predicted next UID.\r\n* SEARCH 3 5 8\r\n* SEARCH\r\n* BYE bye\r\n* 5 EXPUNGE\r\n"]).unwrap();
    assert_eq!((r[0].event().as_deref(), r[5].event().as_deref(), r[6].event().as_deref()), (Some("EXISTS"), Some("BYE"), Some("EXPUNGE")));
    assert_eq!((r[1].code("UIDVALIDITY"), r[2].code("UIDNEXT"), r[2].code("UIDVALIDITY")), (Some(6), Some(4392), None));
    assert_eq!((r[3].found(), r[4].found(), r[0].found()), (Some(vec![3, 5, 8]), Some(vec![]), None));
}

fn mail() -> Vec<u8> {
    let head = "From: Bank (US) <a@b.com>\r\nSubject: =?utf-8?B?5L2g5aW9?=\r\n\r\n";
    format!("* 12 FETCH (X-GM-THRID 1278455344230334865 UID 4392 INTERNALDATE \"17-Jul-2026 02:44:25 -0700\" FLAGS (\\Flagged) BODYSTRUCTURE ((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"UTF-8\") NIL NIL \"BASE64\" 100 2 NIL NIL NIL)(\"TEXT\" \"HTML\" (\"CHARSET\" \"UTF-8\") NIL NIL \"QUOTED-PRINTABLE\" 200 9 NIL NIL NIL) \"ALTERNATIVE\" (\"BOUNDARY\" \"x\") NIL NIL) BODY[HEADER.FIELDS (FROM SUBJECT)] {{{}}}\r\n{head})\r\n", head.len()).into_bytes()
}

#[test]
fn 一封信() {
    let f = replies(&[&mail()]).unwrap()[0].fetched().unwrap();
    let m = Letter::read(&f, 4392, 0);
    assert_eq!(m, Letter { id: 4392, thread: 1278455344230334865, from: "Bank".into(), address: "a@b.com".into(), subject: "你好".into(), snippet: "".into(), date: 1_784_281_465, unread: true });
    assert_eq!(Shape::new(f.get("BODYSTRUCTURE").unwrap()).pieces[0].plain, [Part { number: "1".into(), html: false, charset: Some("UTF-8".into()), encoding: "BASE64".into(), flowed: false }]);
    assert_eq!(m.url("me+a@example.com").unwrap().as_str(), "https://mail.google.com/mail/?authuser=me%2Ba@example.com#all/11bdfc5cae0c8191");
}

/// 网络随时会在任何一个字节处断开，分几次到都得拼得回来；内容残缺也不能崩
#[test]
fn 分成任意两段到达_残缺的回复() {
    let whole = mail();
    let want = replies(&[&whole]).unwrap();
    for n in 0..=whole.len() {
        assert_eq!(replies(&[&whole[..n], &whole[n..]]).unwrap(), want);
        for x in replies(&[&whole[..n], b"\r\n)\r\n\r\n"]).unwrap() { if let Some(f) = x.fetched() { Letter::read(&f, 1, 0); if let Some(s) = f.get("BODYSTRUCTURE") { Shape::new(s); } } }
    }
    for s in ["((((((", "* ))) (", "* {99999999999}", "* {5}", "* \"abc", "*", "", "* 1 FETCH", "* 1 FETCH (UID", "* 1 FETCH ((((UID 1) BODY[ x"] { let _ = replies(&[s.as_bytes(), b"\r\n"]); }
    replies(&[format!("* 1 FETCH {}\r\n", "(".repeat(5000)).as_bytes()]).unwrap();
    assert_eq!(replies(&[b"* {99999999}\r\n"]), Err(Trouble::Garbled));
    // 一条回复里一段接一段，每段都不大，加起来也不能没完没了
    let more = [b"A {100000}\r\n".to_vec(), vec![65; 100_000]].concat();
    assert_eq!(replies(&[&[b"* 1 FETCH (" as &[u8]], vec![more.as_slice(); 40].as_slice()].concat()), Err(Trouble::Garbled));
}

/// 只有明确是账号或密码的问题才停下来，其余的过一会儿再试
#[test]
fn 登录被拒绝的原因() {
    for (code, text, want) in [
        ("AUTHENTICATIONFAILED", "Invalid credentials (Failure)", Some(Refusal::WrongPassword)), ("", "Username and Password not accepted", Some(Refusal::WrongPassword)),
        ("ALERT", "Application-specific password required: https://support.google.com/accounts/answer/185833 (Failure)", Some(Refusal::NeedsAppPassword)),
        ("ALERT", "Please log in via your web browser: https://support.google.com/mail/accounts/answer/78754 (Failure)", Some(Refusal::NeedsBrowser)), ("WEBALERT https://accounts.google.com/signin/continue", "Web login required.", Some(Refusal::NeedsBrowser)),
        ("ALERT", "Your account is not enabled for IMAP use. Please visit your Gmail settings", Some(Refusal::Other("Your account is not enabled for IMAP use. Please visit your Gmail settings".into()))),
        ("ALERT", "Too many simultaneous connections. (Failure)", None), ("UNAVAILABLE", "Temporary System Problem. Try again later", None), ("OVERQUOTA", "Account exceeded command or bandwidth limits. (Failure)", None),
        ("INUSE", "Invalid credentials cannot be checked right now", None), ("", "Lookup failed 5abcdef", None), ("", "", None),
    ] { assert_eq!(Refusal::judge(code, text), want, "{code} {text}"); }
}

/// 直接写服务器会发来的样子
fn shape(s: &str) -> Shape {
    let line = format!("* 1 FETCH (BODYSTRUCTURE {s})\r\n");
    Shape::new(replies(&[line.as_bytes()]).unwrap()[0].fetched().unwrap().get("BODYSTRUCTURE").unwrap())
}
fn numbers(s: &Shape) -> String {
    let list = |p: &[Part]| p.iter().map(|p| p.number.as_str()).collect::<Vec<_>>().join(",");
    s.pieces.iter().map(|p| p.picture.as_ref().map_or_else(|| format!("{}/{}", list(&p.plain), list(&p.html)), |p| format!("图{}", p.number))).collect::<Vec<_>>().join(" ")
}

#[test]
fn 由哪几块组成() {
    let t = |kind: &str| format!("(\"text\" \"{kind}\" (\"charset\" \"gbk\") NIL NIL \"base64\" 10 1)");
    let file = |kind: &str, name: &str, how: &str| format!("({kind} {name} NIL NIL \"base64\" 10 NIL {how})");
    let all = |parts: &[String], kind: &str| format!("({} \"{kind}\")", parts.concat());
    let (p, h, alt, mixed) = (t("plain"), t("html"), "alternative", "mixed");
    let pic = file("\"image\" \"png\"", "(\"name\" \"logo.png\")", "NIL");
    assert_eq!(numbers(&shape(&p)), "1/");
    let one = shape(&pic);
    assert!(one.files.is_empty());
    assert_eq!(one.pieces[0].picture, Some(PicturePart { number: "1".into(), id: "".into(), encoding: "base64".into(), size: 10, name: "logo.png".into(), attached: false }));
    let usual = shape(&all(&[all(&[p.clone(), all(&[h.clone(), pic.clone()], "related")], alt), file("\"application\" \"pdf\"", "(\"name\" \"=?utf-8?B?5Y+R56WoLnBkZg==?=\")", "NIL"), file("\"application\" \"pkcs7-signature\"", "(\"name\" \"smime.p7s\")", "NIL")], mixed));
    assert_eq!((numbers(&usual).as_str(), usual.pictures.len(), usual.files), ("1.1/1.2.1 图1.2.2", 1, vec!["发票.pdf".to_owned()]));
    // 当附件发来的文字不是正文；名字切成几段、写成百分号的也要拼回来；当附件发的图算附件
    let odd = shape(&all(&[
        "(\"text\" \"plain\" (\"charset\" \"gbk\") NIL NIL \"base64\" 10 1 NIL (\"attachment\" (\"filename\" \"说明.txt\")))".into(), "(\"text\" \"html\" (\"charset\" \"gbk\" \"format\" \"Flowed\") NIL NIL \"base64\" 10 1)".into(),
        file("\"application\" \"zip\"", "NIL", "(\"ATTACHMENT\" (\"filename*0*\" \"utf-8''%E8%B4%A6\" \"filename*1*\" \"%E5%8D%95.zip\"))"), file("\"image\" \"jpeg\"", "(\"name\" \"照片.jpg\")", "(\"attachment\" NIL)"),
    ], mixed));
    assert!(numbers(&odd) == "/2" && odd.pieces[0].html[0].flowed && odd.pictures[0].attached);
    assert_eq!(odd.files, ["说明.txt", "账单.zip", "照片.jpg"]);
    // 同一段话的两种写法只看一种；前后两段的都要看
    assert_eq!(numbers(&shape(&all(&[all(&[p.clone(), all(&[h.clone(), file("\"application\" \"pdf\"", "NIL", "NIL"), h.clone()], mixed)], alt), p.clone()], mixed))), "1.1/1.2.1,1.2.3 2/");
    // 选中的那种写法里夹着纯文本，也要按顺序留着；两份都是网页的，看后面那份
    assert_eq!(numbers(&shape(&all(&[p.clone(), all(&[h.clone(), p.clone()], mixed)], alt))), "1/2.1,2.2");
    assert_eq!(numbers(&shape(&all(&[p.clone(), h.clone(), h.clone()], alt))), "1/3");
    // 网页那种里面还包着两种写法的：外面没有纯文本，就用里面那份
    let nested = all(&[all(&[p.clone(), h.clone()], alt), pic], "related");
    assert_eq!(numbers(&shape(&all(std::slice::from_ref(&nested), alt))), "1.1.1/1.1.2 图1.2");
    assert_eq!(numbers(&shape(&all(&[p.clone(), nested], alt))), "1/2.1.2 图2.2");
    // 直接夹在里面转发的信也看得到；当附件发的只列名字
    let forward = |letter: &str, how: &str| format!("(\"message\" \"rfc822\" NIL NIL NIL \"7bit\" 900 (\"Thu, 24 Dec 2026 09:00:00 +0800\" \"原来的标题\") {letter} 20 NIL {how})");
    assert_eq!(numbers(&shape(&all(&[p.clone(), forward(&h, "NIL"), forward(&all(&[p.clone(), h.clone()], alt), "NIL")], mixed))), "1/ /2.1 3.1/3.2");
    assert_eq!(numbers(&shape(&forward(&p, "NIL"))), "1.1/");
    let sent = shape(&all(&[p.clone(), forward(&p, "(\"attachment\" (\"filename\" \"转发.eml\"))")], mixed));
    assert!(numbers(&sent) == "1/" && sent.files == ["转发.eml"]);
    // 几截名字的先后按编号，不按写的顺序
    assert_eq!(shape(&file("\"application\" \"pdf\"", "(\"name*1\" \" 2026.pdf\" \"name*0*\" \"utf-8''%E8%B4%A6%E5%8D%95\")", "NIL")).files, ["账单 2026.pdf"]);
}

#[test]
fn 时间() {
    let date = |s: &str| Letter::read(&replies(&[format!("* 1 FETCH (INTERNALDATE \"{s}\")\r\n").as_bytes()]).unwrap()[0].fetched().unwrap(), 1, -1).date;
    for (s, want) in [("17-Jul-2026 02:44:25 -0700", 1_784_281_465), (" 1-Jan-2027 00:00:00 +0000", 1_798_761_600), ("01-Jan-2027 08:00:00 +0800", 1_798_761_600)] { assert_eq!(date(s), want); }
    for s in ["", "abc", "17-Foo-2026 02:44:25 -0700", "17-Jul-2026", "17-Jul-9223372036854775807 02:44:25 -0700", "9223372036854775807-Jul-2026 02:44:25 -0700", "17-Jul-2026 9223372036854775807:44:25 -0700", "17-Jul-2026 02:9223372036854775807:25 -0700", "0-Jul-2026 02:44:25 -0700"] { assert_eq!(date(s), -1, "{s}"); }
}

// MARK: 正文

#[test]
fn 扣款失败的通知() {
    let r = read(r#"<html><head><style>.preheader{display:none!important} @media (max-width:600px){.a{display:none}}</style></head><body><span class="x preheader">预览文字</span><p><a href="https://www.dmit.io"><img src="https://www.dmit.io/logo.png" alt="DMIT" height="40"></a></p>
<p class="a">Dear Alex,</p><p>Invoice No: 482913<br />Amount: $10.90 USD</p><p>Pay here:<br><a href="https://www.dmit.io/viewinvoice.php?id=482913">https://www.dmit.io/viewinvoice.php?id=482913</a></p>
<p><strong>Invoice Items</strong></p><p>AS3 Pro TINY $10.90 USD<br />------------------------------<br />Total: $10.90 USD<br />------------------------------</p></body></html>"#);
    assert_eq!(show(&r), "{[logo.png ?×40 DMIT]}\n\nDear Alex,\n\nInvoice No: 482913⏎Amount: $10.90 USD\n\nPay here:⏎[dmit.io/viewinvoice.php?id=482913]\n\n**Invoice Items**\n\nAS3 Pro TINY $10.90 USD\n\nTotal: $10.90 USD");
    assert_eq!(r.blocks[3].hosts(), ["www.dmit.io"]);
    assert!(r.text().starts_with("DMIT\n\nDear Alex,\n\nInvoice No: 482913\nAmount") && !r.cut && !r.is_pictorial());
}

#[test]
fn 标题_按钮_页脚_账单明细() {
    assert_eq!(seen(r#"<table><tr height="32"><td></td></tr><tr><td><div style="font-size: 24px">A new sign-in on Mac </div><div style="font-size:14px">We noticed a new sign-in.<div style="padding-top:32px"><a href="https://accounts.google.com/a?b=1&amp;c=2" style="display:inline-block;padding: 10px 24px;background-color:#4184F3">Check activity</a></div></div>
<div style="font-size: 11px"><div>You received this email because…</div><div>&copy; 2026 Google LLC</div></div></td></tr></table>"#), "# A new sign-in on Mac\nWe noticed a new sign-in.\n\n( ) [Check activity]\n\n小 You received this email because…\n小 © 2026 Google LLC");
    // 验证码字号大，要醒目
    assert_eq!(seen("<td style=\"font:14px/20px Arial\"><p>登录验证码：</p><p style='font-size:32px'>482&nbsp;913</p><p>十分钟内有效，不是你本人操作就不用管。</p>"), "登录验证码：\n\n# 482 913\n\n十分钟内有效，不是你本人操作就不用管。");
    assert_eq!(seen(r#"<table width="700"><tr><td><img src="top.jpg"/></td></tr><tr><td><b>尊敬的陈先生：</b><br/><br/>您的账单已出：<br/><table border="1"><tr><td>账单周期</td><td>2026/11/25 - 2026/12/24</td></tr><tr><td>本期应还</td><td><font size="4"><b>￥3,482.15</b></font></td></tr></table><br/>请按时还款。<a href="https://card.example.com/pay">立即还款</a></td></tr></table>"#), "**尊敬的陈先生：**\n\n您的账单已出：\n\n| 账单周期 | 2026/11/25 - 2026/12/24\n| 本期应还 | **￥3,482.15**\n\n请按时还款。[立即还款]");
    // 只是用来排版的表格，拆开按顺序放；一格是序号的，当成列表
    assert_eq!(seen("<table><tr><td><p>左边一段</p><p>还有一段</p></td><td>右边</td></tr><tr><td>1</td><td>打开设置，找到“通知”，把开关打开，然后回到这里点“继续”</td></tr></table>"), "左边一段\n\n还有一段\n\n右边\n\n1 打开设置，找到“通知”，把开关打开，然后回到这里点“继续”");
}

#[test]
fn 该藏的藏_不该藏的不藏() {
    assert_eq!(seen("<title>标题</title><div style=\"display:none;max-height:0\">预览 &zwnj;&nbsp;&#847;</div><!--[if mso]><p>给 Outlook 的</p><![endif]--><![if !mso]><p>你好&#8203;，👨‍👩‍👧 ❤️</p><![endif]><p style='font-size:0'>零号字</p><p hidden>藏</p><script>alert(1)</script>"), "你好，👨‍👩‍👧 ❤️");
    assert_eq!(seen("<style>span.a{display:none} .b,p.c{display:none}</style><div class=a>付款金额</div><span class='x a'>藏</span><p class=b>藏</p><p class=c>藏</p><div class=c>$10.90</div>"), "付款金额\n\n$10.90");
    assert!(read("<img hidden alt='付款成功'><img style='display:none' alt='付款成功'><img width=1 height=1 alt='统计'>").blocks.is_empty());
    // 内容一样的两笔是两笔，验证码里挨着的两个 4 也是两个
    assert_eq!(seen("<ul><li>费用 $10</li><li>费用 $10</li></ul>"), "• 费用 $10\n• 费用 $10");
    assert_eq!(seen("<div>4</div><div>4</div><div>1</div>"), "4\n4\n1");
}

#[test]
fn 列表和引用() {
    assert_eq!(seen("<ul><li><b>甲</b>：一</li><li>乙<ul><li>乙一</li></ul></li></ul><ol start=3><li>丙</li><li><p>丁</p><p>接着说</p></li></ol>"), "• **甲**：一\n• 乙\n  • 乙一\n\n3. 丙\n\n4. 丁\n\n接着说");
    assert_eq!(seen("<div>好的，<b>周二下午三点</b>见。<div><br></div><div>安娜</div></div><blockquote class=gmail_quote><div>下周见吗？</div><div>高街 12 号</div></blockquote>"), "好的，**周二下午三点**见。\n\n安娜\n\n> 下周见吗？\n> 高街 12 号");
    assert_eq!(seen("<ol start=-9223372036854775808><li>甲</ol><ol start=9223372036854775807><li>乙<li>丙</ol>"), "0. 甲\n\n9999. 乙\n10000. 丙");
    assert_eq!(seen("<p>跑一下 <code>make test</code></p><pre>a  b\n  c</pre>"), "跑一下 make test\n\n` a  b⏎  c");
}

#[test]
fn 链接写的和去的不一样() {
    for (s, want) in [
        ("<p>登录 <a href=\"http://paypa1.example.net/x\">https://www.paypal.com/signin</a>，或者 <a href=\"javascript:alert(1)\">点这里</a>，<a href='mailto:a@b.com'>写信</a>。</p>", "登录 [paypal.com/signin (paypa1.example.net)]，或者 点这里，写信。"),
        ("<a href='https://click.news.dmit.io/1'>dmit.io</a> <a href=\" https://例子.com/账单 \">账单</a>", "[dmit.io] [账单]"),
        // 分成几截写的、夹在一句话里的也认得出来
        ("<a href='https://example.net/x'><b>paypal</b>.com</a>", "**[paypal]**[.com (example.net)]"), ("<a href='https://example.net/x'>去 PayPal.com 登录</a>", "[去 PayPal.com 登录 (example.net)]"),
        // 谁都能开一个的网站，前半截不同就是两家；同一家公司的不啰嗦，文件名不是网址
        ("<a href='https://bob.github.io'>alice.github.io</a> <a href='https://accounts.google.com/x'>myaccount.google.com</a> <a href='https://github.com/a'>看 README.md</a> <a href='https://github.com/a'>账单.pdf a.pdf</a> <a href='https://github.com/a'>a.pdf</a>", "[alice.github.io (bob.github.io)] [myaccount.google.com] [看 README.md] [账单.pdf a.pdf] [a.pdf]"),
        // 少见的国家域名：单独写着的都认，夹在句子里的看前半截
        ("<a href='https://e.com/x'>postfinance.li</a> <a href='https://e.com/x'>去 www.example.li 看</a> <a href='https://e.com/x'>去 amazon.com.py 看</a>", "[postfinance.li (e.com)] [去 www.example.li 看 (e.com)] [去 amazon.com.py 看 (e.com)]"),
    ] { assert_eq!(seen(s), want); }
    assert_eq!(show(&text("https://github.com/example/mio/issues/42#issuecomment-3141592653")), "[github.com/example/mio/issues/42…]");
    assert_eq!(text("https://example.com/a_____b").blocks[0].cells[0][0].link.as_ref().unwrap().path(), "/a_____b");
    assert_eq!(show(&text("-----原始邮件-----\na_____b")), "原始邮件⏎a_____b");
    assert_eq!(show(&text("看 https://docs.example.com/a/very/long/path/that/goes/on/and/on?t=0123456789。或 www.example.com/x)，(见 https://e.com/a_(b))")), "看 [docs.example.com/…]。或 [example.com/x])，(见 [e.com/a_(b)])");
    // 太长的只留结尾，是谁家的看结尾
    assert_eq!(read(&format!("<a href=\"https://{}.{}.evil.com/x\">paypal.com</a>", "a".repeat(60), "b".repeat(60))).text(), format!("paypal.com (…{}.evil.com)", "b".repeat(31)));
}

#[test]
fn 整封都是图() {
    let r = read("<center><a href='https://s.example.com/1'><img src='https://e.com/a.jpg' alt='全场五折'></a><br><img src='https://e.com/b.jpg'><img src='https://e.com/t.gif' width=1></center><p style='font-size:11px'>不想再收到，点这里退订</p>");
    assert_eq!(show(&r), "{[a.jpg 全场五折]}\n{b.jpg}\n\n小 不想再收到，点这里退订");
    assert!(r.is_pictorial() && r.text() == "全场五折\n\n不想再收到，点这里退订");
    // 只有几个小图、又没说明的，它们就是要紧的
    let tiny = read("<img src='https://e.com/1.png' width=40 height=40><img src='https://e.com/2.png' width=40 height=40>");
    assert!(tiny.telling().len() == 2 && tiny.is_pictorial() && read("<p>你好</p><img src='https://e.com/1.png' width=40 height=40>").telling().is_empty());
    // 地址不能用的，和浏览器一样看它自带的说明；说明只是个文件名的不要
    assert_eq!(seen("<a href='https://s.example.com/1'><img src=a.jpg alt='全场五折'></a><img alt='logo.png'>"), "[全场五折]");
    assert!(read("<img src=a.jpg>").blocks.is_empty());
}

#[test]
fn 图在原来的位置() {
    assert_eq!(seen("<p>你好</p><img src='http://e.com/a.png' width=600 height=200><p>看图</p><p>上面<img src='//e.com/b.png' style='width:300px;height:auto' width=900 height=100>下面</p>"), "你好\n\n{a.png 600×200}\n\n看图\n\n上面\n{b.png 300×100}\n下面");
    let r = read("<img src='https://e.com/a.png' width='50%' style='max-width:200px;max-height:80px;height:auto'>");
    let p = r.pictures().next().unwrap();
    assert_eq!(p.size, Size { width: Some(300.0), height: None, most: Some(200.0), tallest: Some(80.0), free: true });
    assert_eq!(read("<img src='http://e.com/a b.png'>").pictures().next().unwrap().source, Source::Web(Url::web("https://e.com/a%20b.png").unwrap().into()));
    // 网页邮箱把表情换成了小图，换回来；图标夹在一句话中间的不要，别把话断开
    assert_eq!(seen("<p>生日快乐<img alt='🎂' src='https://e.com/1.png'>！点<img src='https://e.com/arrow.png' width=12 height=12>这里</p>"), "生日快乐🎂！点这里");
    // 国旗是两个字母拼的，两面旗算两个字
    assert_eq!(seen("<p>好<img alt='🇨🇳🇯🇵' src='https://e.com/1.png' width=300></p>"), "好🇨🇳🇯🇵");
    // 图前面的表情、五角星是要给人看的；只有一条竖线、一个点的，是用来隔开的
    for s in ["🎂", "★★★★☆", "→"] { assert_eq!(seen(&format!("<p>{s}<img src='https://e.com/a.png' width=300></p>")), format!("{s}\n{{a.png 300×?}}")); }
    for s in ["|", "·", "———"] { assert_eq!(seen(&format!("<p>{s}<img src='https://e.com/a.png' width=300></p>")), "{a.png 300×?}"); }
}

/// 一封信分成几段写的，图也是加起来算。多的不要，字照样都在
#[test]
fn 图太多的() {
    let mut shape = Shape { pieces: vec![web(&["1"]), web(&["2"])], ..Shape::default() };
    for each in [50, 300] {
        let r = Body::read(&shape, |p| Some(format!("{}<p>第{}段说完</p>", "<p><img src='https://e.com/a.png'></p>".repeat(each), p.number).into_bytes()));
        assert!(r.pictures().map(|p| p.id).eq(0..MOST_PICTURES) && r.cut && r.text() == "第1段说完\n\n第2段说完");
    }
    // 夹着上千张照片，也挤不掉后面的话
    let photo = |i: usize| PicturePart { number: format!("{i}"), id: "".into(), encoding: "base64".into(), size: 900, name: "".into(), attached: false };
    shape.pictures = (3..1003).map(photo).collect();
    shape.pieces = shape.pictures.iter().map(|p| Piece { picture: Some(p.clone()), ..Piece::default() }).chain([web(&["2"])]).collect();
    let r = Body::read(&shape, |_| Some("<p>都看完了</p>".into()));
    assert!(r.pictures().count() == MOST_PICTURES && r.cut && r.text() == "都看完了");
}

#[test]
fn 追踪用的小图和占位的图不要() {
    for s in ["src='https://e.com/a.gif' width=1 height=1", "src='https://e.com/a.gif' style='width:1px;height:1px'", "src='https://e.com/a.gif' width=600 height=1", "src='https://e.com/wf/open?u=1'", "src='https://e.com/a.gif' style='max-width:1px;max-height:1px'", "src='https://e.com/a.gif' style='max-width:1px'", "src='https://e.com/pixel.gif?id=1'", "src='https://e.com/a.png' style='display:none'", "src='https://192.168.1.1/a.png'", "src='https://e.com/side.png' width=8 height=300", "src='data:image/png;base64,AAAA'", ""] {
        assert_eq!(read(&format!("<p>字</p><img {s}>")).pictures().count(), 0, "{s}");
    }
    // 写着大小、有说明，或者能点的，是真的图
    assert_eq!(read("<img src='https://e.com/pixel-9.png' alt='Pixel 9'><img src='https://e.com/open.png' width=300><a href='https://e.com'><img src='https://e.com/track.png'></a>").pictures().count(), 3);
}

/// 一张大图切成几条寄来的，要能接回去；隔着空的，记得隔多高
#[test]
fn 切开的大图() {
    let slice = |n: usize, style: &str| format!("<tr><td style='{style}'><img src='https://e.com/{n}.png' width=600 style='display:block'></td></tr>");
    let r = read(&format!("<table cellpadding=0>{}{}{}<tr><td height=30></td></tr>{}</table>", slice(1, "padding:0"), slice(2, "padding:0"), slice(3, "padding:20px 0 10px"), slice(4, "padding:0")));
    assert_eq!(show(&r), "{1.png 600×?}\n\n{2.png 600×?}\n\n{3.png 600×?}\n\n{4.png 600×?}");
    assert_eq!(r.blocks.iter().map(|b| b.air).collect::<Vec<_>>(), [0.0, 0.0, 20.0, 40.0]);
    let cells = |style: &str, w: usize| read(&format!("<table><tr>{}</tr></table>", (1..4).map(|n| format!("<td style='{style}'><img src='https://e.com/{n}.png' width={w} height=80></td>")).collect::<String>())).blocks.remove(0);
    let (joined, spread) = (cells("padding:0", 200), cells("padding:0 10px", 200));
    assert!(joined.rank == Rank::Joined && spread.rank == Rank::Spread && joined.pictures.len() == 3);
    // 三格一共 600 宽：接上的占满卡片，隔着空的让出两条缝；每格都是整数，加起来不多不少
    assert_eq!((rooms(&joined), rooms(&spread)), (vec![119.0, 118.0, 119.0], vec![104.0, 104.0, 104.0]));
    // 比字宽一点、又占不满卡片的，缩到和字对齐
    assert_eq!(rooms(&cells("padding:0", 115)), [109.0, 110.0, 109.0]);
    let first = |s: &str| read(s).blocks.remove(0);
    // 格子多得一行放不下的，换行
    assert_eq!(first(&format!("<table><tr>{}</tr></table>", "<td style='padding:4px'><img src='https://e.com/1.png' width=60 height=60></td>".repeat(20))).rank, Rank::Flow);
    // 没写多宽的平分；放得下的不放大；单独一张可以占满卡片，在引用里的只到字那么宽
    assert_eq!(rooms(&first("<table><tr><td><img src='https://e.com/1.png'></td><td><img src='https://e.com/2.png' width=50 height=80></td></tr></table>")), [178.0, 178.0]);
    assert_eq!(rooms(&first("<table><tr><td><img src='https://e.com/1.png' width=100></td><td><img src='https://e.com/2.png' width=60 height=90></td></tr></table>")), [100.0, 60.0]);
    assert_eq!(first("<img src='https://e.com/1.png'>").rooms(356.0, 328.0), [(356.0, 328.0)]);
    assert_eq!(first("<blockquote><img src='https://e.com/1.png'></blockquote>").rooms(356.0, 328.0), [(316.0, 316.0)]);
}

#[test]
fn 图标跟着它的字() {
    let icon = "<img src='https://e.com/i.png' width=24 height=24>";
    for (s, want) in [
        (format!("<table><tr><td>{icon}</td><td>发货了，明天就能送到你手上</td></tr></table>"), "{i.png 24×24} 发货了，明天就能送到你手上"), (format!("<p>{icon} 发货了</p>"), "{i.png 24×24} 发货了"),
        // 一格商标、一格几个图标的，分成两行；一排社交图标并在一起；带图标的账单，还是账单明细
        (format!("<table><tr><td><img src='https://e.com/logo.png' width=140 height=40></td><td>{icon}{icon}</td></tr></table>"), "{logo.png 140×40}\n\n{i.png 24×24} {i.png 24×24}"),
        (format!("<a href='https://x.com/a'>{icon}</a> | <a href='https://e.com/b'>{icon}</a>"), "{[i.png 24×24]} {[i.png 24×24]}"),
        (format!("<table><tr><td>{icon}</td><td>月费</td><td>$10.90</td></tr></table>"), "| {i.png 24×24} 月费 | $10.90"),
        // 大图在字的左边，先图后字
        ("<table><tr><td><img src='https://e.com/shoe.jpg' width=200 height=200></td><td><p>跑鞋</p><p>还剩两双，颜色有蓝色和白色</p></td></tr></table>".into(), "{shoe.jpg 200×200}\n\n跑鞋\n\n还剩两双，颜色有蓝色和白色"),
        ("<a href='https://e.com/1' style='padding:8px;background:#000'>甲</a><a href='https://e.com/2' style='padding:8px;background:#000'>乙</a>".into(), "( ) [甲] | [乙]"),
    ] { assert_eq!(seen(&s), want); }
}

#[test]
fn 信里自己带着的图() {
    let pic = |n: &str, id: &str, attached: bool, name: &str| PicturePart { number: n.into(), id: id.into(), encoding: "base64".into(), size: 900, name: name.into(), attached };
    let one = |p: &PicturePart| Piece { picture: Some(p.clone()), ..Piece::default() };
    let (a, b, c) = (pic("2", "a@x", false, ""), pic("3", "b@x", true, "海报.png"), pic("4", "", false, ""));
    let mut shape = Shape { pieces: vec![web(&["1"]), one(&a), one(&c)], files: vec!["海报.png".into(), "发票.pdf".into()], pictures: vec![a.clone(), b.clone(), c.clone()] };
    let r = Body::read(&shape, |_| Some("<p>图在下面，一共有两张，都是信里自己带着的</p><img src='cid:a@x' width=300><img src='CID:b%40x'><img src='cid:找不到'>".into()));
    // 正文里用到的放在用它的地方；没用到的留在后面；当附件寄、正文里又用了的，不算附件
    assert_eq!(show(&r), "图在下面，一共有两张，都是信里自己带着的\n\n{第2块 300×?} {第3块}\n\n{第4块}");
    assert!(r.files == ["发票.pdf"] && r.pictures().map(|p| p.id).eq(0..3));
    // 藏起来的、小得看不见的，不会又跑到信末；当附件寄的还是附件。没写名字的，谁也对不上
    shape.files = vec!["海报.png".into()];
    let hid = Body::read(&shape, |_| Some("<p>这封信里藏着两张不给人看的图，还有一张没写清楚是哪张</p><img src='cid:a@x' style='display:none'><img src='cid:b@x' width=1 height=1><img src='cid:' alt='标志'>".into()));
    assert!(show(&hid) == "这封信里藏着两张不给人看的图，还有一张没写清楚是哪张\n\n标志\n\n{第4块}" && hid.files == ["海报.png"]);
    // 只有一张照片的信
    let only = Body::read(&Shape { pieces: vec![one(&c)], pictures: vec![c], ..Shape::default() }, |_| None);
    assert!(show(&only) == "{第4块}" && only.is_pictorial());
    // 网页那份只有一张找不到的、太大不会去取的图，就看纯文本那份
    shape.pieces = vec![Piece { plain: vec![part("2", false)], ..web(&["1"]) }];
    shape.pictures = vec![PicturePart { size: PicturePart::MOST + 1, ..pic("3", "大@x", false, "") }];
    for id in ["找不到", "大@x"] { assert_eq!(show(&Body::read(&shape, |p| Some(if p.html { format!("<img src='cid:{id}'>") } else { "账单在这里".into() }.into_bytes()))), "账单在这里"); }
}

#[test]
fn 纯文本里被拆开的行() {
    assert_eq!(show(&text("I can reproduce this on macOS 27.2. The panel closes as soon as the menu bar\nmanager redraws its overlay, even though the click was inside the panel.\n\n* only with two displays\n* not when it is off\n\n> Which version?\n\n-- \nView it: https://github.com/a/b\n")), "I can reproduce this on macOS 27.2. The panel closes as soon as the menu bar manager redraws its overlay, even though the click was inside the panel.\n\n• only with two displays\n• not when it is off\n\n> Which version?\n\nView it: [github.com/a/b]");
    assert_eq!(show(&text("发票已经开具，请查收附件。发票抬头和税号请仔细核对，如有错误请在三十天\n内联系我们重新开具。\n\n号码：263120\n金额：128.00 元\n[image: logo]\n==========\n请勿回复。")), "发票已经开具，请查收附件。发票抬头和税号请仔细核对，如有错误请在三十天内联系我们重新开具。\n\n号码：263120⏎金额：128.00 元\n\n请勿回复。");
    assert_eq!(show(&plain("one \ntwo\nthree", true, MOST)), "one two⏎three");
    assert_eq!(show(&text("要点：\n1. 甲\n2. 乙\n - 丙\n - 丁\n\n回头见\n- 安娜")), "要点：\n1. 甲\n2. 乙\n• 丙\n• 丁\n\n回头见\n- 安娜");
}

#[test]
fn 先用网页那份_没字才用纯文本() {
    let mut shape = Shape { pieces: vec![Piece { plain: vec![part("1", false)], ..web(&["2"]) }], files: vec!["发票.pdf".into()], ..Shape::default() };
    let long = "写得很全，一共有四十来个字，这样才看得出来到底用的是哪一份，再凑几个字就够了。";
    let pick = |shape: &Shape, html: &str, plain: &str| Body::read(shape, |p| Some(if p.html { html } else { plain }.as_bytes().to_vec()));
    let words = format!("纯文本里{long}");
    assert!(show(&pick(&shape, &format!("<p>网页那份也{long}</p>"), &words)).starts_with("网页"));
    let r = pick(&shape, "<img src=a>", &words);
    assert!(show(&r).starts_with("纯文本") && r.files == ["发票.pdf"]);
    // 整封都是图的，不拿纯文本顶替；只有一个小图标的不算
    assert_eq!(show(&pick(&shape, "<img src='https://e.com/a.jpg'>", &words)), "{a.jpg}");
    assert!(show(&pick(&shape, "<img src='https://e.com/a.jpg' width=20 height=20>", &words)).starts_with("纯文本"));
    // 不是两种写法，而是前后两段的，两段都要
    let two = |shape: &mut Shape, plain: bool| shape.pieces = vec![web(&["1"]), if plain { Piece { plain: vec![part("2", false)], ..Piece::default() } } else { web(&["2"]) }];
    two(&mut shape, true);
    assert_eq!(show(&pick(&shape, "<p>账单在上面</p>", "付款说明在下面")), "账单在上面\n\n付款说明在下面");
    // 前一段正好写满，后一段一个字都放不下，也要说一声没显示全
    let full = pick(&shape, &format!("<p>{}</p>", "字".repeat(MOST)), "放不下的");
    assert!(full.cut && letters(&full) == MOST);
    let none = Body::read(&shape, |_| None);
    assert!(none.blocks.is_empty() && none.files == ["发票.pdf"] && !none.cut);
    assert!(Body::read(&shape, |p| p.html.then(|| vec![65; p.room()])).cut);
    // 每一段都没超，加起来超了，也只显示那么多
    two(&mut shape, false);
    let (much, many) = (pick(&shape, &format!("<p>{}</p>", "字".repeat(20_000)), ""), pick(&shape, &"<p>字</p>".repeat(600), ""));
    assert!(much.cut && letters(&much) == MOST && many.cut && many.blocks.len() == MOST_BLOCKS);
    // 刚好卡在上限的一整段，不能因为多数了一个空格就整段不要
    shape.pieces = vec![web(&["1"])];
    let edge = pick(&shape, &format!("<p>{} y</p>", "字".repeat(MOST - 1)), "");
    assert!(edge.cut && letters(&edge) == MOST - 1);
}

fn letter(who: &str, address: &str, subject: &str) -> Letter { Letter { id: 1, thread: 1, from: who.into(), address: address.into(), subject: subject.into(), snippet: "".into(), date: 0, unread: true } }

#[test]
fn 哪封信下面放已付() {
    for (name, who, address, want) in [
        ("DMIT as3-pro-tiny", "DMIT, Inc.", "billing@dmit.io", true), ("Claude Pro", "Anthropic, PBC", "invoice@stripe.com", true), ("健身房", "超级健身房", "a@b.com", true), ("Linode", "Billing", "no-reply@akamai.com", true), ("蓝天云主机", "蓝天云主机", "a@b.com", true), ("Skyline VPS", "Support", "help@skyline.example", true),
        ("DMIT", "Chase", "a@chase.com", false), ("Apple Music", "Apple", "a@apple.com", false), ("VPS 香港", "vps", "a@vps.com", false), ("A", "a", "a@a.com", false),
    ] {
        let s = Subscription::new(name, money::parse("10").unwrap(), "USD", Cycle::MONTHLY, Day::new(2026, 12, 29), vec![]);
        assert_eq!(letter(who, address, "").comes_from(&s), want, "{name} ← {who}");
    }
    let about = |subject: &str, body: Option<&str>| letter("", "", subject).is_about_paying(body.map(read).as_ref());
    assert!(about("Automatic renewal failed: Invoice #1", None) && about("续费失败", Some("")) && about("提醒", Some("<p>您的信用卡扣款失败</p>")) && about("ご請求金額のお知らせ", None));
    assert!(!about("Weekly update", Some("<p style='font-size:16px'>这周更新了三个功能，都在下面。</p><p style='font-size:11px'>Manage billing</p>")) && !about("您的重設密碼請求", None));
}

/// 只取开头一段，在哪里切断都不能崩；标签没关、关错了也一样
#[test]
fn 写坏的和切断的() {
    let whole = "<html><style>.a{display:none}</style><table><tr><td><p style=\"font-size:20px\">一<b>二</p></b><a href='https://e.com/?a=1&amp;b=2'>三</td></td><td>四&nbsp;&#x4F60;<!-- 注 --></table></div></td>五<ul><li>六<li>七</ul>";
    for n in 0..=whole.len() { read(&String::from_utf8_lossy(&whole.as_bytes()[..n])); }
    assert_eq!(seen(whole), "# 一**二**\n\n[三]\n\n四 你\n\n五\n\n• 六\n• 七");
    assert_eq!(seen("a < b <3 &amp;lt; &#146;s &eacute;&Eacute; &#0;&#xD800;&#99999999;"), "a < b <3 &lt; ’s éÉ &#xD800;&#99999999;");
}

struct Roll(u64);
impl Roll { fn to(&mut self, n: usize) -> usize { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (self.0 >> 33) as usize % n } }

/// 标签、属性和字随便拼，也不能崩：提前取正文时就会碰到，崩了等于被人关掉
#[test]
fn 随便拼的信() {
    const BITS: &[&str] = &["<table>", "<tr>", "<td", "<div", "<a href=https://e.com/?", "<img src=https://e.com/", "<img src=cid:a", "<img", "<li>", "<ol start=", "</td>", "</table>", "</div>", "</a>", "<b>", "<style>.a{", "display:none", "}", "</style>", " class=a", " style=\"", " width=", " height=", " alt=", "width:", "font-size:", "padding:", "1e400", "-1px", "nan", "50%", "600", "0", "\"", "'", ">", " ", "\n", "render?auto", "open", "a.png", "&", "&#xD800;", "&nbsp;", "\0", "🐱", "e\u{301}", "字", "https://", "<!--", "-->", "logo"];
    let mut d = Roll(11);
    for _ in 0..20_000 {
        let r = read(&(0..d.to(60)).map(|_| BITS[d.to(BITS.len())]).collect::<String>());
        (r.text(), r.is_pictorial());
        for b in &r.blocks { for (p, (room, inner)) in b.pictures.iter().zip(b.rooms(356.0, 328.0)) { assert!(room.is_finite() && inner.is_finite()); p.common(); } }
    }
}

/// 存心写得很怪的，也不能把 Mio 拖住
#[test]
fn 很怪的邮件也很快() {
    let quick = |name: &str, most: u64, f: &dyn Fn()| { let t = Instant::now(); f(); assert!(t.elapsed() < Duration::from_secs(most), "{name} {:?}", t.elapsed()); };
    for piece in ["<svg>", "<div>", "</div>", "<b><table><td>", "<!--", "<a href=", "<li>", "<style>.a{", "&", "a.", "<p>----------", "<br>x", "[cid:", "https://a.com/", ")", "-", "<b></i>", "<ul></ol>", "<i><p>x</i>", "<table><tr><td>x", "a\u{FE0F}", "\u{200D}", "<img src='https://e.com/a.png' width=20>", "<table><tr><td><img src='https://e.com/a.png'>", "<img style='width:", "<img src='cid:a'>x", "<", "=?", "<a@", "h", "www.", "[h"] {
        let s = format!("https://example.com/x{}x)", piece.repeat(300_000 / piece.len()));
        quick(piece, 3, &|| { read(&s); });
        quick(piece, 3, &|| { text(&s); });
        quick(piece, 3, &|| { mime::snippet(s.as_bytes(), "8bit", None, true); });
        quick(piece, 3, &|| { mime::header(&s); mime::sender(&s); });
    }
    // 一长串标点后面跟着几千个小图标，不能每个图标都把标点从头看一遍；标签名和类名都很长很多时，也不能乘起来
    quick("图标", 1, &|| assert_eq!(read(&format!("{}字{}", ".".repeat(29_000), "<img src=cid:a width=9>".repeat(11_000))).blocks.len(), 1));
    for piece in ["x", "\u{301}"] { quick("标签", 1, &|| assert_eq!(seen(&format!("<style>b.a{{display:none}}</style><x{} class=\"{}\">字", piece.repeat(150_000 / piece.len()), "a ".repeat(75_000))), "字")); }
}

/// 一条很长的链接拆成很多截，也只算一份；一个标签上写几万项，也不慢
#[test]
fn 占多少内存() {
    let far = "a".repeat(100_000);
    let b = read(&format!("<a href='https://e.com/{far}'>{}</a>", "<b>x</b>y".repeat(5_000)));
    assert!((100_000..2_000_000).contains(&b.weight()), "{}", b.weight());
    let many = |sep: &str, end: &str| (0..40_000).map(|i| format!("k{i}{sep}1{end}")).collect::<String>();
    let start = std::time::Instant::now();
    assert_eq!(seen(&format!("<p {}>甲</p><p style='{}'>乙</p>", many("=", " "), many(":", ";"))), "甲\n\n乙");
    // 用得到的写在最后，也照样算
    assert_eq!(seen(&format!("<p {} hidden>甲</p><p style='{};display:none'>乙</p><p>丙</p>", many("=", " "), many(":", ";"))), "丙");
    assert!(start.elapsed().as_secs_f64() < 2.0, "{:?}", start.elapsed());
}

/// 商标的说明不用再念一遍发件人；别的说明一句都不能少
#[test]
fn 只是商标() {
    for (say, from, want) in [("Webshare", "Webshare", true), ("webshare Logo", "Webshare", true), ("Acme logo", "Acme Support", true), ("DMIT Logo", "DMIT, Inc.", true), ("logo", "Acme", true), ("X logo", "Example Shop", false), ("Support", "Acme Support", false), ("别家 logo", "Acme", false), ("Catálogo", "Acme", false), ("今天有优惠", "Acme", false)] {
        assert_eq!(read(&format!("<img src=https://e.com/a.png alt='{say}' width=600>")).blocks[0].names(from), want, "{say}");
    }
}

#[test]
fn 太长的只留前面() {
    let r = read(&"<p>一二三四五六七八九十</p><p>不重复</p>".repeat(5000));
    assert!(r.cut && letters(&r) < MOST + 100 && text(&"一二三四五六七八九十\n".repeat(5000)).cut);
    assert!(!read(&format!("<p>字</p>{}", " ".repeat(100)).repeat(700)).cut, "源码里的缩进不算字数");
    assert!(letters(&read(&"a ".repeat(90_000))) <= MOST && letters(&read(&format!("<pre>x{}x", "<br>".repeat(60_000)))) <= MOST, "空格和换行也算");
    // 一整段不换行的也一样，断在网址中间的那半截不要
    for r in [read(&format!("<p>{}", "字".repeat(90_000))), text(&"字".repeat(90_000)), text(&format!("{} https://example.com/abc", "字".repeat(29_990)))] { assert!(r.cut && (29_000..=30_100).contains(&letters(&r)) && !r.text().contains("example"), "{}", letters(&r)); }
}

// MARK: 防追踪

/// 随便编的，长得像各家给每个人单独编的那种
fn codes() -> (&'static str, &'static str, &'static str) { ("9f8e7d6c-1234-5678-9abc-def012345678", "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d", "gAAx7Kq2mTzR9wVbYc4LhPnQe8sJdFuXo3iWkZr6HvMtBy1CaNfE5GjUlSpD0") }
fn url(s: &str) -> Url { Url::web(s).unwrap() }

/// 去掉编号后谁来取都一样的，自动取。空着是照原样
#[test]
fn 人人一样的() {
    let (uuid, hex, code) = codes();
    for (s, want) in [
        (format!("https://mcusercontent.com/{hex}/images/{uuid}.png"), None), (format!("https://d3k81ch9hvuctc.cloudfront.net/company/AbC123/images/{uuid}.jpeg"), None), ("https://userimg-assets.customeriomail.com/images/client-env-12345/1700000000000_hero_01HABCDEFGHJKMNPQRSTVWXYZ0.png".to_owned(), None),
        ("https://storage.mlcdn.com/account_image/123456/ZaYbXcWdVeUfTgShRiQjPkOlNmMnLoKpJqIr12Hs.png".to_owned(), None), ("https://stripe-images.s3.amazonaws.com/emails/acct_1AbCdEf/1/twelve_degree_icon@2x.png".to_owned(), None), ("https://cdn.jsdelivr.net/npm/pkg@1.2.3/logo.png".to_owned(), None), ("https://i0.hdslb.com/bfs/archive/abc.jpg@640w_400h_1c.webp".to_owned(), None), ("https://img10.360buyimg.com/n1/jfs/t1/1234/5/678/90123/5f0a1b2cE3d4e5f6a/0123456789abcdef.jpg!cc_800x800".to_owned(), None), (format!("https://pub-{hex}.r2.dev/logo.png"), None),
        (format!("https://substackcdn.com/image/fetch/$s_!AbCd!,w_1100,c_limit,f_auto,q_auto:good,fl_progressive:steep/https%3A%2F%2Fsubstack-post-media.s3.amazonaws.com%2Fpublic%2Fimages%2F{uuid}_1200x800.png"), None), ("https://track.example.com/images/logo.png".to_owned(), None), ("https://i0.wp.com/blog.example.com/a.png?resize=600%2C400&ssl=1".to_owned(), None), ("https://example.com/Newsletter-December-2026-Header-Image-Final-Version-2-1200x600.png".to_owned(), None), ("https://d1.cloudfront.net/PoPqpb28RqKwZYoU7XBA_Bildschirmfoto-2014-09-20-um-16.09.35_06_0.gif".to_owned(), None),
        ("https://1234.fs1.hubspotusercontent-na1.net/hub/1234/hubfs/My%20Logo.png?width=600&upscale=true&name=My%20Logo.png".to_owned(), Some("https://1234.fs1.hubspotusercontent-na1.net/hub/1234/hubfs/My%20Logo.png?width=600&upscale=true".to_owned())),
        (format!("https://media.beehiiv.com/cdn-cgi/image/fit=scale-down,format=auto,quality=80/uploads/asset/file/{uuid}/hero.png?t=1700000000"), Some(format!("https://media.beehiiv.com/cdn-cgi/image/fit=scale-down,format=auto,quality=80/uploads/asset/file/{uuid}/hero.png"))),
        ("https://cdn.shopify.com/s/files/1/0001/2345/files/shoe_600x.jpg?v=1700000000".to_owned(), Some("https://cdn.shopify.com/s/files/1/0001/2345/files/shoe_600x.jpg".to_owned())), ("https://example.com/a.png?1700000000".to_owned(), Some("https://example.com/a.png".to_owned())), (format!("https://example.com/a.png?utm_source=mail&utm_campaign={code}#top"), Some("https://example.com/a.png".to_owned())), (format!("https://e.com/a.png?v={hex}&w=600"), Some("https://e.com/a.png?w=600".to_owned())), ("https://cdn.example.com/1a2b3c4d5e6f7a8b9c0d1e2f/1a2b3c4d5e6f7a8b9c0d1e2f_Hero%20image%20final.png".to_owned(), None), ("https://emails-prod-us-east-1-123456789012.s3.amazonaws.com/logo.png".to_owned(), None), ("https://example.com/sites/default/files/styles/large/public/photo.jpg?itok=AbCd1234".to_owned(), None),
        (format!("https://files.constantcontact.com/0a1b2c3d001/{uuid}.png?rdr=true"), None), (format!("https://content.app-us1.com/AbCd1/2026/01/02/{uuid}.png?r=1234567"), Some(format!("https://content.app-us1.com/AbCd1/2026/01/02/{uuid}.png"))), (format!("https://ph-files.imgix.net/{uuid}.png?auto=compress&codec=mozjpeg&cs=strip&auto=format&w=72&h=72&fit=crop&frame=1&dpr=2"), None),
        // 决定图长什么样的，一个都不能少
        ("https://x.oss-cn-hangzhou.aliyuncs.com/a.png?x-oss-process=image/resize,m_lfit,w_600/format,webp".to_owned(), None), ("https://img.example.com/a.jpg?imageView2/1/w/200/h/200".to_owned(), None), ("https://images.pexels.com/photos/1/a.jpeg?auto=compress&cs=tinysrgb&w=600".to_owned(), None),
        // 网址里不写格式，但说得清是图的
        ("https://e.com/a.png?auto".to_owned(), None), ("https://e.com/render?f&fm=webp".to_owned(), None),
        ("https://avatars.githubusercontent.com/u/9919?s=40&v=4".to_owned(), Some("https://avatars.githubusercontent.com/u/9919?s=40".to_owned())), ("https://gw.alicdn.com/imgextra/i1/O1CN01Vsbhxr1zTVEa8HhZP_!!6000000006715-2-tps-1200-400.png".to_owned(), None), (format!("https://files.stripe.com/links/{code}{code}"), None), (format!("https://i.ytimg.com/vi/AbC/mqdefault.jpg?sqp={code}"), None), (format!("https://i.scdn.co/image/{hex}1a2b3c4d"), None), (format!("https://mmbiz.qpic.cn/mmbiz_png/{code}/640?wx_fmt=png"), None), (format!("https://lh3.googleusercontent.com/{code}=w600"), None), ("https://pbs.twimg.com/media/GaBcDeFgHiJkLmN?format=jpg&name=small".to_owned(), None), ("https://images.example.com/hero?auto=compress%2Cformat&w=600".to_owned(), None),
    ] { assert_eq!(track::common(&url(&s), false).map(|u| u.as_str().to_owned()), Some(want.unwrap_or(s))); }
}

/// 可能认得出你的，不取
#[test]
fn 可能认得出你的() {
    let (uuid, hex, code) = codes();
    for s in [
        format!("https://u1234.ct.sendgrid.net/wf/open?upn=u001.{code}"), format!("https://links.example.com/s/eo/{code}{code}/{code}/21"), format!("https://example.us1.list-manage.com/track/open.php?u={hex}&id=1a2b&e=3c4d"), format!("https://track.customer.io/e/o/{code}"), format!("https://pstmrk.it/open?m=v3_1.{code}"), format!("https://abc.r.us-east-1.awstrack.me/I0/0100017b655e9634-{uuid}-000000/{code}=211"), format!("https://github.com/notifications/beacon/{code}.gif"), "https://example.com/image.php?id=5".to_owned(),
        "https://e.com/render?auto".to_owned(), "https://e.com/render?format&w=600".to_owned(), "https://sli.example.com/imp?s=810140&e=me@example.com&stpe=default".to_owned(), "https://img.example.com/render/me%40example.com/logo.png".to_owned(), "https://img.example.com/me@example.com.png".to_owned(), format!("https://img.example.com/{code}/logo.png"), format!("https://img.example.com/{hex}{hex}{hex}/logo.png"), format!("https://track.example.com/logo/{uuid}.png"), "https://img.example.com/u001.gAAx7Kq2mTzR9wVbYc4Lh-PnQe8sJdFuXo3iWkZr6HvMtBy1CaNfE5_GjUlSpD0.png".to_owned(), "https://example.com/logo.png?w=123456789".to_owned(), "https://club.example.org/logo.png?member=4711".to_owned(),
        "https://e.com/a.png?s=ab12cd34ef56".to_owned(), "https://e.com/a.png?width=alice".to_owned(), "https://e.com/a.png?size=a1b2c3d4".to_owned(), "https://e.com/a.png?f=4711".to_owned(), "https://e.com/a.png?alice".to_owned(), "https://e.com/a.png?w=600;uid=4711".to_owned(), "https://e.com/logo.png;uid=4711".to_owned(), "https://e.com/uid=4711/logo.png".to_owned(), "https://e.com/me%2540example.com/logo.png".to_owned(), "https://e.com/alice%40gmail.com-200x200.png".to_owned(), format!("https://e.com/{hex}{hex}/logo.png"), format!("https://e.com/{hex}{hex}.png"), format!("https://{hex}1a2b3c4d.e.com/logo.png"), format!("https://imagedelivery.net/AbC/{code}/public"), "https://1.2.3.4.bc.googleusercontent.com/open".to_owned(), "https://e.com/open/4711.png".to_owned(), format!("https://e.com/open-{uuid}.png"), "https://e.com/a.png?w=600;u=4711".to_owned(), "https://e.com/a.png?size=me@example.com".to_owned(), format!("https://e.com/{hex}_{hex}/hero.png"), format!("https://e.com/{uuid}.{uuid}.png"), format!("https://{uuid}.e.com/logo.png"), "https://images.unsplash.com/photo-123456789?member=4711".to_owned(), format!("https://e.com/a.png?itok={hex}"), "https://e.com/a.png?me@example.com=true".to_owned(), format!("https://e.com/a.png?r={code}"), "https://images1-focus-opensocial.googleusercontent.com/gadgets/proxy?container=focus&url=https%3A%2F%2Ft.example.com%2Fa.png".to_owned(), format!("https://ci3.googleusercontent.com/proxy/{code}=s0-d-e1-ft"), format!("https://mosaic.scdn.co/640/{hex}{hex}{hex}"),
        // 要带着签名才给看的；二维码去掉参数就成了另一张
        format!("https://preview.redd.it/abc.jpg?width=640&crop=smart&auto=webp&s={hex}"), format!("https://media.licdn.com/dms/image/v2/D4E/photo-shrink_100/0/1700000000000?e=1800000000&v=beta&t={code}"), format!("https://b.s3.amazonaws.com/a.png?X-Amz-Signature={hex}"), format!("https://private-user-images.githubusercontent.com/1/2.png?jwt={code}"), "https://tickets.example.com/qr.png?code=A12345".to_owned(), "https://ui-avatars.com/api/?name=Alice&format=png".to_owned(), "https://e.com/thumb.jpg?v=dQw4w9WgXcQ".to_owned(),
    ] { assert_eq!(track::common(&url(&s), false), None, "{s}"); }
}

/// 小得看不见的，哪些算追踪。撑空当的不算
#[test]
fn 数追踪() {
    let (uuid, hex, code) = codes();
    for s in [&format!("https://notifications.google.com/g/img/AD-{code}.gif"), "https://link.example.com/ss/o/u001.AbCdEfGhIjKl/4a7/ZyXwVuTsRqPo/ho.gif", &format!("https://t.example.com/t/{hex}/spacer.gif"), "https://example.com/123ef89329817898/3248932743", "https://www.facebook.com/tr?id=1&ev=PageView", "https://example.com/pixel.gif", "https://link.example.com/mo/W37jKbRM_645781705_2447263.gif", "https://j.example.com/Mail/Gif/9v96vM1dgN1UEWub2mRhNBg_.gif"] { assert!(track::spies(&url(s), true, false), "{s}"); }
    for s in ["https://www.redditstatic.com/spacer.gif", "https://image.example.com/lib/fe90157070640d7a7c/m/3/pi_svc_spacer.gif", "https://www.paypalobjects.com/images/sidebar-gradient.png", "https://www.example.com/images/logo_mobile.png?v=3", "https://d1.cloudfront.net/oD2XPM6QQiajFKLdePkw_gmail_fix.gif"] { assert!(!track::spies(&url(s), true, false), "{s}"); }
    // 看得见、什么都没写的，网址自己说了才算；说不准的留着，让用户决定
    for (s, fetched) in [("https://t.example.com/AbC12dEfGh34IjKlMn.gif", false), ("https://t.example.com/AbC12dEfGh34IjKlMn/o.gif", false), ("https://media.giphy.com/media/3o7TKSjRrfIPjeiVyM/giphy.gif", true), ("https://d1.cloudfront.net/x6ZC1VfwQSczKhp5fkRu_newbg_07.gif", true)] {
        let u = url(s);
        assert!(!track::spies(&u, false, false) && track::common(&u, true).is_some() == fetched && track::common(&u, false).as_ref() == Some(&u), "{s}");
    }
    let page = |s: &str| url(&format!("https://e.com/{s}"));
    for s in ["open?u=1", "open/4711.gif", "wf/open?upn=1", "track/open.php?u=1", "pixel.gif", "1x1_pixel.png", "email-open/a1.gif", &format!("beacon/{code}.gif"), &format!("open-{uuid}.gif"), "open-u7k2m9xab4.gif", "pixel1.gif"] { assert!(track::spies(&page(s), false, false), "{s}"); }
    for s in ["open-source.png", "image?id=1", "unopened-envelope.png?signature=abc", "track-your-order.png?x=1", "tracking/hero.png", "pixel-7-pro.png", "open/header2.png", "open-cafe-berlin.png"] { assert!(!track::spies(&page(s), false, false), "{s}"); }
}

/// 网址是别人写的，再怪也不能出错；取的地址只会比原来少，不会多出东西
#[test]
fn 怪网址() {
    const BITS: &[&str] = &["a.png", ".gif", "%", "%zz", "%2F", "%40", "@", "?", "&", "=", "#", "/", ";", "w=9", "v=1", "f=auto", "auto", "format", "fm", "ext=", "é", "图", " ", "|", "[", "\\", "\"", "\0", "x", "9f8e7d6c5b4a39281706", "..", "+", ":", "wx_fmt=png", "open", "name=", "½", "a.b@"];
    let mut d = Roll(7);
    for k in 0..30_000 {
        let host = ["e.com", "track.e.com", "mmbiz.qpic.cn", "lh3.googleusercontent.com", "i.scdn.co"][d.to(5)];
        let n = if k % 100 == 0 { 400 } else { d.to(9) };
        let s = format!("https://{host}/{}", (0..n).map(|_| BITS[d.to(BITS.len())]).collect::<String>());
        let Some(u) = site(&s) else { continue };
        track::spies(&u, k % 2 == 0, false);
        if let Some(c) = track::common(&u, k % 3 == 0) { assert!(c.path() == u.path() && c.host() == u.host() && c.as_str().len() <= u.as_str().len(), "{s}"); }
    }
    // 有人故意写得很长，也要马上算完
    for s in ["a/", "%2540", "w=9&", "aB3", "@a.", ".png", "9-"] {
        for head in ["", "?"] {
            let (u, t) = (site(&format!("https://e.com/{head}{}", s.repeat(300_000 / s.len()))).unwrap(), Instant::now());
            (track::spies(&u, true, false), track::common(&u, true));
            assert!(t.elapsed() < Duration::from_secs(3), "{head}{s} {:?}", t.elapsed());
        }
    }
}

#[test]
fn 信里拦下几个() {
    let page = "<p>你好</p><img src='https://e.com/wf/open?u=1' width=1 height=1><img src='https://e.com/spacer.gif' width=1 height=20><div style='display:none'><img src='https://e.com/hero.png' width=600><img src='https://t.e.com/beacon/a' width=1></div><img src='https://e.com/open?u=2'><img hidden width=600 src='https://e.com/open?u=3'>";
    let (r, sites) = (read(page), ["e.com", "t.e.com", "e.com", "e.com"]);
    assert!(r.trackers == sites && r.pictures().count() == 0);
    // 网页那份没写什么，改用纯文本的，也照样数
    let shape = Shape { pieces: vec![Piece { plain: vec![part("2", false)], ..web(&["1"]) }], ..Shape::default() };
    let two = Body::read(&shape, |p| Some(if p.html { page } else { "这是纯文本那份，写得比网页那份多" }.into()));
    assert!(two.trackers == sites && two.text().starts_with("这是纯文本"));
    // 看得见、但可能认得出你的，留着位置和说明，不算追踪
    let ad = read("<img src='https://e.com/imp?e=me@example.com' width=600 alt='广告'><img src='https://e.com/a.png' width=600>");
    assert!(ad.trackers.is_empty() && ad.pictures().map(|p| p.common().is_some()).eq([false, true]));
    // 服务商在通知信里常用的两种：藏起来的一张，网址里是一长串编号
    let (_, _, code) = codes();
    for (src, host) in [(format!("http://links.example.com/s/eo/{code}{code}/{}/21", &code[..43]), "links.example.com"), (format!("https://url1234.mail.example.com/wf/open?upn=u001.{code}"), "url1234.mail.example.com")] {
        for how in ["width=1 height=1 style='display:none'", "width=1 height=1", "style='display:none;max-height:0'", "", "alt='Open'"] {
            let r = read(&format!("<img src='{src}' {how}><p>你的账号有新动静</p>"));
            assert!(r.trackers == [host] && r.pictures().count() == 0, "{src} {how}");
        }
    }
    // 写着说明的图片文件，名字碰巧是 track.png，不是追踪；写了大小、带着链接的，留着让用户决定
    for img in ["src='https://e.com/images/track.png' alt='物流'", "src='https://e.com/wf/open?u=1' width=600", "src='https://e.com/wf/open?u=1' alt='头图' height=200"] { let r = read(&format!("<img {img}>")); assert!(r.trackers.is_empty() && r.pictures().count() == 1); }
    // 前面塞得再多，后面的也照样拦
    let (n, t) = (7000, Instant::now());
    let r = read(&("<img src=https://e.com/wf/open?u=1>".repeat(n) + "<p>你好</p>"));
    assert!(r.trackers.len() == n && r.pictures().count() == 0 && t.elapsed() < Duration::from_secs(5));
}

#[test]
fn 私人邮箱() {
    for (address, want) in [("me@Gmail.com", true), ("someone@qq.com", true), ("a@yahoo.co.uk", true), ("a@hotmail.fr", true), ("a@outlook.jp", true), ("a@tutanota.com", true), ("system@notice.aliyun.com", false), ("noreply@dmit.io", false), ("noreply@live.example.com", false), ("news@email.yahoo.com", false), ("no-reply@accounts.google.com", false), ("", false)] { assert_eq!(letter("", address, "").is_personal(), want, "{address}"); }
}

// MARK: 取图

/// 图本来多大、信里怎么写、该画多大。卡片 356 宽，字 328 宽
#[test]
fn 画多大() {
    let order = |size: Size, scale: f64| Order { size, room: 356.0, inner: 328.0, scale, ..Order::default() };
    let wide = |width: Option<f64>, height: Option<f64>| Size { width, height, ..Size::default() };
    for (w, h, width, height, scale, want) in [
        // 大的占满，差一点的和字对齐，小的不放大
        (1200.0, 600.0, None, None, 1.0, (356.0, 178.0)), (600.0, 200.0, Some(600.0), None, 1.0, (356.0, 119.0)), (340.0, 100.0, None, None, 1.0, (328.0, 96.0)), (120.0, 40.0, None, None, 1.0, (120.0, 40.0)),
        // 写了多大按写的；凑成整数个像素
        (240.0, 80.0, Some(120.0), None, 2.0, (120.0, 40.0)), (100.0, 50.0, None, Some(20.0), 1.0, (40.0, 20.0)), (10.0, 10.0, Some(600.0), Some(4.0), 1.0, (356.0, 2.0)), (1200.0, 777.0, Some(600.0), None, 2.0, (356.0, 230.5)),
    ] { assert_eq!(order(wide(width, height), scale).fit(w, h), want); }
    assert_eq!(order(Size { free: true, ..wide(Some(300.0), Some(999.0)) }, 1.0).fit(600.0, 200.0), (300.0, 100.0));
    assert_eq!(order(Size { most: Some(200.0), tallest: Some(50.0), ..Size::default() }, 1.0).fit(600.0, 300.0), (100.0, 50.0));
    // 故意写得离谱高的，不照着留位置
    assert_eq!(order(wide(Some(356.0), Some(5e9)), 2.0).fit(3.0, 3e7), (356.0, TALLEST));
    // 切成几条的，凑整以后还是一样宽、接得上
    for (w, h) in [(600.0, 333.0), (600.0, 71.0), (600.0, 412.0)] { let (a, d) = order(wide(Some(600.0), None), 2.0).fit(w, h); assert!(a == 356.0 && (d * 2.0).fract() == 0.0); }
}

#[test]
fn 哪些网址去得() {
    for (s, want) in [
        ("https://e.com/a.png", Some("https://e.com/a.png")), (" http://e.com/a.png ", Some("https://e.com/a.png")), ("//cdn.e.com/a", Some("https://cdn.e.com/a")), ("HTTP://E.com/a b", Some("https://E.com/a%20b")), ("https://e.com:443/a", Some("https://e.com:443/a")), ("https://xn--fsqu00a.xn--0zwm56d/a", Some("https://xn--fsqu00a.xn--0zwm56d/a")),
        ("https://192.168.1.1/a", None), ("https://0x7f000001/a", None), ("https://[::1]/a", None), ("https://localhost/a", None), ("https://nas.local/a", None), ("https://router.lan/a", None), ("https://10.0.0.1.home/a", None), ("https://e.com:8443/a", None), ("https://me:pw@e.com/a", None), ("ftp://e.com/a", None), ("file:///etc/passwd", None), ("data:image/png;base64,AA", None), ("a.png", None), ("", None),
    ] { assert_eq!(site(s).as_ref().map(Url::as_str), want, "{s}"); }
}

#[test]
fn 网站说转去哪儿() {
    let from = site("https://e.com/a/b.png?x=1").unwrap();
    for (to, want) in [
        ("https://cdn.e.com/c.png", Some("https://cdn.e.com/c.png")), ("http://cdn.e.com/c.png", Some("https://cdn.e.com/c.png")), ("//cdn.e.com/c", Some("https://cdn.e.com/c")), ("/c.png?y=2", Some("https://e.com/c.png?y=2")), ("c.png", Some("https://e.com/a/c.png")), ("?y=2", Some("https://e.com/a/b.png?y=2")),
        ("https://192.168.1.1/a.png", None), ("https://localhost/a", None), ("file:///etc/passwd", None), ("ftp://e.com/a", None), ("https://e.com:8443/a", None),
    ] { assert_eq!(follow(&from, to).as_ref().map(Url::as_str), want, "{to}"); }
    assert_eq!(follow(&site("https://e.com").unwrap(), "c.png").unwrap().as_str(), "https://e.com/c.png");
}

#[test]
fn 交给小进程的每一件() {
    let (mut all, order) = (vec![], Order { id: 3, from: "https://e.com/图.png".into(), size: Size { width: Some(600.0), most: Some(0.0), free: true, ..Size::default() }, room: 360.0, inner: 332.0, scale: 1.5 });
    let some = [Parcel { what: What::Ask, order: order.clone(), data: vec![] }, Parcel { what: What::Whole, order: Order { from: String::new(), ..order.clone() }, data: vec![7; 70_000] }, Parcel { what: What::Lost, order, data: vec![] }];
    for p in &some { p.write(&mut all).unwrap(); }
    let mut from = &all[..];
    for p in &some { assert_eq!(&Parcel::read(&mut from).unwrap(), p); }
    assert!(Parcel::read(&mut from).is_err() && Parcel::read(&mut &all[..40]).is_err());
}

#[test]
fn 交回来的每一张() {
    let some = |width: f64, height: f64, across: u32, down: u32| Answer { width, height, across, down, ..Answer::new(1) };
    for r in [Answer { tone: 200, ..some(356.0, 178.5, 712, 357) }, Answer::new(0), some(20.0, 20.0, 0, 0)] { assert_eq!(Answer::read(&r.bytes()), Some(r)); }
    // 尺寸离谱的不认，免得照它说的去要内存
    for r in [some(9.0, 9.0, 20_000, 1), some(9.0, 9.0, 16_000, 16_000), some(9.0, 9.0, u32::MAX, u32::MAX), some(9.0, 9.0, 4, 0), some(-9.0, 9.0, 0, 0), some(9.0, 20_001.0, 0, 0), some(1001.0, 9.0, 0, 0)] { assert_eq!(Answer::read(&r.bytes()), None); }
    assert_eq!(Answer::read(&[1, 2, 3]), None);
}
