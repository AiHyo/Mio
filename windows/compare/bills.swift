// 认账单题目的答案，写法和 core/examples/compare/bills.rs 一样
import Foundation

func bills(_ f: [String]) -> String {
    func list(_ s: String) -> [Scrap] {
        s.split(separator: "\u{1E}").map { l in let p = l.split(separator: "\u{1F}", omittingEmptySubsequences: false).map(String.init); return Scrap(text: p[0], x: Double(p[1])!, y: Double(p[2])!, w: Double(p[3])!, h: Double(p[4])!) }
    }
    func cycle(_ c: Cycle?) -> String { c.map { "\($0.count) \($0.unit.rawValue)" } ?? "" }
    func plain(_ a: Decimal) -> String { NSDecimalNumber(decimal: a).description(withLocale: Money.plain) }
    let scan = Scan(width: 0, height: 0, han: list(f[2]), latin: list(f[3]), close: list(f[4]))
    return Bill.read(scan, today: Day(iso: f[1])!, brands: brands).map { b in
        let amounts = b.amounts.map { "\(plain($0.amount)) \($0.currency ?? "?") \(cycle($0.cycle))" }.joined(separator: ","), cards = b.cards.map { "\($0.brand) \($0.kind?.rawValue ?? "") \($0.last4)" }.joined(separator: ",")
        return "\(b.name)/\(b.brand ?? "?")/\(b.amount.map(plain) ?? "?")/\(b.currency ?? "?")/\(cycle(b.cycle))/\(b.day?.iso ?? "?") \(b.monthDay ?? 0)/\(b.trial) \(b.stopped)/\(amounts)/\(b.days.map(\.iso).joined(separator: ","))/\(cards)"
    }.joined(separator: "|")
}
