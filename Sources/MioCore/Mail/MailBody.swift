import Foundation

/// 一封信的正文，只有文字、粗体和链接。图片不显示也不去下载，否则发信人就知道你什么时候看过
public struct MailBody: Equatable, Sendable {
    public struct Run: Equatable, Sendable {
        public var text: String, bold = false, code = false, link: URL?
        public init(_ text: String, bold: Bool = false, code: Bool = false, link: URL? = nil) { self.text = text; self.bold = bold; self.code = code; self.link = link }
    }

    public struct Block: Equatable, Sendable {
        public enum Kind: Equatable, Sendable { case text, title, item(String), row, button, code }
        public var kind = Kind.text
        /// 除了表格的一行，都只有一格
        public var cells: [[Run]]
        /// 和上一段之间要空开。地址那样连着的几行不空
        public var apart = true
        public var indent = 0, quoted = false
        /// 比正文小的字，多半是页脚
        public var small = false
        var size = 16.0

        public var text: String { cells.map { $0.map(\.text).joined() }.joined(separator: "  ") }
        /// 这一段里的链接实际去哪些网站
        public var hosts: [String] { var seen: [String] = []; for case let h? in cells.joined().map({ $0.link?.host() }) where !seen.contains(h) { seen.append(h) }; return seen }
    }

    public var blocks: [Block] = [], files: [String] = []
    /// 太长，后面的没拿
    public var cut = false

    public init(_ blocks: [Block] = [], files: [String] = [], cut: Bool = false) { self.blocks = blocks; self.files = files; self.cut = cut }

    /// 最多显示这么多字
    static let most = 30_000

    public var text: String {
        blocks.enumerated().map { i, b in
            let mark = if case .item(let m) = b.kind { m + " " } else { "" }
            return (i == 0 ? "" : b.apart ? "\n\n" : "\n") + mark + b.text
        }.joined()
    }

