import Foundation
import Testing
@testable import MioCore

/// 模拟账单页该认出什么。没写的就是页面上没有，必须留空
private struct Want: Decodable {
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
private struct Shot: Decodable {
    var scan: Scan
    init(from d: Decoder) throws {
        struct Line: Decodable { var s: Scrap; init(from d: Decoder) throws { var c = try d.unkeyedContainer(); s = try Scrap(text: c.decode(String.self), x: c.decode(Double.self), y: c.decode(Double.self), w: c.decode(Double.self), h: c.decode(Double.self)) } }
        var c = try d.unkeyedContainer(); let w = try c.decode(Double.self), h = try c.decode(Double.self)
        func lines() throws -> [Scrap] { try c.decode([Line].self).map(\.s) }
        scan = try Scan(width: w, height: h, han: lines(), latin: lines(), close: lines())
    }
}
private struct Case: Decodable { var want: Want, scan: Shot }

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
            check("周期", cycle(b), w.cycle, w.fine?.cycle); #expect(!b.trial || w.trial == true || w.fine?.trial == true, "\(name) 不是试用")
            if let days = w.choice?.day { #expect(Set(b.days.map(\.iso)) == Set(days), "\(name) 该让人选日期") }
            if let list = w.choice?.amount { #expect(Set(b.amounts.map { "\($0.amount)" }) == Set(list.compactMap(plain)), "\(name) 该让人选金额") }
            if w.complete, b.amount != nil, b.currency != nil, b.cycle != nil, b.day != nil, b.trial == (w.trial ?? false) { right += 1 }
        }
        #expect(right >= full, "四项全填对的只有 \(right) 页，以前有 \(full) 页")
    }

    /// 小进程把结果写成 JSON 交回来，金额的小数一位都不能走样
    @Test func 来回传不走样() throws {
        for (amount, day) in [("10.9", "2027-01-09"), ("0.07", "2028-02-29"), ("1299.99", "2027-12-31"), ("5900", "2027-03-01")] {
            var b = Bill(); b.name = "名字“引号”\n换行"; b.brand = "claude"; b.amount = Decimal(string: amount); b.currency = "JPY"; b.cycle = Cycle(4, .week); b.day = Day(iso: day); b.trial = true
            b.amounts = [.init(amount: Decimal(string: "36.90")!, currency: nil)]; b.days = [Day(2027, 1, 8), Day(2027, 8, 1)]
            #expect(try JSONDecoder().decode([Bill].self, from: JSONEncoder().encode([b, Bill()])) == [b, Bill()])
        }
    }

    /// 一行一行往下排的页面。一行里用 | 隔开的是左右几格
    private func read(_ lines: [String], _ today: Day = Self.today) -> [Bill] {
        let all = lines.enumerated().flatMap { n, l in l.split(separator: "|").enumerated().map { k, t in Scrap(text: t.trimmingCharacters(in: .whitespaces), x: 40 + Double(k) * 300, y: 40 + Double(n) * 30, w: min(280, Double(t.count) * 8), h: 16) } }
        return Bill.read(Scan(width: 1200, height: Double(lines.count) * 30 + 80, han: all, latin: all), today: today, brands: Self.brands)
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
