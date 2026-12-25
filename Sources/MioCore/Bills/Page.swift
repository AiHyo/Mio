import Foundation

/// 一整页：两种读法合成一格一格的，判断每个金额和日期是什么，再决定填哪个
struct Page {
    struct Cell {
        var box: Box, raw: String
        /// 第一个是主要听的那一遍
        var reads: [Reading]
        /// 另一遍的原文和里面的数字，核对用。没有另一遍就空着
        var other = "", numbers: [Substring]?
        var prices: [Sum<Price>] = [], days: [Sum<Moment>] = [], beats: [Rhythm] = []
        var plain: Bool { prices.isEmpty && days.isEmpty }
        /// 劝人换套餐、买别的，里面的价格和周期都不算
        var pitch = false
    }
    /// 一个金额或日期，和它在各种读法里的位置
    struct Sum<Value> { var value: Value, spots: [(read: Int, range: NSRange)], role: Word? = nil, weight = 0, cell = 0, trial = false, rough = false }

    let today: Day, brands: Brands
    private(set) var cells: [Cell]
    let line: Double
    /// 这一页上只写了 ¥、$、元的，当作哪种货币。没有把握的不在里面
    private(set) var marks: [String: String] = [:]
    private let close: [(box: Box, numbers: [Substring])]

    init(_ scan: Scan, today: Day, brands: Brands) {
        self.today = today; self.brands = brands
        close = scan.close.map { (Box(x: $0.x, y: $0.y, w: $0.w, h: $0.h), Self.numbers(Fold.plain($0.text))) }
        cells = Self.unwrap(Self.merge(Self.sharpen(scan))).map { box, texts in
            // 有中日文的一行只听中文那一遍，拉丁那一遍会把汉字编成别的数；没有的反过来，中文那一遍常把英文拼错。另一遍都只用来核对数字
            let han = Self.cjk(texts[0]), text = han || texts[1].isEmpty ? texts[0] : texts[1], other = han || texts[1].isEmpty ? texts[1] : texts[0]
            let raw = text.hasPrefix("Cloud+") ? "i" + text : Fold.latin(text)  // 细细的 i 常常漏掉，只有 iCloud+ 会写成这样
            let main = Reading(Fold.mend(Fold.plain(raw)), today: today), check = Fold.mend(Fold.plain(other))
            let reads = han || check.isEmpty || check == main.text ? [main] : [main, Reading(check, today: today)]
            return Cell(box: box, raw: raw, reads: reads, other: check, numbers: check.isEmpty ? nil : Self.numbers(check), pitch: reads.contains { Self.pitch.hits($0.text) })
        }
        let heights = cells.map(\.box.h).sorted()
        line = heights.isEmpty ? 16 : heights[heights.count / 2]
        for i in cells.indices { gather(i) }
        orderSlashes()
        suggest()
        marks = guess()
        for i in cells.indices { weigh(i) }
        for i in cells.indices { lend(i) }
        for i in cells.indices { tie(i) }
    }

    // MARK: 合成一格一格

    /// 放大再看的那一眼更清楚：数字和原来一样的，字就听它的；和另一遍对得上的，也听它的
    private static func sharpen(_ scan: Scan) -> Scan {
        var scan = scan
        for c in scan.close {
            let b = Box(x: c.x, y: c.y, w: c.w, h: c.h), own = numbers(Fold.plain(c.text))
            /// 说的是同一行，而且数字一样
            func here(_ s: Scrap) -> Bool { let o = Box(x: s.x, y: s.y, w: s.w, h: s.h); return o.rowOverlap(b) > 0.6 && min(o.right, b.right) - max(o.x, b.x) > max(o.w, b.w) * 0.8 }
            func agrees(_ s: Scrap) -> Bool { here(s) && numbers(Fold.plain(s.text)) == own }
            if let k = scan.han.firstIndex(where: here), agrees(scan.han[k]) || scan.latin.contains(where: agrees) { scan.han[k].text = c.text }
        }
        return scan
    }

