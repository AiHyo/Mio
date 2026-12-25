import Foundation
import Testing
@testable import MioCore

/// 模拟账单页该认出什么。没写的就是页面上没有，必须留空
struct Want: Decodable {
    struct Loose: Decodable { var amount: String?, currency: String?, cycle: String?, day: String?, trial: Bool? }
    struct Choice: Decodable { var amount: [String]?, day: [String]? }
    var amount: String?, currency: String?, cycle: String?, day: String?, trial: Bool?
    var stopped: Bool?, many: [Row]?, choice: Choice?, fine: Loose?
    struct Row: Decodable {
        var name: String, amount: Decimal, currency: String, cycle: String, day: String
        init(from d: Decoder) throws {
            var c = try d.unkeyedContainer(); name = try c.decode(String.self)
            amount = try (try? c.decode(Decimal.self)) ?? Decimal(string: c.decode(String.self))!; currency = try c.decode(String.self); cycle = try c.decode(String.self); day = try c.decode(String.self)
        }
    }
    enum CodingKeys: String, CodingKey { case amount, currency, cycle, day, trial, stopped = "停了", many = "几个", choice = "选", fine = "也行" }
    var complete: Bool { amount != nil && currency != nil && cycle != nil && day != nil }
}

/// 识别小进程认出来的一页字：宽、高、中文那遍、拉丁那遍、放大再看的
struct Shot: Decodable {
    var scan: Scan
    init(from d: Decoder) throws {
        struct Line: Decodable { var s: Scrap; init(from d: Decoder) throws { var c = try d.unkeyedContainer(); s = try Scrap(text: c.decode(String.self), x: c.decode(Double.self), y: c.decode(Double.self), w: c.decode(Double.self), h: c.decode(Double.self)) } }
        var c = try d.unkeyedContainer(); let w = try c.decode(Double.self), h = try c.decode(Double.self)
        func lines() throws -> [Scrap] { try c.decode([Line].self).map(\.s) }
        scan = try Scan(width: w, height: h, han: lines(), latin: lines(), close: lines())
    }
}
struct Case: Decodable { var want: Want, scan: Shot }

