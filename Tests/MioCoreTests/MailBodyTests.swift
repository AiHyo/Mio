import Foundation
import Testing
@testable import MioCore
@testable import MioMail

/// 写成一行一段，方便核对。空一行是和上一段空开；[ ] 是链接，** 是粗体；{ } 是图：在哪、多大、自带的说明
private func show(_ r: MailBody) -> String {
    r.blocks.enumerated().map { i, b in
        let kind = switch b.kind { case .text: ""; case .title: "# "; case .item(let m): m + " "; case .row: "| "; case .button: "( ) "; case .code: "` "; case .image: b.rank == .joined ? "接 " : b.rank == .spread ? "并 " : "" }
        let text = b.pictures.map(show).joined(separator: " ") + (b.kind == .image || b.pictures.isEmpty ? "" : " ") + b.cells.map { $0.map { r in (r.bold ? "**" : "") + (r.link == nil ? r.text : "[\(r.text)]") + (r.bold ? "**" : "") }.joined() }.joined(separator: " | ").replacingOccurrences(of: "\n", with: "⏎")
        return (b.apart && i > 0 ? "\n" : "") + String(repeating: "  ", count: max(0, b.indent - 1)) + (b.quoted ? "> " : "") + (b.small ? "小 " : "") + kind + text
    }.joined(separator: "\n")
}
private func show(_ p: MailBody.Picture) -> String {
    let from = switch p.source { case .web(let u): u.lastPathComponent; case .cid(let id): "cid:" + id; case .part(let one): "第" + one.number + "块" }
    let size = p.width == nil && p.height == nil ? "" : " " + [p.width, p.height].map { $0.map { "\(Int($0))" } ?? "?" }.joined(separator: "×"), all = from + size + (p.alt.isEmpty ? "" : " " + p.alt)
    return "{" + (p.link == nil ? all : "[\(all)]") + "}"
}

@Suite struct 邮件正文 {
    @Test func 扣款失败的通知() {
        let r = MailBody.html("""
            <html><head><style>.preheader{display:none!important} @media (max-width:600px){.a{display:none}}</style></head><body><span class="x preheader">预览文字</span><p><a href="https://www.dmit.io"><img src="https://www.dmit.io/logo.png" alt="DMIT" height="40"></a></p>
            <p class="a">Dear Alex,</p><p>Invoice No: 482913<br />Amount: $10.90 USD</p><p>Pay here:<br><a href="https://www.dmit.io/viewinvoice.php?id=482913">https://www.dmit.io/viewinvoice.php?id=482913</a></p>
            <p><strong>Invoice Items</strong></p><p>AS3 Pro TINY $10.90 USD<br />------------------------------<br />Total: $10.90 USD<br />------------------------------</p></body></html>
            """)
        #expect(show(r) == "{[logo.png ?×40 DMIT]}\n\nDear Alex,\n\nInvoice No: 482913⏎Amount: $10.90 USD\n\nPay here:⏎[dmit.io/viewinvoice.php?id=482913]\n\n**Invoice Items**\n\nAS3 Pro TINY $10.90 USD\n\nTotal: $10.90 USD")
        #expect(r.blocks[3].hosts == ["www.dmit.io"]); #expect(r.text.hasPrefix("DMIT\n\nDear Alex,\n\nInvoice No: 482913\nAmount")); #expect(!r.cut && !r.pictorial)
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
        let r = MailBody.html("<center><a href='https://s.example.com/1'><img src='https://e.com/a.jpg' alt='全场五折'></a><br><img src='https://e.com/b.jpg'><img src='https://e.com/t.gif' width=1></center><p style='font-size:11px'>不想再收到，点这里退订</p>")
        #expect(show(r) == "{[a.jpg 全场五折]}\n{b.jpg}\n\n小 不想再收到，点这里退订"); #expect(r.pictorial && r.text == "全场五折\n\n不想再收到，点这里退订")
        // 只有几个小图、又没说明的，它们就是要紧的
        let tiny = MailBody.html("<img src='https://e.com/1.png' width=40 height=40><img src='https://e.com/2.png' width=40 height=40>"); #expect(tiny.telling.count == 2 && tiny.pictorial); #expect(MailBody.html("<p>你好</p><img src='https://e.com/1.png' width=40 height=40>").telling.isEmpty)
        // 地址不能用的，和浏览器一样看它自带的说明；说明只是个文件名的不要
        #expect(show(.html("<a href='https://s.example.com/1'><img src=a.jpg alt='全场五折'></a><img alt='logo.png'>")) == "[全场五折]"); #expect(MailBody.html("<img src=a.jpg>").blocks.isEmpty)
    }