    private static func merge(_ scan: Scan) -> [(Box, [String])] {
        struct Group { var box: Box, scraps: [[Scrap]] }
        var groups = scan.han.map { Group(box: Box(x: $0.x, y: $0.y, w: $0.w, h: $0.h), scraps: [[$0], []]) }
        for s in scan.latin {
            let b = Box(x: s.x, y: s.y, w: s.w, h: s.h), hits = groups.indices.filter { groups[$0].box.rowOverlap(b) > 0.5 && groups[$0].box.columnOverlap(b) > 0.5 }
            guard let first = hits.first else { groups.append(Group(box: b, scraps: [[], [s]])); continue }
            groups[first].scraps[1].append(s); groups[first].box = groups[first].box.union(b)
            for i in hits.dropFirst().reversed() { groups[first].box = groups[first].box.union(groups[i].box); for k in 0...1 { groups[first].scraps[k] += groups[i].scraps[k] }; groups.remove(at: i) }
        }
        return groups.map { g in (g.box, g.scraps.map { $0.sorted { $0.x < $1.x }.map(\.text).joined(separator: " ") }) }.sorted { ($0.0.y, $0.0.x) < ($1.0.y, $1.0.x) }
    }

    /// 这一行主要是中文日文
    static func cjk(_ s: String) -> Bool { let n = s.unicodeScalars.filter { (0x3041...0x9FFF).contains($0.value) }.count; return n > 1 || (n == 1 && s.count <= 8) }
    private static func pick(_ texts: [String]) -> String { cjk(texts[0]) || texts[1].isEmpty ? texts[0] : texts[1] }
    /// 一行字里的数，一段一段的：“1,299.00” 是 1、299、00
    private static func numbers(_ s: String) -> [Substring] { s.split { !$0.isASCIIDigit } }

