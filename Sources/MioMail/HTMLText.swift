import Foundation
import MioAsk

/// 把网页写的邮件变成一段段文字和图。不联网，也不执行任何东西；写坏的、后面被截掉的也照样读
struct HTMLText {
    private typealias Block = MailBody.Block
    private typealias Run = MailBody.Run
    private typealias Picture = MailBody.Picture

    private struct Style { var hidden = false, bold = false, code = false, pre = false, quoted = false, link: URL?, lists = 0, size = 16.0, backdrop: UInt32? }
    /// below 是关上时下面要空多高，tall 是写明的高度，里面什么都没有时才算；pad 是表格给每一格留的边，wide 是左右留着边，above 是进这一格之前已经空了多高
    private struct Open { let name: String, style: Style; var count = 0, own = false, button = false, below = 0.0, tall = 0.0, pad = 0.0, above = 0.0, wide = false, made = 0 }
    /// 一行有哪几格。air 是有东西的格子下面还空着多高，bare 是空格子撑开的高度，spread 是格子之间隔着空
    private struct Row { var cells: [[Block]] = [], air = 0.0, bare = 0.0, spread = false }

    private let s: [UInt8], most: Int
    private var i = 0, open: [Open] = [], total = 0, made = 0, cut = false
    private var runs: [Run] = [], first = Style(), space = false, mark: String?, apart = true
    /// 这一段里有字，不只是标点
    private var worded = false
    /// 这一行里已经有的图；一共有几张；上一段之后已经空了多高
    private var shots: [Picture] = [], photos = 0, air = 0.0
    /// 每进一个格子就另起一叠，出来时交给它所在的那一行
    private var pile: [[Block]] = [[]], rows: [Row] = []
    /// 样式表里写着不显示的类，写成 .a 或 span.a；已经知道后面再也找不到结尾的标签，免得每次都从头找到尾
    private var gone: Set<String> = [], endless: Set<String> = []
    /// 提到过的、信里自己带着的图
    private var named: Set<String> = []
    private var trackers: [String] = []

    private init(_ html: String, _ most: Int) { s = Array(html.utf8); self.most = most }

    static func read(_ html: String, _ most: Int) -> MailBody {
        var t = HTMLText(html, most)
        t.walk()
        var r = MailBody(rank(t.pile[0]), cut: t.cut); r.named = t.named; r.trackers = t.trackers; return r
    }

    /// 字比正文大不少的是标题，小不少的是页脚。正文多大，看哪种字号的字最多
    private static func rank(_ blocks: [Block]) -> [Block] {
        var weight: [Double: Int] = [:]
        for b in blocks where b.kind != .image { weight[b.size, default: 0] += b.text.count }
        let usual = max(14, weight.max { ($0.value, $0.key) < ($1.value, $1.key) }?.key ?? 16)
        return blocks.map { b in
            guard b.kind != .image else { return b }
            var b = b
            if b.kind == .text, b.size >= 17, b.size >= usual * 1.25, b.text.count <= 90 { b.kind = .title }
            b.small = b.size < 14 && b.size <= usual * 0.87
            return b
        }
    }

    // MARK: 逐个标签读

    private static let void: Set = ["img", "br", "hr", "input", "meta", "link", "area", "base", "col", "embed", "source", "track", "wbr", "param"]
    private static let blocks: Set = ["address", "article", "aside", "blockquote", "body", "caption", "center", "dd", "div", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "html", "li", "main", "nav", "ol", "p", "pre", "section", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "ul"]
    /// 没写外边距时，上下默认空着一行的
    private static let spaced: Set = ["blockquote", "dl", "figure", "h1", "h2", "h3", "h4", "h5", "h6", "ol", "p", "pre", "ul"]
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
        case "img": picture(a); return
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
        if let c = css.color ?? Css.color(a["bgcolor"]) { st.backdrop = c }

