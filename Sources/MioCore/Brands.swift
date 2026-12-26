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
    /// 官网以外，它发邮件用的域名
    public let mail: [String]?
}

public struct Brands: Sendable {
    public let all: [Brand]
    public init(_ all: [Brand]) { self.all = all }

    /// 装进应用的那份由 scripts/build.sh 压过，开头不是方括号
    public init(contentsOf url: URL) {
        let d = (try? Data(contentsOf: url)) ?? Data()
        all = (try? JSONDecoder().decode([Brand].self, from: d.first == UInt8(ascii: "[") ? d : NSData(data: d).decompressed(using: .zlib) as Data)) ?? []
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

    /// 发件人的图标，只认邮箱地址的域名，名字谁都能乱写。几个服务共用一个域名时，才按名字分
    public func sender(_ name: String, _ address: String) -> Brand? {
        let id = name + "\n" + address
        if let known = memo.table.withLock({ $0[id] }) { return known }
        let host = address.split(separator: "@").last?.lowercased() ?? "", site = Self.base(host), label = String(site.prefix { $0 != "." })
        let those = Self.personal(host) ? [] : all.filter { b in b.mail?.contains(site) == true || b.manage.map { Self.base(String($0.split(separator: "/").dropFirst().first ?? "")) } == site }, named = find(in: name)?.brand
        let brand = those.first { $0 == named } ?? those.first { $0.names.contains(label) } ?? (those.count == 1 ? those[0] : nil)
        memo.table.withLock { if $0.count > 400 { $0 = [:] }; $0[id] = .some(brand) }
        return brand
    }
    /// 谁都能注册的邮箱，说明不了是哪家公司
    public static func personal(_ host: String) -> Bool {
        let labels = host.split(separator: ".")
        return mailboxes.contains(host) || labels.count < 4 && everywhere.contains(String(labels.first ?? "")) && labels.dropFirst().allSatisfy { $0.count < 4 }
    }
    private static let mailboxes = Set("gmail.com googlemail.com msn.com icloud.com me.com mac.com ymail.com rocketmail.com aol.com aim.com qq.com vip.qq.com foxmail.com 163.com vip.163.com 126.com vip.126.com yeah.net sina.com vip.sina.com sina.cn sohu.com 139.com 189.cn wo.cn 21cn.com tom.com aliyun.com proton.me protonmail.com pm.me tutanota.com tutamail.com tuta.com tuta.io hey.com fastmail.com fastmail.fm zoho.com zohomail.com duck.com mail.com web.de t-online.de freenet.de laposte.net orange.fr free.fr libero.it mail.ru bk.ru list.ru inbox.ru ya.ru naver.com hanmail.net daum.net docomo.ne.jp ezweb.ne.jp au.com softbank.ne.jp i.softbank.jp rediffmail.com comcast.net verizon.net att.net".split(separator: " ").map(String.init))
    /// 每个国家各有一个的：yahoo.co.jp、hotmail.fr
    private static let everywhere: Set = ["hotmail", "outlook", "live", "yahoo", "gmx", "yandex"]

    /// mail.example.co.uk → example.co.uk
    public static func base(_ host: String) -> String {
        let p = host.lowercased().split(separator: "."), n = p.count > 2 && p.last!.count == 2 && ["co", "com", "net", "org", "gov", "edu", "ac"].contains(p[p.count - 2]) ? 3 : 2
        return p.suffix(n).joined(separator: ".")
    }

    private final class Memo: Sendable { let table = Mutex<[String: Brand?]>([:]) }
    private let memo = Memo()

    private func joins(_ a: Character?, _ b: Character?) -> Bool {
        guard let a, let b else { return false }
        return a.isASCII && b.isASCII && (a.isLetter || a.isNumber) && (b.isLetter || b.isNumber)
    }
}