    /// 一句话折成两三行的，接回一句。只接确实没说完的，表格和菜单里一行一行的不动
    private static func unwrap(_ list: [(Box, [String])]) -> [(Box, [String])] {
        let heights = list.map(\.0.h).sorted(), usual = heights.isEmpty ? 16 : heights[heights.count / 2]
        var lines = list.map { (box: $0.0, texts: $0.1, last: $0.0, count: 1) }, i = 0
        while i < lines.count {
            let up = lines[i], h = min(up.last.h, usual * 1.3)
            /// 正下方最近的一行
            let below = lines.indices.filter { k in let b = lines[k].box; return k != i && lines[k].count == 1 && b.y - up.last.bottom < min(h, b.h * 1.2) * 0.9 && b.y - up.last.bottom > -h * 0.4 && b.y > up.last.y + h * 0.5 && (abs(b.x - up.last.x) < h * 0.7 || abs(b.x + b.w / 2 - up.last.x - up.last.w / 2) < h * 0.7) && max(b.h, up.last.h) < min(b.h, up.last.h) * 1.65 }.min { lines[$0].box.y < lines[$1].box.y }
            guard up.count < 5, let k = below, follows(pick(up.texts), pick(lines[k].texts), up.last, lines[k].box) else { i += 1; continue }
            for t in 0...1 { let a = lines[i].texts[t], b = lines[k].texts[t]; lines[i].texts[t] = a.isEmpty ? b : b.isEmpty ? a : a + (wide(a.last) && wide(b.first) ? "" : " ") + b }
            lines[i].box = lines[i].box.union(lines[k].box); lines[i].last = lines[k].box; lines[i].count += 1
            lines.remove(at: k); if k < i { i -= 1 }
        }
        return lines.map { ($0.box, $0.texts) }
    }
    private static func wide(_ c: Character?) -> Bool { c?.unicodeScalars.first.map { $0.value > 0x2E7F } ?? false }
    private static let unfinished = Pattern(#"(?:,|(?<![a-z])(?:on|at|of|for|by|the|a|an|to|until|from|is|and|or|will|be|with|your|per|in|am|der|die|das|und|le|la|les|et|de|du|el|y|il|ve|icin|our))$"#)
    private static let ended = Pattern(#"[.。!！?？:：;；]["”')）]?$"#), begins = Pattern(#"^(?:[a-z]|\d|[$€£¥₺]|(?:us|nt|hk)\$)"#), datehead = Pattern("(?:[a-z]{3,9}\\.? \\d{1,2},?|年|月|\\d[-/])$")
    private static func follows(_ a: String, _ b: String, _ up: Box, _ low: Box) -> Bool {
        let x = Fold.plain(a), y = Fold.plain(b); guard !ended.hits(x), let first = y.split(separator: " ").first else { return false }
        let han = a.unicodeScalars.filter { $0.value > 0x2E7F }.count
        if wide(a.last) || han > 8 {
            // 中文日文写满一行就折，下一行不会比上一行长
            return han >= 12 && b.unicodeScalars.contains { $0.value > 0x2E7F } && up.right >= low.right - low.h * 1.6
        }
        // 下一行开头那个词要是放得下，就不是折行
        let room = Double(first.count + 1) * low.w / Double(max(1, y.count)) * 1.15
        guard up.w + room >= low.w else { return false }
        let words = x.split(separator: " ").count
        if words >= 3, datehead.hits(x), Pattern(#"^(?:20\d\d|\d{1,2})(?!\d)"#).hits(y) { return true }
        // 大写开头的可能是另起一句，前面那行够长才接
        return (words >= 4 && unfinished.hits(x)) || (words >= 5 && (begins.hits(y) && b.first?.isUppercase != true)) || words >= 12
    }

    /// 两种读法对一遍：都有的合成一个；只有一边有的，看另一边的数字、放大再看的那一眼对不对得上
    private mutating func gather(_ i: Int) {
        let cell = cells[i], reads = cell.reads, looks = close.filter { $0.box.rowOverlap(cell.box) > 0.5 && $0.box.columnOverlap(cell.box) > 0.5 }.map(\.numbers)
        /// 同样的几段数字，按同样的顺序挨在一起
        func backs(_ all: [Substring], _ own: [Substring]) -> Bool { all.count >= own.count && (0...(all.count - own.count)).contains { all[$0..<($0 + own.count)].elementsEqual(own) } }
        func pair<V>(_ all: [[V]], range: (V) -> NSRange, same: (V, V) -> Bool, join: (V, V) -> V, doubt: (inout V) -> Void) -> [Sum<V>] {
            var list = all[0].map { Sum(value: $0, spots: [(0, range($0))]) }, alone = Set(list.indices)
            if all.count == 2 { for v in all[1] {
                if let k = alone.sorted().first(where: { same(list[$0].value, v) }) { alone.remove(k); list[k].value = join(list[k].value, v); list[k].spots.append((1, range(v))) }
                else { alone.insert(list.count); list.append(Sum(value: v, spots: [(1, range(v))])) }
            } }
            // 同一处两遍读得不一样长：“36.90”和“36”，听主要的那遍
            func own(_ s: Sum<V>) -> [Substring] { Self.numbers((reads[s.spots[0].read].text as NSString).substring(with: s.spots[0].range)) }
            for k in alone.sorted(by: >) where list[k].spots[0].read == 1 && list[..<all[0].count].contains(where: { own($0).count > own(list[k]).count && backs(own($0), own(list[k])) }) { list.remove(at: k); alone = Set(alone.compactMap { $0 == k ? nil : $0 > k ? $0 - 1 : $0 }) }
            guard let check = cell.numbers else { return list }
            var weak: Set<Int> = []
            for k in alone {
                let s = list[k].spots[0], own = own(list[k])
                let other = s.read == 0 ? reads.count == 2 || all.count == 1 ? check : [] : Self.numbers(reads[0].text)
                if reads.count == 1, cell.numbers != nil, check == Self.numbers(reads[0].text) { continue }
                if !backs(other, own), !looks.contains(where: { backs($0, own) }) { doubt(&list[k].value); weak.insert(k) }
            }
            // 已经再看过一眼、还是对不上，又有别的数对上了的，就是认错的
            if !looks.isEmpty, weak.count < list.count { for k in weak.sorted(by: >) { list.remove(at: k) } }
            return list
        }
        cells[i].prices = pair(reads.map(\.prices), range: \.range, same: { $0.amount == $1.amount }, join: { a, b in
            var p = a; p.cycle = a.cycle ?? b.cycle; p.plusTax = a.plusTax || b.plusTax; p.minus = a.minus && b.minus; p.other = a.other || b.other
            if a.currency == nil { p.currency = b.currency; if b.currency == nil, a.mark.isEmpty { p.mark = b.mark } } else if let c = b.currency, c != a.currency { p.currency = nil }
            return p
        }, doubt: { $0.sure = false })
        cells[i].days = pair(reads.map(\.moments), range: \.range, same: { $0.days == $1.days }, join: { a, b in var m = a; m.start = a.start || b.start; m.end = a.end || b.end; return m }, doubt: { $0.sure = false })
        // 认错的字不会碰巧拼成“按年付”，哪一遍看出来了就听哪一遍
        let beats = reads.map(\.rhythms); cells[i].beats = beats.first { $0.contains(where: \.billing) } ?? beats.first { !$0.isEmpty } ?? []
    }

    /// 01/08/2027 是一月还是八月：看页面上别的日期是怎么写的，再看哪种读法和以前的扣款日合得上
    private mutating func orderSlashes() {
        let all = cells.flatMap { c in c.reads.flatMap { r in r.moments.filter(\.slash) } }, loose = all.filter { $0.days.count == 2 }
        guard !loose.isEmpty else { return }
        /// 只剩一种读法的，看它是月在前还是日在前
        var monthFirst: Bool?
        for c in cells { for r in c.reads { for m in r.moments where m.slash && m.days.count == 1 {
            let n = (r.text as NSString).substring(with: m.range).split(whereSeparator: { !$0.isNumber }).compactMap { Int($0) }
            guard n.count == 3, n[0] != n[1] else { continue }
            let first = n[1] > 12
            if let known = monthFirst, known != first { return }
            monthFirst = first
        } } }
        if monthFirst == nil {
            // 写明了是上次扣款的都该在今天之前，写明了是下次的都在今天之后，而且是同一号
            var past: [[Day]] = [], next: [[Day]] = []
            for i in cells.indices { for r in cells[i].reads { for m in r.moments where m.slash && m.days.count == 2 {
                let role = r.role(m.range) ?? tag(i, money: false).flatMap(label)
                if role == .past { past.append(m.days) } else if role?.ahead == true { next.append(m.days) }
            } } }
            let ok = [0, 1].filter { k in !past.isEmpty && !next.isEmpty && past.allSatisfy { $0[k] <= today } && next.allSatisfy { n in n[k] > today && past.contains { $0[k].parts.day == n[k].parts.day } } }
            if ok.count == 1 { monthFirst = ok[0] == 0 }
        }
        // 法语、德语这些页面都是日在前。西班牙语例外：美国的西班牙语页面跟着美国写
        if monthFirst == nil {
            let texts = cells.flatMap(\.reads).map(\.text), local = texts.filter { Self.european.hits($0) }.count, spanish = texts.filter { Self.spanish.hits($0) }.count
            if local + spanish > 2, local + spanish > texts.filter({ Self.english.hits($0) }).count * 2, spanish == 0 || !cells.contains(where: { $0.raw.contains("$") || $0.raw.contains("USD") }) { monthFirst = false }
        }
        guard let monthFirst else { return }
        for i in cells.indices { for k in cells[i].days.indices where cells[i].days[k].value.slash && cells[i].days[k].value.days.count == 2 { cells[i].days[k].value.days = [cells[i].days[k].value.days[monthFirst ? 0 : 1]] } }
    }

    /// 只收别的语言里没有的词：Mon 也是英文的星期一，mes 也是西班牙语的月
    private static let european = Pattern(#"(?<![a-z])(?:abonnements?|prelevements?|prochain[a-z]*|votre|vos|facturation|paiements?|souscription|nachste[a-z]*|zahlung[a-z]*|rechnung[a-z]*|kundigen|ihr[a-z]*|verlanger[a-z]*|konto|abbonament[oi]|pagament[oi]|prossim[oa]|rinnov[a-z]+|assinaturas?|pagamentos?|cobranca|proxima|renovacao|betaling[a-z]*|volgende|abonelik[a-z]*|odeme[a-z]*|yenile[a-z]*|sonraki)(?![a-z])"#)
    private static let spanish = Pattern(#"(?<![a-z])(?:suscripcion(?:es)?|pagos?|proximo|renovacion|factura[a-z]*|tu|cuenta|cobro|cancelar)(?![a-z])"#), english = Pattern(#"(?<![a-z])(?:your|next|billing|payments?|subscriptions?|renews?|invoices?|account|cancel|due)(?![a-z])"#)

    // MARK: 旁边的标签

    /// 写着“切换到”“升级到”“限时特惠”的
    private static let pitch = Pattern(#"(?<![a-z])(?:(?:switch|change|upgrade|move|go) to|save (?:with|up to|\d+ ?%|[$€£]\d)|try [a-z]+ (?:[a-z]+ )?(?:for|free)|explore|compare|see (?:all )?plans|limited[- ]time|special offer|most popular|recommended for you|you (?:may|might) also like|gecis yap[a-z]*|yukselt[a-z]*|wechseln|upgraden|passer (?:a|au)|cambia[r]? a|passa a)(?![a-z])|"# + Fold.plain("限时特惠|切换(?:到|为|成|至)|改为年付|升级(?:到|为|至)|升级年付|换成年付|开通年|立即升级|更划算|変更(?:も|が)可能|に変更する|への変更|比較する"))

    func row(_ i: Int) -> [Int] { cells.indices.filter { $0 != i && cells[$0].box.rowOverlap(cells[i].box) > 0.5 } }
    /// 能当标签的一格：没有数，也不是一句话。说“不相干”的要更短，免得把一句介绍当成标签
    private func label(_ i: Int) -> Word? {
        guard cells[i].plain, cells[i].raw.count <= 60, let w = cells[i].reads.lazy.compactMap(\.label).first else { return nil }
        return w.good || brief(i) ? w : nil
    }
    func brief(_ i: Int) -> Bool { let s = cells[i].raw; return s.count <= (s.unicodeScalars.contains { $0.value > 0x2E7F } ? 14 : 30) && s.last != "." && s.last != "。" }

    /// 同一行左边最近的那格
    func left(_ i: Int) -> Int? {
        let b = cells[i].box
        return row(i).filter { cells[$0].box.right <= b.x + line * 0.3 && cells[$0].raw.count > 2 }.max { cells[$0].box.right < cells[$1].box.right }
    }
    private func aligned(_ a: Box, _ b: Box) -> Bool { abs(a.x - b.x) < line || abs(a.right - b.right) < line || a.columnOverlap(b) > 0.6 }
    func above(_ i: Int) -> Int? {
        let b = cells[i].box
        return cells.indices.filter { $0 != i && cells[$0].box.bottom <= b.y + line * 0.35 && aligned(cells[$0].box, b) }.max { cells[$0].box.bottom < cells[$1].box.bottom }
    }
    func below(_ i: Int) -> Int? {
        let b = cells[i].box
        return cells.indices.filter { $0 != i && cells[$0].box.y >= b.bottom - line * 0.35 && aligned(cells[$0].box, b) }.min { cells[$0].box.y < cells[$1].box.y }
    }
    func gap(_ upper: Int, _ lower: Int) -> Double { cells[lower].box.y - cells[upper].box.bottom }

    static let clock = Pattern(#"^\d{1,2}:\d{2}"#)
    /// 管着这一格的标签在哪一格：左边、正上方、表头，都没有再看正下方
    private func tag(_ i: Int, money: Bool) -> Int? {
        if let l = left(i), label(l) != nil { return l }
        var at = i, steps = 0
        /// 表头，或者同一列里上面那一行：表格的行距可以很宽
        func roomy(_ up: Int) -> Bool { !cells[up].plain || (label(up) != nil && row(up).filter { cells[$0].plain && brief($0) }.count >= 2 && row(i).count >= 2) }
        while let up = above(at), gap(up, at) < line * (steps == 0 && !roomy(up) ? 2.2 : 4), steps < 60 {
            // 一行一行“标签 —— 值”往下排的，上面那个值有自己的标签。自己的标签不认识，也不能借上面的
            if left(i) != nil, let own = left(up), label(own) != nil, !cells[up].plain || !cells[up].beats.isEmpty || cells[up].raw.contains(where: \.isNumber) { break }
            // 日期下面另起一行写着几点几分的，跳过去
            if !money, cells[up].reads.contains(where: { Self.clock.hits($0.text) }) { at = up; steps += 1; continue }
            // 一列里都是金额的，往上找表头；“下次付款”下面金额、日期叠着写的，隔着一个也认
            if money ? !cells[up].prices.isEmpty : !cells[up].days.isEmpty { at = up; steps += 1; continue }
            if !cells[up].plain, gap(up, at) < line * 1.3, let top = above(up), gap(top, up) < line * 1.6, label(top)?.good == true { return top }
            guard label(up) != nil else { break }
            // 字在数的下面、一组一组往下排的，上面这个标签是上一组的
            if steps == 0, let over = above(up), !cells[over].plain, gap(over, up) < gap(up, i) * 0.6, gap(up, i) - gap(over, up) > line * 0.3 { break }
            return up
        }
        // “Usage: 1.2 TB”自己带着数，说的是它自己，不是上面这个
        if let d = below(i), label(d) != nil, brief(d), !cells[d].raw.contains(where: \.isNumber), gap(i, d) < max(line, cells[i].box.h) * 0.9 { return d }
        return nil
    }

    /// “其他套餐”“升级推荐”这种标题下面的价格，都不是现在订的
    private mutating func suggest() {
        for i in cells.indices where cells[i].plain && cells[i].raw.count < 40 && cells[i].reads.contains(where: { Self.others.hits($0.text) }) {
            cells[i].pitch = true
            var end = cells[i].box.bottom
            for k in cells.indices.filter({ cells[$0].box.y > cells[i].box.y + line * 0.5 && cells[$0].box.x > cells[i].box.x - line * 2 }).sorted(by: { cells[$0].box.y < cells[$1].box.y }) {
                guard cells[k].box.y - end < line * 2.6, cells[k].box.h < cells[i].box.h * 1.5 || !cells[k].plain else { break }
                cells[k].pitch = true; end = max(end, cells[k].box.bottom)
            }
        }
    }
    private static let others = Pattern(#"(?<![a-z])(?:(?:explore |see |compare |view |all )?other plans|more plans|available plans|change (?:your )?plan|upgrade options|you (?:may|might) also like|recommended|diger planlar|weitere (?:tarife|plane)|andere tarife|autres (?:offres|formules)|otros planes|altri piani|(?:want|need) (?:to |more |an? )(?!cancel|stop|pause|leave|change|update|pay|end)[^?]{1,40}\?)(?![a-z])|"# + Fold.plain("(?:想|需要)(?!.{0,6}(?:取消|退订|解约|暂停|停止|帮助|发票|客服|联系|修改|更换))[^?。]{1,16}[?]$|其他套餐|更多套餐|更多方案|其他方案|推荐套餐|升级套餐|为你推荐|猜你喜欢|アップグレードの候補|他のプラン|その他のプラン|おすすめ"))

    // MARK: 是什么、有多可靠

    private mutating func weigh(_ i: Int) {
        guard !cells[i].plain else { return }
        let reads = cells[i].reads
        func own(_ spots: [(read: Int, range: NSRange)]) -> Word? { spots.lazy.compactMap { reads[$0.read].role($0.range) }.first }
        for k in cells[i].days.indices {
            let m = cells[i].days[k].value, spots = cells[i].days[k].spots, coming = m.days.contains { $0 > today }
            cells[i].days[k].cell = i
            var role = own(spots) ?? tag(i, money: false).flatMap(label)
            // “第一笔 1 月 21 日扣”：还没到的第一笔，就是下一笔
            if role == .once, coming { role = .next }
            if spots.contains(where: { reads[$0.read].began($0.range) }) { role = .past }
            // 银行卡的有效期、推荐的别的套餐，都不是这个订阅的日子
            if (role == .expiry || role == .due) && plastic(i) || cells[i].pitch { role = .aside }
            // 一段账期：已经开始的，头不算；还没开始的，到开头那天才扣，尾也不算
            if m.start { role = coming ? .expiry : .past }
            if m.end, k > 0, cells[i].days[k - 1].value.start, cells[i].days[k - 1].value.days.contains(where: { $0 > today }) { role = .past }
            cells[i].days[k].role = role
            cells[i].days[k].trial = role == .trial || spots.contains { s in let r = reads[s.read], c = r.clause(s.range); return r.words.contains { $0.word == .trial && NSIntersectionRange($0.range, c).length > 0 } }
        }
        let past = ([i] + row(i)).contains { c in cells[c].days.contains { $0.value.days.allSatisfy { $0 < today } } || label(c) == .past }
        for k in cells[i].prices.indices {
            cells[i].prices[k].cell = i
            var role = own(cells[i].prices[k].spots), p = cells[i].prices[k].value
            // 到期、出账说的是日期，和金额是什么没关系
            if role == .expiry || role == .statement { role = nil }
            let near = tag(i, money: true)
            if role == nil { role = near.flatMap(label) }
            if p.cycle == nil { p.cycle = follow(i, k) ?? near.flatMap { cells[$0].beats.count == 1 ? cells[$0].beats[0].cycle : nil } }
            cells[i].prices[k].value = p; cells[i].prices[k].role = role
            // 自己这半句，或者它的标签，写着是估的
            cells[i].prices[k].rough = cells[i].prices[k].spots.contains { s in Self.rough.hits((reads[s.read].text as NSString).substring(with: reads[s.read].clause(s.range))) } || near.map { cells[$0].reads.contains { Self.rough.hits($0.text) } } == true
            cells[i].prices[k].weight = p.amount == 0 || p.minus || p.other || cells[i].pitch ? 0 : weight(role, cycled: p.cycle != nil, past: past)
        }
    }

    /// 预估的、到今天为止累计的，最后扣多少还不知道。“预计扣款”不算，那是排好的下一次
    private static let rough = Pattern(words: #"estimate[ds]?|est\.|projected|forecast(?:ed)?|(?:month|year)-to-date|so far|unbilled|accrued|geschatzt[a-z]*|hochrechnung|estime[es]*|estimad[oa]s?|stimat[oaie]|tahmini"#, "预估|估算|暂估|累计|本月至今|预计(?:费用|账单|总额|支出|消费)|見込み|概算")

    /// 说的是银行卡：自己这格写着卡号，或者旁边、上面那格写着
    private func plastic(_ i: Int) -> Bool {
        if cells[i].reads.contains(where: { Self.bankcard.hits($0.text) }) { return !cells[i].reads.contains { Self.about.hits($0.text) } }
        guard !cells[i].reads.contains(where: { Self.about.hits($0.text) }) else { return false }
        return ([left(i)] + [above(i).flatMap { gap($0, i) < line * 1.2 ? $0 : nil }]).compactMap(\.self).contains { c in cells[c].raw.count < 60 && cells[c].plain && cells[c].reads.contains { Self.bankcard.hits($0.text) && !Self.about.hits($0.text) } }
    }
    private static let bankcard = Pattern(#"(?<![a-z])(?:visa|master ?card|amex|american express|unionpay|union pay|jcb|discover|maestro|(?:credit|debit|bank) card|card (?:ending|number|expir[a-z]*|details|on file)|ending in|kredi karti[a-z]*|banka karti[a-z]*|kreditkarte|carte (?:bancaire|bleue|de credit)|tarjeta(?: de (?:credito|debito))?|cartao de credito|carta di credito)(?![a-z])|[•*·.]{2,} ?\d{4}(?!\d)|"# + Fold.plain("银行卡|信用卡|储蓄卡|借记卡|尾号|卡号|カード番号|クレジットカード|カード有効期限"))
    private static let about = Pattern(#"(?<![a-z])(?:subscriptions?|plan|membership|service|domain|licen[cs]e|trial|renew[a-z]*|access|abonelik|uyelik|abo|abonnement|suscripcion|assinatura|abbonamento)(?![a-z])|"# + Fold.plain("订阅|会员|套餐|服务|域名|试用|续费|サブスク|会員|プラン"))

    /// 同一行里，金额写明了是续费的，旁边那个将来的日子就是续费日
    private mutating func lend(_ i: Int) {
        for k in cells[i].days.indices where cells[i].days[k].role == nil && cells[i].days[k].value.days.contains(where: { $0 > today }) {
            let beside = ([i] + row(i)).flatMap { cells[$0].prices }
            cells[i].days[k].role = beside.first { $0.role?.ahead == true && $0.weight >= 9 }?.role
        }
    }

    /// 和下次扣款日写在同一句、同一行的金额，就是要扣的那个，比别处的都可信
    private mutating func tie(_ i: Int) {
        guard !cells[i].prices.isEmpty, !cells[i].pitch else { return }
        func coming(_ d: Sum<Moment>) -> Bool { d.value.days.contains { $0 >= today } }
        let beside = row(i).contains { cells[$0].days.contains { $0.role?.ahead == true && coming($0) } }
        for k in cells[i].prices.indices where cells[i].prices[k].weight >= 3 {
            let p = cells[i].prices[k]
            let near = p.spots.contains { s in let r = cells[i].reads[s.read], c = r.clause(s.range); return cells[i].days.contains { d in coming(d) && (d.role?.ahead == true || d.role == p.role) && d.spots.contains { $0.read == s.read && NSIntersectionRange($0.range, c).length > 0 } } }
            let whole = cells[i].prices.count == 1 && cells[i].days.contains { $0.role?.ahead == true && coming($0) }
            if p.role?.ahead == true ? near || whole || beside : (near || whole || beside) && [nil, .price, .total].contains(p.role) { cells[i].prices[k].weight = 12 }
        }
    }

    /// 要紧又没把握的地方：先是下次扣款的日子和金额，再是别的
    var doubts: [Box] {
        var list: [(rank: Int, box: Box)] = []
        for c in cells {
            let day = c.days.filter { !$0.value.sure && $0.value.days.contains { $0 >= today } }.map { $0.role?.ahead == true ? 12 : $0.role?.good == true ? 9 : 5 }.max() ?? 0
            let price = c.prices.filter { !$0.value.sure }.map(\.weight).max() ?? 0
            if max(day, price) > 1 { list.append((max(day, price), c.box)) }
        }
        return list.sorted { $0.rank > $1.rank }.prefix(10).map(\.box)
    }

    private func weight(_ role: Word?, cycled: Bool, past: Bool) -> Int {
        switch role {
        case .next: 10
        case .renew: 9
        case .due: past ? 2 : 9
        case .once, .aside, .tax, .trial: 0
        case .past: 2
        case .total: past ? 2 : cycled ? 9 : 6
        default: cycled ? (past && role == nil ? 4 : 8) : past ? 2 : role == .price ? 7 : 3
        }
    }

    /// 金额独占一格时，“每月”写在右边或下面那一格
    private func follow(_ i: Int, _ k: Int) -> Cycle? {
        guard cells[i].prices.count == 1, cells[i].days.isEmpty else { return nil }
        let b = cells[i].box, next = row(i).filter { cells[$0].box.x >= b.right - line * 0.3 && cells[$0].box.x - b.right < max(line, b.h) }.min { cells[$0].box.x < cells[$1].box.x }
        for c in [next, below(i).flatMap { gap(i, $0) < line * 0.9 ? $0 : nil }].compactMap(\.self) { for r in cells[c].reads { if let u = Facts.unit(after: r.text) { return u } } }
        // 大字的价格后面，小字的“/ 月”常被认成“1月”“I月”
        guard let n = next, cells[n].box.h < b.h * 0.85, let m = Self.smudged.first(in: cells[n].reads[0].text) else { return nil }
        return Facts.unit(after: "/" + m.groups[1])
    }
    private static let smudged = Pattern(#"^[1il|7ノ丿] ?(月|年|季|周|mo|month|yr|year)$"#)
}
