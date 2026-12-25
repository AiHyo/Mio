import Foundation

/// 一张常用的卡。只记种类、末四位和分组。完整卡号写在哪一格都存不进来，只留末四位
public struct Card: Identifiable, Hashable, Sendable {
    public enum Kind: String, Codable, Sendable, CaseIterable { case credit, debit, virtual }

    public var id = UUID()
    /// 内置图标的键，如 visa；自己写的就是原文
    public var brand = "" { didSet { brand = Self.named(brand) } }
    public var kind: Kind?
    public var last4 = "" { didSet { last4 = Self.tail(last4) } }
    public var group = "" { didSet { group = Self.safe(group) } }

    public init(brand: String = "", kind: Kind? = nil, last4: String = "", group: String = "") { self.brand = Self.named(brand); self.kind = kind; self.last4 = Self.tail(last4); self.group = Self.safe(group) }

    /// PayPal 这样的没有卡号
    public var isComplete: Bool { last4.isEmpty ? !brand.trimmingCharacters(in: .whitespaces).isEmpty : last4.count == 4 }
    /// 指的是同一张卡。种类或分组写得不一样的，宁可算两张
    public func same(as c: Card) -> Bool { alike(c) && (kind == nil || c.kind == nil || kind == c.kind) && (group.isEmpty || c.group.isEmpty || group == c.group) }
    func alike(_ c: Card) -> Bool { last4 == c.last4 && brand.caseInsensitiveCompare(c.brand) == .orderedSame }
    /// 是哪家的网络。自己起的名字里看不出来，就是空的
    var network: String? { Self.find(Self.marks, in: brand)?.0 }

    /// 只留四位数字。多打一位的不理；把整个卡号粘进来的，只要最后四位
    public static func tail(_ text: String) -> String {
        let digits = Fold.plain(text).filter { $0.isASCII && $0.isNumber }
        return String(digits.count > 5 ? digits.suffix(4) : digits.prefix(4))
    }
    public static func safe(_ text: String) -> String {
        whole.all(in: text).reversed().reduce(text) { ($0 as NSString).replacingCharacters(in: $1.range, with: String($1.groups[0].filter(\.isNumber).suffix(4))) }
    }
    /// 整个卡号：连着写的，或者照卡面那样一组一组隔开的。网页上复制来的，隔开的常常不是普通空格
    private static let whole = Pattern(full), full = {
        let gap = #"[\s\p{Pd}\p{Cf}.·]{1,3}"#
        return #"(?<!\d)(?:\d{13,19}|\d{4}(?:_\d{4}){2}_\d{1,7}(?:_\d{3}(?![\d/]))?|\d{4}_\d{6}_\d{3,5}|\d{6}_\d{7,13})(?!\d)"#.replacingOccurrences(of: "_", with: gap)
    }()
    /// 自己写的“VISA”“万事达”，就是内置的那几种
    private static func named(_ text: String) -> String {
        let s = safe(text), t = s.trimmingCharacters(in: .whitespaces) as NSString
        return marks.first { $0.words.first(in: t as String)?.range == NSRange(location: 0, length: t.length) }?.key ?? s
    }

