import Foundation

/// 把网页写的邮件变成一段段文字。不联网，也不执行任何东西；写坏的、后面被截掉的也照样读
struct HTMLText {
    private typealias Block = MailBody.Block
    private typealias Run = MailBody.Run

    private struct Style { var hidden = false, bold = false, code = false, pre = false, quoted = false, link: URL?, lists = 0, size = 16.0 }
    private struct Open { let name: String, style: Style; var count = 0, own = false, button = false }

    private let s: [UInt8], alts: Bool, most: Int
    private var i = 0, open: [Open] = [], total = 0, made = 0, cut = false
    private var runs: [Run] = [], first = Style(), space = false, mark: String?, apart = true
    /// 每进一个格子就另起一叠，出来时交给它所在的那一行
    private var pile: [[Block]] = [[]], rows: [[[Block]]] = []
    /// 样式表里写着不显示的类，写成 .a 或 span.a；已经知道后面再也找不到结尾的标签，免得每次都从头找到尾
    private var gone: Set<String> = [], endless: Set<String> = []

    private init(_ html: String, _ alts: Bool, _ most: Int) { s = Array(html.utf8); self.alts = alts; self.most = most }

    static func read(_ html: String, alts: Bool, _ most: Int) -> MailBody {
        var t = HTMLText(html, alts, most)
        t.walk()
        return MailBody(rank(t.pile[0]), cut: t.cut)
    }

    /// 字比正文大不少的是标题，小不少的是页脚。正文多大，看哪种字号的字最多
    private static func rank(_ blocks: [Block]) -> [Block] {
        var weight: [Double: Int] = [:]
        for b in blocks { weight[b.size, default: 0] += b.text.count }
        let usual = max(14, weight.max { ($0.value, $0.key) < ($1.value, $1.key) }?.key ?? 16)
        return blocks.map { b in
            var b = b
            if b.kind == .text, b.size >= 17, b.size >= usual * 1.25, b.text.count <= 90 { b.kind = .title }
            b.small = b.size < 14 && b.size <= usual * 0.87
            return b
        }
    }

    // MARK: 逐个标签读

    private static let void: Set = ["img", "br", "hr", "input", "meta", "link", "area", "base", "col", "embed", "source", "track", "wbr", "param"]
    private static let blocks: Set = ["address", "article", "aside", "blockquote", "body", "caption", "center", "dd", "div", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "html", "li", "main", "nav", "ol", "p", "pre", "section", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "ul"]
    private static let loose: Set = ["blockquote", "dl", "figure", "h1", "h2", "h3", "h4", "h5", "h6", "ol", "p", "pre", "section", "table", "ul"]
    private static let cell: Set = ["td", "th"], walls: Set = ["td", "th", "table"]
    private static let heads = ["h1": 32.0, "h2": 24, "h3": 18.7, "h4": 16, "h5": 14, "h6": 13]

    private mutating func walk() {
        while i < s.count, !cut {
            if s[i] != 60 {
                let from = i
                while i < s.count, s[i] != 60 { i += 1 }
                write(MIME.entities(String(decoding: s[from..<i], as: UTF8.self)))
            } else if at("<!--", i) { i = find("-->", i + 4).map { $0 + 3 } ?? s.count }
            else if i + 1 < s.count, s[i + 1] == 33 || s[i + 1] == 63 { i = find(">", i).map { $0 + 1 } ?? s.count }
            else if i + 1 < s.count, s[i + 1] == 47 || (s[i + 1] | 32) >= 97 && (s[i + 1] | 32) <= 122 {
                let closing = s[i + 1] == 47
                guard let (name, a) = tag() else { break }
                if closing { end(name) } else { begin(name, a) }
            } else { write("<"); i += 1 }
        }
        while !open.isEmpty { pop() }
        flush()
    }

    private func at(_ word: String, _ k: Int) -> Bool { var j = k; for b in word.utf8 { guard j < s.count, s[j] == b || (b >= 97 && b <= 122 && s[j] | 32 == b) else { return false }; j += 1 }; return true }
    private func find(_ word: String, _ from: Int) -> Int? { let b = word.utf8.first!; var j = from; while j < s.count { if s[j] == b, at(word, j) { return j }; j += 1 }; return nil }

