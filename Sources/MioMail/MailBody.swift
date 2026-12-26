import Foundation
import MioCore

/// 一封信的正文：文字、粗体、链接和图。图在这里只记下在哪、多大，点开信才去取
public struct MailBody: Equatable, Sendable {
    public struct Run: Equatable, Sendable {
        public var text: String, bold = false, code = false, link: URL?
        public init(_ text: String, bold: Bool = false, code: Bool = false, link: URL? = nil) { self.text = text; self.bold = bold; self.code = code; self.link = link }
    }

    public struct Block: Equatable, Sendable {
        public enum Kind: Equatable, Sendable { case text, title, item(String), row, button, code, image }
        public var kind = Kind.text
        /// 表格的一行有几格，挨着的几个按钮各占一格，图没有，其余都是一格
        public var cells: [[Run]]
        /// 几张图。写在文字上的只有一张，是放在前面的小图标
        public var pictures: [Picture] = []
        /// 几张图怎么排：放不下就换行；同一行的几格，隔着空；同一行的几格，原本就是一张图切开的，要接上
        public enum Rank: Equatable, Sendable { case flow, spread, joined }
        public var rank = Rank.flow
        /// 和上一段之间要空开。地址那样连着的几行不空
        public var apart = true
        public var indent = 0, quoted = false
        /// 比正文小的字，多半是页脚
        public var small = false
        /// 原本和上面隔着多高。切成几条的大图之间是零，要严丝合缝接上
        public var air = 0.0
        var size = 16.0