    /// 卡上的标志和它在图标表里的键
    static let marks: [(key: String, words: Pattern)] = [("visa", "visa"), ("mastercard", "master ?card|万事达卡?|萬事達卡?"), ("unionpay", "union ?pay|银联卡?|銀聯卡?"), ("amex", "american express|amex|(?:美国|美國)?(?:运通|運通)卡?"), ("jcb", "jcb"), ("discover", "discover")].map { ($0, Pattern("(?i)(?<![a-z])(?:\($1))(?![a-z])")) }
    static func find<K>(_ table: [(key: K, words: Pattern)], in s: String) -> (K, Pattern.Match)? { for (k, p) in table { if let m = p.first(in: s) { return (k, m) } }; return nil }
    /// 提到了哪一种。提到两种的说不准，算没有
    static func only<K>(_ table: [(key: K, words: Pattern)], in s: String) -> K? { let all = table.filter { $0.words.hits(s) }; return all.count == 1 ? all[0].key : nil }
    static let kinds: [(key: Kind, words: Pattern)] = [(.credit, "credit(?: card)?|信用卡?|貸記卡?|贷记卡?|クレジット(?:カード)?"), (.debit, "debit(?: card)?|借[记記]卡?|[储儲]蓄卡?|デビット(?:カード)?"), (.virtual, "virtual(?: card)?|prepaid(?: card)?|[虚虛][拟擬]卡?|[预預]付卡?|バーチャル(?:カード)?")].map { ($0, Pattern("(?i)(?<![a-z])(?:\($1))(?![a-z])")) }
    /// 第一组是“尾号”或星号，第二组是数字：整个卡号，或者单独的四位。有效期、手机号都不算
    private static let tails = Pattern({
        let mask = "[•·*＊#…]"
        let sign = #"(?:ending in|尾[号號]|末四[位码碼])[\s:：]*(?:_|[\sx.-])*|(?<!\d)\d{4}[ -]?(?:\d\d)?[ -]?(?:_|x){2}(?:_|[\sx.-])*|(?<!\d|_|x)(?:_|\.{2}|(?<![a-z])x{2})(?:_|[\sx.-])*"#.replacingOccurrences(of: "_", with: mask)
        return #"(?i)(?:("# + sign + #")|(?<!\d|(?<!\d)\d{1,2}/|"# + mask + #")(?<!(?:期限|有效期|到期|exp|expires|valid)[\s:：]{0,3}))("# + full + #"|\d{4})(?!\d|/\d{1,2}(?!\d)|\s*[年月])"#
    }())
    private static let phone = Pattern(#"(?<!\d)1\d\d[ -]?(?:\d{4}|[•·*＊xX]{4})[ -]?\d{4}(?!\d)"#)

    /// 以前随手写的一行字，如“招行 Visa 1234”。拆得准的才拆，拿不准的整句当种类，一个字都不丢
    init?(text: String) {
        let whole = text.trimmingCharacters(in: .whitespacesAndNewlines); var rest = whole
        guard !whole.isEmpty else { return nil }
        // 有好几串四位数的，像年份的不算；还剩两串，就分不清哪个是尾号
        let phones = Self.phone.all(in: whole)
        var tails = Self.tails.all(in: whole).filter { t in !phones.contains { NSIntersectionRange($0.range, t.range).length > 0 } }
        if tails.count > 1 { tails.removeAll { $0.groups[1].isEmpty && Self.year.hits(Fold.plain($0.groups[2])) } }
        guard tails.count < 2, Self.marks.count(where: { $0.words.hits(whole) }) < 2 else { self = Card(brand: whole); return }
        if let m = tails.first { last4 = Self.tail(String(m.groups[2].filter(\.isNumber).suffix(4))); take(m) }
        func take(_ m: Pattern.Match) { rest = (rest as NSString).replacingCharacters(in: m.range, with: " ") }
        if let (key, m) = Self.find(Self.marks, in: rest) { brand = key; take(m) }
        if let (k, m) = Self.find(Self.kinds, in: rest) { kind = k; take(m) }
        rest = rest.split(whereSeparator: \.isWhitespace).joined(separator: " ").trimmingCharacters(in: Self.loose)
        if brand.isEmpty { brand = rest } else { group = rest }
        if last4.isEmpty, brand.isEmpty || brand == rest && kind == nil { self = Card(brand: whole) }
        (brand, group) = (Self.named(brand), Self.safe(group))
    }
    private static let year = Pattern("^20[2-4][0-9]$"), loose = CharacterSet.whitespaces.union(.init(charactersIn: ",，、;；:：·•()（）[]【】#＊*-–—_/|.。…"))
}

extension Card: Codable {
    private enum Key: String, CodingKey { case id, brand, kind, last4, group }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        func text(_ k: Key) -> String { (try? c.decodeIfPresent(String.self, forKey: k)) ?? "" }
        self.init(brand: text(.brand), kind: Kind(rawValue: text(.kind)), last4: Self.tail(text(.last4)), group: text(.group))
        id = UUID(uuidString: text(.id)) ?? UUID()
    }
}
