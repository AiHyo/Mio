import Foundation
import Testing
@testable import MioCore
@testable import MioMail

private func b(_ s: String) -> [UInt8] { Array(s.utf8) }
private func gb(_ s: String) -> [UInt8] { Array(s.data(using: String.Encoding(rawValue: CFStringConvertEncodingToNSStringEncoding(CFStringEncoding(CFStringEncodings.GB_18030_2000.rawValue))))!) }

@Suite struct 邮件解码 {
    @Test(arguments: [
        ("Hello", "Hello"), ("=?UTF-8?B?5L2g5aW9?=", "你好"), ("=?utf-8?Q?Caf=C3=A9_au_lait?=", "Café au lait"), ("Re: =?utf-8?B?5L2g5aW9?= OK", "Re: 你好 OK"),
        ("=?utf-8?B?5L2g?=\r\n =?utf-8?B?5aW9?=", "你好"), ("=?utf-8?Q?a?= =?utf-8?Q?b?=", "ab"), ("=?utf-8?Q?a?= x =?utf-8?Q?b?=", "a x b"),
        ("=?gb2312?B?xOO6ww==?=", "你好"), ("=?iso-2022-jp?B?GyRCRnxLXBsoQg==?=", "日本"), ("=?Shift_JIS?B?k/qWew==?=", "日本"), ("=?utf-8*en?Q?hi?=", "hi"),
        ("=?iso-8859-1?Q?=A35?=", "£5"), ("=?windows-1252?Q?=8020?=", "€20"), ("=?x-unknown?Q?abc?=", "abc"), ("=?utf-8?B?5L2g5aW9", "=?utf-8?B?5L2g5aW9"), ("", ""),
        ("Long\r\n\tsubject", "Long subject"),
    ]) func 标题(raw: String, want: String) { #expect(MIME.header(raw) == want) }

    @Test func 一个字被切成两段() {
        let all = b("你好"), one = Data(all[..<4]).base64EncodedString(), two = Data(all[4...]).base64EncodedString()
        #expect(MIME.header("=?utf-8?B?\(one)?= =?utf-8?B?\(two)?=") == "你好")
    }

    @Test func 没有声明编码的国标标题() { #expect(MIME.header(gb("账单已生成")) == "账单已生成") }

    @Test(arguments: [
        ("GitHub <noreply@github.com>", "GitHub", "noreply@github.com"), ("\"Chase, Inc.\" <A@Chase.com>", "Chase, Inc.", "a@chase.com"), ("<a@b.com>", "a@b.com", "a@b.com"), ("a@b.com", "a@b.com", "a@b.com"),
        ("a@b.com (Bob Lee)", "Bob Lee", "a@b.com"), ("=?utf-8?B?5L2g5aW9?= <x@y.cn>", "你好", "x@y.cn"), ("\"=?utf-8?B?5L2g5aW9?=\" <x@y.cn>", "你好", "x@y.cn"), ("One <1@a.com>, Two <2@a.com>", "One", "1@a.com"),
        ("\"O\\\"Neil\" <o@n.com>", "O\"Neil", "o@n.com"), ("", "", ""), ("坏掉 <", "坏掉", ""), ("\"没关上 <a@b.com>", "没关上", "a@b.com"),
    ]) func 发件人(raw: String, name: String, address: String) { let s = MIME.sender(raw); #expect(s.name == name); #expect(s.address == address) }

    @Test func 取头部字段() {
        let h = b("Subject: =?utf-8?B?5L2g?=\r\n =?utf-8?B?5aW9?=\r\nFrom: A <a@b.com>\r\n\r\n")
        #expect(MIME.header(MIME.field("subject", in: h)!) == "你好"); #expect(MIME.sender(MIME.header(MIME.field("From", in: h)!)).address == "a@b.com"); #expect(MIME.field("Date", in: h) == nil)
    }

    @Test func 摘要() {
        #expect(MIME.snippet(b("Hi there,\r\n\r\n  your bill is ready.  "), encoding: "7bit", charset: nil, html: false) == "Hi there, your bill is ready.")
        #expect(MIME.snippet(b("=E4=BD=A0=E5=\r\n=A5=BD=EF=BC=8C=E4=B8=96"), encoding: "QUOTED-PRINTABLE", charset: "UTF-8", html: false) == "你好，世")
        #expect(MIME.snippet(b(Data(b("你好，世界")).base64EncodedString()), encoding: "BASE64", charset: "utf-8", html: false) == "你好，世界")
        #expect(MIME.snippet(gb("您的发票已开具"), encoding: "8bit", charset: "gb2312", html: false) == "您的发票已开具")
        let html = "<html><head><title>x</title><style>.a{color:red}</style></head><body><!-- hi --><div style='display:none'>Pre\u{200C}\u{34F}&zwnj;&nbsp;view</div><p>Tom &amp; Jerry &#39;ok&#x27; &unknown;</p><a href='https://x.com/a?b=c'>Go</a><im"
        #expect(MIME.snippet(b(html), encoding: "7bit", charset: nil, html: true) == "Pre view Tom & Jerry 'ok' &unknown; Go")
        #expect(MIME.snippet(b("View: https://t.co/abc?x=1 Hello"), encoding: "7bit", charset: nil, html: false) == "View: Hello")
        #expect(MIME.snippet(b("<style>.a{"), encoding: "7bit", charset: nil, html: true) == ""); #expect(MIME.snippet([], encoding: "base64", charset: "gbk", html: true) == "")
    }

    /// 正文只取开头一段，在任何地方切断都不能崩，也不能出现乱码方块
    @Test(arguments: ["utf-8", "gb18030", "big5", "shift_jis"]) func 从中间切断(charset: String) {
        let e = String.Encoding(rawValue: CFStringConvertEncodingToNSStringEncoding(CFStringConvertIANACharSetNameToEncoding(charset as CFString))), whole = Array("日本中文大小日本".data(using: e)!)
        for n in 0...whole.count { let s = MIME.snippet(Array(whole[..<n]), encoding: "8bit", charset: charset, html: false); #expect("日本中文大小日本".hasPrefix(s)); #expect(!s.contains("\u{FFFD}")) }
    }
}

@Suite struct 邮件协议 {
    private func read(_ chunks: String...) throws -> [Reply] { var r = ReplyReader(), out: [Reply] = []; for c in chunks { r.feed(b(c)); while let x = try r.next() { out.append(x) } }; return out }

    @Test func 普通回复() throws {
        #expect(try read("* OK Gimap ready\r\nA1 OK [CAPABILITY IMAP4rev1 IDLE] done\r\nA2 NO [AUTHENTICATIONFAILED] Invalid credentials (Failure)\r\n+ idling\r\n+\r\n") == [
            .note([.atom("OK"), .atom(""), .bytes(b("Gimap ready"))]), .done(tag: "A1", status: "OK", code: "CAPABILITY IMAP4rev1 IDLE", text: "done"),
            .done(tag: "A2", status: "NO", code: "AUTHENTICATIONFAILED", text: "Invalid credentials (Failure)"), .ready, .ready])
    }

    @Test func 收件箱状态() throws {
        let r = try read("* 17 EXISTS\r\n* OK [UIDVALIDITY 6] UIDs valid.\r\n* OK [UIDNEXT 4392] Predicted next UID.\r\n* SEARCH 3 5 8\r\n* SEARCH\r\n* BYE bye\r\n* 5 EXPUNGE\r\n")
        #expect(r[0].event == "EXISTS"); #expect(r[1].code("UIDVALIDITY") == 6); #expect(r[2].code("UIDNEXT") == 4392); #expect(r[2].code("UIDVALIDITY") == nil)
        #expect(r[3].found == [3, 5, 8]); #expect(r[4].found == []); #expect(r[5].event == "BYE"); #expect(r[6].event == "EXPUNGE"); #expect(r[0].found == nil)
    }

    private static let head = "From: Bank (US) <a@b.com>\r\nSubject: =?utf-8?B?5L2g5aW9?=\r\n\r\n"
    private let mail = "* 12 FETCH (X-GM-THRID 1278455344230334865 UID 4392 INTERNALDATE \"17-Jul-2026 02:44:25 -0700\" FLAGS (\\Flagged) BODYSTRUCTURE ((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"UTF-8\") NIL NIL \"BASE64\" 100 2 NIL NIL NIL)(\"TEXT\" \"HTML\" (\"CHARSET\" \"UTF-8\") NIL NIL \"QUOTED-PRINTABLE\" 200 9 NIL NIL NIL) \"ALTERNATIVE\" (\"BOUNDARY\" \"x\") NIL NIL) BODY[HEADER.FIELDS (FROM SUBJECT)] {\(head.utf8.count)}\r\n\(head))\r\n"

    @Test func 一封信() throws {
        let f = try #require(try read(mail).first?.fetched), m = try #require(Letter(f, uid: 4392))
        #expect(m == Letter(id: 4392, thread: 1278455344230334865, from: "Bank", address: "a@b.com", subject: "你好", snippet: "", date: Date(timeIntervalSince1970: 1_784_281_465), unread: true))
        #expect(Shape(f["BODYSTRUCTURE"]!).pieces.first?.plain == [TextPart(number: "1", html: false, charset: "UTF-8", encoding: "BASE64")])
        #expect(m.url(account: "me+a@example.com")?.absoluteString == "https://mail.google.com/mail/?authuser=me%2Ba@example.com#all/11bdfc5cae0c8191")
    }

    /// 网络随时会在任何一个字节处断开，分几次到都得拼得回来
    @Test func 分成任意两段到达() throws {
        let whole = b(mail), want = try read(mail)
        for n in 0...whole.count { var r = ReplyReader(), out: [Reply] = []; r.feed(whole[..<n]); while let x = try r.next() { out.append(x) }; r.feed(whole[n...]); while let x = try r.next() { out.append(x) }; #expect(out == want) }
    }

    /// 内容残缺也不能崩
    @Test func 残缺的回复() throws {
        let whole = b(mail)
        for n in stride(from: 0, to: whole.count, by: 1) { var r = ReplyReader(); r.feed(whole[..<n] + b("\r\n)\r\n\r\n")); while let x = try r.next() { if let f = x.fetched { _ = Letter(f, uid: 1); if let s = f["BODYSTRUCTURE"] { _ = Shape(s) } } } }
        for s in ["((((((", "* ))) (", "* {99999999999}", "* {5}", "* \"abc", "*", "", "* 1 FETCH", "* 1 FETCH (UID", "* 1 FETCH ((((UID 1) BODY[ x"] { _ = try read(s + "\r\n") }
        _ = try read("* 1 FETCH " + String(repeating: "(", count: 5000) + "\r\n")
        #expect(throws: MailError.garbled) { _ = try read("* {99999999}\r\n") }
        // 一条回复里一段接一段，每段都不大，加起来也不能没完没了
        #expect(throws: MailError.garbled) {
            var r = ReplyReader(); r.feed(b("* 1 FETCH ("))
            for _ in 0..<40 { r.feed(b("A {100000}\r\n") + [UInt8](repeating: 65, count: 100_000)); _ = try r.next() }
        }
    }

    /// 只有明确是账号或密码的问题才停下来，其余的过一会儿再试
    @Test(arguments: [
        ("AUTHENTICATIONFAILED", "Invalid credentials (Failure)", Refusal.wrongPassword), ("", "Username and Password not accepted", .wrongPassword),
        ("ALERT", "Application-specific password required: https://support.google.com/accounts/answer/185833 (Failure)", .needsAppPassword),
        ("ALERT", "Please log in via your web browser: https://support.google.com/mail/accounts/answer/78754 (Failure)", .needsBrowser), ("WEBALERT https://accounts.google.com/signin/continue", "Web login required.", .needsBrowser),
        ("ALERT", "Your account is not enabled for IMAP use. Please visit your Gmail settings", .other("Your account is not enabled for IMAP use. Please visit your Gmail settings")),
        ("ALERT", "Too many simultaneous connections. (Failure)", nil), ("UNAVAILABLE", "Temporary System Problem. Try again later", nil), ("OVERQUOTA", "Account exceeded command or bandwidth limits. (Failure)", nil),
        ("INUSE", "Invalid credentials cannot be checked right now", nil), ("", "Lookup failed 5abcdef", nil), ("", "", nil),
    ] as [(String, String, Refusal?)]) func 登录被拒绝的原因(code: String, text: String, want: Refusal?) { #expect(Refusal.judge(code: code, text: text) == want) }

    @Test func 由哪几块组成() {
        func words(_ s: String...) -> Token { .list(s.map { .bytes(b($0)) }) }
        func text(_ kind: String, _ extra: [Token] = [], _ more: [Token] = []) -> Token { .list([.bytes(b("text")), .bytes(b(kind)), .list([.bytes(b("charset")), .bytes(b("gbk"))] + more), .atom("NIL"), .atom("NIL"), .bytes(b("base64")), .atom("10"), .atom("1")] + extra) }
        func file(_ type: String, _ kind: String, _ name: Token = .atom("NIL"), _ how: Token = .atom("NIL")) -> Token { .list([.bytes(b(type)), .bytes(b(kind)), name, .atom("NIL"), .atom("NIL"), .bytes(b("base64")), .atom("10"), .atom("NIL"), how]) }
        func all(_ parts: Token..., kind: String = "mixed") -> Token { .list(parts + [.bytes(b(kind))]) }
        let picture = file("image", "png", words("name", "logo.png"))
        func numbers(_ s: Shape) -> String { s.pieces.map { $0.picture.map { "图" + $0.number } ?? $0.plain.map(\.number).joined(separator: ",") + "/" + $0.html.map(\.number).joined(separator: ",") }.joined(separator: " ") }
        #expect(numbers(Shape(text("plain"))) == "1/"); #expect(Shape(picture).pieces.map(\.picture) == [PicturePart(number: "1", id: "", encoding: "base64", size: 10, name: "logo.png")]); #expect(Shape(picture).files.isEmpty)
        let usual = Shape(all(all(text("plain"), all(text("html"), picture, kind: "related"), kind: "alternative"), file("application", "pdf", words("name", "=?utf-8?B?5Y+R56WoLnBkZg==?=")), file("application", "pkcs7-signature", words("name", "smime.p7s"))))
        #expect(usual.pieces[0].plain == [TextPart(number: "1.1", html: false, charset: "gbk", encoding: "base64")]); #expect(numbers(usual) == "1.1/1.2.1 图1.2.2" && usual.pictures.count == 1); #expect(usual.files == ["发票.pdf"])
        // 当附件发来的文字不是正文；名字切成几段、写成百分号的也要拼回来；当附件发的图算附件
        let odd = Shape(all(text("plain", [.atom("NIL"), .list([.bytes(b("attachment")), words("filename", "说明.txt")])]), text("html", [], [.bytes(b("format")), .bytes(b("Flowed"))]), file("application", "zip", .atom("NIL"), .list([.bytes(b("ATTACHMENT")), words("filename*0*", "utf-8''%E8%B4%A6", "filename*1*", "%E5%8D%95.zip")])), file("image", "jpeg", words("name", "照片.jpg"), .list([.bytes(b("attachment")), .atom("NIL")]))))
        #expect(numbers(odd) == "/2" && odd.pieces[0].html[0].flowed); #expect(odd.files == ["说明.txt", "账单.zip", "照片.jpg"] && odd.pictures.map(\.attached) == [true])
        // 同一段话的两种写法只看一种；前后两段的都要看。几截名字的先后按编号，不按写的顺序
        #expect(numbers(Shape(all(all(text("plain"), all(text("html"), file("application", "pdf"), text("html")), kind: "alternative"), text("plain")))) == "1.1/1.2.1,1.2.3 2/")
        // 选中的那种写法里夹着纯文本，也要按顺序留着；两份都是网页的，看后面那份
        #expect(numbers(Shape(all(text("plain"), all(text("html"), text("plain")), kind: "alternative"))) == "1/2.1,2.2"); #expect(numbers(Shape(all(text("plain"), text("html"), text("html"), kind: "alternative"))) == "1/3")
        // 网页那种里面还包着两种写法的：外面没有纯文本，就用里面那份
        let nested = all(all(text("plain"), text("html"), kind: "alternative"), picture, kind: "related")
        #expect(numbers(Shape(all(nested, kind: "alternative"))) == "1.1.1/1.1.2 图1.2"); #expect(numbers(Shape(all(text("plain"), nested, kind: "alternative"))) == "1/2.1.2 图2.2")
        // 直接夹在里面转发的信也看得到；当附件发的只列名字
        func forward(_ letter: Token, _ how: Token = .atom("NIL")) -> Token { .list([.bytes(b("message")), .bytes(b("rfc822")), .atom("NIL"), .atom("NIL"), .atom("NIL"), .bytes(b("7bit")), .atom("900"), .list([.bytes(b("Thu, 24 Dec 2026 09:00:00 +0800")), .bytes(b("原来的标题"))]), letter, .atom("20"), .atom("NIL"), how]) }
        #expect(numbers(Shape(all(text("plain"), forward(text("html")), forward(all(text("plain"), text("html"), kind: "alternative"))))) == "1/ /2.1 3.1/3.2"); #expect(numbers(Shape(forward(text("plain")))) == "1.1/")
        let sent = Shape(all(text("plain"), forward(text("plain"), .list([.bytes(b("attachment")), words("filename", "转发.eml")])))); #expect(numbers(sent) == "1/" && sent.files == ["转发.eml"])
        #expect(Shape(file("application", "pdf", words("name*1", " 2026.pdf", "name*0*", "utf-8''%E8%B4%A6%E5%8D%95"))).files == ["账单 2026.pdf"])
    }

    @Test(arguments: [("17-Jul-2026 02:44:25 -0700", 1_784_281_465.0), (" 1-Jan-2027 00:00:00 +0000", 1_798_761_600), ("01-Jan-2027 08:00:00 +0800", 1_798_761_600)]) func 时间(s: String, want: Double) { #expect(Letter.date(s)?.timeIntervalSince1970 == want) }
    @Test(arguments: ["", "abc", "17-Foo-2026 02:44:25 -0700", "17-Jul-2026", "17-Jul-9223372036854775807 02:44:25 -0700", "9223372036854775807-Jul-2026 02:44:25 -0700", "17-Jul-2026 9223372036854775807:44:25 -0700", "17-Jul-2026 02:9223372036854775807:25 -0700", "0-Jul-2026 02:44:25 -0700"]) func 坏时间(s: String) { #expect(Letter.date(s) == nil) }
}
