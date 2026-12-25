import Foundation
import Testing
@testable import MioCore
@testable import MioMail

/// 写成一行一段，方便核对。空一行是和上一段空开；[ ] 是链接，** 是粗体
private func show(_ r: MailBody) -> String {
    r.blocks.enumerated().map { i, b in
        let kind = switch b.kind { case .text: ""; case .title: "# "; case .item(let m): m + " "; case .row: "| "; case .button: "( ) "; case .code: "` " }
        let text = b.cells.map { $0.map { r in (r.bold ? "**" : "") + (r.link == nil ? r.text : "[\(r.text)]") + (r.bold ? "**" : "") }.joined() }.joined(separator: " | ").replacingOccurrences(of: "\n", with: "⏎")
        return (b.apart && i > 0 ? "\n" : "") + String(repeating: "  ", count: max(0, b.indent - 1)) + (b.quoted ? "> " : "") + (b.small ? "小 " : "") + kind + text
    }.joined(separator: "\n")
}

@Suite struct 邮件正文 {
    @Test func 扣款失败的通知() {
        let r = MailBody.html("""
            <html><head><style>.preheader{display:none!important} @media (max-width:600px){.a{display:none}}</style></head><body><span class="x preheader">预览文字</span><p><a href="https://www.dmit.io"><img src="logo.png" alt="DMIT"></a></p>
            <p class="a">Dear Alex,</p><p>Invoice No: 482913<br />Amount: $10.90 USD</p><p>Pay here:<br><a href="https://www.dmit.io/viewinvoice.php?id=482913">https://www.dmit.io/viewinvoice.php?id=482913</a></p>
            <p><strong>Invoice Items</strong></p><p>AS3 Pro TINY $10.90 USD<br />------------------------------<br />Total: $10.90 USD<br />------------------------------</p></body></html>
            """)
        #expect(show(r) == "Dear Alex,\n\nInvoice No: 482913⏎Amount: $10.90 USD\n\nPay here:⏎[dmit.io/viewinvoice.php?id=482913]\n\n**Invoice Items**\n\nAS3 Pro TINY $10.90 USD\n\nTotal: $10.90 USD")
        #expect(r.blocks[2].hosts == ["www.dmit.io"]); #expect(r.text.hasPrefix("Dear Alex,\n\nInvoice No: 482913\nAmount")); #expect(!r.cut)
    }