        public var text: String { kind == .image ? pictures.map(\.alt).filter { !$0.isEmpty }.joined(separator: "  ") : cells.map { $0.map(\.text).joined() }.joined(separator: "  ") }
        /// 图的说明只是发件人的名字，或者写明了是商标
        public func names(_ sender: String) -> Bool {
            func words(_ s: String) -> Set<String> { Set(s.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)) }
            let say = words(text); return text.lowercased() == sender.lowercased() || say.contains("logo") && say.subtracting(["logo"]).isSubset(of: words(sender))
        }
        /// 这一段里的链接实际去哪些网站
        public var hosts: [String] { var seen: [String] = []; for case let h? in cells.joined().map({ $0.link?.host() }) + pictures.map({ $0.link?.host() }) where !seen.contains(h) { seen.append(h) }; return seen }
    }

    public var blocks: [Block] = [], files: [String] = []
    /// 太长，后面的没拿
    public var cut = false
    /// 拦下的、用来知道你看没看的小图，各是哪个网站的
    public var trackers: [String] = []
    /// 网页里提到过的、信里自己带着的图，藏起来不显示的也算
    var named: Set<String> = []

    public init(_ blocks: [Block] = [], files: [String] = [], cut: Bool = false) { self.blocks = blocks; self.files = files; self.cut = cut }

    /// 最多显示这么多字、这么多段、这么多张图
    public static let most = 30_000
    static let mostBlocks = 800, mostPictures = 80

    public var text: String {
        blocks.lazy.filter { !$0.text.isEmpty }.enumerated().map { i, b in
            let mark = if case .item(let m) = b.kind { m + " " } else { "" }
            return (i == 0 ? "" : b.apart ? "\n\n" : "\n") + mark + b.text
        }.joined()
    }

    public var pictures: [Picture] { blocks.flatMap(\.pictures) }
    /// 要紧的图。跟着字走的小图标不算，除非整封信只有它们
    public var telling: [Picture] { let all = pictures, big = all.filter { !$0.small }; return big.isEmpty && !blocks.contains { !$0.text.isEmpty } ? all : big }
    /// 要说的话主要在图里：除了页脚和按钮，没写什么字
    public var pictorial: Bool { !telling.isEmpty && !blocks.contains { !$0.small && $0.kind != .image && $0.kind != .button } }

    /// 拿一长排横线、等号当分隔的，去掉。夹在网址和单词中间的不动
    static func unruled(_ s: String) -> String {
        let marks = "-=_*~─━—#"
        guard marks.contains(where: { s.contains(String(repeating: $0, count: 5)) }) else { return s }
        return s.split(omittingEmptySubsequences: false, whereSeparator: \.isWhitespace).map { word -> Substring in
            var w = word
            if w.contains("://") || w.hasPrefix("www.") { return w }
            for c in marks {
                let head = w.prefix { $0 == c }.count; if head > 4 { w = w.dropFirst(head) }
                let tail = w.reversed().prefix { $0 == c }.count; if tail > 4 { w = w.dropLast(tail) }
            }
            return w
        }.joined(separator: " ")
    }

    /// 从中间断开时，最后可能是半个单词、半截网址，不要了
    static func whole(_ s: String) -> String { s.suffix(300).lastIndex(where: \.isWhitespace).map { String(s[..<$0]) } ?? s }

    var count: Int { blocks.reduce(0) { $0 + ($1.kind == .image ? 0 : $1.text.unicodeScalars.count) } }

    /// 同一段话有网页写的就用它，那才是发信人想让人看到的样子；里面几乎没有字的，才用纯文本那份
    public init(_ shape: Shape, _ body: (TextPart) -> [UInt8]?) {
        var room = Self.most
        let mine = Set(shape.pictures.filter { $0.size <= PicturePart.most }.map(\.id))
        func real(_ p: Picture) -> Bool { if p.small { false } else if case .cid(let id) = p.source { mine.contains(id) } else { true } }
        func read(_ parts: [TextPart]) -> MailBody {
            var all = MailBody()
            for p in parts {
                guard let bytes = body(p) else { continue }
                let s = MIME.text(MIME.decode(bytes, p.encoding), charset: p.charset), left = room - all.count, r = p.html ? Self.html(s, left) : Self.plain(s, flowed: p.flowed, left)
                all.blocks += r.blocks; all.named.formUnion(r.named); all.trackers += r.trackers; all.cut = all.cut || r.cut || bytes.count >= Self.room(p)
            }
            return all
        }
        for piece in shape.pieces {
            if let p = piece.picture { blocks.append(Block(kind: .image, cells: [], pictures: [Picture(.part(p))], air: 12)); continue }
            var r = read(piece.html); named.formUnion(r.named); trackers += r.trackers
            if r.count < 40, !r.pictures.contains(where: real) { let other = read(piece.plain); if other.count > r.count { r = other } else { r.cut = r.cut || other.cut } }
            blocks += r.blocks; cut = cut || r.cut; room -= r.count
        }
        files = shape.files
        place(shape.pictures)
        if blocks.count > Self.mostBlocks { blocks.removeLast(blocks.count - Self.mostBlocks); cut = true }
    }

    /// 网页里写着“用信里带的哪一张”，对上号。没提到过的，留在它自己的位置；当附件寄又用在正文里的，不再算附件。最后排好号，太多的不要
    private mutating func place(_ parts: [PicturePart]) {
        var used: Set<String> = []
        for i in blocks.indices {
            blocks[i].pictures = blocks[i].pictures.compactMap { p in
                switch p.source {
                case .web: return p
                case .part(let mine): return named.contains(mine.id) ? nil : p
                case .cid(let id): guard let part = parts.first(where: { $0.id == id }) else { return nil }; used.insert(part.number); var p = p; p.source = .part(part); return p
                }
            }
        }
        named = []
        for p in parts where p.attached && used.contains(p.number) { if let i = files.firstIndex(of: p.name) { files.remove(at: i) } }
        var n = 0
        for i in blocks.indices {
            let more = n + blocks[i].pictures.count - Self.mostPictures; if more > 0 { blocks[i].pictures.removeLast(more); cut = true }
            for k in blocks[i].pictures.indices { blocks[i].pictures[k].id = n; n += 1 }
        }
        blocks.removeAll { $0.kind == .image && $0.pictures.isEmpty }
    }

    /// 一段正文最多取这么多字节，再长的去 Gmail 里看
    static func room(_ p: TextPart) -> Int { p.html ? 300_000 : 100_000 }

    /// 只要前面这么多字
    public static func html(_ s: String, _ most: Int = most) -> MailBody { HTMLText.read(s, most) }
}

extension MailBody {
    /// 信里的一张图
    public struct Picture: Equatable, Sendable {
        /// 在网上的；信里自己带着的，先只有名字，对上号才知道是哪一块
        public enum Source: Equatable, Sendable { case web(URL), cid(String), part(PicturePart) }
        public var source: Source, alt = "", link: URL?
        /// 在这封信里排第几
        public var id = 0
        /// 信里写的宽高和上限，没写就是空。free 是高度不照写的，按图本来的比例
        public var width: Double?, height: Double?, most: Double?, tallest: Double?, free = false
        /// 图后面原本垫着什么颜色。透明的图少了它可能看不见
        public var backdrop: UInt32?

        public init(_ source: Source, alt: String = "", link: URL? = nil) { self.source = source; self.alt = alt; self.link = link }

        /// 小图标，跟着字走，不单独占一行
        public var small: Bool { width.map { $0 <= 48 && height ?? 0 <= 64 } ?? height.map { $0 <= 24 } ?? false }
        /// 谁来取都一样的地址。在网上、又没有这个的，取了发信人就可能知道是你
        public var common: URL? { if case .web(let url) = source { Tracking.common(url, mute: width == nil && height == nil && alt.isEmpty && link == nil) } else { nil } }
    }
}

