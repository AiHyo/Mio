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
    /// 写的是“每月 31 号”、这个月却没有 31 号时，记住原来说的几号
    public var monthDay: Int?

    public init() {}

    /// words 是英文单词，只有紧挨着数字才算，免得 “Dollar Shave Club” 丢了名字
    private static let currencies: [(code: String, pattern: String, words: String)] = [
        ("TRY", #"₺|里拉|リラ|\bTRY\b|\bTL\b"#, #"lira\b"#), ("EUR", #"€|欧元|歐元|ユーロ|\bEUR\b"#, #"euros?\b"#), ("GBP", #"£|英镑|英鎊|ポンド|\bGBP\b"#, #"pounds?\b"#),
        ("JPY", #"日元|日圆|日圓|日币|日幣|円|\bJPY\b"#, #"yen\b"#), ("HKD", #"HK\$|港币|港幣|港元|\bHKD\b"#, ""), ("CAD", #"CA\$|加元|加币|加幣|\bCAD\b"#, ""),
        ("TWD", #"NT\$|新?[台臺][币幣]|\bTWD\b"#, ""), ("AUD", #"(?<![A-Z])A\$|澳元|澳币|澳幣|\bAUD\b"#, ""),
        ("CNY", #"[¥￥]|人民币|人民幣|块|塊|(?<![美日港加澳欧歐])元|\bCNY\b|\bRMB\b"#, #"yuan\b"#), ("USD", #"\$|美元|美金|刀|ドル|\bUSD\b"#, #"dollars?\b|bucks?\b"#),
    ]
    private static let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
    private static let monthName = #"(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\b\.?"#
    /// 日期前面的 “renews on” 这类话，和日期一起取走
    private static let lead = #"(?:\b(?:next|renews?|due|charged|starts?|starting|from|on|the)\s)*"#

    public init?(_ raw: String, today: Day, brands: Brands) {
        // 全角和别的文字里的数字都换成普通数字
        let plain = String(String.UnicodeScalarView(raw.unicodeScalars.map { $0.properties.numericType == .decimal ? Unicode.Scalar(48 + UInt8($0.properties.numericValue ?? 0)) : $0 }))
        var text = " " + plain.split(whereSeparator: \.isWhitespace).joined(separator: " ") + " "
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

        if let m = take(#"(?:每|毎|\bevery\s)\s?(\d{1,2})\s?(个?月|個月|[かヶカケ]月|months?|周|週間?|weeks?|年|years?)"#) ?? take(#"(\d{1,2})\s?([かヶカケ]月|週間|年)(?:ごと|毎)"#), let n = Int(m[1]), n > 0 {
            let unit = m[2].lowercased()
            cycle = Cycle(n, unit.contains("月") || unit.hasPrefix("m") ? .month : unit.contains("年") || unit.hasPrefix("y") ? .year : .week); saysCycle = true
        }
        else if take(#"[每毎]?半年(?:ごと|[付払]い?)?|semi-?annual(?:ly)?"#) != nil { cycle = .halfYearly; saysCycle = true }
        else if take(#"每季度?|季付|季度|四半期(?:ごと)?|quarterly|\bevery quarter\b|3 ay\b"#) != nil { cycle = .quarterly; saysCycle = true }
        else if take(#"[每毎][周週]|每星期|[周週]付|weekly|\b(?:every|per|a) week\b"#) != nil { cycle = .weekly; saysCycle = true }
        else if take(#"[每毎]年|年付|年払い|年額|[\/／]\s?年|yearly|annual(?:ly)?|[\/／]\s?(?:yr|year)\b|\b(?:every|per|a) year\b"#) != nil { cycle = .yearly; saysCycle = true }
        else if take(#"每[个個]?月|毎月|月付|月払い|月額|[\/／]\s?月|monthly|[\/／]\s?(?:mo|month)\b|\b(?:every|per|a) month\b"#) != nil { saysCycle = true }

        func month(_ name: String) -> Int { Self.months.firstIndex(of: String(name.prefix(3)).lowercased())! + 1 }
        func written(_ mo: Int, _ d: String, _ y: String) -> Day? { let d = Int(d) ?? 0; return !(1...31).contains(d) ? nil : Int(y).map { .clamped($0, mo, d) } ?? future(mo, d) }
        /// 这个月的几号，已经过了就算下个月
        func monthday(_ d: Int) -> Day? {
            guard (1...31).contains(d) else { return nil }
            let p = today.parts, this = Day.clamped(p.year, p.month, d), found = this < today ? .clamped(p.year, p.month + 1, d) : this
            if found.parts.day != d { monthDay = d }
            return found
        }
        if let m = take(#"(20\d\d)\s?[-\/.年]\s?(\d{1,2})\s?[-\/.月]\s?(\d{1,2})\s?日?"#) {
            if let y = Int(m[1]), let mo = Int(m[2]), let d = Int(m[3]), (1...12).contains(mo), (1...31).contains(d), y <= 2040 { day = .clamped(y, mo, d) }
        } else if let m = take(#"(\d{1,2})\s?月\s?(\d{1,2})\s?[日号號]?"#) { day = future(Int(m[1])!, Int(m[2])!) }
        else if let m = take(#"(\d{1,3})\s?(?:天[后後]|日[后後])"#) ?? take(#"\bin (\d{1,3}) days?\b"#) { day = today + Int(m[1])! }
        else if take(#"[后後]天|明後日|あさって"#) != nil { day = today + 2 }
        else if take("明[天日]|" + Self.lead + #"\btomorrow\b"#) != nil { day = today + 1 }
        else if take("今[天日]|" + Self.lead + #"\btoday\b"#) != nil { day = today }
        else if let m = take(Self.lead + #"\b"# + Self.monthName + #"\s(\d{1,2})(?:st|nd|rd|th)?(?!\d)(?:,?\s(20\d\d))?"#) { day = written(month(m[1]), m[2], m[3]) }
        else if let m = take(Self.lead + #"\b(\d{1,2})(?:st|nd|rd|th)?\s(?:of\s)?"# + Self.monthName + #"(?:,?\s(20\d\d))?"#) { day = written(month(m[2]), m[1], m[3]) }
        else if let m = take(#"(?<!\d)(\d{1,2})\s?[日号號](?!元)"#) ?? take(Self.lead + #"\b(\d{1,2})(?:st|nd|rd|th)\b"#) { day = monthday(Int(m[1])!) }
        else if let m = take(#"(?<![\d.\/])(\d{1,2})\/(\d{1,2})(?![\d.\/])"#), let a = Int(m[1]), let b = Int(m[2]) {
            // 1/8 分不清是 1 月 8 日还是 8 月 1 日，留空
            if min(a, b) >= 1, min(a, b) <= 12, max(a, b) <= 31, max(a, b) > 12 || a == b { day = future(min(a, b), max(a, b)) }
        }

        let symbols = Self.currencies.map(\.pattern).joined(separator: "|"), number = #"\d[\d,]*(?:\.\d{1,2})?"#
        let words = Self.currencies.map(\.words).filter { !$0.isEmpty }.joined(separator: "|"), before = text
        if let m = take("(?:\(symbols))\\s?(\(number))|(\(number))\\s?(?:\(symbols)|\(words))|(?<![\\w.])(\(number))(?![\\w.])") {
            amount = Money.parse([m[1], m[2], m[3]].first { !$0.isEmpty } ?? "")
            func has(_ s: String, _ pattern: String) -> Bool { !pattern.isEmpty && s.range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil }
            currency = (Self.currencies.first { has(m[0], $0.pattern) || has(m[0], $0.words) } ?? Self.currencies.first { has(before, $0.pattern) })?.code
        }
        for c in Self.currencies where c.code != "CNY" { _ = take(c.pattern) }
        while take(#"next (?:payment|charge)|renews? on|billed|下次(?:扣款|续费|續費|付款|结算|結算)(?:日期?)?|扣款|续费|續費|次回の?(?:お?支払い?|請求|更新)日?|[，,、：:。|]"#) != nil {}
        text = text.replacingOccurrences(of: "\u{1}", with: brands[brand]?.title ?? "")
        name = String(text.split(whereSeparator: \.isWhitespace).joined(separator: " ").prefix(40))
    }
}