    /// 拿一长排横线、等号当分隔的，去掉
    static func unruled(_ s: String) -> String { ["-----", "=====", "_____", "*****", "~~~~~", "─────", "━━━━━", "—————", "#####"].contains(where: s.contains) ? s.replacingOccurrences(of: #"([-=_*~─━—#])\1{4,}"#, with: "", options: .regularExpression) : s }

    var count: Int { blocks.reduce(0) { $0 + $1.text.count } }

    /// 有网页写的就用它，那才是发信人想让人看到的样子；里面几乎没有字的，才用纯文本那份
    public init(_ shape: Shape, _ body: (TextPart) -> [UInt8]?) {
        func read(_ parts: [TextPart]) -> MailBody {
            var all = MailBody()
            for p in parts {
                guard let bytes = body(p) else { continue }
                let s = MIME.text(MIME.decode(bytes, p.encoding), charset: p.charset), r = p.html ? Self.html(s) : Self.plain(s, flowed: p.flowed)
                all.blocks += r.blocks; all.cut = all.cut || r.cut || bytes.count >= Self.room(p)
            }
            return all
        }
        self = read(shape.html)
        if count < 40 { let other = read(shape.plain); if other.count > count { self = other } }
        files = shape.files
    }

    /// 一段正文最多取这么多字节，再长的去 Gmail 里看
    static func room(_ p: TextPart) -> Int { p.html ? 300_000 : 100_000 }

    public static func html(_ s: String) -> MailBody {
        var r = HTMLText.read(s, alts: false)
        // 整封都是图的，只能看图片自带的说明
        if r.count < 40 { let more = HTMLText.read(s, alts: true); if more.count > r.count { r = more } }
        return r
    }
}

// MARK: 链接

extension MailBody {
    /// 没写成链接的网址也能点；网址太长只留网站名；写着一个网站、实际去另一个的，把实际的写出来
    static func link(_ run: Run) -> [Run] {
        if let url = run.link {
            var r = run
            let shown = r.text.trimmingCharacters(in: .whitespaces)
            guard let said = host(shown) else { return [r] }
            r.text = r.text.replacingOccurrences(of: shown, with: short(shown))
            if let real = url.host(), base(real) != base(said) { r.text += " (\(real))" }
            return [r]
        }
        guard !run.code, run.text.contains("://") || run.text.contains("www."), let regex = try? NSRegularExpression(pattern: #"<?((?:https?://|www\.)[^\s<>"'，。；！？、）】》]+)>?"#, options: .caseInsensitive) else { return [run] }
        var out: [Run] = [], from = run.text.startIndex
        for m in regex.matches(in: run.text, range: NSRange(run.text.startIndex..., in: run.text)) {
            guard let whole = Range(m.range, in: run.text), let r = Range(m.range(at: 1), in: run.text) else { continue }
            var s = String(run.text[r]), tail = ""
            while let c = s.last, ".,;:!?)]*_".contains(c), c != ")" || s.count(where: { $0 == ")" }) > s.count(where: { $0 == "(" }) { tail = String(c) + tail; s.removeLast() }
            guard let url = web(s.lowercased().hasPrefix("www.") ? "https://" + s : s) else { continue }
            if from < whole.lowerBound { out.append(Run(String(run.text[from..<whole.lowerBound]), bold: run.bold)) }
            out.append(Run(short(s), bold: run.bold, link: url)); if !tail.isEmpty { out.append(Run(tail, bold: run.bold)) }
            from = whole.upperBound
        }
        if from < run.text.endIndex { out.append(Run(String(run.text[from...]), bold: run.bold)) }
        return out.isEmpty ? [run] : out
    }

    /// 只认网页链接，别的一律不能点
    static func web(_ s: String) -> URL? {
        let s = s.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let u = URL(string: s) ?? s.addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed).flatMap({ URL(string: $0) }), ["http", "https"].contains(u.scheme?.lowercased()), u.host()?.contains(".") == true else { return nil }
        return u
    }

    /// 这串字本身就是个网址时，它写的是哪个网站
    static func host(_ s: String) -> String? {
        guard s.utf8.count < 2000, s.range(of: #"^(https?://)?([a-z0-9-]+\.)+[a-z]{2,}([/?#:]\S*)?$"#, options: [.regularExpression, .caseInsensitive]) != nil else { return nil }
        return URL(string: s.contains("://") ? s : "https://" + s)?.host()?.lowercased()
    }

    static func short(_ s: String) -> String {
        let bare = s.replacingOccurrences(of: #"^(https?://)?(www\.)?"#, with: "", options: [.regularExpression, .caseInsensitive]), site = bare.prefix { !"/?#".contains($0) }, page = bare.prefix { !"?#".contains($0) }
        return bare.count <= 42 ? (bare.hasSuffix("/") ? String(bare.dropLast()) : bare) : page.count <= 42 && page.count > site.count + 1 ? page + "…" : site + "/…"
    }

    /// mail.example.co.uk → example.co.uk
    static func base(_ host: String) -> String {
        let p = host.lowercased().split(separator: "."), n = p.count > 2 && p.last!.count == 2 && ["co", "com", "net", "org", "gov", "edu", "ac"].contains(p[p.count - 2]) ? 3 : 2
        return p.suffix(n).joined(separator: ".")
    }
}

// MARK: 纯文本

extension MailBody {
    public static func plain(_ s: String, flowed: Bool = false) -> MailBody {
        var lines = s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: #"\[(image|cid):[^\]]*\]"#, with: "", options: .regularExpression).split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        let cut = lines.reduce(0) { $0 + $1.count } > most
        if cut { var room = most; lines = Array(lines.prefix { room -= $0.count; return room > 0 }) }
        // 很多软件把一段话按七十多格硬拆成几行，面板比那还窄，要先接回去
        let widest = lines.lazy.filter { !$0.contains("://") }.map(width).max() ?? 0, wrapped = (60...80).contains(widest)
        var out: [Block] = [], now: [String] = [], quoted = false, apart = true, before = "", mark = ""
        func flush() {
            defer { now = []; mark = "" }
            let text = now.joined().trimmingCharacters(in: .whitespacesAndNewlines)
            guard text.contains(where: { $0.isLetter || $0.isNumber || $0.isSymbol && !"=~+|<>^`".contains($0) }) else { apart = apart || !text.isEmpty; return }
            out.append(Block(kind: mark.isEmpty ? .text : .item(mark), cells: [link(Run(text))], apart: apart, indent: mark.isEmpty ? 0 : 1, quoted: quoted)); apart = false
        }
        for raw in lines {
            var line = raw, q = false
            while line.hasPrefix(">") { line.removeFirst(); q = true; if line.hasPrefix(" ") { line.removeFirst() } }
            let soft = flowed && line.hasSuffix(" ") && line != "-- "
            line = line == "-- " ? "" : unruled(line); while let c = line.last, c.isWhitespace { line.removeLast() }
            if line.isEmpty || q != quoted { flush(); apart = true; before = "" }
            quoted = q
            guard !line.isEmpty else { continue }
            let whole = line
            if let m = line.range(of: #"^\s*([-*•–·]|\d{1,2}[.)])\s+"#, options: .regularExpression) { flush(); mark = line[m].trimmingCharacters(in: .whitespaces); line = String(line[m.upperBound...]) }
            if !now.isEmpty {
                let glued = now.last == " "
                if !glued {
                    let first = line.first!, word = first.isASCII ? String(line.prefix { !$0.isWhitespace }) : String(first)
                    let joins = wrapped && width(before) + width(word) + (first.isASCII ? 1 : 0) > widest && (!first.isWhitespace || !mark.isEmpty)
                    now.append(joins ? (before.last!.isASCII || first.isASCII ? " " : "") : "\n")
                }
            }
            now.append(line); if soft { now.append(" ") }
            before = whole
        }
        flush()
        // 单独一行“- 安娜”是署名，不是列表
        func dot(_ i: Int) -> Bool { if out.indices.contains(i), case .item(let m) = out[i].kind { !m.first!.isNumber } else { false } }
        let dots = out.indices.map(dot), lone = out.indices.map { i in out[i].kind == .item("-") && !dot(i - 1) && !dot(i + 1) }
        for i in out.indices where dots[i] { if lone[i] { out[i].kind = .text; out[i].indent = 0; out[i].cells[0].insert(Run("- "), at: 0) } else { out[i].kind = .item("•") } }
        return MailBody(out, cut: cut)
    }

    /// 汉字占两格
    private static func width(_ s: String) -> Int { s.unicodeScalars.reduce(0) { $0 + ($1.value < 0x1100 ? 1 : 2) } }
}