extension MailBody.Block {
    /// 并排的图之间隔这么多
    public static let gap = 8.0

    /// 这几张图各能放多宽。card 是整张卡片，inner 是和字对齐的宽度：单独一张大图占满卡片，一行好几格的一起按比例缩
    public func rooms(_ card: Double, _ inner: Double) -> [(room: Double, inner: Double)] {
        guard kind == .image else { return pictures.map { _ in (40, 40) } }
        let aside = Double(max(0, min(indent, 5))) * 17 + (quoted ? 12 : 0), inner = inner - aside, card = aside > 0 ? inner : card, n = Double(pictures.count)
        if rank == .flow || n == 1 { return pictures.map { _ in (n == 1 ? card : inner, inner) } }
        let known = pictures.compactMap { p in p.width.map { max(1, min($0, p.most ?? $0)) } }, widths = known.count == pictures.count ? known : pictures.map { _ in 600 }, total = widths.reduce(0, +)
        let room = rank == .spread ? inner - Self.gap * (n - 1) : total < card ? inner : card, k = min(1, room / total)
        // 每一条边都落在整数上，加起来才不多不少，接缝处也不会糊
        var edge = 0.0
        return widths.map { let from = edge.rounded(); edge += $0 * k; let w = edge.rounded() - from; return (w, w) }
    }
}

// MARK: 链接

extension MailBody {
    /// 没写成链接的网址也能点；网址太长只留网站名；写着一个网站、实际去另一个的，把实际的写出来
    static func link(_ runs: [Run]) -> [Run] {
        var out: [Run] = [], i = 0
        while i < runs.count {
            guard let url = runs[i].link else { out += link(runs[i]); i += 1; continue }
            // 一个链接里有粗有细，是分成几截的，合起来看才知道写的是哪个网站
            let end = runs[i...].firstIndex { $0.link != url } ?? runs.count, shown = runs[i..<end].map(\.text).joined(), bare = shown.trimmingCharacters(in: .whitespacesAndNewlines)
            var some = Array(runs[i..<end])
            let words = shown.split { $0.isWhitespace || !$0.isASCII }.map(String.init), alone = words == [bare]
            if some.count == 1, alone, host(bare, alone: true) != nil { some[0].text = shown.replacingOccurrences(of: bare, with: short(bare)) }
            if let real = url.host(), words.contains(where: { w in host(w, alone: alone).map { !same($0, real) } == true }) { some[some.count - 1].text += " (\(real.count > 44 ? "…" + real.suffix(40) : real))" }  // 是谁家的看结尾
            out += some; i = end
        }
        return out
    }

    /// 同一家的网站：一样，或者只有前半截不同。谁都能去开一个的那种，要完全一样
    private static func same(_ a: String, _ b: String) -> Bool { let base = Brands.base(a); return a == b || base == Brands.base(b) && !shared.contains(base) }
    private static let shared: Set = ["github.io", "gitlab.io", "vercel.app", "netlify.app", "pages.dev", "workers.dev", "web.app", "firebaseapp.com", "herokuapp.com", "onrender.com", "fly.dev", "azurewebsites.net", "cloudfront.net", "amazonaws.com", "blogspot.com", "wordpress.com", "webflow.io", "notion.site", "myshopify.com", "substack.com"]

