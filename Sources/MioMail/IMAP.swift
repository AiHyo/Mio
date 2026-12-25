import Foundation
import MioCore

/// 服务器回复里的一个成分
public indirect enum Token: Equatable, Sendable {
    case atom(String), bytes([UInt8]), list([Token])

    public var string: String? { switch self { case .atom(let s): s.uppercased() == "NIL" ? nil : s; case .bytes(let b): String(decoding: b, as: UTF8.self); case .list: nil } }
    public var data: [UInt8]? { switch self { case .atom(let s): s.uppercased() == "NIL" ? nil : Array(s.utf8); case .bytes(let b): b; case .list: nil } }
    public var items: [Token]? { if case .list(let l) = self { l } else { nil } }
}

/// 服务器的一条完整回复
public enum Reply: Equatable, Sendable {
    /// 对某条命令的答复：OK、NO 或 BAD
    case done(tag: String, status: String, code: String, text: String)
    /// 主动告诉我们的事情，例如 “* 12 EXISTS”
    case note([Token])
    /// “+”，表示可以继续了
    case ready
}

/// 把陆续到达的字节切成一条条完整回复
public struct ReplyReader: Sendable {
    private var buffer: [UInt8] = []
    /// 一条回复最多这么长，超过说明不对劲
    public static let limit = 2_000_000

    public init() {}
    public mutating func feed(_ data: some Sequence<UInt8>) { buffer += data }

    /// 太长时抛错，由上层断开重连
    public mutating func next() throws -> Reply? {
        var from = 0
        while true {
            guard let end = lineEnd(from: from) else { if buffer.count > Self.limit { throw MailError.garbled }; return nil }
            // 行尾是 {123} 的，后面还跟着 123 个字节的内容
            if let n = literal(before: end) {
                from = end + 2 + n
                guard from <= Self.limit else { throw MailError.garbled }
                if buffer.count < from { return nil }
                continue
            }
            let line = Array(buffer[..<end]); buffer.removeFirst(end + 2)
            if buffer.isEmpty { buffer = [] }
            return Reply(line)
        }
    }

    private func lineEnd(from: Int) -> Int? {
        var i = from
        while i + 1 < buffer.count { if buffer[i] == 13, buffer[i + 1] == 10 { return i }; i += 1 }
        return nil
    }

    private func literal(before end: Int) -> Int? {
        guard end > 2, buffer[end - 1] == 125 else { return nil }
        var i = end - 2, digits: [UInt8] = []
        while i >= 0, (48...57).contains(buffer[i]), digits.count < 9 { digits.append(buffer[i]); i -= 1 }
        return i >= 0 && buffer[i] == 123 && !digits.isEmpty ? Int(String(decoding: digits.reversed(), as: UTF8.self)) : nil
    }
}

public enum MailError: Error, Equatable {
    case refused(Refusal)
    case closed, timeout, garbled
    /// 服务器对一条命令说不行
    case failed(code: String, text: String)
}

/// 登录为什么被拒绝
public enum Refusal: Equatable, Sendable {
    case wrongPassword, needsAppPassword, needsBrowser
    /// 其他原因，附带服务器的原话
    case other(String)

    /// 明确是账号或密码的问题才算拒绝。服务器忙、限流、连接太多，返回空，过一会儿再试
    public static func judge(code: String, text: String) -> Refusal? {
        let code = code.uppercased(), s = text.lowercased()
        func says(_ words: String...) -> Bool { words.contains(where: s.contains) }
        if ["UNAVAILABLE", "INUSE", "LIMIT", "OVERQUOTA", "THROTTLED", "SERVERBUG"].contains(where: code.hasPrefix) { return nil }
        if says("application-specific") { return .needsAppPassword }
        if code.hasPrefix("WEBALERT") || says("web browser", "web login") { return .needsBrowser }
        if code.hasPrefix("AUTHENTICATIONFAILED") || says("invalid credentials", "not accepted") { return .wrongPassword }
        if ["AUTHORIZATIONFAILED", "EXPIRED", "CONTACTADMIN", "PRIVACYREQUIRED"].contains(where: code.hasPrefix) || says("not enabled", "disabled") { return .other(text) }
        return nil
    }
}

