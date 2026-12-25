import Foundation
import Synchronization

/// 常见服务：名字、颜色、图标、官网的订阅管理页。随应用打包，不联网下载。
public struct Brand: Codable, Hashable, Sendable {
    public let key: String
    public let title: String
    public let color: String
    /// 识别名字用的小写别名
    public let names: [String]
    /// 24×24 的 SVG 路径；没有的显示首字母
    public let path: String?
    public let manage: String?
}

public struct Brands: Sendable {
    public let all: [Brand]
    public init(_ all: [Brand]) { self.all = all }

    public init(contentsOf url: URL) {
        all = (try? JSONDecoder().decode([Brand].self, from: Data(contentsOf: url))) ?? []
    }

    public subscript(key: String?) -> Brand? { key.flatMap { k in all.first { $0.key == k } } }

    /// 名字里提到了哪个服务，写得最长的优先：“YouTube Music” 不会认成 YouTube。
    /// 前后不能紧挨着别的字母，避免 “notion” 命中 “promotion”。
    public func find(in text: String) -> (brand: Brand, range: Range<String.Index>)? {
        var best: (brand: Brand, range: Range<String.Index>)?, longest = 0
        for brand in all {
            for name in brand.names where name.count > longest {
                var from = text.startIndex
                while let r = text.range(of: name, options: .caseInsensitive, range: from..<text.endIndex) {
                    let before = r.lowerBound == text.startIndex ? nil : text[text.index(before: r.lowerBound)]
                    let after = r.upperBound == text.endIndex ? nil : text[r.upperBound]
                    if !joins(before, name.first), !joins(after, name.last) { best = (brand, r); longest = name.count; break }
                    from = r.upperBound
                }
            }
        }
        return best
    }

    /// 同一个名字会反复问到，例如邮件列表里每一行的发件人，记住答案
    public func match(_ name: String) -> Brand? {
        if let known = memo.table.withLock({ $0[name] }) { return known }
        let brand = find(in: name)?.brand
        memo.table.withLock { if $0.count > 400 { $0 = [:] }; $0[name] = .some(brand) }
        return brand
    }

    /// 发件人的图标。名字谁都能乱写，要网址对得上才算；网址是哪家的，名字没提到也算
    public func sender(_ name: String, _ address: String) -> Brand? {
        let id = name + "\n" + address
        if let known = memo.table.withLock({ $0[id] }) { return known }
        let site = Self.bare(Self.base(String(address.split(separator: "@").last ?? "")).prefix { $0 != "." }), named = find(in: name)?.brand
        func owns(_ b: Brand) -> Bool { b.names.contains { Self.bare($0) == site } }
        // 这几家的邮箱谁都能注册，网址说明不了是谁
        let brand = named.flatMap { b in owns(b) || b.manage.flatMap { URL(string: $0)?.host() }.map { Self.bare(Self.base($0).prefix { $0 != "." }) } == site ? b : nil } ?? (["icloud", "proton"].contains(site) ? nil : all.first(where: owns))
        memo.table.withLock { if $0.count > 400 { $0 = [:] }; $0[id] = .some(brand) }
        return brand
    }
    /// mail.example.co.uk → example.co.uk
    public static func base(_ host: String) -> String {
        let p = host.lowercased().split(separator: "."), n = p.count > 2 && p.last!.count == 2 && ["co", "com", "net", "org", "gov", "edu", "ac"].contains(p[p.count - 2]) ? 3 : 2
        return p.suffix(n).joined(separator: ".")
    }
    private static func bare(_ s: some StringProtocol) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }

    private final class Memo: Sendable { let table = Mutex<[String: Brand?]>([:]) }
    private let memo = Memo()

    private func joins(_ a: Character?, _ b: Character?) -> Bool {
        guard let a, let b else { return false }
        return a.isASCII && b.isASCII && (a.isLetter || a.isNumber) && (b.isLetter || b.isNumber)
    }
}