    /// 读一个标签，停在它后面。没写完就断了的，返回空
    private mutating func tag() -> (String, [String: String])? {
        func gap(_ b: UInt8) -> Bool { b <= 32 }
        func word(_ most: Int = .max, _ stop: (UInt8) -> Bool) -> String { let from = i; while i < s.count, !stop(s[i]) { i += 1 }; return String(decoding: s[from..<i].prefix(most), as: UTF8.self) }
        i += s[i + 1] == 47 ? 2 : 1
        // 没有这么长的标签；不截短，后面拿它和一堆名字比来比去会很慢
        let name = word(20) { gap($0) || $0 == 47 || $0 == 62 }.lowercased()
        var a: [String: String] = [:]
        while true {
            while i < s.count, gap(s[i]) || s[i] == 47 { i += 1 }
            guard i < s.count else { return nil }
            if s[i] == 62 { i += 1; return (name, a) }
            let key = word { gap($0) || $0 == 61 || $0 == 62 || $0 == 47 }.lowercased()
            while i < s.count, gap(s[i]) { i += 1 }
            guard i < s.count else { return nil }
            guard s[i] == 61 else { if key.isEmpty { i += 1 } else { a[key] = "" }; continue }
            i += 1; while i < s.count, gap(s[i]) { i += 1 }
            guard i < s.count else { return nil }
            let value: String
            if s[i] == 34 || s[i] == 39 { let q = s[i]; i += 1; value = word { $0 == q }; guard i < s.count else { return nil }; i += 1 } else { value = word { gap($0) || $0 == 62 } }
            if a[key] == nil { a[key] = value }
        }
    }

    private mutating func begin(_ name: String, _ a: [String: String]) {
        switch name {
        case "br": newline(); return
        case "hr": flush(); apart = true; return
        case "img": if alts, let t = a["alt"], t.contains(where: \.isLetter), !t.contains("."), a["width"] != "1", !hides(name, a, Css(a["style"])) { flush(); write(MIME.entities(t)); flush() }; return
        case "script", "style", "title":
            let e = find("</" + name, i) ?? s.count
            if name == "style" { learn(s[i..<e]) }
            i = e; return
        case "svg", "math", "template", "select", "textarea": if !endless.contains(name) { if let e = find("</" + name, i) { i = e; return }; endless.insert(name) }
        case "li": close(["li"], stop: ["ul", "ol", "table"])
        case "dt", "dd": close(["dt", "dd"], stop: ["dl", "table"])
        case "tr": close(["tr"], stop: ["table"])
        case "td", "th": close(Self.cell, stop: ["tr", "table"])
        case "a": close(["a"], stop: Self.walls)
        default: break
        }
        guard !Self.void.contains(name), open.count < 300 else { return }

        let css = Css(a["style"])
        var st = style
        st.hidden = st.hidden || hides(name, a, css)
        if let h = Self.heads[name] { st.size = h; st.bold = true }
        switch name {
        case "b", "strong", "th": st.bold = true
        case "code", "tt", "kbd", "samp": st.code = true
        case "pre": st.pre = true; st.code = true
        case "blockquote": st.quoted = true
        case "ul", "ol": st.lists += 1
        case "small": st.size *= 0.83
        case "font": if let n = a["size"].flatMap(Int.init), (1...7).contains(n) { st.size = [10, 13, 16, 18, 24, 32, 48][n - 1] }
        case "a": st.link = a["href"].flatMap { MailBody.web(MIME.entities($0)) }
        default: break
        }
        if let w = css["font-weight"] { st.bold = w == "bold" || w == "bolder" || (Int(w) ?? 0) >= 600 }
        if let f = css["font-size"] ?? css["font"].flatMap(Css.sizeInFont) { st.size = Css.size(f, st.size) }
        if let w = css["white-space"] { st.pre = w.hasPrefix("pre") }

        let shown = css["display"] ?? "", inTable = !rows.isEmpty
        let button = name == "a" && st.link != nil && [css.padded, css.filled, shown.hasSuffix("block")].count { $0 } > 1
        let own = Self.blocks.contains(name) || button || shown == "block" || shown == "table"
        if own { if Self.blocks.contains(name), name != "table" { close(["p"], stop: Self.walls) }; flush(); if Self.loose.contains(name) || button { apart = apart || st.lists < 2 } }
        // 不在表格里的格子，当普通的一段
        var o = Open(name: !inTable && (Self.cell.contains(name) || name == "tr") ? "div" : name, style: st, own: own, button: button)
        switch o.name {
        case "ol": o.count = (a["start"].flatMap(Int.init).map { min(max($0, 0), 9999) } ?? 1) - 1
        case "li": if let k = open.lastIndex(where: { $0.name == "ul" || $0.name == "ol" }) { open[k].count += 1; mark = css.bare ? nil : open[k].name == "ol" ? "\(open[k].count)." : "•" }
        case "table": rows.append([])
        case "td", "th": pile.append([]); apart = true
        default: break
        }
        open.append(o)
    }