        let shown = css["display"] ?? "", inTable = !rows.isEmpty
        let button = name == "a" && st.link != nil && [css.padded, css.filled, shown.hasSuffix("block")].count { $0 } > 1
        let own = Self.blocks.contains(name) || button || shown == "block" || shown == "table"
        if own { if Self.blocks.contains(name), name != "table" { close(["p"], stop: Self.walls) }; flush(); if Self.loose.contains(name) || button { apart = apart || st.lists < 2 } }
        // 不在表格里的格子，当普通的一段
        var o = Open(name: !inTable && (Self.cell.contains(name) || name == "tr") ? "div" : name, style: st, own: own, button: button)
        switch o.name {
        case "ol": o.count = (a["start"].flatMap(Int.init).map { min(max($0, 0), 9999) } ?? 1) - 1
        case "li": if let k = open.lastIndex(where: { $0.name == "ul" || $0.name == "ol" }) { open[k].count += 1; mark = css.bare ? nil : open[k].name == "ol" ? "\(open[k].count)." : "•" }
        case "table": rows.append(Row()); o.pad = Css.px(a["cellpadding"]) ?? 0
        case "td", "th": pile.append([]); apart = true; o.above = air
        default: break
        }
        if own {
            // 没写内边距的格子，用表格统一给的；没写外边距的段落，默认空一行
            let pad = Self.cell.contains(o.name) && !css.padding ? open.last { $0.name == "table" }?.pad ?? 0 : 0, usual = Self.spaced.contains(name) ? 14.0 : 0
            air += css.edge(0, usual) + pad; o.below = css.edge(2, usual) + pad; o.wide = pad + css.edge(1, 0) + css.edge(3, 0) > 0; o.tall = css.px("height") ?? Css.px(a["height"]) ?? 0; o.made = made
        }
        open.append(o)
    }

    /// 图只记下在哪、多大。小得看不见的，是用来追踪的，或者只是撑个空当，都不要
    private mutating func picture(_ a: [String: String]) {
        let css = Css(a["style"]), st = style, src = MIME.entities(a["src"] ?? "").trimmingCharacters(in: .whitespacesAndNewlines), tail = String(src.dropFirst(4)), own = src.lowercased().hasPrefix("cid:") && !tail.isEmpty ? tail.removingPercentEncoding ?? tail : nil
        if let own { named.insert(own) }
        // 宽度写成百分之几的，按邮件通常的 600 宽来算
        let w = css.px("width") ?? Css.px(a["width"]) ?? Css.share(css["width"] ?? a["width"]).map { $0 * 600 }, h = css.px("height") ?? Css.px(a["height"]), most = css.px("max-width"), tallest = css.px("max-height")
        let alt = String(MIME.entities(a["alt"] ?? "").split(whereSeparator: \.isWhitespace).joined(separator: " ").prefix(200))
        let tiny = min(w ?? 9, most ?? 9, h ?? 9, tallest ?? 9) <= 2, vague = w == nil && h == nil && st.link == nil, mute = vague && alt.isEmpty
        let unseen = st.hidden || hides("img", a, css)
        if tiny || unseen || vague && photos <= MailBody.mostPictures, let url = PictureOrder.site(src), Tracking.spies(url, tiny: tiny || unseen && mute, told: !alt.isEmpty) { trackers.append(url.host() ?? ""); if !tiny { return } }
        guard !unseen, photos <= MailBody.mostPictures else { return }
        if tiny { if let h, h > 2 { air += h }; return }
        // 又细又长的，是用图拼的边框
        if let w, let h, w <= 12, h > w * 3 { return }
        // 网页邮箱把表情换成了小图，换回来
        if !alt.isEmpty, alt.count <= 3, alt.unicodeScalars.allSatisfy({ $0.value > 0xFF }), alt.unicodeScalars.contains(where: \.properties.isEmoji) { write(alt); return }
        let source: Picture.Source
        if let own { source = .cid(own) } else if let url = PictureOrder.site(src) { source = .web(url) } else {
            // 地址不能用的，和浏览器一样显示它自带的说明
            if alt.contains(where: \.isLetter), !alt.contains(".") { flush(); write(alt); flush() }
            return
        }
        var p = Picture(source, alt: alt.contains(where: { $0.isLetter || $0.isNumber }) ? alt : "", link: st.link)
        p.width = w; p.height = h; p.most = most; p.tallest = tallest; p.free = css["height"] == "auto"; p.backdrop = st.backdrop
        if !runs.isEmpty {
            // 前面只有一条竖线、一个点的，是用来隔开的；夹在一行字中间的小图标不要，别把话断开
            if !worded { runs = []; space = false } else if p.small { return } else { flush() }
        }
        if shots.isEmpty { first = st }
        photos += 1; shots.append(p)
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
        if e.own {
            flush(as: e.button ? .button : nil); if Self.loose.contains(e.name) || e.button { apart = apart || e.style.lists < 2 }
            air += e.made == made ? max(e.below, e.tall) : e.below
        }
        switch e.name {
        case "td", "th":
            let cell = pile.removeLast(), r = rows.count - 1
            if cell.isEmpty { rows[r].bare = max(rows[r].bare, air) } else { rows[r].cells.append(cell); rows[r].air = max(rows[r].air, air) }
            rows[r].spread = rows[r].spread || cell.isEmpty || e.wide
            air = e.above
        case "tr": layRow()
        case "table": layRow(); rows.removeLast(); apart = true
        case "li": mark = nil
        default: break
        }
    }

    /// 每格都只有一句短话的，是账单明细那样的数据；其余的表格只是用来排版，拆开按顺序放
    private mutating func layRow() {
        let row = rows[rows.count - 1], top = pile.count - 1; var cells = row.cells
        rows[rows.count - 1] = Row()
        guard !cells.isEmpty else { air = max(air, row.bare); return }
        air = row.air
        defer { apart = true }
        let art = cells.map { $0.allSatisfy { $0.kind == .image } }
        if !art.contains(false) {
            // 一格一张图的，几张并排；一格里有好几张的，一格一格往下排
            if cells.allSatisfy({ $0.count == 1 && $0[0].pictures.count == 1 }) { var b = cells[0][0]; b.pictures = cells.flatMap { $0[0].pictures }; if cells.count > 1 { b.rank = !row.spread ? .joined : cells.count > 12 ? .flow : .spread }; put(b) } else { stack(cells) }
            return
        }
        // 文字左边的小图标跟着那段文字，别处的小图标不要，大图放在文字前面或后面。这样去掉图以后，剩下的还能看出是不是账单明细
        let words = art.firstIndex(of: false)!
        var icon: Picture?, before: [Block] = [], after: [Block] = []
        for (k, cell) in cells.enumerated() where art[k] {
            let big = cell.filter { !$0.pictures.allSatisfy(\.small) }
            if big.isEmpty { if k < words, cell[0].pictures.count == 1 { icon = cell[0].pictures[0] } } else if k < words { before += big } else { after += big }
        }
        cells = zip(cells, art).filter { !$1 }.map(\.0)
        before.forEach { put($0) }; defer { after.forEach { put($0) } }
        if let icon, cells[0][0].pictures.isEmpty, cells[0][0].kind == .text { cells[0][0].pictures = [icon] }
        let plain = cells.allSatisfy { $0.count == 1 && $0[0].kind == .text && !$0[0].text.contains("\n") }
        if cells.count == 2, cells[0].count == 1, cells[0][0].text.count <= 3, cells[1][0].kind == .text, cells[1][0].text.count > 20 {
            var list = cells[1]
            list[0].kind = .item(cells[0][0].text); list[0].pictures = []; for k in list.indices { list[k].indent += 1 }
            pile[top] += list
        } else if plain, (2...4).contains(cells.count), cells.dropFirst().allSatisfy({ $0[0].text.count <= 40 }), cells[0][0].text.count <= 90 {
            var b = cells[0][0]
            b.kind = .row; b.cells = cells.map { $0[0].cells[0] }; b.size = cells.map { $0[0].size }.max()!; b.apart = pile[top].last?.kind != .row
            pile[top].append(b)
        } else { stack(cells) }
    }

    /// 并排的几格改成从上往下放，格与格之间空开
    private mutating func stack(_ cells: [[Block]]) {
        for (k, cell) in cells.enumerated() { for (j, b) in cell.enumerated() { var b = b; if k > 0, j == 0 { b.air = max(b.air, 10) }; put(b) } }
    }

    /// 放到最后。挨着的几个按钮、几个小图标，并成一排
    private mutating func put(_ b: Block) {
        let top = pile.count - 1, end = pile[top].count - 1
        if end >= 0, pile[top][end].kind == b.kind, pile[top][end].quoted == b.quoted, pile[top][end].indent == b.indent {
            if b.kind == .button, pile[top][end].cells.count < 9 { pile[top][end].cells += b.cells; return }
            if b.kind == .image, b.pictures.allSatisfy(\.small), pile[top][end].pictures.allSatisfy(\.small) { pile[top][end].pictures += b.pictures; pile[top][end].rank = .flow; return }
        }
        pile[top].append(b)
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
        // 前面有大图，或者有一排图标的，图自成一段；只有一个小图标的，跟着这段字
        if runs.isEmpty { if shots.count > 1 || shots.first?.small == false { flush() }; first = st }
        worded = worded || out.contains(where: Self.telling)
        if let last = runs.last, last.bold == st.bold, last.code == st.code, last.link == st.link { runs[runs.count - 1].text += out } else { runs.append(Run(out, bold: st.bold, code: st.code, link: st.link)) }
    }

    private mutating func newline() {
        if style.hidden { return }
        if runs.isEmpty { if shots.isEmpty { apart = true; air += 14 } else { flush() } } else if !style.pre, runs.last!.text.hasSuffix("\n") { flush(); apart = true } else { runs[runs.count - 1].text += "\n"; space = false; total += 1 }
    }

    /// 要给人看的。只有一条竖线、一排横杠的，是用来隔开的
    private static func telling(_ c: Character) -> Bool { c.isLetter || c.isNumber || c.isSymbol && !"=~+|<>^`".contains(c) }

    private mutating func flush(as kind: Block.Kind? = nil) {
        defer { runs = []; shots = []; space = false; worded = false }
        while let last = runs.last {
            let text = String(last.text.reversed().drop(while: \.isWhitespace).reversed())
            if text.isEmpty { runs.removeLast(); continue }
            runs[runs.count - 1].text = text; break
        }
        let text = runs.map(\.text).joined()
        defer { if made >= MailBody.mostBlocks { cut = true } }
        func done(_ b: Block) { put(b); apart = false; air = 0; made += 1 }
        guard text.contains(where: Self.telling) else {
            if !shots.isEmpty { done(Block(kind: .image, cells: [], pictures: shots, apart: apart, indent: first.lists, quoted: first.quoted, air: air)) }
            return
        }
        var b = Block(cells: [MailBody.link(runs)], pictures: shots, apart: apart, indent: first.lists, quoted: first.quoted, air: air, size: first.size)
        if first.pre, first.code { b.kind = .code } else if kind == .button { if text.count <= 40, !text.contains("\n") { b.kind = .button } } else if let mark { b.kind = .item(mark) }
        if b.kind != .text { b.pictures = [] }
        mark = nil; done(b)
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
    func px(_ key: String) -> Double? { Self.px(all[key]) }
    var padding: Bool { all.contains { $0.key.hasPrefix("padding") } }
    var padded: Bool { all.contains { $0.key.hasPrefix("padding") && !Self.zero($0.value) } }
    /// 背景色。写成一张图加一个颜色的，只要颜色
    var color: UInt32? { Self.color(all["background-color"] ?? all["background"]) }

    /// 一边空着多少：内边距加外边距，没写外边距就按 usual。side 照样式里的写法，0 到 3 是上、右、下、左
    func edge(_ side: Int, _ usual: Double) -> Double {
        func one(_ kind: String) -> Double? {
            if let v = all[kind + ["-top", "-right", "-bottom", "-left"][side]] { return Self.px(v) ?? 0 }
            guard let v = all[kind]?.split(separator: " "), !v.isEmpty else { return nil }
            // 少写的，和对面那边一样
            return Self.px(String(v[side < v.count ? side : side == 3 && v.count > 1 ? 1 : 0])) ?? 0
        }
        return (one("padding") ?? 0) + (one("margin") ?? usual)
    }
    var filled: Bool { all.contains { ($0.key == "background" || $0.key == "background-color" || $0.key.hasPrefix("border")) && !["none", "0", "transparent", "inherit", "0px"].contains($0.value) } }
    var bare: Bool { ["list-style", "list-style-type"].contains { all[$0]?.hasPrefix("none") == true } }

    /// 写明了长度的才算，百分之几、auto 都不算
    static func px(_ v: String?) -> Double? {
        guard let v = v?.trimmingCharacters(in: .whitespaces), v.first?.isNumber == true || v.first == ".", !v.hasSuffix("%") else { return nil }
        let n = size(v.lowercased(), 16); return n.isFinite ? min(n, 5000) : nil
    }
    static func share(_ v: String?) -> Double? { v.flatMap { $0.hasSuffix("%") ? Double($0.dropLast()) : nil }.map { min(max($0, 1), 100) / 100 } }

    static func color(_ v: String?) -> UInt32? {
        guard let v = v?.lowercased() else { return nil }
        if let i = v.firstIndex(of: "#") {
            let hex = v[v.index(after: i)...].prefix { $0.isHexDigit }
            return hex.count == 6 ? UInt32(hex, radix: 16) : hex.count == 3 ? UInt32(hex.map { "\($0)\($0)" }.joined(), radix: 16) : nil
        }
        if let r = v.range(of: "rgb") {
            let n = v[r.upperBound...].split { !$0.isNumber && $0 != "." }.prefix(4).compactMap { Double($0) }
            return n.count < 3 || n.count == 4 && n[3] == 0 ? nil : n.prefix(3).reduce(0) { $0 << 8 | UInt32(min($1, 255)) }
        }
        return ["white": 0xFFFFFF, "black": 0][v.prefix { $0.isLetter }.description]
    }

    static func zero(_ v: String) -> Bool { v.prefix { $0.isNumber || $0 == "." }.allSatisfy { $0 == "0" || $0 == "." } && v.first?.isNumber == true }

    /// “bold 14px/20px Arial” 里的 14px
    static func sizeInFont(_ v: String) -> String? { v.split(whereSeparator: { $0 == " " || $0 == "/" }).first { $0.first?.isNumber == true && $0.last?.isNumber == false }.map(String.init) }

    static func size(_ v: String, _ base: Double) -> Double {
        let digits = v.prefix { $0.isNumber || $0 == "." }, unit = v.dropFirst(digits.count)
        guard let n = Double(digits) else { return ["xx-small": 9, "x-small": 10, "small": 13, "medium": 16, "large": 18, "x-large": 24, "xx-large": 32][v] ?? base }
        return unit.hasPrefix("pt") ? n * 4 / 3 : unit.hasPrefix("em") ? n * base : unit.hasPrefix("rem") ? n * 16 : unit.hasPrefix("%") ? n / 100 * base : n
    }
}
