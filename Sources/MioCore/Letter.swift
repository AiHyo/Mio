import Foundation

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