@Suite struct 认账单 {
    private static let here = URL(filePath: #filePath).deletingLastPathComponent(), today = Day(2026, 12, 24)
    private static let brands = Brands(contentsOf: here.appending(path: "../../Resources/brands.json").standardized)

    /// 一处都不能认错，四项都写着的页面里全填对的不能变少
    @Test(arguments: [("mine", 18), ("a", 20), ("b", 19), ("c", 18), ("d", 18)]) func 模拟账单页(_ set: String, _ full: Int) throws {
        let pages = try JSONDecoder().decode([String: Case].self, from: Data(contentsOf: Self.here.appending(path: "Bills/\(set).json")))
        #expect(Self.brands.all.count > 100)
        var right = 0
        for (name, page) in pages.sorted(by: { $0.key < $1.key }) {
            let got = Bill.read(page.scan.scan, today: Self.today, brands: Self.brands), w = page.want
            func cycle(_ b: Bill) -> String? { b.cycle.map { "\($0.count) \($0.unit.rawValue)" } }
            if let rows = w.many {
                #expect(got.count == rows.count, "\(name) 有 \(rows.count) 个，认出 \(got.count) 个")
                for (b, r) in zip(got, rows) {
                    #expect(b.amount == nil || b.amount == r.amount, "\(name)"); #expect(b.day == nil || b.day?.iso == r.day, "\(name)"); #expect(b.cycle == nil || cycle(b) == r.cycle, "\(name)")
                    #expect(([b.currency] + b.amounts.map(\.currency)).allSatisfy { $0 == nil || $0 == r.currency }, "\(name) 货币")
                    #expect(b.days.allSatisfy { $0.iso == r.day }, "\(name) 列出来的日期")
                    #expect(b.amounts.allSatisfy { $0.amount == r.amount && ($0.cycle == nil || "\($0.cycle!.count) \($0.cycle!.unit.rawValue)" == r.cycle) }, "\(name) 列出来的金额")
                }
                continue
            }
            #expect(got.count <= 1, "\(name) 只有一个")
            let b = got.first ?? Bill()
            if w.stopped == true { #expect(b.stopped && b.day == nil, "\(name) 已经停了"); continue }
            #expect(!b.stopped, "\(name) 没停")
            /// 空着可以；填了就得对
            func check(_ what: String, _ got: String?, _ want: String?, _ fine: String?) { #expect(got == nil || got == (want ?? fine), "\(name) \(what)：认成 \(got ?? "")，应该是 \(want ?? fine ?? "空着")") }
            func plain(_ s: String?) -> String? { s.flatMap { Decimal(string: $0, locale: Money.plain) }.map { "\($0)" } }
            check("金额", b.amount.map { "\($0)" }, plain(w.amount), plain(w.fine?.amount)); check("日期", b.day?.iso, w.day, w.fine?.day)
            for c in [b.currency] + b.amounts.map(\.currency) { check("货币", c, w.currency, w.fine?.currency) }
            check("周期", cycle(b), w.cycle, w.fine?.cycle); for o in b.amounts { check("选项的周期", o.cycle.map { "\($0.count) \($0.unit.rawValue)" }, w.cycle, w.fine?.cycle) }; #expect(!b.trial || w.trial == true || w.fine?.trial == true, "\(name) 不是试用")
            if let days = w.choice?.day { #expect(Set(b.days.map(\.iso)) == Set(days), "\(name) 该让人选日期") }
            if let list = w.choice?.amount { #expect(Set(b.amounts.map { "\($0.amount)" }) == Set(list.compactMap(plain)), "\(name) 该让人选金额") }
            // 有标准答案的，列出来的只能是它。没有的（按用量算、没写下次多少钱），列页面上的让人自己挑
            else if let right = plain(w.amount) { for o in b.amounts { check("列出来的金额", "\(o.amount)", right, nil) } }
            else if let right = plain(w.fine?.amount), !b.amounts.isEmpty { #expect(b.amounts.contains { "\($0.amount)" == right }, "\(name) 列出来的金额里没有对的") }
            if w.choice?.day == nil { for d in b.days { check("列出来的日期", d.iso, w.day, w.fine?.day) } }
            if w.complete, b.amount != nil, b.currency != nil, b.cycle != nil, b.day != nil, b.trial == (w.trial ?? false) { right += 1 }
        }
        #expect(right >= full, "四项全填对的只有 \(right) 页，以前有 \(full) 页")
    }

    /// 小进程把结果写成 JSON 交回来，金额的小数一位都不能走样
    @Test func 来回传不走样() throws {
        for (amount, day) in [("10.9", "2027-01-09"), ("0.07", "2028-02-29"), ("1299.99", "2027-12-31"), ("5900", "2027-03-01")] {
            var b = Bill(); b.name = "名字“引号”\n换行"; b.brand = "claude"; b.amount = Decimal(string: amount); b.currency = "JPY"; b.cycle = Cycle(4, .week); b.day = Day(iso: day); b.trial = true; b.cards = [Card(brand: "visa", kind: .debit, last4: "0088")]
            b.amounts = [.init(amount: Decimal(string: "36.90")!, currency: nil)]; b.days = [Day(2027, 1, 8), Day(2027, 8, 1)]
            #expect(try JSONDecoder().decode([Bill].self, from: JSONEncoder().encode([b, Bill()])) == [b, Bill()])
        }
    }

    /// 一行一行往下排的页面。一行里用 | 隔开的是左右几格，# 开头的是大字
    private func read(_ lines: [String], _ today: Day = Self.today) -> [Bill] {
        let all = lines.enumerated().flatMap { n, l in l.split(separator: "|").enumerated().map { k, t in let big = t.hasPrefix("# "), s = t.trimmingCharacters(in: ["#", " "]); return Scrap(text: s, x: 40 + Double(k) * 300, y: 40 + Double(n) * 30 - (big ? 12 : 0), w: min(280, Double(s.count) * (big ? 20 : 8)), h: big ? 40 : 16) } }
        return Bill.read(Scan(width: 1200, height: Double(lines.count) * 30 + 80, han: all, latin: all), today: today, brands: Self.brands)
    }

    /// 页面上的字，和该认出来的卡，写成“网络 种类 末四位”
    private static let written: KeyValuePairs<String, String> = [
        "Visa 4111 1111 1111 1234": "visa  1234", "Visa 4111 11** **** 1234": "visa  1234", "Visa 4111 **** ****": "", "Visa ••1234 2028": "visa  1234", "Visa ••••1234 08/29": "visa  1234",
        "VISA|•••• 1234": "visa  1234", "Discover •••• 1234": "discover  1234", "Karte endet auf 1234": "  1234", "Your account will be charged: Visa ending in 1234": "visa  1234",
        "招商银行信用卡(1234)": " credit 1234", "微信支付（招商银行 储蓄卡 尾号1234）": " debit 1234", "Visa credit card ••1234\nMastercard ••5678": "visa credit 1234, mastercard  5678",
        "Discover 2026 plans\nGift card 1000 points": "", "SEPA-Lastschrift|•••• 1234": "", "Bank account|•••• 1234": "", "手机号 138****1234": "", "Visa expires 08/2029": "",
        "Amex 3782 822463 10005": "", "Phone ending in 1234": "", "Customer ID: **** 1234": "", "电话 尾号1234": "", "Visa credit card ••1234\nVisa debit card ••1234": "visa credit 1234, visa debit 1234", "Visa ••1234\nVisa ••1234": "visa  1234",
        "Visa Debit •••• 1234": "visa debit 1234", "Mastercard Platinum ••1234": "mastercard  1234", "Visa Rewards Plus •••• 1234": "visa  1234", "We accept Visa and Mastercard|•••• 1234": "  1234", "Visa Debit ••1234, Mastercard Credit ••5678": "visa debit 1234, mastercard credit 5678",
        "微信支付 尾号1234": "", "支付宝|尾号 1234": "", "微信支付（招商银行 尾号1234）": "  1234", "招商银行(1234)": "  1234", "银行账户 尾号1234": "", "UnionPay 6222 0212 3456 7890 123": "", "UnionPay 6222 0212 3456 7890": "unionpay  7890",
    ]
    /// 两遍认出来的尾号不一样，不能拿同一行里的有效期凑数
    @Test func 两遍认的尾号要一样() {
        func cards(_ a: String, _ b: String) -> [Card] { let at = { (s: String) in [Scrap(text: "Premium $20.00 / month", x: 40, y: 40, w: 300, h: 16), Scrap(text: s, x: 40, y: 80, w: 300, h: 16)] }; return Bill.read(Scan(width: 1200, height: 300, han: at(a), latin: at(b)), today: Self.today, brands: Self.brands).flatMap(\.cards) }
        #expect(cards("Visa ending in 2023 exp 12/2028", "Visa ending in 2028 exp 12/2028").isEmpty && cards("Visa ending in 2023 exp 12/2028", "Visa ending in 2023 exp 12/2028").map(\.last4) == ["2023"])
        #expect(cards("Vlsa endlng 1n 2023", "Visa ending in 2023").map(\.last4) == ["2023"], "另一遍把字拼错了，数字对得上就行")
        #expect(cards("信用卡 Visa •••• 2028 有效期 12/2028", "Visa •••• 2023 exp 12/2028").isEmpty && cards("信用卡 Visa •••• 2023 有效期 12/2028", "Visa •••• 2023 exp 12/2028").map(\.last4) == ["2023"])
    }
    @Test func 看得出是哪张卡() {
        for (text, want) in Self.written {
            let got = read(["Premium", "$20.00 / month"] + text.components(separatedBy: "\n")).flatMap(\.cards).map { "\($0.brand) \($0.kind?.rawValue ?? "") \($0.last4)" }.joined(separator: ", ")
            #expect(got == want, "\(text)")
        }
        // 很长、很怪的字也马上看完
        for piece in ["x", "• ", "card ", "visa •", "card number ", "4111 "] {
            let clock = ContinuousClock.now; _ = read(["Visa " + String(repeating: piece, count: 400) + "12345"]); #expect(ContinuousClock.now - clock < .seconds(1), "\(piece)")
        }
    }

    @Test func 不是扣款日的不当扣款日() {
        #expect(read(["Monthly plan $20", "Visa ending in 1234 • Expires January 31, 2029"])[0].day == nil)
        #expect(read(["Premium", "$20.00 / month", "Payment method", "Visa •••• 4242", "Expires January 31, 2029"])[0].day == nil)
        #expect(read(["会员套餐 ¥25/月", "银行卡 尾号 1234", "有效期至 2029-01-31"])[0].day == nil)
        #expect(read(["Premium-Abo 9,99 € pro Monat", "Nächste Lieferung: 10. Januar 2027", "Verlängerung: 5. Januar 2027"])[0].day == Day(2027, 1, 5))
        #expect(read(["Abonnement Premium 9,99 € par mois", "Prochaine livraison : 10 janvier 2027", "Prochain prélèvement : 5 janvier 2027"])[0].day == Day(2027, 1, 5))
        let b = read(["Current plan", "Basic $10/month", "", "", "", "Other plans", "Pro $20/month", "First payment on January 15, 2027"])[0]; #expect(b.day == nil && b.amount == 10)
    }

    @Test func 分不清月和日的列出来() {
        let b = read(["Trial starts: 03/02/2027", "Next payment: 03/09/2027", "$20.00 / month"], Day(2027, 3, 1))[0]
        #expect(b.day == nil && Set(b.days) == [Day(2027, 3, 9), Day(2027, 9, 3)])
        #expect(read(["Last payment: 12/05/2026", "Next payment: 01/05/2027", "$20.00 / month"])[0].day == Day(2027, 1, 5), "上次和下次是同一号")
        #expect(read(["Mon abonnement", "Prochain prélèvement | 03/02/2027", "Votre formule | 11,99 € / mois", "Facturation mensuelle"])[0].day == Day(2027, 2, 3), "法语页面日在前")
    }

    @Test func 每月三十一号记得住() {
        let b = read(["会员 ¥25/月", "每月31日扣款"], Day(2027, 2, 3))[0]; #expect(b.day == Day(2027, 2, 28) && b.monthDay == 31)
        #expect(read(["会员 ¥25/月", "每月15日扣款"])[0].monthDay == nil)
    }

    @Test func 折算的月价不当成要扣的钱() {
        for s in ["$10/month billed annually", "$10 / month, billed yearly"] { let b = read([s, "Next payment: January 5, 2027"])[0]; #expect(b.amount == nil && b.cycle == .yearly, "\(s) → \(b)") }
        let b = read(["$8/month, billed annually at $96", "Renews January 5, 2027"])[0]; #expect(b.amount == 96 && b.cycle == .yearly)
    }

    @Test func 每月几号只跟着选中的日子() {
        let b = read(["下次扣款 2027年1月5日 ¥20/月", "每月15日扣款"])[0]; #expect(b.day == Day(2027, 1, 5) && b.monthDay == nil, "\(b)")
    }

    @Test func 英文的星期一不是法语() {
        let b = read(["Mon 11/09/2026 | $20.00", "Mon 12/07/2026 | $20.00", "Next payment: Mon 03/08/2027", "$20.00 / month"])[0]; #expect(b.day != Day(2027, 8, 3), "\(b)")
        #expect(read(["$20.00 / mes", "$20.00 al mes", "Next payment: 03/08/2027", "Plan por mes"])[0].day != Day(2027, 8, 3))
    }

    @Test func 下一笔月付说的是周期() {
        for s in ["Next monthly payment: $10 on January 5, 2027", "Your next monthly charge of $10 is on January 5, 2027"] { let b = read(["Annual plan", s])[0]; #expect(b.cycle == .monthly && b.amount == 10, "\(s) → \(b)") }
        #expect(read(["Monthly plan", "Next annual payment: $96 on January 5, 2027"])[0].cycle == .yearly)
        for s in ["You used 5 GB this month", "Starts next year", "Rest of the quarter"] { #expect(read(["Total $20.00", s, "Next payment: January 5, 2027"])[0].cycle == nil, "\(s)") }
    }

    /// 让人选的金额各带各的周期。没写的就空着，不照着旁边的猜；写法一样、只是换了先后，结果也要一样
    @Test func 几个金额各有各的周期() {
        func cycles(_ l: [String]) -> [String: String?] { Dictionary(uniqueKeysWithValues: read(l)[0].amounts.map { ("\($0.amount)", $0.cycle?.key) }) }
        let next = "Next payment: January 5, 2027", a = "Price $10/month", b = "Price $100/year", c = "Price $150"
        for l in [[a, b, c], [b, a, c], [c, a, b]] { #expect(cycles(l + [next]) == ["10": "month", "100": "year", "150": nil], "\(l)") }
        // 含税和不含税的，差不了多少，周期是一回事
        let near = read(["Price $24.00/month", "Price $26.40", next])[0]; #expect(near.amounts.count == 2 && near.cycle == .monthly && near.amounts.allSatisfy { $0.cycle == nil }, "\(near)")
        let far = read(["Price $8", "Price $96", "Monthly plan", next])[0]; #expect(far.amounts.count == 2 && far.cycle == nil, "差着十二倍，不知道每月的是哪个：\(far)")
    }

    @Test func 大字写着的价格() {
        let next = "Next payment: January 5, 2027"
        let b = read(["# $10/month", "Billed annually at $120 for your plan", next])[0]; #expect(b.amount == 120 && b.cycle == .yearly, "大字的是折算价：\(b)")
        let two = read(["# ¥1200", "The subscription price is €10.50 for your plan", next])[0]; #expect(two.amount == nil && two.currency == nil && Set(two.amounts.map { "\($0.amount) \($0.currency ?? "?")" }) == ["1200 ?", "10.5 EUR"], "\(two)")
    }

    /// 大字价格后面小小的“/ 月”，常被认成“1月”；问句标题下面推销的是别的套餐
    @Test func 斜杠认成一的还是每月() {
        let lines = [("NT$149", 40.0, 40.0, 110.0, 40.0), ("1月", 156, 60, 28, 16), ("下次扣款日 2027年1月5日", 40, 110, 200, 16), ("想與家人一起聽？", 40, 200, 140, 18), ("NT$249 / 月", 40, 230, 90, 16)].map { Scrap(text: $0.0, x: $0.1, y: $0.2, w: $0.3, h: $0.4) }
        let b = Bill.read(Scan(width: 900, height: 400, han: lines, latin: lines), today: Self.today, brands: Self.brands)[0]; #expect(b.cycle == .monthly && b.amount == 149 && b.day == Day(2027, 1, 5), "\(b)")
    }

    /// 大图切成几块认：重复的不要，只认出一截的换成整行，两栏并成一行的也不要
    @Test func 切开认的拼得回来() {
        func at(_ t: String, _ x: Double, _ w: Double, _ y: Double = 100) -> Scrap { Scrap(text: t, x: x, y: y, w: w, h: 16) }
        let part = at("Next payment", 40, 96), full = at("Next payment: $20 on January 5, 2027", 40, 280)
        #expect(full.replaces(in: [part]) == [0]); #expect(part.replaces(in: [full]) == nil); #expect(full.replaces(in: [full]) == nil); #expect(full.replaces(in: []) == []); #expect(full.replaces(in: [at("别的一行", 40, 80, 130)]) == [])
        #expect(at("Next payment January 5, 2027", 40, 700).replaces(in: [part, at("January 5, 2027", 620, 120)]) == nil, "两栏都有了")
        #expect(at("Next payment: $120", 0, 118).replaces(in: [at("$12", 100, 30)]) == [0], "只盖住六成，也是同一处")
    }

    @Test func 俄文字母认成的名字() { #expect(Fold.latin("ККВОХ") == "KKBOX" && Fold.latin("Яндекс Плюс") != "" && Fold.latin("KKBOX") == "KKBOX") }

    /// 细笔画挤在一起，billed annually 常被认丢几个字母；看不懂它，就会把折算的月价摆出来让人选
    @Test func 按年付认丢了字母也看得懂() {
        for s in ["$8/month, bled annuall at $96", "$8 month, billed anally at $96", "$8/montn biled anualy at $96", "$8/month, bitled annuallyar $96", "$8/month, billed annualIy at $96", "$8/month, bil1ed annua1ly at $96", "$8/month, billed annuallyy at $96"] { let b = read([s, "Renews on Mar 3, 2027"])[0]; #expect(b.amount == 96 && b.cycle == .yearly, "\(s) → \(b)") }
        for s in ["we based and also added a small plan", "cloud-based analytics", "based annually in london", "web-based analysis", "bed and alarm"] { #expect(Fold.mend(s) == s) }
        #expect(read(["Cloud-based analytics", "Next payment: $20 on January 5, 2027"])[0].cycle == nil)
        // 漏了空格，后面紧跟着的是金额，头一位不能当成字母吃掉
        for (s, n) in [("billed annual120 usd", "120 usd"), ("billed annual1,200 usd", "1,200 usd"), ("billed annual1.99 usd", "1.99 usd"), ("billed annual1 200 usd", "1 200 usd"), ("billed annually1200 usd", "1200 usd")] { #expect(Fold.mend(s).hasSuffix(n), "\(s) → \(Fold.mend(s))") }
        #expect(Fold.mend("billed annua1 $96") == "billed annually $96" && Fold.mend("billed annual1 96 usd") == "billed annually 96 usd")
        // 中文那遍数字认错了，放大再看的那一眼和另一遍对得上，就听它们的
        func at(_ t: String, _ y: Double) -> Scrap { Scrap(text: t, x: 40, y: y, w: 260, h: 20) }
        let next = at("Renews on Mar 3, 2027", 90), scan = Scan(width: 800, height: 300, han: [at("$8/month, bXd anX $g6", 40), next], latin: [at("$8 month, bXd anX at $96", 40), next], close: [at("$8/month, billed annually at $96", 40)])
        let b = Bill.read(scan, today: Self.today, brands: Self.brands)[0]; #expect(b.amount == 96 && b.cycle == .yearly, "\(b)")
    }

    /// 以前那笔是年付，不代表下一笔也是
    @Test func 过去的付款周期不算数() {
        for old in ["Previous annual payment: $120", "Last annual payment: $120", "Letzte jährliche Zahlung: 120 €"] {
            let b = read([old, "Next payment: $10/month on January 5, 2027"])[0]; #expect(b.cycle == .monthly && b.amount == 10, "\(old) → \(b)")
        }
        #expect(read(["Next annual payment: $120 on January 5, 2027"])[0].cycle == .yearly)
    }

    /// 正好差十二倍，也得是同一种钱才算折算价
    @Test func 不同货币不算折算价() {
        let b = read(["Price $10", "Billed annually at €120", "Renews on January 5, 2027"])[0]
        #expect(b.amount == nil || b.amounts.isEmpty, "\(b)"); #expect(b.amount != 120 || b.currency == "EUR"); #expect(!(b.amount == 120 && b.amounts.isEmpty), "两种货币，说不准是哪个：\(b)")
        #expect(read(["Price 10 kr", "Billed annually at ¥120", "Renews on January 5, 2027"])[0].amount == nil, "都看不出是哪国的钱，符号不一样，也不算")
        #expect(read(["HK$ plans available", "$8", "billed annually at $96", "Renews on January 5, 2027"])[0].amount != 8)
    }

    /// 预估出来的、到今天为止累计的，最后扣多少还不知道：只给参考，不填。旁边明细里的小数目不用列
    @Test func 预估的金额只当作参考() {
        for extra in [[], ["Product|Amount", "Droplets (2)|$13.92", "Snapshots|$0.71", "Subtotal|$14.63"]] {
            let b = read(["Month-to-date usage", "$14.63", "Estimated monthly total: $18.94", "Your next invoice will be issued on January 1, 2027"] + extra)[0]
            #expect(b.amount == nil && b.amounts.map(\.amount) == [Decimal(string: "18.94")!] && b.cycle == .monthly && b.day == Day(2027, 1, 1), "\(b)")
        }
        #expect(read(["本月预估费用合计：¥18.94", "下次扣款日期：2027年1月1日"])[0].amount == nil)
        #expect(read(["Estimated total", "$18.94", "Next payment on January 1, 2027"])[0].amount == nil, "预估写在上面一行")
        // 固定的月费不受旁边的用量、预估的税影响；“预计扣款”是排好的下一次，不是估的
        #expect(read(["Pro plan", "$10/month", "Month-to-date usage: 1.2 TB", "Next payment on January 5, 2027"])[0].amount == 10)
        #expect(read(["Estimated tax: $0.80", "Total: $10.79", "Next payment on January 5, 2027"])[0].amount == Decimal(string: "10.79"))
        #expect(read(["预计扣款金额：¥25", "预计扣款日期：2027年1月5日"])[0].amount == 25)
        // 估的和写死的都有，两个都列，不能只剩估的那个
        let two = read(["Your plan: $10/month", "# Estimated monthly total: $18.94", "Next payment on January 5, 2027"])[0]
        #expect(two.amount == nil && two.amounts.contains { $0.amount == 10 }, "\(two)")
    }

    /// 不限流量不是按流量计费
    @Test func 不限流量的照样填() {
        #expect(read(["Unmetered bandwidth", "$10/month", "Next payment on January 5, 2027"])[0].amount == 10)
        #expect(read(["Metered billing", "$10/month", "Next payment on January 5, 2027"])[0].amount == nil)
    }

    @Test func 没写多久一次的不猜() {
        for s in ["We will send an email before your next payment on January 5, 2027.", "You used 5 GB this month. Next payment: January 5, 2027", "Mes informations. Prochain paiement : 5 janvier 2027"] { #expect(read(["Total $20.00", s])[0].cycle == nil, "\(s)") }
        #expect(read(["99 € par an", "Prochain paiement : 5 janvier 2027"])[0].cycle == .yearly); #expect(read(["9,99 €/mes", "Próximo pago: 5 de enero de 2027"])[0].cycle == .monthly)
    }

    @Test func 拿不准是哪国的钱就空着() {
        func currency(_ l: [String]) -> String? { read(l)[0].currency }
        #expect(currency(["次回請求額: ¥1,200", "次回請求日: 2027年1月15日"]) == "JPY"); #expect(currency(["下次扣费日期: 2027年1月15日", "扣费金额: ¥25"]) == "CNY")
        #expect(currency(["月 ¥25", "2027年1月15日 自動"]) == nil); #expect(currency(["Next payment: January 5, 2027", "$20.00 + GST"]) == nil); #expect(currency(["Next payment: January 5, 2027", "$20.00"]) == "USD")
    }

    @Test func 同一天扣同样钱的两个都在() {
        let two = read(["Name | Next payment | Price", "Tokyo VPS | January 5, 2027 | $10.00", "Osaka VPS | January 5, 2027 | $10.00"]); #expect(two.map(\.name) == ["Tokyo VPS", "Osaka VPS"])
        let three = read(["Name | Renews on | Price", "Netflix | January 5, 2027 | €10.00", "Spotify | January 5, 2027 | $10.00", "Notion | January 9, 2027 | $10.00"]); #expect(three.map(\.brand) == ["netflix", "spotify", "notion"])
    }

    @Test func 很长的页面也很快() {
        let lines = (0..<60).map { "Service \($0) | January \($0 % 27 + 1), 2027 | $\($0 + 1).00" }, start = ContinuousClock.now
        #expect(read(["Name | Next payment | Price"] + lines).count == 60); #expect(ContinuousClock.now - start < .seconds(10), "没优化的调试版也不该超过这么久；正式版不到 0.1 秒")
    }

    private func moments(_ s: String) -> [[String]] { Facts.moments(in: Fold.plain(s), today: Self.today).map { $0.days.map(\.iso) } }
    private func price(_ s: String) -> (Decimal, String?, String?)? { Facts.prices(in: Fold.plain(s), avoiding: []).first.map { ($0.amount, $0.currency, $0.cycle?.key) } }

    @Test func 日期的各种写法() {
        for s in ["2027-01-05", "2027/1/5", "2027年1月5日", "Jan 5, 2027", "5 January 2027", "5. Januar 2027", "5 Ocak 2027", "5 de enero de 2027", "05.01.2027", "1月5日", "Jan 5", "12 天后", "in 12 days", "每月5日"] { #expect(moments(s) == [["2027-01-05"]], "\(s)") }
        #expect(moments("01/05/2027") == [["2027-01-05", "2027-05-01"]]); #expect(moments("13/01/2027") == [["2027-01-13"]]); #expect(moments("2027-02-30").isEmpty); #expect(moments("192.168.1.5").isEmpty)
    }

    @Test func 金额的各种写法() {
        let list: [(String, Decimal, String?, String?)] = [("$20.00/month", 20, nil, "month"), ("US$1,299.00", 1299, "USD", nil), ("1.299,00 €", 1299, "EUR", nil), ("₺249,90 / ay", Decimal(string: "249.9")!, "TRY", "month"), ("NT$390", 390, "TWD", nil), ("月額790円（税込）", 790, "JPY", "month"), ("新臺幣199元", 199, "TWD", nil), ("£12.00 every four weeks", 12, "GBP", nil), ("每3个月扣费45元", 45, nil, "quarter"), ("$36.90 USD Quarterly", Decimal(string: "36.9")!, "USD", "quarter")]
        for (s, amount, currency, cycle) in list { let p = price(s); #expect(p?.0 == amount && p?.1 == currency && (cycle == nil || p?.2 == cycle), "\(s) → \(String(describing: p))") }
        #expect(Facts.prices(in: Fold.plain("£12.00 every four weeks"), avoiding: []).first?.cycle == Cycle(4, .week))
        for s in ["50% off", "20 GB", "v2.0", "2027", "1234 5678"] { #expect(price(s) == nil, "\(s)") }
    }
}
