import Foundation
import Testing
@testable import MioCore

@Suite struct 银行卡 {
    private func read(_ text: String) -> String { Card(text: text).map { "\($0.brand)|\($0.kind?.rawValue ?? "")|\($0.last4)|\($0.group)" } ?? "空" }

    @Test(arguments: [
        ("Visa 1234", "visa||1234|"), ("visa1234", "visa||1234|"), ("VISA ••1234", "visa||1234|"), ("Visa **** 1234", "visa||1234|"), ("Visa ending in 1234", "visa||1234|"), ("万事达 1234", "mastercard||1234|"),
        ("招行 Visa 1234", "visa||1234|招行"), ("招行 Visa 信用卡 尾号1234", "visa|credit|1234|招行"), ("工银万事达信用卡（1234）", "mastercard|credit|1234|工银"), ("公司-Amex-1234", "amex||1234|公司"),
        ("Chase Sapphire Visa xxxx-1234", "visa||1234|Chase Sapphire"), ("銀聯 1234", "unionpay||1234|"), ("MasterCard", "mastercard|||"), ("储蓄卡 1234", "|debit|1234|"), ("1234", "||1234|"), ("２号卡 １２３４", "２号卡||1234|"),
        ("招行 1234", "招行||1234|"), ("PayPal", "PayPal|||"), ("老婆的卡", "老婆的卡|||"), ("信用卡", "信用卡|||"), ("Visa 12", "visa|||12"), ("支付宝", "支付宝|||"), ("Revisable 1234", "Revisable||1234|"),
        // 整个卡号都写上了的，也只剩最后四位
        ("6222 0212 3456 1234", "||1234|"), ("Visa 4111-1111-1111-1234", "visa||1234|"), ("Amex 3782 822463 11234", "amex||1234|"), ("6222 0212 3456 7890 123", "||0123|"), ("Visa 4111 11** **** 1234", "visa||1234|"),
        // 旁边还有有效期、年份的，别拼到一起
        ("Visa 1234 12/28", "visa||1234|12/28"), ("Visa 1234 2028", "visa||1234|2028"), ("Visa 1234 12/2028", "visa||1234|12/2028"), ("Visa 1234 手机 138 0000 5678", "visa||1234|手机 138 0000 5678"), ("Visa 1234（2028年到期）", "visa||1234|2028年到期"), ("Visa 2028", "visa||2028|"), ("6225****1234", "||1234|"), ("Visa 1234 手机 13800005678", "visa||1234|手机 13800005678"), ("Visa 尾号1234 13800005678", "visa||1234|13800005678"),
        ("Visa 1234 有効期限２０２８年１２月", "visa||1234|有効期限２０２８年１２月"), ("Visa 有効期限2028年12月", "visa|||有効期限2028年12月"), ("Visa exp 2028", "visa|||exp 2028"), ("4111 1111 1111 1234", "||1234|"), ("Visa 4111　1111　1111　1234", "visa||1234|"),
        // 分不清谁配谁的，不猜
        ("Visa 1234 / Mastercard 5678", "Visa 1234 / Mastercard 5678|||"), ("招行 6225 1234", "招行 6225 1234|||"), ("支付宝 13800001234", "支付宝 13800001234|||"), ("Visa 2028 2031", "visa|||2028 2031"), ("尾号 1234 5678", "尾号 1234 5678|||"), ("Visa 1234 • 2028", "Visa 1234 • 2028|||"),
        ("Visa **** 2028 1234", "Visa **** 2028 1234|||"), ("Visa 1234/5678", "Visa 1234/5678|||"), ("支付宝 138 **** 5678", "支付宝 138 **** 5678|||"), ("支付宝 138xxxx5678", "支付宝 138xxxx5678|||"), ("支付宝 138****5678", "支付宝 138****5678|||"), ("Visa 1234 电话 138****5678", "visa||1234|电话 138****5678"),
        // 看不懂的一个字都不动
        ("  ", "空"), ("？", "？|||"), ("C++", "C++|||"), ("💳家庭卡", "💳家庭卡|||"), ("（备用）", "（备用）|||"), ("💳 招行 Visa 1234", "visa||1234|💳 招行"),
    ]) func 以前随手写的(_ text: String, _ want: String) { #expect(read(text) == want, "\(text)") }

    @Test func 只留四位数字() {
        #expect(["12", "1234", "12345", "4111 1111 1111 1234", "１２３４", "ab1c2", ""].map(Card.tail) == ["12", "1234", "1234", "1234", "1234", "12", ""])
        #expect(Card(brand: "visa", last4: "1234").isComplete && Card(last4: "1234").isComplete && Card(brand: "PayPal").isComplete)
        #expect(!Card().isComplete && !Card(brand: " ").isComplete && !Card(brand: "visa", last4: "12").isComplete)
        #expect(["VISA", "Visa ", "万事达卡", "american express", "Visa Infinite", "PayPal"].map { Card(brand: $0).brand } == ["visa", "visa", "mastercard", "amex", "Visa Infinite", "PayPal"], "自己写的，和内置的是同一种")
    }

    @Test func 整个卡号写在哪都存不进去() throws {
        var c = Card(brand: "我的 4111 1111 1111 1234", last4: "4111111111111234", group: "3782-822463-11234"); #expect([c.brand, c.last4, c.group] == ["我的 1234", "1234", "1234"])
        c.brand = "4111111111111234"; c.group = "工行６２２２０２１２３４５６７８９０１２３"; c.last4 = "12"; #expect(c.brand == "1234" && c.group == "工行０１２３" && c.last4 == "12")
        // 网页上复制来的，隔开的不是普通空格。两串不相干的数不能拼成一个卡号
        for gap in ["\u{202F}", "\u{3000}", "\u{A0}", "–", " - ", "\u{200B}", "."] { c.group = ["我的 4111", "1111", "1111", "1234"].joined(separator: gap); #expect(c.group == "我的 1234", "\(gap.unicodeScalars.map(\.value))") }
        c.group = "工行 6222 0212 3456 7890123"; #expect(c.group == "工行 0123")
        for s in ["电话 13800001234", "1234 13800005678", "2026-12-25 1234"] { c.group = s; #expect(c.group == s) }
        let old = try Store.decode(Data(#"{"subscriptions":[{"name":"A","anchor":"2027-01-01","card":"我家的 4111 1111 1111 1234 那张"}]}"#.utf8)); #expect(!String(decoding: try Store.encode(old), as: UTF8.self).contains("4111"))
    }

    @Test func 分不清是哪张的不合并() {
        var db = Database(); let a = db.keep(Card(brand: "visa", last4: "1234", group: "招行")), b = db.keep(Card(brand: "visa", last4: "1234", group: "工行")), c = db.keep(Card(brand: "visa", last4: "1234"))
        #expect(Set([a, b, c]).count == 3 && db.keep(Card(brand: "visa", last4: "1234", group: "工行")) == b && db.keep(Card(brand: "visa", last4: "1234")) == c)
        // 存过又改过的，再存一次是另一张，编号不能撞
        let new = Card(brand: "jcb", last4: "1111"); #expect(db.keep(new) == new.id); db.cards[3].last4 = "2222"; #expect(db.keep(new) != new.id && Set(db.cards.map(\.id)).count == 5)
    }

    @Test func 同一张只存一份() {
        var db = Database()
        let a = db.keep(Card(brand: "visa", last4: "1234")), b = db.keep(Card(brand: "Visa", kind: .credit, last4: "1234", group: "招行")), c = db.keep(Card(brand: "mastercard", last4: "1234"))
        #expect(a == b && a != c && db.cards.map(\.last4) == ["1234", "1234"] && db.cards[0].kind == .credit && db.cards[0].group == "招行")
    }

    @Test func 第一版的文件换成新格式() throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: "mio-\(UUID().uuidString)"), store = Store(folder: folder)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let old = #"{"version":1,"subscriptions":[{"name":"A","anchor":"2027-01-01","card":"Visa 1234"},{"name":"B","anchor":"2027-01-02","card":"visa ••1234","ended":"2026-12-01"},{"name":"C","anchor":"2027-01-03","card":"招行"},{"name":"D","anchor":"2027-01-04","card":""},{"name":"E","anchor":"2027-01-05"}],"settings":{"remindAt":600}}"#
        try Data(old.utf8).write(to: store.file)
        let (db, from) = store.load()
        #expect(from == .file && db.version == 2 && db.settings.remindAt == 600 && db.cards.map(\.brand) == ["visa", "招行"])
        #expect(db.subscriptions.map { s in db.cards.firstIndex { $0.id == s.card } } == [0, 0, 1, nil, nil])
        // 原来的留不下来，就不能盖掉
        let kept = store.backups.appending(path: "format-1.json"), fm = FileManager.default
        try fm.createDirectory(at: store.backups, withIntermediateDirectories: true); try fm.setAttributes([.posixPermissions: 0o500], ofItemAtPath: store.backups.path)
        #expect(throws: (any Error).self) { try store.save(db, today: Day(2026, 12, 25)) }; #expect(try Data(contentsOf: store.file) == Data(old.utf8))
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: store.backups.path)
        // 留好了再换，以后不会盖掉
        try store.save(db, today: Day(2026, 12, 25)); #expect(try Data(contentsOf: kept) == Data(old.utf8))
        try store.save(db, today: Day(2026, 12, 26))
        #expect(store.load() == (db, .file))
        #expect(try Data(contentsOf: kept) == Data(old.utf8))
        #expect(try Store.decode(Data(old.utf8)).cards.map(\.last4) == ["1234", ""])
        // 回到旧版用过一阵再升上来的，另留一份，存几次都只多一份
        let later = Data(old.replacingOccurrences(of: "招行", with: "工行").utf8); try later.write(to: store.file); let (new, _) = store.load()
        try store.save(new, today: Day(2026, 12, 26)); try later.write(to: store.file); try store.save(new, today: Day(2026, 12, 26))
        let copies = try fm.contentsOfDirectory(atPath: store.backups.path).filter { $0.hasPrefix("format-") }; #expect(try copies.count == 2 && Set(copies.map { try Data(contentsOf: store.backups.appending(path: $0)) }) == [Data(old.utf8), later])
        // 旧文件突然读不了了，不能当成没有，直接盖掉
        try later.write(to: store.file); try fm.setAttributes([.posixPermissions: 0], ofItemAtPath: store.file.path); #expect(throws: (any Error).self) { try store.save(new, today: Day(2026, 12, 27)) }
        try fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: store.file.path); #expect(try Data(contentsOf: store.file) == later)
    }

    /// 换格式时怎么合并，和订阅的先后没关系；有两种说法对不上的，不替人决定
    @Test(arguments: [
        (["Visa 1234", "招行 Visa 1234", "工行 Visa 1234"], [0, 1, 2]), (["Visa 1234", "招行 Visa 1234", "Visa 信用卡 1234"], [0, 0, 0]), (["Visa 信用卡 1234", "招行 Visa 1234", "Visa 借记卡 1234"], [0, 1, 2]), (["PayPal", "paypal", "招行 Visa 1234"], [0, 0, 1]), (["Visa", "招行 Visa", "Visa 1234"], [0, 1, 2]),
    ]) func 旧文字合并成卡(_ texts: [String], _ want: [Int]) throws {
        for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2], [0, 2, 1], [1, 2, 0], [2, 0, 1]] {
            let list = order.map { #"{"name":"\#($0)","anchor":"2027-01-01","card":"\#(texts[$0])"}"# }, db = try Store.decode(Data("{\"subscriptions\":[\(list.joined(separator: ","))]}".utf8))
            let card = Dictionary(uniqueKeysWithValues: db.subscriptions.map { ($0.name, $0.card) }), got = (0...2).map { card["\($0)"]! }
            #expect(got.map { got.firstIndex(of: $0)! } == want.map { want.firstIndex(of: $0)! } && db.cards.count == Set(want).count, "\(order)：\(db.cards)")
        }
    }