extension Reply {
    init(_ line: [UInt8]) {
        var p = Parser(line)
        switch p.word() {
        case "+": self = .ready
        case "*":
            let list = p.all()
            // “* OK [UIDNEXT 5] …” 和 “* BYE …” 后面是人话，不拆
            self = .note(list)
        case let tag: let status = p.word().uppercased(); let (code, text) = p.rest(); self = .done(tag: tag, status: status, code: code, text: text)
        }
    }

    private struct Parser {
        let b: [UInt8]
        var i = 0
        init(_ b: [UInt8]) { self.b = b }

        mutating func skip() { while i < b.count, b[i] == 32 { i += 1 } }
        mutating func word() -> String { skip(); let s = i; while i < b.count, b[i] != 32 { i += 1 }; return String(decoding: b[s..<i], as: UTF8.self) }

        /// 剩下的是 [代码] 加说明文字
        mutating func rest() -> (String, String) {
            skip()
            let s = String(decoding: b[min(i, b.count)...], as: UTF8.self)
            guard s.hasPrefix("["), let end = s.firstIndex(of: "]") else { return ("", s) }
            return (String(s[s.index(after: s.startIndex)..<end]), s[s.index(after: end)...].trimmingCharacters(in: .whitespaces))
        }

        mutating func all() -> [Token] {
            var out: [Token] = []
            let start = i, first = word()
            if ["OK", "NO", "BAD", "BYE", "PREAUTH"].contains(first.uppercased()) { let (code, text) = rest(); return [.atom(first.uppercased()), .atom(code), .bytes(Array(text.utf8))] }
            i = start
            while let t = token(0) { out.append(t) }
            return out
        }

        mutating func token(_ depth: Int) -> Token? {
            skip()
            guard i < b.count, depth < 60 else { return nil }
            switch b[i] {
            case 41: return nil
            case 40:
                i += 1
                var items: [Token] = []
                while let t = token(depth + 1) { items.append(t) }
                skip(); if i < b.count, b[i] == 41 { i += 1 } else if depth + 1 >= 60 { i = b.count }
                return .list(items)
            case 34:
                i += 1
                var s: [UInt8] = []
                while i < b.count, b[i] != 34 { if b[i] == 92, i + 1 < b.count { i += 1 }; s.append(b[i]); i += 1 }
                i = min(i + 1, b.count)
                return .bytes(s)
            case 123:
                var j = i + 1, n = 0
                while j < b.count, (48...57).contains(b[j]), n < 100_000_000 { n = n * 10 + Int(b[j] - 48); j += 1 }
                if j + 2 < b.count + 1, j < b.count, b[j] == 125, j + 3 <= b.count, j + 3 + n <= b.count { i = j + 3 + n; return .bytes(Array(b[(j + 3)..<(j + 3 + n)])) }
                fallthrough
            default:
                let s = i
                // BODY[HEADER.FIELDS (FROM)] 方括号里可以有空格和括号
                while i < b.count, b[i] != 32, b[i] != 41, b[i] != 40 || i == s { if b[i] == 91 { while i < b.count, b[i] != 93 { i += 1 } }; if i < b.count { i += 1 } }
                return .atom(String(decoding: b[s..<i], as: UTF8.self))
            }
        }
    }
}

extension Reply {
    /// “* 12 FETCH (UID 5 FLAGS (\Seen) …)” 里的各项。键一律大写。
    public var fetched: [String: Token]? {
        guard case .note(let t) = self, t.count >= 3, t[1].string?.uppercased() == "FETCH", let items = t[2].items else { return nil }
        var out: [String: Token] = [:], i = 0
        while i + 1 < items.count { if let k = items[i].string { out[k.uppercased()] = items[i + 1] }; i += 2 }
        return out
    }

    /// “* SEARCH 3 5 8”
    public var found: [UInt32]? {
        guard case .note(let t) = self, t.first?.string?.uppercased() == "SEARCH" else { return nil }
        return t.dropFirst().compactMap { $0.string.flatMap(UInt32.init) }
    }

    /// “* 12 EXISTS” 的 EXISTS；“* BYE …” 的 BYE
    public var event: String? {
        guard case .note(let t) = self else { return nil }
        if t.count >= 2, t[0].string.flatMap(UInt32.init) != nil { return t[1].string?.uppercased() }
        return t.first?.string?.uppercased()
    }

