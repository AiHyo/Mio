import Foundation

/// 从截图里认出来的一行字，和它的位置。坐标从左上角数起
public struct Scrap: Codable, Sendable {
    public var text: String, x: Double, y: Double, w: Double, h: Double
    public init(text: String, x: Double, y: Double, w: Double, h: Double) { self.text = text; self.x = x; self.y = y; self.w = w; self.h = h }
}

extension Scrap {
    /// 大图是一块一块认的，同一行字会认到不止一回。已经有了就返回空；没有就返回它能顶替的那几段，都是同一行里只认出一截的
    public func replaces(in list: [Scrap]) -> [Int]? {
        func shared(_ o: Scrap) -> Double { max(0, min(x + w, o.x + o.w) - max(x, o.x)) * max(0, min(y + h, o.y + o.h) - max(y, o.y)) }
        func size(_ s: Scrap) -> Double { Double(s.text.reduce(0) { $0 + ($1.isWhitespace ? 0 : 1) }) }
        let same = list.indices.filter { let o = list[$0]; return shared(o) > min(w * h, o.w * o.h) * 0.4 }
        guard same.isEmpty || size(self) > same.reduce(0) { $0 + size(list[$1]) } * 1.4 + 2 else { return nil }
        // 只压着一小半的，两边都留着，免得丢字
        return same.filter { let o = list[$0]; return shared(o) > o.w * o.h * 0.5 }
    }
}

/// 同一张图认两遍：一遍按中文日文，一遍按拉丁字母。各有认不准的字，合起来看，数字还能互相核对。
/// 对不上的地方放大了再看一眼，放在 close 里
public struct Scan: Codable, Sendable {
    public var width: Double, height: Double
    public var han: [Scrap], latin: [Scrap], close: [Scrap]
    public init(width: Double, height: Double, han: [Scrap], latin: [Scrap], close: [Scrap] = []) { self.width = width; self.height = height; self.han = han; self.latin = latin; self.close = close }

    /// 金额和日期里，两遍读法对不上、值得再看一眼的几处。要紧的在前
    public func doubts(today: Day) -> [CGRect] { Page(self, today: today, brands: Brands([])).doubts.map { CGRect(origin: CGPoint(x: $0.x, y: $0.y), size: CGSize(width: $0.w, height: $0.h)) } }
}

struct Box: Equatable {
    var x: Double, y: Double, w: Double, h: Double
    var right: Double { x + w }
    var bottom: Double { y + h }
    var mid: Double { y + h / 2 }

    func union(_ b: Box) -> Box { let l = min(x, b.x), t = min(y, b.y); return Box(x: l, y: t, w: max(right, b.right) - l, h: max(bottom, b.bottom) - t) }
    /// 上下重叠了多少，按矮的那个算
    func rowOverlap(_ b: Box) -> Double { max(0, min(bottom, b.bottom) - max(y, b.y)) / max(1, min(h, b.h)) }
    func columnOverlap(_ b: Box) -> Double { max(0, min(right, b.right) - max(x, b.x)) / max(1, min(w, b.w)) }
}

enum Fold {
    /// 全角变半角、繁体变简体、去掉重音、全部小写。页面上的字和规则里的字都这样整理过再比
    static func plain(_ s: String) -> String {
        var t = s.precomposedStringWithCompatibilityMapping
        if t.unicodeScalars.contains(where: { $0.value > 0x2E7F }) { t = t.applyingTransform(StringTransform("Hant-Hans"), reverse: false) ?? t }
        t = String(String.UnicodeScalarView(t.lowercased().decomposedStringWithCanonicalMapping.unicodeScalars.filter { !(0x300...0x36F).contains($0.value) })).precomposedStringWithCanonicalMapping
        for (a, b) in [("ı", "i"), ("ß", "ss"), ("ø", "o"), ("’", "'"), ("−", "-"), ("–", "-"), ("—", "-"), ("\u{A0}", " "), ("\u{202F}", " ")] { t = t.replacingOccurrences(of: a, with: b) }
        return t.split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }
}

extension Fold {
    /// 拉丁字母的字，系统偶尔认成长得一样的俄文字母：ККВОХ 其实是 KKBOX
    static func latin(_ s: String) -> String { s.unicodeScalars.contains { (0x400...0x4FF).contains($0.value) } ? String(s.map { twins[$0] ?? $0 }) : s }
    private static let twins = Dictionary(uniqueKeysWithValues: zip("АВЕКМНОРСТУХаеорсухкі", "ABEKMHOPCTYXaeopcyxki"))
}

extension Fold {
    /// 整理过的一行字里，补回认丢的字母：bled annuall、biled anualy 都是 billed annually。只补这一句，看不懂它会把折算的月价当真。
    /// 只认这两个词里本来就有的字母，和长得像 l 的 i、1、|；cloud-based analytics 这样的不能沾边。漏了空格紧跟着金额的，1 是金额的头一位，不能吃掉
    static func mend(_ s: String) -> String { s.contains("ed an") ? annual.replace(in: s, with: "billed annually") : s }
    private static let annual = Pattern(#"(?<![a-z])b[ilt1|]{1,4}ed an[nu]*a(?:[li|]|1(?![.,]?\d| \d{3}(?!\d)))(?:[liy|]|1(?![.,]?\d| \d{3}(?!\d)))*(?:a[rt])?(?![a-z])"#)
}

/// 一条写法。查找的都是整理过的文字
struct Pattern: Sendable {
    struct Match { let range: NSRange; let groups: [String] }
    private let regex: NSRegularExpression

    init(_ source: String) { regex = try! NSRegularExpression(pattern: source) }
    /// 拉丁字母的词前后不能再连着字母，中文日文的词不用管
    init(words latin: String, _ han: String = "") { self.init("(?<![a-z])(?:\(latin))(?![a-z])" + (han.isEmpty ? "" : "|(?:\(Fold.plain(han)))")) }

    func all(in s: String) -> [Match] {
        let n = s as NSString
        return regex.matches(in: s, range: NSRange(location: 0, length: n.length)).map { m in
            Match(range: m.range, groups: (0..<m.numberOfRanges).map { m.range(at: $0).location == NSNotFound ? "" : n.substring(with: m.range(at: $0)) })
        }
    }
    func first(in s: String) -> Match? { all(in: s).first }
    func replace(in s: String, with t: String) -> String { regex.stringByReplacingMatches(in: s, range: NSRange(location: 0, length: (s as NSString).length), withTemplate: t) }
    func hits(_ s: String) -> Bool { regex.firstMatch(in: s, range: NSRange(location: 0, length: (s as NSString).length)) != nil }
}