    @Test func 手改坏的卡不影响别的() throws {
        let id = UUID(), db = try Store.decode(Data(#"{"version":2,"cards":[{"id":"\#(id)","brand":"visa","kind":"gold","last4":"4111111111111234"},{"id":"\#(id)","last4":5}],"subscriptions":[{"id":"\#(id)","name":"A","anchor":"2027-01-01","card":"\#(id)"},{"name":"B","anchor":"2027-01-01","card":"\#(UUID())"}]}"#.utf8))
        #expect(db.cards.count == 2 && db.cards[0].id == id && db.cards[1].id != id && db.cards.map(\.last4) == ["1234", ""] && db.cards[0].kind == nil)
        #expect(db.subscriptions.map(\.card) == [id, nil])
    }
}

@Suite struct 认卡 {
    private static let here = URL(filePath: #filePath).deletingLastPathComponent(), brands = Brands(contentsOf: here.appending(path: "../../Resources/brands.json").standardized)
    /// 哪几页上写着什么卡，尾号都是 1234。别的页面上的手机号、银行账户、微信支付的尾号，一个都不能当成卡
    private static let want = [
        "visa ": "mine/1password-annual mine/chatgpt-portal mine/claude-settings mine/hk-tc mine/jp-monthly mine/spotify-gb mine/youtube-tr a/adobe-commitment a/amazon-prime-jp a/chatgpt-plus a/dropbox-fr a/netflix-tw a/perplexity-trial a/porkbun-domain a/spotify-off a/spotify-tr a/vultr-statement b/coursera-trial b/de-jetbrains b/figma-team b/hosting-numeric b/jp-icloud-sheet b/lemonade-policy b/mobile-statement b/tr-blutv b/tw-notion b/vault-family b/xbox-expiring c/amazon-prime-jp c/bitwarden-renewal c/fastmail-history c/filmin-anual c/friday-video c/linear-billing c/namecheap-domain c/notion-workspace c/turk-telekom d/chatgpt-manage d/deezer-fr d/digitalocean-billing d/fastmail-renewal-email d/google-one-receipt d/namecheap-order d/netflix-account d/pro-plan-crop d/youtube-premium",
        "mastercard ": "a/claude-annual a/google-one-tw a/youtube-tr b/bear-paddle-receipt b/synology-c2 b/times-subscriber b/tr-spotify c/cropped-date-order c/exxen-package",
        "visa credit": "b/jp-nintendo d/kkbox-tw d/nintendo-online-jp", " credit": "b/jp-nikkei", " debit": "c/cropped-collection", " ": "mine/netflix-en b/nord-renewal c/jd-plus-offer",
    ]

    @Test(arguments: ["mine", "a", "b", "c", "d"]) func 账单页上的卡(_ set: String) throws {
        let pages = try JSONDecoder().decode([String: Case].self, from: Data(contentsOf: Self.here.appending(path: "Bills/\(set).json")))
        for (name, page) in pages {
            let got = Bill.read(page.scan.scan, today: Day(2026, 12, 24), brands: Self.brands).flatMap(\.cards), want = Self.want.first { $0.value.split(separator: " ").contains { $0 == "\(set)/\(name)" } }?.key
            #expect(got.allSatisfy { $0.last4 == "1234" } && got.map { "\($0.brand) \($0.kind?.rawValue ?? "")" } == (want.map { [$0] } ?? []), "\(set)/\(name)：\(got)")
        }
    }

    @Test func 拿去和存过的对() {
        var db = Database(); let visa = db.keep(Card(brand: "visa", kind: .credit, last4: "1234")); _ = db.keep(Card(brand: "mastercard", last4: "5678")); let plain = db.keep(Card(last4: "9012"))
        #expect(db.card(like: Card(brand: "visa", last4: "1234"))?.id == visa && db.card(like: Card(last4: "1234"))?.id == visa && db.card(like: Card(brand: "visa", last4: "9012"))?.id == plain)
        #expect(db.card(like: Card(brand: "mastercard", last4: "1234")) == nil && db.card(like: Card(brand: "visa")) == nil)
        // 自己起的名字：提到了网络的按网络比，没提的只看尾号
        let gold = db.keep(Card(brand: "Visa Infinite", last4: "3333")), bank = db.keep(Card(brand: "招行经典白", last4: "4444"))
        #expect(db.card(like: Card(brand: "visa", last4: "3333"))?.id == gold && db.card(like: Card(brand: "jcb", last4: "3333")) == nil && db.card(like: Card(brand: "visa", last4: "4444"))?.id == bank)
        _ = db.keep(Card(brand: "jcb", last4: "1234")); #expect(db.card(like: Card(last4: "1234")) == nil && db.card(like: Card(brand: "visa", last4: "1234"))?.id == visa)
        // 种类对不上的，多半是当初选错了；真有两张同号的，才靠它分
        #expect(db.card(like: Card(brand: "visa", kind: .debit, last4: "1234"))?.id == visa); let other = db.keep(Card(brand: "visa", kind: .debit, last4: "1234"))
        #expect(db.card(like: Card(brand: "visa", kind: .debit, last4: "1234"))?.id == other && db.card(like: Card(brand: "visa", kind: .credit, last4: "1234"))?.id == visa && db.card(like: Card(brand: "visa", last4: "1234")) == nil)
    }
}