    @Test func 图在原来的位置() {
        #expect(show(.html("<p>你好</p><img src='http://e.com/a.png' width=600 height=200><p>看图</p><p>上面<img src='//e.com/b.png' style='width:300px;height:auto' width=900 height=100>下面</p>")) == "你好\n\n{a.png 600×200}\n\n看图\n\n上面\n{b.png 300×100}\n下面")
        let p = MailBody.html("<img src='https://e.com/a.png' width='50%' style='max-width:200px;max-height:80px;height:auto'>").pictures[0]
        #expect(p.width == 300 && p.most == 200 && p.tallest == 80 && p.free && p.source == .web(URL(string: "https://e.com/a.png")!))
        #expect(MailBody.html("<img src='http://e.com/a b.png'>").pictures[0].source == .web(URL(string: "https://e.com/a%20b.png")!))
        // 网页邮箱把表情换成了小图，换回来；图标夹在一句话中间的不要，别把话断开
        #expect(show(.html("<p>生日快乐<img alt='🎂' src='https://e.com/1.png'>！点<img src='https://e.com/arrow.png' width=12 height=12>这里</p>")) == "生日快乐🎂！点这里")
    }

    /// 一封信分成几段写的，图也是加起来算。多的不要，字照样都在
    @Test func 图太多的() {
        var shape = Shape(.atom("NIL")); shape.pieces = ["1", "2"].map { .init(html: [TextPart(number: $0, html: true, charset: nil, encoding: "8bit")]) }
        for each in [50, 300] { let r = MailBody(shape) { Array((String(repeating: "<p><img src='https://e.com/a.png'></p>", count: each) + "<p>第\($0.number)段说完</p>").utf8) }; #expect(r.pictures.map(\.id) == Array(0..<MailBody.mostPictures) && r.cut && r.text == "第1段说完\n\n第2段说完") }
        // 夹着上千张照片，也挤不掉后面的话
        let photos = (1...1000).map { PicturePart(number: "\($0 + 2)", id: "", encoding: "base64", size: 900) }; shape.pictures = photos; shape.pieces = photos.map { .init(picture: $0) } + shape.pieces.suffix(1)
        let r = MailBody(shape) { _ in Array("<p>都看完了</p>".utf8) }; #expect(r.pictures.count == MailBody.mostPictures && r.cut && r.text == "都看完了")
    }

    /// 图前面的表情、五角星是要给人看的；只有一条竖线、一个点的，是用来隔开的
    @Test func 图前面的符号() {
        for s in ["🎂", "★★★★☆", "→"] { #expect(show(.html("<p>\(s)<img src='https://e.com/a.png' width=300></p>")) == "\(s)\n{a.png 300×?}") }
        for s in ["|", "·", "———"] { #expect(show(.html("<p>\(s)<img src='https://e.com/a.png' width=300></p>")) == "{a.png 300×?}") }
    }

    @Test func 追踪用的小图和占位的图不要() {
        for s in ["src='https://e.com/a.gif' width=1 height=1", "src='https://e.com/a.gif' style='width:1px;height:1px'", "src='https://e.com/a.gif' width=600 height=1", "src='https://e.com/wf/open?u=1'", "src='https://e.com/a.gif' style='max-width:1px;max-height:1px'", "src='https://e.com/a.gif' style='max-width:1px'", "src='https://e.com/pixel.gif?id=1'", "src='https://e.com/a.png' style='display:none'", "src='https://192.168.1.1/a.png'", "src='https://e.com/side.png' width=8 height=300", "src='data:image/png;base64,AAAA'", ""] { #expect(MailBody.html("<p>字</p><img \(s)>").pictures.isEmpty, "\(s)") }
        // 写着大小、有说明，或者能点的，是真的图
        #expect(MailBody.html("<img src='https://e.com/pixel-9.png' alt='Pixel 9'><img src='https://e.com/open.png' width=300><a href='https://e.com'><img src='https://e.com/track.png'></a>").pictures.count == 3)
    }

    /// 一张大图切成几条寄来的，要能接回去；隔着空的，记得隔多高
    @Test func 切开的大图() {
        func slice(_ n: Int, _ style: String = "padding:0") -> String { "<tr><td style='\(style)'><img src='https://e.com/\(n).png' width=600 style='display:block'></td></tr>" }
        let r = MailBody.html("<table cellpadding=0>\(slice(1))\(slice(2))\(slice(3, "padding:20px 0 10px"))<tr><td height=30></td></tr>\(slice(4))</table>")
        #expect(show(r) == "{1.png 600×?}\n\n{2.png 600×?}\n\n{3.png 600×?}\n\n{4.png 600×?}"); #expect(r.blocks.map(\.air) == [0, 0, 20, 40])
        let cells = { (style: String) in "<table><tr>" + (1...3).map { "<td style='\(style)'><img src='https://e.com/\($0).png' width=200 height=80></td>" }.joined() + "</tr></table>" }
        let joined = MailBody.html(cells("padding:0")).blocks[0], spread = MailBody.html(cells("padding:0 10px")).blocks[0]
        #expect(joined.rank == .joined && spread.rank == .spread && joined.pictures.count == 3)
        // 三格一共 600 宽：接上的占满卡片，隔着空的让出两条缝；每格都是整数，加起来不多不少
        #expect(joined.rooms(356, 328).map(\.room) == [119, 118, 119]); #expect(spread.rooms(356, 328).map(\.room) == [104, 104, 104])
        // 比字宽一点、又占不满卡片的，缩到和字对齐
        #expect(MailBody.html(cells("padding:0").replacingOccurrences(of: "width=200", with: "width=115")).blocks[0].rooms(356, 328).map(\.room) == [109, 110, 109])
        // 格子多得一行放不下的，换行
        #expect(MailBody.html("<table><tr>" + String(repeating: "<td style='padding:4px'><img src='https://e.com/1.png' width=60 height=60></td>", count: 20) + "</tr></table>").blocks[0].rank == .flow)
        // 没写多宽的平分；放得下的不放大；单独一张可以占满卡片，在引用里的只到字那么宽
        #expect(MailBody.html("<table><tr><td><img src='https://e.com/1.png'></td><td><img src='https://e.com/2.png' width=50 height=80></td></tr></table>").blocks[0].rooms(356, 328).map(\.room) == [178, 178])
        #expect(MailBody.html("<table><tr><td><img src='https://e.com/1.png' width=100></td><td><img src='https://e.com/2.png' width=60 height=90></td></tr></table>").blocks[0].rooms(356, 328).map(\.room) == [100, 60])
        #expect(MailBody.html("<img src='https://e.com/1.png'>").blocks[0].rooms(356, 328)[0] == (356, 328)); #expect(MailBody.html("<blockquote><img src='https://e.com/1.png'></blockquote>").blocks[0].rooms(356, 328)[0] == (316, 316))
    }

    @Test func 图标跟着它的字() {
        let icon = "<img src='https://e.com/i.png' width=24 height=24>"
        #expect(show(.html("<table><tr><td>\(icon)</td><td>发货了，明天就能送到你手上</td></tr></table>")) == "{i.png 24×24} 发货了，明天就能送到你手上"); #expect(show(.html("<p>\(icon) 发货了</p>")) == "{i.png 24×24} 发货了")
        // 一格商标、一格几个图标的，分成两行；一排社交图标并在一起；带图标的账单，还是账单明细
        #expect(show(.html("<table><tr><td><img src='https://e.com/logo.png' width=140 height=40></td><td>\(icon)\(icon)</td></tr></table>")) == "{logo.png 140×40}\n\n{i.png 24×24} {i.png 24×24}")
        #expect(show(.html("<a href='https://x.com/a'>\(icon)</a> | <a href='https://e.com/b'>\(icon)</a>")) == "{[i.png 24×24]} {[i.png 24×24]}")
        #expect(show(.html("<table><tr><td>\(icon)</td><td>月费</td><td>$10.90</td></tr></table>")) == "| {i.png 24×24} 月费 | $10.90")
        // 大图在字的左边，先图后字
        #expect(show(.html("<table><tr><td><img src='https://e.com/shoe.jpg' width=200 height=200></td><td><p>跑鞋</p><p>还剩两双，颜色有蓝色和白色</p></td></tr></table>")) == "{shoe.jpg 200×200}\n\n跑鞋\n\n还剩两双，颜色有蓝色和白色")
        #expect(show(.html("<a href='https://e.com/1' style='padding:8px;background:#000'>甲</a><a href='https://e.com/2' style='padding:8px;background:#000'>乙</a>")) == "( ) [甲] | [乙]")
    }

    @Test func 信里自己带着的图() {
        func part(_ n: String, _ id: String, attached: Bool = false, name: String = "") -> PicturePart { PicturePart(number: n, id: id, encoding: "base64", size: 900, name: name, attached: attached) }
        var shape = Shape(.atom("NIL")); shape.files = ["海报.png", "发票.pdf"]
        let a = part("2", "a@x"), b = part("3", "b@x", attached: true, name: "海报.png"), c = part("4", "")
        shape.pieces = [.init(html: [TextPart(number: "1", html: true, charset: nil, encoding: "8bit")]), .init(picture: a), .init(picture: c)]; shape.pictures = [a, b, c]
        let r = MailBody(shape) { _ in Array("<p>图在下面，一共有两张，都是信里自己带着的</p><img src='cid:a@x' width=300><img src='CID:b%40x'><img src='cid:找不到'>".utf8) }
        // 正文里用到的放在用它的地方；没用到的留在后面；当附件寄、正文里又用了的，不算附件
        #expect(show(r) == "图在下面，一共有两张，都是信里自己带着的\n\n{第2块 300×?} {第3块}\n\n{第4块}"); #expect(r.files == ["发票.pdf"]); #expect(r.pictures.map(\.id) == [0, 1, 2])
        // 只有一张照片的信
        shape.pieces = [.init(picture: c)]; shape.pictures = [c]; let one = MailBody(shape) { _ in nil }; #expect(show(one) == "{第4块}" && one.pictorial)
        // 网页那份只有一张找不到的图，就看纯文本那份
        shape.pieces = [.init(html: [TextPart(number: "1", html: true, charset: nil, encoding: "8bit")], plain: [TextPart(number: "2", html: false, charset: nil, encoding: "8bit")])]
        #expect(show(MailBody(shape) { Array(($0.html ? "<img src='cid:找不到'>" : "账单在这里").utf8) }) == "账单在这里")
        // 太大、不会去取的，也一样
        shape.pictures = [PicturePart(number: "3", id: "大@x", encoding: "base64", size: PicturePart.most + 1)]; #expect(show(MailBody(shape) { Array(($0.html ? "<img src='cid:大@x'>" : "账单在这里").utf8) }) == "账单在这里")
        // 藏起来的、小得看不见的，不会又跑到信末；当附件寄的还是附件。没写名字的，谁也对不上
        shape.files = ["海报.png"]; shape.pieces = [.init(html: [TextPart(number: "1", html: true, charset: nil, encoding: "8bit")]), .init(picture: a), .init(picture: c)]; shape.pictures = [a, b, c]
        let hid = MailBody(shape) { _ in Array("<p>这封信里藏着两张不给人看的图，还有一张没写清楚是哪张</p><img src='cid:a@x' style='display:none'><img src='cid:b@x' width=1 height=1><img src='cid:' alt='标志'>".utf8) }
        #expect(show(hid) == "这封信里藏着两张不给人看的图，还有一张没写清楚是哪张\n\n标志\n\n{第4块}" && hid.files == ["海报.png"])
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
        // 整封都是图的，不拿纯文本顶替；只有一个小图标的不算
        #expect(show(MailBody(shape) { $0.html ? pack("<img src='https://e.com/a.jpg'>") : plain }) == "{a.jpg}"); #expect(show(MailBody(shape) { $0.html ? pack("<img src='https://e.com/a.jpg' width=20 height=20>") : plain }).hasPrefix("纯文本"))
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

    /// 标签、属性和字随便拼，也不能崩：提前取正文时就会碰到，崩了等于被人关掉
    @Test(.timeLimit(.minutes(1))) func 随便拼的信() {
        var seed: UInt64 = 11; func roll(_ n: Int) -> Int { seed = seed &* 6364136223846793005 &+ 1442695040888963407; return Int(seed >> 33) % n }
        let bits = ["<table>", "<tr>", "<td", "<div", "<a href=https://e.com/?", "<img src=https://e.com/", "<img src=cid:a", "<img", "<li>", "<ol start=", "</td>", "</table>", "</div>", "</a>", "<b>", "<style>.a{", "display:none", "}", "</style>", " class=a", " style=\"", " width=", " height=", " alt=", "width:", "font-size:", "padding:", "1e400", "-1px", "nan", "50%", "600", "0", "\"", "'", ">", " ", "\n", "render?auto", "open", "a.png", "&", "&#xD800;", "&nbsp;", "\0", "🐱", "e\u{301}", "字", "https://", "<!--", "-->", "logo"]
        for _ in 0..<4000 { let r = MailBody.html((0..<roll(60)).map { _ in bits[roll(bits.count)] }.joined()); _ = r.text; _ = r.pictorial; for b in r.blocks { for (p, x) in zip(b.pictures, b.rooms(356, 328)) { #expect(x.room.isFinite && x.inner.isFinite); _ = p.common } } }
    }

    /// 存心写得很怪的，也不能把 Mio 拖住
    @Test(.timeLimit(.minutes(1)), arguments: ["<svg>", "<div>", "</div>", "<b><table><td>", "<!--", "<a href=", "<li>", "<style>.a{", "&", "a.", "<p>----------", "<br>x", "[cid:", "https://a.com/", ")", "-", "<b></i>", "<ul></ol>", "<i><p>x</i>", "<table><tr><td>x", "a\u{FE0F}", "\u{200D}", "<img src='https://e.com/a.png' width=20>", "<table><tr><td><img src='https://e.com/a.png'>", "<img style='width:", "<img src='cid:a'>x"]) func 很怪的邮件也很快(piece: String) {
        let s = "https://example.com/x" + String(repeating: piece, count: 300_000 / piece.utf8.count) + "x)", t = ContinuousClock.now
        _ = MailBody.html(s); _ = MailBody.plain(s); #expect(ContinuousClock.now - t < .seconds(3))
    }

    /// 商标的说明不用再念一遍发件人；别的说明一句都不能少
    @Test(arguments: [("Webshare", "Webshare", true), ("webshare Logo", "Webshare", true), ("Acme logo", "Acme Support", true), ("DMIT Logo", "DMIT, Inc.", true), ("logo", "Acme", true), ("X logo", "Example Shop", false), ("Support", "Acme Support", false), ("别家 logo", "Acme", false), ("Catálogo", "Acme", false), ("今天有优惠", "Acme", false)]) func 只是商标(say: String, from: String, want: Bool) {
        #expect(MailBody.html("<img src=https://e.com/a.png alt='\(say)' width=600>").blocks[0].names(from) == want)
    }

    /// 一长串标点后面跟着几千个小图标，不能每个图标都把标点从头看一遍
    @Test(.timeLimit(.minutes(1))) func 标点后面一堆小图标() {
        let s = String(repeating: ".", count: 29_000) + "字" + String(repeating: "<img src=cid:a width=9>", count: 11_000), t = ContinuousClock.now
        #expect(MailBody.html(s).blocks.count == 1); #expect(ContinuousClock.now - t < .seconds(1))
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
