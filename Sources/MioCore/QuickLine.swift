import Foundation

/// 把一句话变成一个订阅，例如“健身房 300元 每季 1月19日”。认不出的留空，不猜。
public struct QuickLine: Sendable, Equatable {
    public var name = ""
    public var brand: String?
    public var amount: Decimal?
    public var currency: String?
    public var cycle = Cycle.monthly
    public var saysCycle = false
    public var day: Day?

    public init() {}

    private static let currencies: [(code: String, pattern: String)] = [
        ("TRY", #"₺|里拉|\bTRY\b|\bTL\b"#), ("EUR", #"€|欧元|\bEUR\b"#), ("GBP", #"£|英镑|\bGBP\b"#), ("JPY", #"日元|円|\bJPY\b"#),
        ("HKD", #"HK\$|港币|\bHKD\b"#), ("CAD", #"CA\$|加元|\bCAD\b"#), ("TWD", #"NT\$|新台币|台币|\bTWD\b"#), ("AUD", #"(?<![A-Z])A\$|澳元|澳币|\bAUD\b"#),
        ("CNY", #"[¥￥]|人民币|块|元|\bCNY\b|\bRMB\b"#), ("USD", #"\$|美元|美金|刀|\bUSD\b"#),
    ]
    private static let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]

    public init?(_ raw: String, today: Day, brands: Brands) {
        var text = " " + raw.split(whereSeparator: \.isWhitespace).joined(separator: " ") + " "
        guard text.count > 2 else { return nil }
        /// 找到就取走，返回各个括号里的内容
        func take(_ pattern: String) -> [String]? {
            guard let regex = try? NSRegularExpression(pattern: pattern, options: .caseInsensitive),
                  let m = regex.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)), let whole = Range(m.range, in: text) else { return nil }
            let groups = (0..<m.numberOfRanges).map { Range(m.range(at: $0), in: text).map { String(text[$0]) } ?? "" }
            text.replaceSubrange(whole, with: " ")
            return groups
        }
        func future(_ month: Int, _ day: Int) -> Day? {
            guard (1...12).contains(month), (1...31).contains(day) else { return nil }
            let this = Day.clamped(today.parts.year, month, day)
            return this < today ? .clamped(today.parts.year + 1, month, day) : this
        }

        // 服务名先换成占位符，免得 “1Password” 的 1 被当成金额
        if let hit = brands.find(in: text) { brand = hit.brand.key; text.replaceSubrange(hit.range, with: "\u{1}") }

        if take(#"每半年|半年付?|semi-?annual(ly)?"#) != nil { cycle = .halfYearly; saysCycle = true }
        else if take(#"每季度?|季付|季度|quarterly|3 ay"#) != nil { cycle = .quarterly; saysCycle = true }
        else if take(#"每周|周付|weekly"#) != nil { cycle = .weekly; saysCycle = true }
        else if take(#"每年|年付|[\/／]\s?年|yearly|annual(ly)?|[\/／]\s?(yr|year)|per year"#) != nil { cycle = .yearly; saysCycle = true }
        else if let m = take(#"每\s?(\d{1,2})\s?个?月"#), let n = Int(m[1]), n > 0 { cycle = Cycle(n, .month); saysCycle = true }
        else if let m = take(#"每\s?(\d{1,2})\s?周"#), let n = Int(m[1]), n > 0 { cycle = Cycle(n, .week); saysCycle = true }
        else if take(#"每个?月|月付|[\/／]\s?月|monthly|[\/／]\s?(mo|month)\b|per month"#) != nil { saysCycle = true }

        if let m = take(#"(20\d\d)\s?[-\/.年]\s?(\d{1,2})\s?[-\/.月]\s?(\d{1,2})\s?日?"#) {
            if let y = Int(m[1]), let mo = Int(m[2]), let d = Int(m[3]), (1...12).contains(mo), (1...31).contains(d), y <= 2040 { day = .clamped(y, mo, d) }
        } else if let m = take(#"(\d{1,2})\s?月\s?(\d{1,2})\s?[日号]?"#) { day = future(Int(m[1])!, Int(m[2])!) }
        else if let m = take("(\(Self.months.joined(separator: "|")))[a-z]*\\.? (\\d{1,2})(?!\\d)(?:,? (20\\d\\d))?"), let mo = Self.months.firstIndex(of: m[1].lowercased()) {
            if let y = Int(m[3]) { day = (1...31).contains(Int(m[2])!) ? .clamped(y, mo + 1, Int(m[2])!) : nil } else { day = future(mo + 1, Int(m[2])!) }
        } else if let m = take(#"(?<!\d)(\d{1,2})\s?[日号](?!元)"#), let d = Int(m[1]), (1...31).contains(d) {
            let p = today.parts, this = Day.clamped(p.year, p.month, d)
            day = this < today ? .clamped(p.year, p.month + 1, d) : this
        } else if let m = take(#"(?<![\d.\/])(\d{1,2})\/(\d{1,2})(?![\d.\/])"#), let a = Int(m[1]), let b = Int(m[2]) {
            // 1/8 分不清是 1 月 8 日还是 8 月 1 日，留空
            if min(a, b) >= 1, min(a, b) <= 12, max(a, b) <= 31, max(a, b) > 12 || a == b { day = future(min(a, b), max(a, b)) }
        } else if let m = take(#"(\d{1,3})\s?天后"#) { day = today + Int(m[1])! }
        else if let m = take(#"今天|明天|后天"#) { day = today + ["今天", "明天", "后天"].firstIndex(of: m[0])! }

        let symbols = Self.currencies.map(\.pattern).joined(separator: "|"), number = #"\d[\d,]*(?:\.\d{1,2})?"#
        let before = text
        if let m = take("(?:\(symbols))\\s?(\(number))|(\(number))\\s?(?:\(symbols))|(?<![\\w.])(\(number))(?![\\w.])") {
            amount = Money.parse([m[1], m[2], m[3]].first { !$0.isEmpty } ?? "")
            func names(_ s: String) -> String? { Self.currencies.first { s.range(of: $0.pattern, options: [.regularExpression, .caseInsensitive]) != nil }?.code }
            currency = names(m[0]) ?? names(before)
        }
        for c in Self.currencies where c.code != "CNY" { _ = take(c.pattern) }
        while take(#"next payment|renews? on|billed|下次(扣款|续费|付款|结算)(日期?)?|扣款|续费|[，,：:。|]"#) != nil {}
        text = text.replacingOccurrences(of: "\u{1}", with: brands[brand]?.title ?? "")
        name = String(text.split(whereSeparator: \.isWhitespace).joined(separator: " ").prefix(40))
    }
}
