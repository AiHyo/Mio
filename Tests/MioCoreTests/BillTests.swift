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
    @Test(arguments: [("mine", 18), ("a", 20), ("b", 19), ("c", 18)]) func 模拟账单页(_ set: String, _ full: Int) throws {
        let pages = try JSONDecoder().decode([String: Case].self, from: Data(contentsOf: Self.here.appending(path: "Bills/\(set).json")))
        #expect(Self.brands.all.count > 100)
        var right = 0
        for (name, page) in pages.sorted(by: { $0.key < $1.key }) {
            let got = Bill.read(page.scan.scan, today: Self.today, brands: Self.brands), w = page.want
            func cycle(_ b: Bill) -> String? { b.cycle.map { "\($0.count) \($0.unit.rawValue)" } }
            if let rows = w.many {
                #expect(got.count == rows.count, "\(name) 有 \(rows.count) 个，认出 \(got.count) 个")
                for (b, r) in zip(got, rows) { #expect(b.amount == nil || b.amount == r.amount, "\(name)"); #expect(b.day == nil || b.day?.iso == r.day, "\(name)"); #expect(b.cycle == nil || cycle(b) == r.cycle, "\(name)"); #expect(b.currency == nil || b.currency == r.currency, "\(name)") }
                continue
            }
            #expect(got.count <= 1, "\(name) 只有一个")
            let b = got.first ?? Bill()
            if w.stopped == true { #expect(b.stopped && b.day == nil, "\(name) 已经停了"); continue }
            #expect(!b.stopped, "\(name) 没停")
            /// 空着可以；填了就得对。只有 USD 这种货币，跟着留空的金额出现不算
            func check(_ what: String, _ got: String?, _ want: String?, _ fine: String?) { #expect(got == nil || got == (want ?? fine), "\(name) \(what)：认成 \(got ?? "")，应该是 \(want ?? fine ?? "空着")") }
            func plain(_ s: String?) -> String? { s.flatMap { Decimal(string: $0, locale: Money.plain) }.map { "\($0)" } }
            check("金额", b.amount.map { "\($0)" }, plain(w.amount), plain(w.fine?.amount)); check("日期", b.day?.iso, w.day, w.fine?.day)
            if b.amount != nil { check("货币", b.currency, w.currency, w.fine?.currency) }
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