    private func hides(_ name: String, _ a: [String: String], _ css: Css) -> Bool {
        a["hidden"] != nil || css["display"] == "none" || css["visibility"] == "hidden" || css["mso-hide"] == "all" || css["opacity"] == "0" || css["max-height"].map { Css.zero($0) } == true
            || !gone.isEmpty && a["class"]?.split(whereSeparator: \.isWhitespace).contains { gone.contains("." + $0) || gone.contains(name + "." + $0) } == true
    }

    /// 只看最外层的规则。写在 @media 里的是给手机的，不算
    private mutating func learn(_ css: ArraySlice<UInt8>) {
        var depth = 0, head: [UInt8] = [], body: [UInt8] = [], k = css.startIndex
        while k < css.endIndex {
            let b = css[k]; k += 1
            if b == 47, k < css.endIndex, css[k] == 42 { while k + 1 < css.endIndex, css[k] != 42 || css[k + 1] != 47 { k += 1 }; k = min(k + 2, css.endIndex); continue }
            if b == 123 { depth += 1; continue }
            if b == 125 {
                depth = max(0, depth - 1)
                if depth == 0 {
                    if Css(String(decoding: body, as: UTF8.self))["display"] == "none" {
                        for one in String(decoding: head, as: UTF8.self).split(separator: ",") {
                            let p = one.trimmingCharacters(in: .whitespacesAndNewlines).split(separator: ".", omittingEmptySubsequences: false)
                            if p.count == 2, p[0].allSatisfy(\.isLetter), p[1].allSatisfy({ $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" }) { gone.insert(p[0].lowercased() + "." + p[1]) }
                        }
                    }
                    head = []; body = []
                }
                continue
            }
            if depth == 0 { head.append(b) } else if depth == 1 { body.append(b) }
        }
    }

    private mutating func end(_ name: String) {
        if name == "p", !open.contains(where: { $0.name == "p" }) { flush(); apart = true; return }
        close([name], stop: name == "table" ? [] : Self.cell.contains(name) || name == "tr" || name == "tbody" ? ["table"] : Self.walls)
    }

    private mutating func close(_ names: Set<String>, stop: Set<String>) {
        var k = open.count - 1
        while k >= 0 {
            if names.contains(open[k].name) { while open.count > k { pop() }; return }
            if stop.contains(open[k].name) { return }
            k -= 1
        }
    }

    private mutating func pop() {
        let e = open.removeLast()
        if e.own { flush(as: e.button ? .button : nil); if Self.loose.contains(e.name) || e.button { apart = apart || e.style.lists < 2 } }
        switch e.name {
        case "td", "th": rows[rows.count - 1].append(pile.removeLast())
        case "tr": layRow()
        case "table": layRow(); rows.removeLast(); apart = true
        case "li": mark = nil
        default: break
        }
    }

    /// 每格都只有一句短话的，是账单明细那样的数据；其余的表格只是用来排版，拆开按顺序放
    private mutating func layRow() {
        let cells = rows[rows.count - 1].filter { !$0.isEmpty }, top = pile.count - 1
        rows[rows.count - 1] = []
        guard !cells.isEmpty else { return }
        let plain = cells.allSatisfy { $0.count == 1 && $0[0].kind == .text && !$0[0].text.contains("\n") }
        if cells.count == 2, cells[0].count == 1, cells[0][0].text.count <= 3, cells[1][0].kind == .text, cells[1][0].text.count > 20 {
            var list = cells[1]
            list[0].kind = .item(cells[0][0].text); for k in list.indices { list[k].indent += 1 }
            pile[top] += list
        } else if plain, (2...4).contains(cells.count), cells.dropFirst().allSatisfy({ $0[0].text.count <= 40 }), cells[0][0].text.count <= 90 {
            var b = cells[0][0]
            b.kind = .row; b.cells = cells.map { $0[0].cells[0] }; b.size = cells.map { $0[0].size }.max()!; b.apart = pile[top].last?.kind != .row
            pile[top].append(b)
        } else { pile[top] += cells.joined() }
        apart = true
    }

    // MARK: 写字

    private var style: Style { open.last?.style ?? Style() }

    private mutating func write(_ text: String) {
        let st = style
        guard !st.hidden, st.size >= 3 else { return }
        let text = st.pre ? text : MailBody.unruled(text)
        var out = ""
        func ready() -> Bool { !out.isEmpty || !runs.isEmpty }
        for u in text.unicodeScalars {
            if total + (space ? 1 : 0) >= most { cut = true; out = MailBody.whole(out); break }
            if st.pre, u == "\n" || u == " " || u == "\t" { if ready() { out.unicodeScalars.append(u); total += 1 }; continue }
            if u.properties.isWhitespace || u.properties.generalCategory == .control { space = true; continue }
            // 广告邮件用一串看不见的字符占位。表情里连接几个图形的那几个字符要留着
            if u.properties.isDefaultIgnorableCodePoint || u == "\u{2800}" || u == "\u{FFFC}" || u == "\u{FFFD}" { if [0x200D, 0xFE0F, 0xFE0E].contains(u.value), !space, !out.isEmpty { out.unicodeScalars.append(u); total += 1 }; continue }
            if space {
                total += 1
                if !out.isEmpty { out += " " } else if let last = runs.last, !last.text.hasSuffix("\n") { if last.link == nil { runs[runs.count - 1].text += " " } else if st.link == nil { out = " " } else { runs.append(Run(" ")) } }
                space = false
            }
            out.unicodeScalars.append(u); total += 1
        }
        guard !out.isEmpty else { return }
        if runs.isEmpty { first = st }
        if let last = runs.last, last.bold == st.bold, last.code == st.code, last.link == st.link { runs[runs.count - 1].text += out } else { runs.append(Run(out, bold: st.bold, code: st.code, link: st.link)) }
    }

    private mutating func newline() {
        if style.hidden { return }
        if runs.isEmpty { apart = true } else if !style.pre, runs.last!.text.hasSuffix("\n") { flush(); apart = true } else { runs[runs.count - 1].text += "\n"; space = false; total += 1 }
    }

    private mutating func flush(as kind: Block.Kind? = nil) {
        defer { runs = []; space = false }
        while let last = runs.last {
            let text = String(last.text.reversed().drop(while: \.isWhitespace).reversed())
            if text.isEmpty { runs.removeLast(); continue }
            runs[runs.count - 1].text = text; break
        }
        let text = runs.map(\.text).joined()
        // 只有一条竖线、一排横杠的，是用来隔开的
        guard text.contains(where: { $0.isLetter || $0.isNumber || $0.isSymbol && !"=~+|<>^`".contains($0) }) else { return }
        var b = Block(cells: [MailBody.link(runs)], apart: apart, indent: first.lists, quoted: first.quoted, size: first.size)
        if first.pre, first.code { b.kind = .code } else if kind == .button { if text.count <= 40, !text.contains("\n") { b.kind = .button } } else if let mark { b.kind = .item(mark) }
        mark = nil
        pile[pile.count - 1].append(b); apart = false; made += 1; if made >= MailBody.mostBlocks { cut = true }
    }
}

/// 写在标签上的样式，只看用得到的几项
private struct Css {
    private var all: [String: String] = [:]

    init(_ s: String?) {
        guard let s, !s.isEmpty else { return }
        for d in MIME.entities(s).lowercased().split(separator: ";") {
            let p = d.split(separator: ":", maxSplits: 1)
            if p.count == 2 { all[p[0].trimmingCharacters(in: .whitespacesAndNewlines)] = p[1].replacingOccurrences(of: "!important", with: "").trimmingCharacters(in: .whitespacesAndNewlines) }
        }
    }

    subscript(_ key: String) -> String? { all[key] }
    var padded: Bool { all.contains { $0.key.hasPrefix("padding") && !Self.zero($0.value) } }
    var filled: Bool { all.contains { ($0.key == "background" || $0.key == "background-color" || $0.key.hasPrefix("border")) && !["none", "0", "transparent", "inherit", "0px"].contains($0.value) } }
    var bare: Bool { ["list-style", "list-style-type"].contains { all[$0]?.hasPrefix("none") == true } }

    static func zero(_ v: String) -> Bool { v.prefix { $0.isNumber || $0 == "." }.allSatisfy { $0 == "0" || $0 == "." } && v.first?.isNumber == true }

    /// “bold 14px/20px Arial” 里的 14px
    static func sizeInFont(_ v: String) -> String? { v.split(whereSeparator: { $0 == " " || $0 == "/" }).first { $0.first?.isNumber == true && $0.last?.isNumber == false }.map(String.init) }

    static func size(_ v: String, _ base: Double) -> Double {
        let digits = v.prefix { $0.isNumber || $0 == "." }, unit = v.dropFirst(digits.count)
        guard let n = Double(digits) else { return ["xx-small": 9, "x-small": 10, "small": 13, "medium": 16, "large": 18, "x-large": 24, "xx-large": 32][v] ?? base }
        return unit.hasPrefix("pt") ? n * 4 / 3 : unit.hasPrefix("em") ? n * base : unit.hasPrefix("rem") ? n * 16 : unit.hasPrefix("%") ? n / 100 * base : n
    }
}
