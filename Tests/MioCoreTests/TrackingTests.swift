import Foundation
import Testing
@testable import MioAsk
@testable import MioMail

@Suite struct 防追踪 {
    private static let uuid = "9f8e7d6c-1234-5678-9abc-def012345678", hex = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d"
    /// 随便编的，长得像各家给每个人单独编的那种
    private static let code = "gAAx7Kq2mTzR9wVbYc4LhPnQe8sJdFuXo3iWkZr6HvMtBy1CaNfE5GjUlSpD0"

    /// 去掉编号后谁来取都一样的，自动取。空着是照原样
    @Test(arguments: [
        ("https://mcusercontent.com/\(hex)/images/\(uuid).png", nil), ("https://d3k81ch9hvuctc.cloudfront.net/company/AbC123/images/\(uuid).jpeg", nil), ("https://userimg-assets.customeriomail.com/images/client-env-12345/1700000000000_hero_01HABCDEFGHJKMNPQRSTVWXYZ0.png", nil),
        ("https://storage.mlcdn.com/account_image/123456/ZaYbXcWdVeUfTgShRiQjPkOlNmMnLoKpJqIr12Hs.png", nil), ("https://stripe-images.s3.amazonaws.com/emails/acct_1AbCdEf/1/twelve_degree_icon@2x.png", nil), ("https://cdn.jsdelivr.net/npm/pkg@1.2.3/logo.png", nil), ("https://i0.hdslb.com/bfs/archive/abc.jpg@640w_400h_1c.webp", nil), ("https://img10.360buyimg.com/n1/jfs/t1/1234/5/678/90123/5f0a1b2cE3d4e5f6a/0123456789abcdef.jpg!cc_800x800", nil), ("https://pub-\(hex).r2.dev/logo.png", nil),
        ("https://substackcdn.com/image/fetch/$s_!AbCd!,w_1100,c_limit,f_auto,q_auto:good,fl_progressive:steep/https%3A%2F%2Fsubstack-post-media.s3.amazonaws.com%2Fpublic%2Fimages%2F\(uuid)_1200x800.png", nil), ("https://track.example.com/images/logo.png", nil), ("https://i0.wp.com/blog.example.com/a.png?resize=600%2C400&ssl=1", nil), ("https://example.com/Newsletter-December-2026-Header-Image-Final-Version-2-1200x600.png", nil), ("https://d1.cloudfront.net/PoPqpb28RqKwZYoU7XBA_Bildschirmfoto-2014-09-20-um-16.09.35_06_0.gif", nil),
        ("https://1234.fs1.hubspotusercontent-na1.net/hub/1234/hubfs/My%20Logo.png?width=600&upscale=true&name=My%20Logo.png", "https://1234.fs1.hubspotusercontent-na1.net/hub/1234/hubfs/My%20Logo.png?width=600&upscale=true"),
        ("https://media.beehiiv.com/cdn-cgi/image/fit=scale-down,format=auto,quality=80/uploads/asset/file/\(uuid)/hero.png?t=1700000000", "https://media.beehiiv.com/cdn-cgi/image/fit=scale-down,format=auto,quality=80/uploads/asset/file/\(uuid)/hero.png"),
        ("https://cdn.shopify.com/s/files/1/0001/2345/files/shoe_600x.jpg?v=1700000000", "https://cdn.shopify.com/s/files/1/0001/2345/files/shoe_600x.jpg"), ("https://example.com/a.png?1700000000", "https://example.com/a.png"), ("https://example.com/a.png?utm_source=mail&utm_campaign=\(code)#top", "https://example.com/a.png"), ("https://e.com/a.png?v=\(hex)&w=600", "https://e.com/a.png?w=600"), ("https://cdn.example.com/\(hex.prefix(24))/\(hex.prefix(24))_Hero%20image%20final.png", nil), ("https://emails-prod-us-east-1-123456789012.s3.amazonaws.com/logo.png", nil), ("https://example.com/sites/default/files/styles/large/public/photo.jpg?itok=AbCd1234", nil),
        ("https://files.constantcontact.com/0a1b2c3d001/\(uuid).png?rdr=true", nil), ("https://content.app-us1.com/AbCd1/2026/01/02/\(uuid).png?r=1234567", "https://content.app-us1.com/AbCd1/2026/01/02/\(uuid).png"), ("https://ph-files.imgix.net/\(uuid).png?auto=compress&codec=mozjpeg&cs=strip&auto=format&w=72&h=72&fit=crop&frame=1&dpr=2", nil),
        // 决定图长什么样的，一个都不能少
        ("https://x.oss-cn-hangzhou.aliyuncs.com/a.png?x-oss-process=image/resize,m_lfit,w_600/format,webp", nil), ("https://img.example.com/a.jpg?imageView2/1/w/200/h/200", nil), ("https://images.pexels.com/photos/1/a.jpeg?auto=compress&cs=tinysrgb&w=600", nil),
        // 网址里不写格式，但说得清是图的
        ("https://e.com/a.png?auto", nil), ("https://e.com/render?f&fm=webp", nil),
        ("https://avatars.githubusercontent.com/u/9919?s=40&v=4", "https://avatars.githubusercontent.com/u/9919?s=40"), ("https://gw.alicdn.com/imgextra/i1/O1CN01Vsbhxr1zTVEa8HhZP_!!6000000006715-2-tps-1200-400.png", nil), ("https://files.stripe.com/links/\(code)\(code)", nil), ("https://i.ytimg.com/vi/AbC/mqdefault.jpg?sqp=\(code)", nil), ("https://i.scdn.co/image/\(hex)1a2b3c4d", nil), ("https://mmbiz.qpic.cn/mmbiz_png/\(code)/640?wx_fmt=png", nil), ("https://lh3.googleusercontent.com/\(code)=w600", nil), ("https://pbs.twimg.com/media/GaBcDeFgHiJkLmN?format=jpg&name=small", nil), ("https://images.example.com/hero?auto=compress%2Cformat&w=600", nil),
    ] as [(String, String?)]) func 人人一样的(s: String, want: String?) { #expect(Tracking.common(URL(string: s)!)?.absoluteString == want ?? s) }

    /// 可能认得出你的，不取
    @Test(arguments: [
        "https://u1234.ct.sendgrid.net/wf/open?upn=u001.\(code)", "https://links.example.com/s/eo/\(code)\(code)/\(code)/21", "https://example.us1.list-manage.com/track/open.php?u=\(hex)&id=1a2b&e=3c4d", "https://track.customer.io/e/o/\(code)", "https://pstmrk.it/open?m=v3_1.\(code)", "https://abc.r.us-east-1.awstrack.me/I0/0100017b655e9634-\(uuid)-000000/\(code)=211", "https://github.com/notifications/beacon/\(code).gif", "https://example.com/image.php?id=5",
        "https://e.com/render?auto", "https://e.com/render?format&w=600", "https://sli.example.com/imp?s=810140&e=me@example.com&stpe=default", "https://img.example.com/render/me%40example.com/logo.png", "https://img.example.com/me@example.com.png", "https://img.example.com/\(code)/logo.png", "https://img.example.com/\(hex)\(hex)\(hex)/logo.png", "https://track.example.com/logo/\(uuid).png", "https://img.example.com/u001.gAAx7Kq2mTzR9wVbYc4Lh-PnQe8sJdFuXo3iWkZr6HvMtBy1CaNfE5_GjUlSpD0.png", "https://example.com/logo.png?w=123456789", "https://club.example.org/logo.png?member=4711",
        "https://e.com/a.png?s=ab12cd34ef56", "https://e.com/a.png?width=alice", "https://e.com/a.png?size=a1b2c3d4", "https://e.com/a.png?f=4711", "https://e.com/a.png?alice", "https://e.com/a.png?w=600;uid=4711", "https://e.com/logo.png;uid=4711", "https://e.com/uid=4711/logo.png", "https://e.com/me%2540example.com/logo.png", "https://e.com/alice%40gmail.com-200x200.png", "https://e.com/\(hex)\(hex)/logo.png", "https://e.com/\(hex)\(hex).png", "https://\(hex)1a2b3c4d.e.com/logo.png", "https://imagedelivery.net/AbC/\(code)/public", "https://1.2.3.4.bc.googleusercontent.com/open", "https://e.com/open/4711.png", "https://e.com/open-\(uuid).png", "https://e.com/a.png?w=600;u=4711", "https://e.com/a.png?size=me@example.com", "https://e.com/\(hex)_\(hex)/hero.png", "https://e.com/\(uuid).\(uuid).png", "https://\(uuid).e.com/logo.png", "https://images.unsplash.com/photo-123456789?member=4711", "https://e.com/a.png?itok=\(hex)", "https://e.com/a.png?me@example.com=true", "https://e.com/a.png?r=\(code)", "https://images1-focus-opensocial.googleusercontent.com/gadgets/proxy?container=focus&url=https%3A%2F%2Ft.example.com%2Fa.png", "https://ci3.googleusercontent.com/proxy/\(code)=s0-d-e1-ft", "https://mosaic.scdn.co/640/\(hex)\(hex)\(hex)",
        // 要带着签名才给看的；二维码去掉参数就成了另一张
        "https://preview.redd.it/abc.jpg?width=640&crop=smart&auto=webp&s=\(hex)", "https://media.licdn.com/dms/image/v2/D4E/photo-shrink_100/0/1700000000000?e=1800000000&v=beta&t=\(code)", "https://b.s3.amazonaws.com/a.png?X-Amz-Signature=\(hex)", "https://private-user-images.githubusercontent.com/1/2.png?jwt=\(code)", "https://tickets.example.com/qr.png?code=A12345", "https://ui-avatars.com/api/?name=Alice&format=png", "https://e.com/thumb.jpg?v=dQw4w9WgXcQ",
    ]) func 可能认得出你的(s: String) { #expect(Tracking.common(URL(string: s)!) == nil) }

    /// 小得看不见的，哪些算追踪。撑空当的不算
    @Test func 数追踪() {
        for s in ["https://notifications.google.com/g/img/AD-\(Self.code).gif", "https://link.example.com/ss/o/u001.AbCdEfGhIjKl/4a7/ZyXwVuTsRqPo/ho.gif", "https://t.example.com/t/\(Self.hex)/spacer.gif", "https://example.com/123ef89329817898/3248932743", "https://www.facebook.com/tr?id=1&ev=PageView", "https://example.com/pixel.gif", "https://link.example.com/mo/W37jKbRM_645781705_2447263.gif", "https://j.example.com/Mail/Gif/9v96vM1dgN1UEWub2mRhNBg_.gif"] { #expect(Tracking.spies(URL(string: s)!, tiny: true), "\(s)") }
        for s in ["https://www.redditstatic.com/spacer.gif", "https://image.example.com/lib/fe90157070640d7a7c/m/3/pi_svc_spacer.gif", "https://www.paypalobjects.com/images/sidebar-gradient.png", "https://www.example.com/images/logo_mobile.png?v=3", "https://d1.cloudfront.net/oD2XPM6QQiajFKLdePkw_gmail_fix.gif"] { #expect(!Tracking.spies(URL(string: s)!, tiny: true), "\(s)") }
        // 看得见、什么都没写的，网址自己说了才算；说不准的留着，让用户决定
        for (s, fetched) in [("https://t.example.com/AbC12dEfGh34IjKlMn.gif", false), ("https://t.example.com/AbC12dEfGh34IjKlMn/o.gif", false), ("https://media.giphy.com/media/3o7TKSjRrfIPjeiVyM/giphy.gif", true), ("https://d1.cloudfront.net/x6ZC1VfwQSczKhp5fkRu_newbg_07.gif", true)] { let u = URL(string: s)!; #expect(!Tracking.spies(u, tiny: false) && (Tracking.common(u, mute: true) != nil) == fetched && Tracking.common(u) == u, "\(s)") }
        for s in ["open?u=1", "open/4711.gif", "wf/open?upn=1", "track/open.php?u=1", "pixel.gif", "1x1_pixel.png", "email-open/a1.gif", "beacon/\(Self.code).gif", "open-\(Self.uuid).gif", "open-u7k2m9xab4.gif", "pixel1.gif"] { #expect(Tracking.spies(URL(string: "https://e.com/" + s)!, tiny: false), "\(s)") }
        for s in ["open-source.png", "image?id=1", "unopened-envelope.png?signature=abc", "track-your-order.png?x=1", "tracking/hero.png", "pixel-7-pro.png", "open/header2.png", "open-cafe-berlin.png"] { #expect(!Tracking.spies(URL(string: "https://e.com/" + s)!, tiny: false), "\(s)") }
    }

    /// 网址是别人写的，再怪也不能出错；取的地址只会比原来少，不会多出东西
    @Test func 怪网址() throws {
        var seed: UInt64 = 7; func roll(_ n: Int) -> Int { seed = seed &* 6364136223846793005 &+ 1442695040888963407; return Int(seed >> 33) % n }
        let bits = ["a.png", ".gif", "%", "%zz", "%2F", "%40", "@", "?", "&", "=", "#", "/", ";", "w=9", "v=1", "f=auto", "auto", "format", "fm", "ext=", "é", "图", " ", "|", "[", "\\", "\"", "\0", "x", "9f8e7d6c5b4a39281706", "..", "+", ":", "wx_fmt=png", "open", "name=", "½", "a.b@"], hosts = ["e.com", "track.e.com", "mmbiz.qpic.cn", "lh3.googleusercontent.com", "i.scdn.co"]
        for k in 0..<30_000 {
            let s = "https://\(hosts[roll(hosts.count)])/" + (0..<(k % 100 == 0 ? 400 : roll(9))).map { _ in bits[roll(bits.count)] }.joined()
            guard let u = PictureOrder.site(s) else { continue }
            _ = Tracking.spies(u, tiny: k % 2 == 0); if let c = Tracking.common(u, mute: k % 3 == 0) { #expect(c.path() == u.path() && c.host() == u.host() && c.absoluteString.count <= u.absoluteString.count, "\(s)") }
        }
        // 有人故意写得很长，也要马上算完
        for s in ["a/", "%2540", "w=9&", "aB3", "@a.", ".png", "9-"] { for head in ["", "?"] {
            let u = try #require(PictureOrder.site("https://e.com/" + head + String(repeating: s, count: 300_000 / s.count))), took = ContinuousClock().measure { _ = Tracking.spies(u, tiny: true); _ = Tracking.common(u, mute: true) }
            #expect(took < .seconds(3), "\(head)\(s) \(took)")
        } }
    }

    @Test func 信里拦下几个() {
        let html = "<p>你好</p><img src='https://e.com/wf/open?u=1' width=1 height=1><img src='https://e.com/spacer.gif' width=1 height=20><div style='display:none'><img src='https://e.com/hero.png' width=600><img src='https://t.e.com/beacon/a' width=1></div><img src='https://e.com/open?u=2'><img hidden width=600 src='https://e.com/open?u=3'>"
        let r = MailBody.html(html), sites = ["e.com", "t.e.com", "e.com", "e.com"]; #expect(r.trackers == sites && r.pictures.isEmpty)
        // 网页那份没写什么，改用纯文本的，也照样数
        var shape = Shape(.atom("NIL")); shape.pieces = [.init(html: [TextPart(number: "1", html: true, charset: nil, encoding: "8bit")], plain: [TextPart(number: "2", html: false, charset: nil, encoding: "8bit")])]
        let two = MailBody(shape) { Array(($0.html ? html : "这是纯文本那份，写得比网页那份多").utf8) }; #expect(two.trackers == sites && two.text.hasPrefix("这是纯文本"))
        // 看得见、但可能认得出你的，留着位置和说明，不算追踪
        let ad = MailBody.html("<img src='https://e.com/imp?e=me@example.com' width=600 alt='广告'><img src='https://e.com/a.png' width=600>"); #expect(ad.trackers.isEmpty && ad.pictures.map { $0.common != nil } == [false, true])
        // 服务商在通知信里常用的两种：藏起来的一张，网址里是一长串编号
        for src in ["http://links.example.com/s/eo/\(Self.code)\(Self.code)/\(Self.code.prefix(43))/21", "https://url1234.mail.example.com/wf/open?upn=u001.\(Self.code)"] { for how in ["width=1 height=1 style='display:none'", "width=1 height=1", "style='display:none;max-height:0'", "", "alt='Open'"] {
            let r = MailBody.html("<img src='\(src)' \(how)><p>你的账号有新动静</p>"); #expect(r.trackers == [URL(string: src)!.host()!] && r.pictures.isEmpty, "\(src) \(how)")
        } }
    }

    /// 写着说明的图片文件，名字碰巧是 track.png，不是追踪；写了大小、带着链接的，留着让用户决定
    @Test(arguments: ["src='https://e.com/images/track.png' alt='物流'", "src='https://e.com/wf/open?u=1' width=600", "src='https://e.com/wf/open?u=1' alt='头图' height=200"]) func 看得见的不算(img: String) { let r = MailBody.html("<img \(img)>"); #expect(r.trackers.isEmpty && r.pictures.count == 1) }

    /// 前面塞得再多，后面的也照样拦
    @Test(.timeLimit(.minutes(1))) func 追踪再多也不漏() {
        let n = 7000, s = String(repeating: "<img src=https://e.com/wf/open?u=1>", count: n), t = ContinuousClock.now, r = MailBody.html(s + "<p>你好</p>")
        #expect(r.trackers.count == n && r.pictures.isEmpty); #expect(ContinuousClock.now - t < .seconds(5), "没优化的调试版也不该超过这么久")
    }

    @Test(arguments: [("me@Gmail.com", true), ("someone@qq.com", true), ("a@yahoo.co.uk", true), ("a@hotmail.fr", true), ("a@outlook.jp", true), ("a@tutanota.com", true), ("system@notice.aliyun.com", false), ("noreply@dmit.io", false), ("noreply@live.example.com", false), ("news@email.yahoo.com", false), ("no-reply@accounts.google.com", false), ("", false)]) func 私人邮箱(address: String, want: Bool) {
        #expect(Letter(id: 1, thread: 1, from: "", address: address, subject: "", snippet: "", date: .now, unread: true).personal == want)
    }
}