    @Test func 标题_按钮_页脚() {
        #expect(show(.html("""
            <table><tr height="32"><td></td></tr><tr><td><div style="font-size: 24px">A new sign-in on Mac </div><div style="font-size:14px">We noticed a new sign-in.<div style="padding-top:32px"><a href="https://accounts.google.com/a?b=1&amp;c=2" style="display:inline-block;padding: 10px 24px;background-color:#4184F3">Check activity</a></div></div>
            <div style="font-size: 11px"><div>You received this email because…</div><div>&copy; 2026 Google LLC</div></div></td></tr></table>
            """)) == "# A new sign-in on Mac\nWe noticed a new sign-in.\n\n( ) [Check activity]\n\n小 You received this email because…\n小 © 2026 Google LLC")
        // 验证码字号大，要醒目
        #expect(show(.html("<td style=\"font:14px/20px Arial\"><p>登录验证码：</p><p style='font-size:32px'>482&nbsp;913</p><p>十分钟内有效，不是你本人操作就不用管。</p>")) == "登录验证码：\n\n# 482 913\n\n十分钟内有效，不是你本人操作就不用管。")
    }

    @Test func 账单明细() {
        #expect(show(.html("""
            <table width="700"><tr><td><img src="top.jpg"/></td></tr><tr><td><b>尊敬的陈先生：</b><br/><br/>您的账单已出：<br/><table border="1"><tr><td>账单周期</td><td>2026/11/25 - 2026/12/24</td></tr><tr><td>本期应还</td><td><font size="4"><b>￥3,482.15</b></font></td></tr></table><br/>请按时还款。<a href="https://card.example.com/pay">立即还款</a></td></tr></table>
            """)) == "**尊敬的陈先生：**\n\n您的账单已出：\n\n| 账单周期 | 2026/11/25 - 2026/12/24\n| 本期应还 | **￥3,482.15**\n\n请按时还款。[立即还款]")
        // 只是用来排版的表格，拆开按顺序放；一格是序号的，当成列表
        #expect(show(.html("<table><tr><td><p>左边一段</p><p>还有一段</p></td><td>右边</td></tr><tr><td>1</td><td>打开设置，找到“通知”，把开关打开，然后回到这里点“继续”</td></tr></table>")) == "左边一段\n\n还有一段\n\n右边\n\n1 打开设置，找到“通知”，把开关打开，然后回到这里点“继续”")
    }

    @Test func 藏起来的字和占位符() {
        #expect(show(.html("<title>标题</title><div style=\"display:none;max-height:0\">预览 &zwnj;&nbsp;&#847;</div><!--[if mso]><p>给 Outlook 的</p><![endif]--><![if !mso]><p>你好&#8203;，👨‍👩‍👧 ❤️</p><![endif]><p style='font-size:0'>零号字</p><p hidden>藏</p><script>alert(1)</script>")) == "你好，👨‍👩‍👧 ❤️")
    }

    @Test func 该藏的藏_不该藏的不藏() {
        #expect(show(.html("<style>span.a{display:none} .b,p.c{display:none}</style><div class=a>付款金额</div><span class='x a'>藏</span><p class=b>藏</p><p class=c>藏</p><div class=c>$10.90</div>")) == "付款金额\n\n$10.90")
        #expect(MailBody.html("<img hidden alt='付款成功'><img style='display:none' alt='付款成功'><img width=1 height=1 alt='统计'>").blocks.isEmpty)
        // 内容一样的两笔是两笔，验证码里挨着的两个 4 也是两个
        #expect(show(.html("<ul><li>费用 $10</li><li>费用 $10</li></ul>")) == "• 费用 $10\n• 费用 $10"); #expect(show(.html("<div>4</div><div>4</div><div>1</div>")) == "4\n4\n1")
    }

    @Test func 列表和引用() {
        #expect(show(.html("<ul><li><b>甲</b>：一</li><li>乙<ul><li>乙一</li></ul></li></ul><ol start=3><li>丙</li><li><p>丁</p><p>接着说</p></li></ol>")) == "• **甲**：一\n• 乙\n  • 乙一\n\n3. 丙\n\n4. 丁\n\n接着说")
        #expect(show(.html("<div>好的，<b>周二下午三点</b>见。<div><br></div><div>安娜</div></div><blockquote class=gmail_quote><div>下周见吗？</div><div>高街 12 号</div></blockquote>")) == "好的，**周二下午三点**见。\n\n安娜\n\n> 下周见吗？\n> 高街 12 号")
        #expect(show(.html("<ol start=-9223372036854775808><li>甲</ol><ol start=9223372036854775807><li>乙<li>丙</ol>")) == "0. 甲\n\n9999. 乙\n10000. 丙")
        #expect(show(.html("<p>跑一下 <code>make test</code></p><pre>a  b\n  c</pre>")) == "跑一下 make test\n\n` a  b⏎  c")
    }

    @Test func 链接写的和去的不一样() {
        #expect(show(.html("<p>登录 <a href=\"http://paypa1.example.net/x\">https://www.paypal.com/signin</a>，或者 <a href=\"javascript:alert(1)\">点这里</a>，<a href='mailto:a@b.com'>写信</a>。</p>")) == "登录 [paypal.com/signin (paypa1.example.net)]，或者 点这里，写信。")
        #expect(show(.plain("https://github.com/example/mio/issues/42#issuecomment-3141592653")) == "[github.com/example/mio/issues/42…]")
        #expect(show(.html("<a href='https://click.news.dmit.io/1'>dmit.io</a> <a href=\" https://例子.com/账单 \">账单</a>")) == "[dmit.io] [账单]")
        // 分成几截写的、夹在一句话里的也认得出来
        #expect(show(.html("<a href='https://example.net/x'><b>paypal</b>.com</a>")) == "**[paypal]**[.com (example.net)]"); #expect(show(.html("<a href='https://example.net/x'>去 PayPal.com 登录</a>")) == "[去 PayPal.com 登录 (example.net)]")
        // 谁都能开一个的网站，前半截不同就是两家；同一家公司的不啰嗦，文件名不是网址
        #expect(show(.html("<a href='https://bob.github.io'>alice.github.io</a> <a href='https://accounts.google.com/x'>myaccount.google.com</a> <a href='https://github.com/a'>看 README.md</a> <a href='https://github.com/a'>账单.pdf a.pdf</a> <a href='https://github.com/a'>a.pdf</a>")) == "[alice.github.io (bob.github.io)] [myaccount.google.com] [看 README.md] [账单.pdf a.pdf] [a.pdf]")
        // 少见的国家域名：单独写着的都认，夹在句子里的看前半截
        #expect(show(.html("<a href='https://e.com/x'>postfinance.li</a> <a href='https://e.com/x'>去 www.example.li 看</a> <a href='https://e.com/x'>去 amazon.com.py 看</a>")) == "[postfinance.li (e.com)] [去 www.example.li 看 (e.com)] [去 amazon.com.py 看 (e.com)]")
        #expect(MailBody.plain("https://example.com/a_____b").blocks[0].cells[0][0].link?.path() == "/a_____b"); #expect(show(.plain("-----原始邮件-----\na_____b")) == "原始邮件⏎a_____b")
        #expect(show(.plain("看 https://docs.example.com/a/very/long/path/that/goes/on/and/on?t=0123456789。或 www.example.com/x)，(见 https://e.com/a_(b))")) == "看 [docs.example.com/…]。或 [example.com/x])，(见 [e.com/a_(b)])")
    }

    @Test func 整封都是图() {
        #expect(show(.html("<center><a href='https://s.example.com/1'><img src=a.jpg alt='全场五折'></a><img alt='logo.png'><img src='t.gif' width=1></center>")) == "[全场五折]"); #expect(MailBody.html("<img src=a.jpg>").blocks.isEmpty)
    }

    @Test func 纯文本里被拆开的行() {
        #expect(show(.plain("I can reproduce this on macOS 27.2. The panel closes as soon as the menu bar\nmanager redraws its overlay, even though the click was inside the panel.\n\n* only with two displays\n* not when it is off\n\n> Which version?\n\n-- \nView it: https://github.com/a/b\n")) == "I can reproduce this on macOS 27.2. The panel closes as soon as the menu bar manager redraws its overlay, even though the click was inside the panel.\n\n• only with two displays\n• not when it is off\n\n> Which version?\n\nView it: [github.com/a/b]")
        #expect(show(.plain("发票已经开具，请查收附件。发票抬头和税号请仔细核对，如有错误请在三十天\n内联系我们重新开具。\n\n号码：263120\n金额：128.00 元\n[image: logo]\n==========\n请勿回复。")) == "发票已经开具，请查收附件。发票抬头和税号请仔细核对，如有错误请在三十天内联系我们重新开具。\n\n号码：263120⏎金额：128.00 元\n\n请勿回复。")
        #expect(show(.plain("one \ntwo\nthree", flowed: true)) == "one two⏎three")
        #expect(show(.plain("要点：\n1. 甲\n2. 乙\n - 丙\n - 丁\n\n回头见\n- 安娜")) == "要点：\n1. 甲\n2. 乙\n• 丙\n• 丁\n\n回头见\n- 安娜")
    }

    @Test func 先用网页那份_没字才用纯文本() {
        func part(_ n: String, _ html: Bool) -> TextPart { TextPart(number: n, html: html, charset: "gbk", encoding: "base64") }
        func pack(_ s: String) -> [UInt8] { Array(Data(s.data(using: String.Encoding(rawValue: CFStringConvertEncodingToNSStringEncoding(CFStringEncoding(CFStringEncodings.GB_18030_2000.rawValue))))!).base64EncodedString().utf8) }
        var shape = Shape(.atom("NIL")); shape.pieces = [.init(html: [part("2", true)], plain: [part("1", false)])]; shape.files = ["发票.pdf"]
        let plain = pack("纯文本里写得很全，一共有四十来个字，这样才看得出来到底用的是哪一份，再凑几个字就够了。")
        #expect(show(MailBody(shape) { $0.html ? pack("<p>网页那份也写得很全，一共有四十来个字，这样才看得出来到底用的是哪一份，再凑几个字就够了。</p>") : plain }).hasPrefix("网页")); let r = MailBody(shape) { $0.html ? pack("<img src=a>") : plain }; #expect(show(r).hasPrefix("纯文本")); #expect(r.files == ["发票.pdf"])
        // 不是两种写法，而是前后两段的，两段都要
        shape.pieces = [.init(html: [part("1", true)]), .init(plain: [part("2", false)])]; #expect(show(MailBody(shape) { $0.html ? pack("<p>账单在上面</p>") : pack("付款说明在下面") }) == "账单在上面\n\n付款说明在下面")
        // 每一段都没超，加起来超了，也只显示那么多
        shape.pieces = [.init(html: [part("1", true)]), .init(html: [part("2", true)])]; let much = MailBody(shape) { _ in pack("<p>\(String(repeating: "字", count: 20_000))</p>") }, many = MailBody(shape) { _ in pack(String(repeating: "<p>字</p>", count: 600)) }
        #expect(much.cut && much.count == MailBody.most && many.cut && many.blocks.count == MailBody.mostBlocks)
        // 刚好卡在上限的一整段，不能因为多数了一个空格就整段不要
        shape.pieces = [.init(html: [part("1", true)])]; let edge = MailBody(shape) { _ in pack("<p>\(String(repeating: "字", count: MailBody.most - 1)) y</p>") }; #expect(edge.cut && edge.count == MailBody.most - 1)
        // 前一段正好写满，后一段一个字都放不下，也要说一声没显示全
        shape.pieces = [.init(html: [part("1", true)]), .init(plain: [part("2", false)])]; let full = MailBody(shape) { pack($0.html ? "<p>\(String(repeating: "字", count: MailBody.most))</p>" : "放不下的") }; #expect(full.cut && full.count == MailBody.most)
        // 写着一个网址、实际去另一个的，后面补上真正的去处；太长的只留结尾，是谁家的看结尾
        #expect(MailBody.html("<a href=\"https://\(String(repeating: "a", count: 60)).\(String(repeating: "b", count: 60)).evil.com/x\">paypal.com</a>").text == "paypal.com (…" + String(repeating: "b", count: 31) + ".evil.com)")
        #expect(MailBody(shape) { _ in nil } == MailBody(files: ["发票.pdf"])); #expect(MailBody(shape) { $0.html ? Array(repeating: 65, count: MailBody.room($0)) : nil }.cut)
    }

    @Test func 哪封信下面放已付() {
        func from(_ who: String, _ address: String, _ subject: String = "") -> Letter { Letter(id: 1, thread: 1, from: who, address: address, subject: subject, snippet: "", date: .now, unread: true) }
        func sub(_ name: String) -> Subscription { Subscription(name: name, amount: 10, currency: "USD", cycle: .monthly, anchor: Day(2026, 12, 29)) }
        for (name, who, address, want) in [("DMIT as3-pro-tiny", "DMIT, Inc.", "billing@dmit.io", true), ("Claude Pro", "Anthropic, PBC", "invoice@stripe.com", true), ("健身房", "超级健身房", "a@b.com", true), ("Linode", "Billing", "no-reply@akamai.com", true), ("蓝天云主机", "蓝天云主机", "a@b.com", true), ("Skyline VPS", "Support", "help@skyline.example", true),
                                           ("DMIT", "Chase", "a@chase.com", false), ("Apple Music", "Apple", "a@apple.com", false), ("VPS 香港", "vps", "a@vps.com", false), ("A", "a", "a@a.com", false)] { #expect(from(who, address).comes(from: sub(name), brands) == want, "\(name) ← \(who)") }
        #expect(from("", "", "Automatic renewal failed: Invoice #1").isAboutPaying(nil)); #expect(from("", "", "续费失败").isAboutPaying(MailBody())); #expect(!from("", "", "Weekly update").isAboutPaying(.html("<p style='font-size:16px'>这周更新了三个功能，都在下面。</p><p style='font-size:11px'>Manage billing</p>")))
        #expect(from("", "", "提醒").isAboutPaying(.html("<p>您的信用卡扣款失败</p>"))); #expect(from("", "", "ご請求金額のお知らせ").isAboutPaying(nil)); #expect(!from("", "", "您的重設密碼請求").isAboutPaying(nil))
    }

    /// 只取开头一段，在哪里切断都不能崩；标签没关、关错了也一样
    @Test func 写坏的和切断的() {
        let whole = Array("<html><style>.a{display:none}</style><table><tr><td><p style=\"font-size:20px\">一<b>二</p></b><a href='https://e.com/?a=1&amp;b=2'>三</td></td><td>四&nbsp;&#x4F60;<!-- 注 --></table></div></td>五<ul><li>六<li>七</ul>".utf8)
        for n in 0...whole.count { _ = MailBody.html(String(decoding: whole[..<n], as: UTF8.self)) }
        #expect(show(.html(String(decoding: whole, as: UTF8.self))) == "# 一**二**\n\n[三]\n\n四 你\n\n五\n\n• 六\n• 七"); #expect(show(.html("a < b <3 &amp;lt; &#146;s &eacute;&Eacute; &#0;&#xD800;&#99999999;")) == "a < b <3 &lt; ’s éÉ &#xD800;&#99999999;")
    }

    /// 存心写得很怪的，也不能把 Mio 拖住
    @Test(.timeLimit(.minutes(1)), arguments: ["<svg>", "<div>", "</div>", "<b><table><td>", "<!--", "<a href=", "<li>", "<style>.a{", "&", "a.", "<p>----------", "<br>x", "[cid:", "https://a.com/", ")", "-", "<b></i>", "<ul></ol>", "<i><p>x</i>", "<table><tr><td>x", "a\u{FE0F}", "\u{200D}"]) func 很怪的邮件也很快(piece: String) {
        let s = "https://example.com/x" + String(repeating: piece, count: 300_000 / piece.utf8.count) + "x)", t = ContinuousClock.now
        _ = MailBody.html(s); _ = MailBody.plain(s); #expect(ContinuousClock.now - t < .seconds(3))
    }

    /// 标签名和类名都很长很多时，也不能乘起来
    @Test(.timeLimit(.minutes(1)), arguments: ["x", "\u{0301}"]) func 很长的标签名(piece: String) {
        let s = "<style>b.a{display:none}</style><x" + String(repeating: piece, count: 150_000 / piece.utf8.count) + " class=\"" + String(repeating: "a ", count: 75_000) + "\">字", t = ContinuousClock.now
        #expect(show(.html(s)) == "字"); #expect(ContinuousClock.now - t < .seconds(1))
    }

    @Test func 太长的只留前面() { let r = MailBody.html(String(repeating: "<p>一二三四五六七八九十</p><p>不重复</p>", count: 5000)); #expect(r.cut); #expect(r.count < MailBody.most + 100); #expect(MailBody.plain(String(repeating: "一二三四五六七八九十\n", count: 5000)).cut)
        // 一整段不换行的也一样，断在网址中间的那半截不要
        #expect(!MailBody.html(String(repeating: "<p>字</p>" + String(repeating: " ", count: 100), count: 700)).cut, "源码里的缩进不算字数")
        #expect(MailBody.html(String(repeating: "a ", count: 90_000)).count <= MailBody.most && MailBody.html("<pre>x" + String(repeating: "<br>", count: 60_000) + "x").count <= MailBody.most, "空格和换行也算")
        for r in [MailBody.html("<p>" + String(repeating: "字", count: 90_000)), .plain(String(repeating: "字", count: 90_000)), .plain(String(repeating: "字", count: 29_990) + " https://example.com/abc")] { #expect(r.cut && (29_000...30_100).contains(r.count) && !r.text.contains("example"), "\(r.count)") }
    }
}