    private static func link(_ run: Run) -> [Run] {
        guard !run.code, run.text.contains("://") || run.text.contains("www."), let regex = try? NSRegularExpression(pattern: #"<?((?:https?://|www\.)[^\s<>"'，。；！？、）】》]+)>?"#, options: .caseInsensitive) else { return [run] }
        var out: [Run] = [], from = run.text.startIndex
        for m in regex.matches(in: run.text, range: NSRange(run.text.startIndex..., in: run.text)) {
            guard let whole = Range(m.range, in: run.text), let r = Range(m.range(at: 1), in: run.text) else { continue }
            // 后面跟着的标点不算网址；括号要成对的才算
            var s = run.text[r], extra = s.count { $0 == ")" } - s.count { $0 == "(" }
            while let c = s.last, ".,;:!?)]*_".contains(c), c != ")" || extra > 0 { if c == ")" { extra -= 1 }; s.removeLast() }
            let tail = String(run.text[s.endIndex..<r.upperBound]), site = String(s)
            guard let url = web(site.lowercased().hasPrefix("www.") ? "https://" + site : site) else { continue }
            if from < whole.lowerBound { out.append(Run(String(run.text[from..<whole.lowerBound]), bold: run.bold)) }
            out.append(Run(short(site), bold: run.bold, link: url)); if !tail.isEmpty { out.append(Run(tail, bold: run.bold)) }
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

    /// 这个词是个网址时，它写的是哪个网站。没写 https:// 的，单独写着就算，只要不是文件名；夹在句子里的只认常见的结尾，README.md 不是网址
    static func host(_ word: String, alone: Bool = false) -> String? {
        guard word.utf8.count < 2000, word.contains(".") else { return nil }
        let w = word.lowercased().trimmingCharacters(in: .alphanumerics.inverted), scheme = ["https://", "http://"].first(where: w.hasPrefix), name = w.dropFirst(scheme?.count ?? 0).prefix { !"/?#:".contains($0) }
        let parts = name.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count > 1, parts.allSatisfy({ p in !p.isEmpty && p.allSatisfy { $0 == "-" || $0.isASCII && ($0.isLetter || $0.isNumber) } }), let last = parts.last, last.count > 1, last.allSatisfy(\.isLetter) else { return nil }
        let known = scheme != nil || name.hasPrefix("www.") || endings.contains(String(last)) || parts.count > 2 && endings.contains(String(parts[parts.count - 2]))
        return known || alone && !files.contains(String(last)) ? String(name) : nil
    }
    private static let endings: Set = ["com", "net", "org", "io", "ai", "app", "dev", "co", "me", "tv", "cn", "hk", "tw", "jp", "kr", "uk", "de", "fr", "it", "es", "eu", "us", "ca", "au", "in", "ru", "tr", "br", "ch", "nl", "se", "pl", "sg", "nz", "gov", "edu", "info", "biz", "xyz", "top", "site", "online", "shop", "store", "club", "vip", "link", "live"]
    /// 只会是文件名，没有网站用它结尾
    private static let files: Set = ["pdf", "txt", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv", "png", "jpg", "jpeg", "gif", "svg", "html", "htm", "js", "json", "xml", "yml", "yaml", "css", "swift", "eml", "ics", "dmg", "exe"]

    static func short(_ s: String) -> String {
        let bare = s.replacingOccurrences(of: #"^(https?://)?(www\.)?"#, with: "", options: [.regularExpression, .caseInsensitive]), site = bare.prefix { !"/?#".contains($0) }, page = bare.prefix { !"?#".contains($0) }
        return bare.count <= 42 ? (bare.hasSuffix("/") ? String(bare.dropLast()) : bare) : page.count <= 42 && page.count > site.count + 1 ? page + "…" : site + "/…"
    }
}

// MARK: 纯文本

extension MailBody {
    public static func plain(_ s: String, flowed: Bool = false, _ most: Int = most) -> MailBody {
        let s = s.replacingOccurrences(of: "\r\n", with: "\n"), cut = s.unicodeScalars.count > most
        let lines = (cut ? whole(String(s.unicodeScalars.prefix(max(0, most)))) : s).replacingOccurrences(of: #"\[(image|cid):[^\]\n]{0,300}\]"#, with: "", options: .regularExpression).split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        // 很多软件把一段话按七十多格硬拆成几行，面板比那还窄，要先接回去
        let widest = lines.lazy.filter { !$0.contains("://") }.map(width).max() ?? 0, wrapped = (60...80).contains(widest)
        var out: [Block] = [], now: [String] = [], quoted = false, apart = true, before = "", mark = ""
        func flush() {
            defer { now = []; mark = "" }
            let text = now.joined().trimmingCharacters(in: .whitespacesAndNewlines)
            guard text.contains(where: { $0.isLetter || $0.isNumber || $0.isSymbol && !"=~+|<>^`".contains($0) }) else { apart = apart || !text.isEmpty; return }
            out.append(Block(kind: mark.isEmpty ? .text : .item(mark), cells: [link([Run(text)])], apart: apart, indent: mark.isEmpty ? 0 : 1, quoted: quoted)); apart = false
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
        let more = out.count > mostBlocks; if more { out.removeLast(out.count - mostBlocks) }
        // 单独一行“- 安娜”是署名，不是列表
        func dot(_ i: Int) -> Bool { if out.indices.contains(i), case .item(let m) = out[i].kind { !m.first!.isNumber } else { false } }
        let dots = out.indices.map(dot), lone = out.indices.map { i in out[i].kind == .item("-") && !dot(i - 1) && !dot(i + 1) }
        for i in out.indices where dots[i] { if lone[i] { out[i].kind = .text; out[i].indent = 0; out[i].cells[0].insert(Run("- "), at: 0) } else { out[i].kind = .item("•") } }
        return MailBody(out, cut: cut || more)
    }

    /// 汉字占两格
    private static func width(_ s: String) -> Int { s.unicodeScalars.reduce(0) { $0 + ($1.value < 0x1100 ? 1 : 2) } }
}