    /// “* OK [UIDNEXT 4392]” 里某个代码的数值
    public func code(_ name: String) -> UInt32? {
        guard case .note(let t) = self, t.count >= 2, t[0].string == "OK", let c = t[1].string, c.uppercased().hasPrefix(name + " ") else { return nil }
        return UInt32(c.dropFirst(name.count + 1))
    }
}

/// 邮件里的一段正文，在哪、怎么编码的
public struct TextPart: Hashable, Sendable {
    public var number: String, html: Bool, charset: String?, encoding: String, flowed = false
}

/// 信里带着的一张图是第几块、多大。attached 是当附件寄的，正文里也可能用到
public struct PicturePart: Equatable, Sendable {
    public var number: String, id: String, encoding: String, size: Int, name = "", attached = false
    /// 比这还大的不取
    public static let most = 16_000_000
}

/// 一封信由哪几块组成，从 BODYSTRUCTURE 里看出来
public struct Shape: Equatable, Sendable {
    /// 一段正文。html 和 plain 是同一段话的两种写法，看一种就够：有网页的那种（里面也可能夹着纯文本），和尽量用纯文本的那种
    /// picture 是直接夹在信里的一张图，手机上发照片就是这样
    public struct Piece: Equatable, Sendable { public var html: [TextPart] = [], plain: [TextPart] = [], picture: PicturePart? }
    /// 从前到后的几段，多半只有一段
    public var pieces: [Piece] = [], files: [String] = [], pictures: [PicturePart] = []

    public init(_ t: Token) { walk(t, "", 0) }
    private init() {}

    private mutating func walk(_ t: Token, _ number: String, _ depth: Int) {
        guard let items = t.items, let first = items.first, depth < 20 else { return }
        if first.items != nil {
            let children = items.prefix { $0.items != nil }, choice = items.dropFirst(children.count).first?.string?.uppercased() == "ALTERNATIVE"
            var piece = Piece(), inner: [TextPart] = [], loose: [Piece] = []
            for (i, child) in children.enumerated() {
                let n = number.isEmpty ? "\(i + 1)" : "\(number).\(i + 1)"
                guard choice else { walk(child, n, depth + 1); continue }
                // 几种写法里，越靠后的越完整
                var one = Shape(); one.walk(child, n, depth + 1); files += one.files; pictures += one.pictures; loose += one.pieces.filter { $0.picture != nil }
                let parts = one.pieces.flatMap { $0.html.isEmpty ? $0.plain : $0.html }
                if parts.contains(where: \.html) { piece.html = parts; inner = one.pieces.contains { !$0.html.isEmpty && !$0.plain.isEmpty } ? one.pieces.flatMap { $0.plain.isEmpty ? $0.html : $0.plain } : [] } else if !parts.isEmpty { piece.plain = parts }
            }
            // 这一层没有纯文本的，网页那种里面可能还包着一份
            if piece.plain.isEmpty { piece.plain = inner }
            if piece != Piece() { pieces.append(piece) }
            pieces += loose
            return
        }
        guard items.count >= 6, let type = first.string?.uppercased(), let kind = items[1].string?.uppercased() else { return }
        let how = items.dropFirst(7).lazy.compactMap(\.items).first { ["ATTACHMENT", "INLINE"].contains($0.first?.string?.uppercased()) }, attached = how?.first?.string?.uppercased() == "ATTACHMENT"
        if type == "TEXT", kind == "PLAIN" || kind == "HTML", !attached {
            let part = TextPart(number: number.isEmpty ? "1" : number, html: kind == "HTML", charset: Self.param("CHARSET", items[2]), encoding: items[5].string ?? "7bit", flowed: Self.param("FORMAT", items[2])?.lowercased() == "flowed")
            pieces.append(part.html ? Piece(html: [part]) : Piece(plain: [part]))
            return
        }
        // 直接夹在里面转发的信。它只有一段时，那一段也要编号
        if type == "MESSAGE", kind == "RFC822", !attached, items.count > 8, let inner = items[8].items {
            let n = number.isEmpty ? "1" : number
            walk(items[8], inner.first?.items == nil ? n + ".1" : n, depth + 1)
            return
        }
        let name = how?.dropFirst().first.flatMap { Self.param("FILENAME", $0) } ?? Self.param("NAME", items[2]) ?? ""
        if type == "IMAGE", ["PNG", "JPEG", "JPG", "PJPEG", "GIF", "WEBP", "HEIC"].contains(kind) {
            let p = PicturePart(number: number.isEmpty ? "1" : number, id: items[3].string?.trimmingCharacters(in: CharacterSet(charactersIn: "<> ")) ?? "", encoding: items[5].string ?? "base64", size: items.count > 6 ? max(0, items[6].string.flatMap(Int.init) ?? 0) : 0, name: name, attached: attached)
            pictures.append(p); if !attached { pieces.append(Piece(picture: p)); return }
        }
        // 电子签名不算附件
        if !name.isEmpty, !kind.contains("SIGNATURE") { files.append(name) }
    }

