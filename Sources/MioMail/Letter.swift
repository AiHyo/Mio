import Foundation
import MioCore

/// 一封邮件的摘要。只有发件人、标题和一行内容，没有正文。
public struct Letter: Identifiable, Hashable, Codable, Sendable {
    public var id: UInt32
    public var thread: UInt64
    public var from: String
    public var address: String
    public var subject: String
    public var snippet: String
    public var date: Date
    public var unread: Bool

    public init(id: UInt32, thread: UInt64, from: String, address: String, subject: String, snippet: String, date: Date, unread: Bool) {
        self.id = id; self.thread = thread; self.from = from; self.address = address; self.subject = subject; self.snippet = snippet; self.date = date; self.unread = unread
    }
}

extension Letter {
    /// 说的是不是付款的事。页脚里的不算；正文没取到就只看标题和摘要
    public func isAboutPaying(_ body: MailBody?) -> Bool {
        let text = ([subject] + (body?.blocks.lazy.filter { !$0.small }.map(\.text) ?? [snippet])).joined(separator: "\n").lowercased()
        return ["invoice", "payment", "receipt", "billing", "renewal", "renew ", "charged", "账单", "付款", "扣款", "扣费", "续费", "发票", "支付", "欠费", "帳單", "扣費", "續費", "發票", "欠費", "請求", "支払", "領収", "決済", "自動更新"].contains { text.contains($0) }
    }

    /// 是不是这个订阅的商家寄来的：同一个牌子，或者名字、网站对得上
    public func comes(from s: Subscription, _ brands: Brands) -> Bool {
        let sites = Set((address.split(separator: "@").last ?? "").split(separator: ".").dropLast().map { $0.replacingOccurrences(of: "-", with: "") })
        if let b = brands[s.icon] ?? brands.match(s.name) { return brands.match(from) == b || b.names.contains { sites.contains($0.filter { $0.isLetter || $0.isNumber }) } }
        func words(_ s: String) -> [String] { s.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init) }
        guard let first = words(s.name).first, first.count >= (first.allSatisfy(\.isASCII) ? 4 : 2) else { return false }
        return sites.contains(first) || words(from).contains { $0 == first || !first.allSatisfy(\.isASCII) && $0.contains(first) }
    }
}