    /// 名字里有中文的，会写成 NAME*，或者切成几段 NAME*0、NAME*1
    private static func param(_ key: String, _ t: Token) -> String? {
        guard let p = t.items else { return nil }
        var pieces: [(n: Int, coded: Bool, text: String)] = [], i = 0
        while i + 1 < p.count {
            if let k = p[i].string?.uppercased(), let v = p[i + 1].string {
                if k == key { return MIME.header(v) }
                if k.hasPrefix(key + "*") { let tail = k.dropFirst(key.count + 1); pieces.append((Int(tail.prefix(while: \.isNumber)) ?? 0, tail.isEmpty || tail.hasSuffix("*"), v)) }
            }
            i += 2
        }
        // 先后看编号，不看写的顺序。第一段开头写着用的是哪种编码
        pieces.sort { $0.n < $1.n }
        guard let first = pieces.first else { return nil }
        let cut = first.text.split(separator: "'", maxSplits: 2, omittingEmptySubsequences: false)
        guard first.coded, cut.count == 3 else { return pieces.map(\.text).joined() }
        pieces[0].text = String(cut[2])
        return MIME.text(pieces.flatMap { $0.coded ? MIME.percent(Array($0.text.utf8)) : Array($0.text.utf8) }, charset: String(cut[0]))
    }
}

extension Letter {
    /// 从一条 FETCH 回复拼出一封信，摘要另外取
    init?(_ f: [String: Token], uid: UInt32) {
        let head = f.first { $0.key.hasPrefix("BODY[HEADER") }?.value.data ?? []
        let from = MIME.sender(MIME.text(MIME.field("From", in: head) ?? [], charset: nil))
        self.init(id: uid, thread: f["X-GM-THRID"]?.string.flatMap(UInt64.init) ?? 0, from: from.name, address: from.address, subject: MIME.header(MIME.field("Subject", in: head) ?? []), snippet: "",
                  date: f["INTERNALDATE"]?.string.flatMap(Self.date) ?? Date(), unread: !(f["FLAGS"]?.items ?? []).contains { $0.string?.lowercased() == "\\seen" })
    }

    /// “17-Jul-2026 02:44:25 -0700”
    static func date(_ s: String) -> Date? {
        let p = s.trimmingCharacters(in: .whitespaces).split(separator: " "), d = p.first?.split(separator: "-") ?? [], t = p.dropFirst().first?.split(separator: ":").compactMap { Int($0) } ?? []
        guard p.count >= 2, d.count == 3, t.count == 3, let day = Int(d[0]), let year = Int(d[2]), (1...31).contains(day), (1970...2999).contains(year), (0...23).contains(t[0]), (0...59).contains(t[1]), (0...60).contains(t[2]), let month = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].firstIndex(of: d[1].lowercased()) else { return nil }
        var shift = 0
        if p.count > 2, let z = Int(p[2].dropFirst()), (0...1500).contains(z) { shift = (z / 100 * 3600 + z % 100 * 60) * (p[2].first == "-" ? -1 : 1) }
        return Date(timeIntervalSince1970: Double(Day(year, month + 1, day).number * 86_400 + t[0] * 3600 + t[1] * 60 + t[2] - shift))
    }

    /// 在浏览器里打开这封信
    public func url(account: String) -> URL? { Self.page(account, thread == 0 ? "inbox" : "all/" + String(thread, radix: 16)) }
    public static func inbox(account: String) -> URL? { page(account, "inbox") }

    private static func page(_ account: String, _ place: String) -> URL? {
        var c = URLComponents(string: "https://mail.google.com/mail/")!
        // 加号要转义，否则会被当成空格
        c.percentEncodedQuery = "authuser=" + (account.addingPercentEncoding(withAllowedCharacters: .alphanumerics.union(CharacterSet(charactersIn: "@.-_"))) ?? "")
        c.fragment = place
        return c.url
    }
}
