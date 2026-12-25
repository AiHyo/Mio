import Foundation

/// 填哪个：只有一个明显胜出的才填，几个都像的列出来，都不像就空着
extension Page {
    func bills() -> [Bill] {
        let zones = split(), frame = chrome()
        if zones.count > 1 {
            let echo = echoes(zones), all = zones.map { (bill: decide(in: $0, many: true, echo: echo, frame: frame), shape: shape($0)) }.filter { !$0.bill.stopped && ($0.bill.amount != nil || !$0.bill.amounts.isEmpty) }
            var seen: [Bill] = [], shapes: [(dx: Double, dy: Double)?] = []
            // 同一笔在页面上写了两遍的，算一个。名字不同、排得又一模一样的，是正好同一天扣同样钱的两个
            for (b, s) in all where !seen.indices.contains(where: { k in
                let o = seen[k]; guard o.amount == b.amount, o.currency == b.currency, o.day == b.day, o.days == b.days else { return false }
                guard o.name != b.name, let s, let t = shapes[k] else { return true }
                return abs(s.dx - t.dx) > line || abs(s.dy - t.dy) > line * 0.5
            }) { seen.append(b); shapes.append(s) }
            if seen.count > 1 {
                // 付款方式常常只在页面上写一遍，每个订阅都算
                let shared = plastics(cells.indices.filter { i in !zones.contains { $0.contains(i) } })
                for i in seen.indices where seen[i].cards.isEmpty { seen[i].cards = shared }
                if seen.allSatisfy({ $0.brand == nil }), let page = brand(cells.indices.filter { !frame.hidden.contains($0) }, near: nil, many: true) { for i in seen.indices { seen[i].brand = page.key; if seen[i].name.isEmpty { seen[i].name = page.title } } }
                return seen
            }
        }
        let one = decide(in: Set(cells.indices), many: false, frame: frame)
        return one.isEmpty && one.brand == nil ? [] : [one]
    }

    /// 这一块里金额和日期隔着多远，用来看几块排得是不是一样
    private func shape(_ zone: Set<Int>) -> (dx: Double, dy: Double)? {
        let list = zone.sorted()
        guard let d = list.first(where: { cells[$0].days.contains { $0.role?.good == true && $0.value.days.contains { $0 >= today } } }), let p = list.first(where: { cells[$0].prices.contains { $0.weight >= 6 } }) else { return nil }
        return (cells[p].box.x - cells[d].box.x, cells[p].box.mid - cells[d].box.mid)
    }

    private func decide(in zone: Set<Int>, many: Bool, echo: [Int: Double] = [:], frame: (hidden: Set<Int>, floor: Double)) -> Bill {
        var bill = Bill()
        let inside = zone.sorted(), prices = inside.flatMap { cells[$0].prices }, days = inside.flatMap { cells[$0].days }
        // “赠送的订阅不会自动续费”这类话，抵不过明明白白写着的下次扣款
        let going = days.contains { $0.role == .next && $0.value.days.contains { $0 >= today } } || prices.contains { $0.weight == 12 }
        bill.stopped = inside.contains { stops($0, firmly: going) }

        // 日期：下次扣款最可信；其次试用到期；再次是应付、到期、出账，三个写得不一样就让人选
        func dates(_ roles: Set<Word>) -> [Sum<Moment>] { days.filter { d in d.role.map(roles.contains) == true && d.value.days.contains { $0 >= today } } }
        let trial = dates([.trial]), found = [dates([.next]), dates([.renew]), trial, dates([.due, .expiry, .statement])].first { !$0.isEmpty } ?? []
        var options = Self.unique(found.flatMap { $0.value.days.filter { $0 >= today } })
        // 有好几个日子都说是下次扣款，和金额写在一起的那个才是
        if options.count > 1 {
            let paid = Self.unique(found.filter { d in ([d.cell] + row(d.cell)).contains { cells[$0].prices.contains { $0.weight == 12 } } }.flatMap { $0.value.days.filter { $0 >= today } })
            if paid.count == 1 { options = paid }
        }
        // 只有到期日、没写扣款日，页面上又有别的将来的日子：说不准是哪天
        if !found.isEmpty, found.allSatisfy({ [.due, .expiry, .statement].contains($0.role) }) {
            options = Self.unique(options + days.filter { $0.role == nil && !$0.value.yearless && $0.value.days.count == 1 && $0.value.days[0] >= today }.map { $0.value.days[0] })
        }
        if !bill.stopped {
            if options.count == 1, found.contains(where: { $0.value.sure && $0.value.days == options }) { bill.day = options[0]; bill.monthDay = found.lazy.filter { $0.value.days == options }.compactMap(\.value.monthDay).first { $0 != options[0].parts.day } }
            else if !options.isEmpty { bill.days = Array(options.prefix(3)) }
            // 没写明是什么日子的，只当作提示
            else {
                let loose = Self.unique(days.filter { $0.role == nil && !$0.value.yearless && $0.value.sure }.map { $0.value.days.filter { $0 > today } }.filter { !$0.isEmpty })
                if loose.count == 1 { bill.days = loose[0] }
            }
        }
        // 试用到 22 号、23 号扣第一笔，也算试用
        bill.trial = days.contains { t in t.trial && bill.day.map { d in t.value.days.contains { (0...1).contains(d - $0) } } ?? false }

        // 周期：说明了多久付一次的最可信，金额后面跟着的其次，套餐名字里的再次，最后看以前的扣款间隔
        /// “每周限额”“每月用量重置”说的不是付款
        func idle(_ i: Int) -> Bool { cells[i].plain || cells[i].prices.isEmpty ? cells[i].reads[0].words.contains { $0.word == .aside } && !cells[i].reads[0].rhythms.contains(where: \.billing) : false }
        let beats = inside.filter { !cells[$0].pitch && !idle($0) }.flatMap { i in cells[i].beats.map { (cell: i, beat: $0, billing: $0.billing || asked(i)) } }
        let billing = Self.unique(beats.filter(\.billing).map(\.beat.cycle))
        let past = history(inside)

        // 金额
        let live = prices.filter { $0.weight >= 6 }, top = live.map(\.weight).max() ?? 0
        /// “每月 8 美元，按年付”：写的是折算价，不是真正要扣的
        func folded(_ p: Sum<Price>) -> Bool {
            if let c = p.value.cycle { return billing.count == 1 && billing[0].span > c.span }
            // 没写周期，但是按年付，而且差不多就是那个年价的十二分之一。得是同一种钱：看不出是哪国的，就比符号
            func alike(_ a: Price, _ b: Price) -> Bool { let c = offer(a).currency; return c == offer(b).currency && (c != nil || a.mark == b.mark) }
            return billing == [.yearly] && live.contains { q in q.value.cycle == .yearly && alike(p.value, q.value) && abs(q.value.amount - p.value.amount * 12) <= q.value.amount * Decimal(0.015) }
        }
        // 写明了续订价的，旁边那些没写明的就不看了
        let bar = top >= 10 ? top : live.contains { $0.role == .renew && $0.weight == top && !folded($0) } ? top : top - 2
        let real = live.filter { !folded($0) && $0.weight >= bar }
        var offers = Self.unique(real.map { offer($0.value) })
        if offers.count > 1, let one = stand(out: real) ?? sum(real, of: prices) ?? nearest(real, to: found, bill.day), !one.rough { offers = [offer(one.value)] }
        // 最像的那个是估出来的，旁边明细里的小数目就更不用列了
        let best = real.filter { $0.weight == top }, guess = !best.isEmpty && best.allSatisfy(\.rough)
        if offers.count > 3 || guess && !real.contains(where: { $0.weight < top && $0.value.cycle != nil }) { offers = Self.unique(real.filter { $0.weight == top }.map { offer($0.value) }) }
        var chosen: Sum<Price>?
        if offers.count == 1, real.contains(where: { $0.value.sure && offer($0.value) == offers[0] }) {
            chosen = real.first { $0.value.sure && offer($0.value) == offers[0] }
            // 按用量算的，每期都不一样；估出来的，也还不是最后的数。都只当作参考
            if chosen?.rough == true || inside.contains(where: { i in cells[i].reads.contains { Self.metered.hits($0.text) } }) { chosen = nil }
            // 写着“+ 税”，下面又有含税的合计，不知道会扣哪个
            if real.contains(where: \.value.plusTax), let sum = prices.filter({ $0.role == .total && $0.value.amount > offers[0].amount && $0.value.amount < offers[0].amount * 2 }).first { offers.append(offer(sum.value)); chosen = nil }
            // 有个大字写着的价格，选中的却是一句话里顺口提到的：不知道哪个才是，让人点
            if let c = chosen, c.weight < 9, cells[c.cell].raw.count >= 24, let big = prices.first(where: { p in p.role == nil && p.weight >= 3 && !folded(p) && p.value.amount != c.value.amount && cells[p.cell].prices.count == 1 && cells[p.cell].raw.count < 24 && cells[p.cell].box.h > line * 1.6 }) { offers = [offer(big.value), offer(c.value)]; chosen = nil }
        } else if live.isEmpty {
            // 页面上只有付款记录：最近两次一样，就当作下次也一样
            let plain = Self.unique(prices.filter { $0.weight == 3 && $0.value.sure }.map { offer($0.value) })
            if let same = past.amount { offers = [same]; chosen = prices.first { offer($0.value) == same } }
            else if plain.count == 1, past.offers.isEmpty || past.offers.contains(plain[0]) { offers = plain }
            else { offers = past.offers.count <= 3 ? past.offers : [] }
        }
        if let c = chosen { bill.amount = c.value.amount; bill.currency = offer(c.value).currency } else if (2...3).contains(offers.count) || (offers.count == 1 && !live.contains(where: folded)) { bill.amounts = offers; if Set(offers.map(\.currency)).count == 1 { bill.currency = offers[0].currency } }

        /// 和选中的金额写在同半句话里的付款周期
        var own: [Cycle] = []
        if let c = chosen {
            for s in c.spots {
                let r = cells[c.cell].reads[s.read], part = r.clause(s.range)
                own += r.rhythms.filter { $0.billing && NSIntersectionRange($0.range, part).length > 0 }.map(\.cycle)
            }
            own = Self.unique(own)
            // 页面上还有个月价，正好是它的十二分之一：付的是整年
            if own.isEmpty, c.value.cycle == nil, prices.contains(where: { $0.value.cycle == .monthly && !cells[$0.cell].pitch && $0.value.amount * 12 >= c.value.amount * Decimal(0.985) && $0.value.amount * 12 <= c.value.amount * Decimal(1.015) }) { own = [.yearly] }
        }
        // 选中的金额后面没跟着周期，看别处同一个金额后面有没有
        let equal = chosen.map { c in c.value.cycle != nil ? [c] : prices.filter { $0.value.amount == c.value.amount && !cells[$0.cell].pitch } }
        let attached = Self.unique((equal ?? real).compactMap(\.value.cycle)), named = Self.unique(beats.map(\.beat.cycle))
        // 两种付法都写着的（按月、按年各一个按钮），看选中的金额后面跟的是哪个
        for list in [own, chosen?.value.cycle.map { [$0] } ?? [], billing.count > 1 && attached.count == 1 && !yearly(inside, but: attached[0]) ? attached : billing, attached, named, past.cycle.map { [$0] } ?? []] where !list.isEmpty { if list.count == 1 { bill.cycle = list[0] }; break }

        // 让人选的几个金额，周期可能不一样：一个写着“每月”，一个写着“每年”。选了哪个，就用它自己写着的，没写的空着。
        // 差不到一倍的不用分：一个含税一个不含税，多久扣一次是一样的
        if bill.amounts.count > 1 {
            let written = bill.amounts.map { o in Self.unique(prices.filter { $0.weight > 2 && offer($0.value) == o }.compactMap(\.value.cycle)) }.map { $0.count == 1 ? $0[0] : nil }
            let sums = bill.amounts.map(\.amount), kinds = Set(written.compactMap(\.self)).count
            if kinds > 1 || sums.max()! >= sums.min()! * 2 { bill.cycle = nil; for i in written.indices { bill.amounts[i].cycle = written[i] } }
        }
        if bill.amount == nil, bill.amounts.isEmpty, bill.day == nil, bill.days.isEmpty { bill.cycle = nil }
        bill.cards = plastics(inside)
        name(&bill, inside, near: chosen.map(\.cell) ?? found.first?.cell ?? real.first?.cell, many: many, echo: echo, frame: frame)
        return bill
    }

    private static let metered = Pattern(#"varies|usage-based|based on (?:your )?usage|pay[- ]as[- ]you[- ]go|(?<![a-z])metered|按量|后付费|从量|以实际.{0,6}为准"#)

    /// 这几格里写着的银行卡。手机号、银行账户、微信支付的尾号都不算
    private func plastics(_ zone: [Int]) -> [Card] {
        var list: [Card] = []
        for i in zone where !cells[i].pitch {
            let text = cells[i].reads[0].text
            /// 只写着“VISA”“信用卡”的，在左边或上面。带数字的是另一张卡
            let label = [left(i), above(i)].compactMap(\.self).filter { cells[$0].raw.count < 24 }.map { cells[$0].reads[0].text }.filter { !$0.contains(where: \.isNumber) }
            /// 另一遍里也看得出是卡的，尾号要一样；看不出的，那一遍里有这个数就行
            let all = Self.tailed.all(in: text), other = Self.tailed.all(in: cells[i].other).map { $0.groups[2] }
            for m in all {
                // 只有星号或“尾号”、没说是卡的，可能是银行账户、电话
                if m.groups[1].isEmpty, ([text] + label).contains(where: Self.account.hits) { continue }
                // 两遍认出来的数字不一样，不知道哪个对，不提
                guard other.isEmpty ? cells[i].numbers?.contains(where: { $0 == m.groups[2] }) != false : other.contains(m.groups[2]) else { continue }
                var c = Card(last4: m.groups[2])
                for s in [m.groups[1]] + (all.count == 1 ? [text] : []) + label { if c.brand.isEmpty { c.brand = Card.only(Card.marks, in: s) ?? "" }; c.kind = c.kind ?? Card.only(Card.kinds, in: s) }
                if let k = list.firstIndex(where: { $0.last4 == c.last4 && ($0.brand == c.brand || $0.brand.isEmpty || c.brand.isEmpty) && ($0.kind == c.kind || $0.kind == nil || c.kind == nil) }) { if list[k].brand.isEmpty { list[k].brand = c.brand }; list[k].kind = list[k].kind ?? c.kind } else { list.append(c) }
            }
        }
        return list
    }
    /// 卡的名字，后面跟着四位数，中间只隔着星号、“ending in”这类。“card”“discover”是平常的词，得真有星号或“尾号”；连名字都没有的也是。
    /// 重复的部分都用 +（吃进去就不吐出来），不然一长串星号能算上几分钟
    private static let tailed = Pattern({
        let mask = "[•·・∙●○*…⋯.]", four = #"(?<![\d,/]|\d[.-])(\d{4})(?![\d年月元円]|[/.,-]\d| ?\d{0,2}[•*]{2}|(?:[ -]\d{4}){2}|[ -]\d{6}[ -]\d{5})"#
        let sure = #"(?:(?<![a-z])(?:visa|master ?card|union ?pay|american express|amex|jcb|(?:credit|debit) card)(?![a-z])|万事达卡?|银联卡?|运通卡?|信用卡|借记卡|储蓄卡|银行卡|银行(?=[(]\d{4}[)])|(?:クレジット|デビット)カード)"#, word = #"(?:银行|(?<![a-z])(?:discover|(?:bank )?card|kreditkarte|karte|karti?|carte|tarjeta)(?![a-z])|カード)"#
        let tail = "(?:\(mask)|x(?=x)|(?<=x)x|" + #"尾号|末尾|末四[位码]|后四位|下 ?4 ?桁|卡号|番号|(?<![a-z])(?:ending|ends|endet|endend|terminant|terminad[ao]|biten|no|number)(?![a-z]))"#
        let link = #"(?:[\s:;,。、#()\[\]-]|(?<![a-z])(?:in|with|auf|mit|se|par|en|ile)(?![a-z]))"#
        let level = #"(?<![a-z])(?:credit|debit|prepaid|virtual|classic|gold|platinum|signature|infinite|business|corporate|world|elite|electron)(?![a-z])"#
        // 整个卡号都写着的，跳过前面几位。不是四组四位的（美国运通、十九位的银联）不认
        let glue = "(?:\(sure)|\(word)|\(level)|\(tail)|\(link)|" + #"(?:\d{4}[ -]){3}(?=\d{4}(?![ -]\d{3}(?!\d)))|\d{4} ?\d{0,2}(?= ?[•*]{2}))"#
        return "(?:((?:\(sure)|\(word)(?=(?:\(link)|\(word)|\(sure)){0,9}+\(tail)))\(glue){0,60}+)|(?<![\\p{L}\\p{N}_•·・∙●○*…⋯.])\(mask){3,60}+ ?|(?:尾号|末尾|末四[位码]|后四位|(?<![a-z])ending(?: in| with)?(?![a-z]))[\\s:(]{0,9}+)\(four)"
    }())
    private static let account = Pattern(#"(?<![a-z])(?:sepa|iban|account|girokonto|konto|compte|cuenta|hesap|phone|mobile|tel|id|customer|member|order|invoice|telefon|telephone|telefono)(?![a-z])|账号|账户|帐号|帐户|用户|客户|会员|编号|单号|手机|电话|微信支付|支付宝|(?<![a-z])(?:wechat|alipay|paypal)|口座|アカウント|電話|番号"#)

    /// 几个价格里有一个字号大得多，那是现在订的
    private func stand(out list: [Sum<Price>]) -> Sum<Price>? {
        let tall = list.sorted { cells[$0.cell].box.h > cells[$1.cell].box.h }
        guard let first = tall.first, cells[first.cell].prices.count == 1, cells[first.cell].raw.count < 24, let next = tall.first(where: { $0.value.amount != first.value.amount }), cells[first.cell].box.h > cells[next.cell].box.h * 1.45 else { return nil }
        return first
    }
    /// 一个正好是另外几项加起来的，它是合计
    private func sum(_ list: [Sum<Price>], of all: [Sum<Price>]) -> Sum<Price>? {
        guard let top = list.max(by: { $0.value.amount < $1.value.amount }) else { return nil }
        let parts = Self.unique(all.filter { $0.value.amount < top.value.amount && $0.value.amount > 0 && !$0.value.minus && $0.role != .past }.map(\.value.amount))
        guard list.allSatisfy({ $0.value.amount == top.value.amount || parts.contains($0.value.amount) }), parts.count < 12 else { return nil }
        return parts.indices.contains { a in parts[(a + 1)...].contains { parts[a] + $0 == top.value.amount } } ? top : nil
    }
    /// 紧挨着扣款日的那个，别的都离得远
    private func nearest(_ list: [Sum<Price>], to found: [Sum<Moment>], _ day: Day?) -> Sum<Price>? {
        guard let day, let spot = found.first(where: { $0.value.days == [day] && $0.role?.ahead == true }).map({ cells[$0.cell].box }) else { return nil }
        func far(_ p: Sum<Price>) -> Double { abs(cells[p.cell].box.mid - spot.mid) }
        guard let first = list.min(by: { far($0) < far($1) }), far(first) < line * 8 else { return nil }
        return list.allSatisfy { $0.value.amount == first.value.amount || far($0) > max(far(first) * 2.4, line * 8) } ? first : nil
    }

    /// 页面上明明白白写着“按年付”，和金额后面跟的不一样
    private func yearly(_ inside: [Int], but cycle: Cycle) -> Bool {
        inside.contains { i in !cells[i].pitch && cells[i].reads.contains { r in Self.settled.hits(r.text) && r.rhythms.contains { $0.billing && $0.cycle != cycle } } }
    }
    private static let settled = Pattern(#"(?<![a-z])(?:billed|paid|charged|invoiced) (?:annually|yearly|quarterly|monthly|every|once)|按[年季月]付|jahrlich (?:abgerechnet|bezahlt)|facture annuellement"#)

    private static func unique<T: Equatable>(_ list: [T]) -> [T] { list.reduce(into: []) { if !$0.contains($1) { $0.append($1) } } }

    // MARK: 货币

    /// 只写了 $ 或 ¥ 的，看页面上别的字：有假名的是日元，有简体字的是人民币，英文页面的 $ 当美元
    private func offer(_ p: Price) -> Bill.Offer { Bill.Offer(amount: p.amount, currency: p.currency ?? twin(p) ?? marks[p.mark]) }
    /// 别处把同一个金额的货币写全了
    private func twin(_ p: Price) -> String? { let all = Set(cells.flatMap(\.prices).filter { $0.value.amount == p.amount }.compactMap(\.value.currency)); return all.count == 1 ? all.first : nil }
    func guess() -> [String: String] {
        let raw = cells.map(\.raw).joined(separator: "\n"), kana = raw.unicodeScalars.filter { (0x3041...0x30FA).contains($0.value) }.count > 3
        let han = raw.unicodeScalars.filter { (0x4E00...0x9FFF).contains($0.value) }.count, folded = raw.applyingTransform(StringTransform("Hant-Hans"), reverse: false) ?? raw
        let traditional = !kana && han > 0 && zip(raw, folded).filter { $0 != $1 }.count > max(2, han / 12)
        let named = Set(cells.flatMap(\.prices).compactMap(\.value.currency)).intersection(["USD", "CAD", "AUD", "HKD", "TWD", "NZD", "SGD", "MXN", "BRL"])
        var list: [String: String] = [:]
        // 日文账单可以一个假名都没有，简体字和日文汉字又有很多一样的，还会认错一两个字：比一比哪边的多，差不多就不猜
        let plain = zip(raw, raw.applyingTransform(StringTransform("Hans-Hant"), reverse: false) ?? raw).filter { $0 != $1 }.count, japan = Self.nippon.all(in: raw).count
        list["¥"] = kana || japan > plain ? "JPY" : plain > japan * 2 ? "CNY" : nil
        list["元"] = traditional ? nil : "CNY"
        list["$"] = named.count == 1 ? named.first : traditional || !named.isEmpty || Self.dollars.hits(Fold.plain(raw)) ? nil : "USD"
        return list
    }

    /// 只有日文里才这样写的字和词
    private static let nippon = Pattern("[価円込払済総変発売読応関覧検様継権]|次回|請求(?:日|額|書)|決済|月額|年額|契約|予定日")
    /// 加拿大、澳大利亚、新西兰、新加坡、香港的账单也写 $
    private static let dollars = Pattern(#"(?<![a-z])(?:gst|hst|qst|abn|acn|canad[a-z]+|australi[a-z]+|new zealand|singapore|hong kong|toronto|vancouver|montreal|sydney|melbourne|auckland)(?![a-z])|\.(?:com\.au|ca|com\.sg|com\.hk|co\.nz)(?:/|$|\s)"#)

    // MARK: 周期、记录、停了没有

    private static let cadence = Pattern(#"cycle|frequency|interval|billing|payment|schedule|term|周期|频率|サイクル|間隔|支払|付款|缴费|计费|donem|dongu|periodi|frecuencia|intervall|zahl"#)
    private static let turned = Pattern(#"(?:has been|was|is|been|successfully|subscription|membership|plan|you(?:'ve| have)?) cancell?ed|cancell?ed (?:on|your)|(?:will not|won'?t|does not|doesn'?t|not) (?:be |automatically |auto-?)*renew|cancels on|set to cancel|(?:turned|switched) off (?:your )?(?:auto|automatic|recurring)|(?:no|not any|aren't any) (?:more|further|upcoming|future|scheduled) (?:payments?|charges?|renewals?|bills?)|(?:won't|will not) be (?:charged|billed) again|auto[- ]?renew(?:al|s)?(?: is| has been| status)?:? ?(?:turned |currently )?(?:off|disabled|inactive|no)(?![a-z])|iptal edildi|otomatik yenileme:? (?:kapali|devre disi)|yenilenmeyecek|gekundigt|nicht (?:automatisch )?verlangert|resiliee?(?![a-z])|ne sera pas renouvele|ha sido cancelad[oa]|suscripcion cancelada|no se renovara|(?:自动|自動)(?:续费|续订|扣款|扣费|续期|更新)(?:状态|服务|功能)?[:]? ?(?:已|未)?(?:关闭|开启失败|开通失败|取消|停止|终止|停用|オフ|無効|无效)|(?:自动|自動)(?:续费|续订|扣款|扣费|续期|更新)(?:状态|服务|功能)?[:]? ?(?:未开启|未开通|未启用|未设置|关)|已(?:取消|关闭|停止|终止)(?:自动)?(?:续费|续订|订阅|会员)|不(?:会)?再?(?:自动)?(?:续费|续订|扣款|扣费)|已退订|解约(?:手続き?)?(?:が|を)?(?:済|しました|され|完了|受け付け)|(?:更新|请求)(?:は|も)?(?:されません|ありません|行われません)"#)
    private static let state = Pattern(#"(?:has been|was|is|successfully|subscription|membership|plan|you(?:'ve| have)?) cancell?ed|cancell?ed on|(?:turned|switched) off|(?:off|disabled|inactive|已?关闭|已?取消|已停止|未开启|kapali|オフ)$"#)
    private static let supposing = Pattern(#"(?<![a-z])(?:if|when|once|unless|gift|before you)(?![a-z])|如果|如需|若|取消后|关闭后|到期后|赠送|场合|设为|设置为|改为|转为"#), counter = Pattern(#"[(] ?\d+ ?[)]$"#)
    func stops(_ i: Int, firmly: Bool) -> Bool {
        let reads = cells[i].reads
        // “到期不续费（0）”是筛选用的标签页
        if reads.contains(where: { Self.counter.hits($0.text) }) { return false }
        if reads.contains(where: { Self.turned.hits($0.text) && (!firmly || Self.state.hits($0.text)) && !Self.supposing.hits($0.text) }) { return true }
        guard let l = left(i) ?? above(i).flatMap({ gap($0, i) < line * 1.5 ? $0 : nil }), cells[i].raw.count < 14, cells[l].raw.count < 30 else { return false }
        return zip(cells[l].reads, reads).contains { !Self.turned.hits($0.text) && Self.turned.hits($0.text + " " + $1.text) }
    }

    /// “付款周期　季付”：格子里只有一个周期，旁边的标签说的是怎么付
    private func asked(_ i: Int) -> Bool {
        guard cells[i].plain, cells[i].raw.count <= 24 else { return false }
        return [left(i), above(i).flatMap { gap($0, i) < line * 2 ? $0 : nil }].compactMap(\.self).contains { c in cells[c].raw.count <= 40 && cells[c].reads.contains { Self.cadence.hits($0.text) } }
    }

    /// 以前的付款：最近两次的金额一样就用它；日子隔得很匀，就知道周期
    private func history(_ inside: [Int]) -> (amount: Bill.Offer?, offers: [Bill.Offer], cycle: Cycle?) {
        var list: [(day: Day, offer: Bill.Offer)] = []
        for i in inside { for p in cells[i].prices where p.weight == 2 && p.value.sure {
            if let d = ([i] + row(i)).lazy.flatMap({ cells[$0].days }).compactMap({ d in d.value.days.count == 1 && d.value.days[0] <= today ? d.value.days[0] : nil }).first { list.append((d, offer(p.value))) }
        } }
        list.sort { $0.day > $1.day }
        let next = inside.flatMap { cells[$0].days }.first { $0.role == .next && $0.value.days.count == 1 }.map { $0.value.days[0] }
        let days = Self.unique((next.map { [$0] } ?? []) + list.map(\.day)), gaps = zip(days, days.dropFirst()).map { $0 - $1 }
        let kinds: [(Cycle, ClosedRange<Int>)] = [(.weekly, 7...7), (.monthly, 28...31), (.quarterly, 89...92), (.halfYearly, 181...184), (.yearly, 365...366)]
        let cycle = gaps.count >= 2 ? kinds.first { k in gaps.prefix(4).allSatisfy(k.1.contains) }?.0 : nil
        return (list.count >= 2 && list[0].offer == list[1].offer ? list[0].offer : nil, Self.unique(list.prefix(3).map(\.offer)), cycle)
    }

    // MARK: 几个订阅

    /// 页面上并排列着几个订阅时，一个一块地分开。以每个将来的扣款日为中心，从中间最宽的空白处切
    private func split() -> [Set<Int>] {
        let anchors = cells.indices.filter { i in cells[i].days.contains { d in [.next, .renew, .due, .expiry, .trial].contains(d.role) && d.value.days.contains { $0 >= today } } }.sorted { (cells[$0].box.y, cells[$0].box.x) < (cells[$1].box.y, cells[$1].box.x) }
        guard anchors.count > 1 else { return [] }
        // 并排列着的，每个写法都一样；到期日、续费日各写一个的，说的是同一个订阅
        let kinds = anchors.map { i in cells[i].days.first { d in d.value.days.contains { $0 >= today } }?.role }
        guard kinds.contains(where: { k in kinds.filter { $0 == k }.count > 1 }) else { return [] }
        var bands: [[Int]] = []
        for a in anchors { if let k = bands.indices.last, cells[bands[k][0]].box.rowOverlap(cells[a].box) > 0.5 { bands[k].append(a) } else { bands.append([a]) } }
        // 表格里一行有到期日也有扣款日，钱只写着一个：是同一个订阅，留下更像扣款的那个。每块都有自己的价格才左右分
        for k in bands.indices where bands[k].count > 1 {
            let top = bands[k].map { cells[$0].box.y }.min()!, end = bands[k].map { cells[$0].box.bottom }.max()!
            func role(_ i: Int) -> Int { cells[i].days.compactMap(\.role?.rawValue).min() ?? 99 }
            let paid = cells.filter { $0.box.bottom > top - line && $0.box.y < end + line && $0.prices.contains { $0.weight >= 6 } }.count, best = bands[k].map(role).min()!
            if paid < 2, Set(bands[k].map(role)).count > 1 { bands[k] = bands[k].filter { role($0) == best } }
        }
        // 上下切
        let rows = cells.map(\.box).sorted { $0.y < $1.y }
        func cut(_ from: Double, _ to: Double) -> Double {
            var edge = from, best = (gap: -1.0, at: (from + to) / 2)
            for b in rows where b.bottom > from && b.y < to + 1 { if b.y - edge > best.gap, b.y > from { best = (b.y - edge, (b.y + edge) / 2) }; edge = max(edge, b.bottom) }
            return best.at
        }
        let mids = zip(bands, bands.dropFirst()).map { cut(cells[$0[0]].box.bottom, cells[$1[0]].box.y) }
        let tops = bands.indices.map { k in k > 0 ? mids[k - 1] : bands.count > 1 ? cells[bands[0][0]].box.y - (cells[bands[1][0]].box.y - mids[0]) : 0 }
        let ends = bands.indices.map { k in k < mids.count ? mids[k] : bands.count > 1 ? cells[bands[k][0]].box.bottom + (mids[k - 1] - cells[bands[k - 1][0]].box.bottom) : .infinity }
        return bands.indices.flatMap { k -> [Set<Int>] in
            let inside = cells.indices.filter { cells[$0].box.mid > tops[k] && cells[$0].box.mid < ends[k] }
            guard bands[k].count > 1 else { return [Set(inside)] }
            // 左右切
            let sorted = bands[k].sorted { cells[$0].box.x < cells[$1].box.x }, sides = zip(sorted, sorted.dropFirst()).map { a, b -> Double in
                let l = cells[a].box.x, r = cells[b].box.x, boxes = inside.map { cells[$0].box }.filter { $0.right > l && $0.x < r + 1 }.sorted { $0.x < $1.x }
                var edge = l, best = (gap: -1.0, at: (l + r) / 2)
                for b in boxes { if b.x - edge > best.gap, b.x > l { best = (b.x - edge, (b.x + edge) / 2) }; edge = max(edge, b.right) }
                return best.at
            }
            return sorted.indices.map { n in Set(inside.filter { c in let x = cells[c].box.x + cells[c].box.w / 2; return (n == 0 || x > sides[n - 1]) && (n == sides.count || x < sides[n]) }) }
        }
    }

    // MARK: 名字

    private static let payers: Set<String> = ["alipay", "paypal", "stripe", "visa", "mastercard", "wechat"], paidBy = Pattern("payment method|pay with|paid with|card|付款方式|支付方式|扣款方式|缴费方式|支払い?方法|odeme yontemi|zahlungsart|zahlungsmethode|moyen de paiement|metodo de pago")
    private static let address = Pattern(#"https?:/|^.{0,3}?[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}(?:/|$)"#)
    private static let link = Pattern(#"https?:|\.(?:com|net|org|io|dev|app|ai|cn|jp|tw|de|uk)/"#), bare = Pattern(#"^.{0,3}?[a-z0-9-]+(?:\.[a-z0-9-]+)+/[a-z0-9]"#)
    /// 网址，不是产品型号
    private static let site = Pattern(#"\.(?:com|net|org|io|dev|app|ai|cn|co|me|xyz|cloud|example|local|jp|uk|de|tr|tw|hk)(?:/|$)"#)

    /// 浏览器自己的标签页、书签，上面写着别的网站，不能拿来认名字。floor 是它们的下沿，网页从这里开始
    private func chrome() -> (hidden: Set<Int>, floor: Double) {
        let height = cells.map(\.box.bottom).max() ?? 1, top = cells.indices.filter { cells[$0].box.y < max(height * 0.16, line * 8) }
        guard let bar = top.first(where: { i in
            // 地址栏里是网址，上面只会有一排标签页。页面里也会写域名，那上面是网站的大标题
            let b = cells[i].box, over = top.filter { cells[$0].box.y < b.y - line * 0.5 }
            return cells[i].reads.contains { (Self.link.hits($0.text) || Self.bare.hits($0.text) || (Self.site.hits($0.text) && over.isEmpty)) && !$0.text.contains("@") } && !over.contains { cells[$0].box.h > max(b.h, line) * 1.4 || cells[$0].box.y < b.y - line * 4 }
        }) else { return ([], 0) }
        let b = cells[bar].box, under = top.filter { cells[$0].box.y > b.bottom - b.h * 0.3 && cells[$0].box.y < b.bottom + b.h * 2.4 }, first = under.min { cells[$0].box.y < cells[$1].box.y }
        let next = first.map { f in under.filter { cells[$0].box.rowOverlap(cells[f].box) > 0.4 } } ?? []
        var kinds: Set<String> = []
        for i in next { var rest = cells[i].raw; while let hit = brands.find(in: rest), kinds.count < 9 { kinds.insert(hit.brand.key); rest.removeSubrange(hit.range) } }
        // 书签那一行：写着好几家的名字，或者好几个小字排在一起
        let marks = kinds.count > 1 || next.count > 2 && next.allSatisfy { cells[$0].box.h < b.h * 1.3 }
        return (Set(top.filter { cells[$0].box.bottom < b.y + b.h * 0.5 } + (marks ? next : [])), marks ? next.map { cells[$0].box.bottom }.max() ?? b.bottom : b.bottom)
    }
    private static let dull = Pattern(#"^(?:my |your |the |all |manage |current |active )*(?:plans?|packages?|subscriptions?|billing|account|settings|products?|services?|details?|invoices?|payments?|overview|dashboard|membership|orders?|licenses?|usage|general|welcome|home|support|status|active|pricing|history|information|method|summary|cycle|date|due|members?|profile|security|help|name|email|on|off|enabled|disabled|yes|no|paid|unpaid|credit card|and|&|/| )+$|^(?:我的|当前|全部|管理)?(?:已?开启|已?关闭|正常|运行中|生效中|使用中|有效|成功|计划|方案|订阅|订单|账单|帐单|账户|帐户|账号|设置|产品|服务|详情|会员|套餐|续费|自动续费|付款|支付|信息|管理|概览|控制台|首页|中心|个人中心|记录|历史|/| )+$|^(?:アカウント|プラン|お支払い|请求|契约|サブスクリプション|设定|会员|信息|情报|管理| )+$"#)
    private static let model = Pattern(#"^(?=[^ ]*[a-z])(?=[^ ]*[\d.-])[a-z0-9][a-z0-9._-]{5,}$"#), order = Pattern(#"^[a-z]{1,4}-?\d{3,}|\d{4}-\d{4}"#)
    /// 自己也是商店、收款方的：页面上还有别的服务时，订的是那个
    private static let hosts: Set<String> = ["apple", "google", "microsoft"]

    /// 字越大、离金额和日期越近，越可能是名字
    private func pull(_ i: Int, _ spot: Box?) -> Double {
        let size = min(2.5, cells[i].box.h / line), height = max(cells.map(\.box.bottom).max() ?? 1, 1)
        return size + (spot.map { 1.5 * (1 - min(1, abs($0.mid - cells[i].box.mid) / height * 2)) } ?? 0)
    }

    private func brand(_ list: [Int], near spot: Box?, many: Bool) -> (key: String, title: String)? {
        var scores: [String: Double] = [:]
        let height = cells.map(\.box.bottom).max() ?? 1
        for i in list {
            guard let b = brands.find(in: cells[i].raw)?.brand, !Self.payers.contains(b.key), !cells[i].reads.contains(where: { Self.paidBy.hits($0.text) }), left(i).map({ l in cells[l].reads.contains { Self.paidBy.hits($0.text) } }) != true else { continue }
            let c = cells[i], said = c.plain && c.raw.count > (Self.cjk(c.raw) ? 18 : 40)
            // 页面顶上的多半是网站自己的名字；一句话里顺口提到的不太算数
            scores[b.key, default: 0] += pull(i, spot) * (said || c.pitch ? 0.25 : 1) + (c.reads.contains { Self.address.hits($0.text) } ? 2 : 0) + (!many && c.box.y < height * 0.12 && !Self.hosts.contains(b.key) ? 1 : 0)
        }
        if scores.contains(where: { !Self.hosts.contains($0.key) && $0.value > 1 }) { scores = scores.filter { !Self.hosts.contains($0.key) } }
        guard let best = scores.max(by: { $0.value < $1.value }), let top = brands[best.key] else { return nil }
        // 页面顶上写 GitHub，订的是 GitHub Copilot：取更具体的那个
        let finer = scores.keys.compactMap { brands[$0] }.first { $0.key != top.key && $0.title.hasPrefix(top.title + " ") && scores[$0.key]! > best.value * 0.4 }
        return ((finer ?? top).key, (finer ?? top).title)
    }

    /// 不是标签、不是数字、也不是“账单”“我的订阅”这类空话的一行
    private func title(_ list: [Int], near spot: Box?, many: Bool, echo: [Int: Double] = [:]) -> String? {
        let list = list.filter(telling)
        /// 上下两行小字，上面是名字，下面是编号、套餐
        func second(_ i: Int) -> Bool { list.contains { abs(cells[$0].box.x - cells[i].box.x) < line * 1.6 && cells[$0].box.y < cells[i].box.y - line * 0.5 && cells[$0].box.y > cells[i].box.y - line * 2 } }
        func rank(_ i: Int) -> Double { pull(i, spot) - (spot.map { cells[i].box.y > $0.bottom + line ? 1.5 : 0 } ?? 0) + (many ? (echo[i] ?? 0) * 3 - cells[i].box.x / 2000 - (second(i) ? 1 : 0) : 0) }
        return list.max { rank($0) < rank($1) }.map { Self.bare(of: cells[$0].raw) }
    }
    /// 并排四五个一样大的短字，是标签页、菜单
    private func menu(_ i: Int) -> Bool { let all = row(i); return all.count > 2 && all.allSatisfy { cells[$0].plain && brief($0) && abs(cells[$0].box.h - cells[i].box.h) < line * 0.35 } }
    private func telling(_ i: Int) -> Bool {
        let c = cells[i]; guard !menu(i), !c.reads.contains(where: { Self.clock.hits($0.text) }), c.plain, !c.pitch, (2...40).contains(c.raw.count), c.raw.contains(where: \.isLetter), !c.reads.contains(where: { Self.chore.hits($0.text) }), !cells.indices.contains(where: { $0 != i && cells[$0].raw == c.raw }) else { return false }
        return !c.reads.contains { Self.dull.hits(Self.bare(of: $0.text)) || !$0.words.isEmpty || !$0.rhythms.isEmpty || Self.turned.hits($0.text) || Self.paidBy.hits($0.text) || Self.address.hits($0.text) || $0.text.contains("@") }
    }

    /// 并排的几块里，离日期一样远的地方都写着字，那才是名字；侧边栏的菜单对不齐
    private func echoes(_ zones: [Set<Int>]) -> [Int: Double] {
        let spots = zones.map { z in z.sorted().first { i in cells[i].days.contains { d in d.role?.good == true && d.value.days.contains { $0 >= today } } } }
        let names = zones.indices.map { k in spots[k].map { s in zones[k].filter(telling).map { (cell: $0, x: cells[$0].box.x - cells[s].box.x, y: cells[$0].box.mid - cells[s].box.mid) } } ?? [] }
        var list: [Int: Double] = [:]
        for k in zones.indices { for n in names[k] { list[n.cell] = Double(zones.indices.filter { o in o != k && names[o].contains { abs($0.x - n.x) < line && abs($0.y - n.y) < line * 0.5 } }.count) / Double(zones.count - 1) } }
        return list
    }

    private func name(_ bill: inout Bill, _ all: [Int], near: Int?, many: Bool, echo: [Int: Double], frame: (hidden: Set<Int>, floor: Double)) {
        let inside = all.filter { !frame.hidden.contains($0) }, spot = near.map { cells[$0].box }, own = brand(inside, near: spot, many: many)
        if many {
            bill.brand = own?.key; bill.name = title(inside, near: spot, many: true, echo: echo) ?? own?.title ?? ""
        } else if let own {
            bill.brand = own.key; bill.name = own.title
            // 同一家买了几台服务器时，光写商家分不清，带上型号
            if let m = inside.filter({ cells[$0].box.h > line * 1.15 }).map({ cells[$0].raw }).first(where: { let s = Fold.plain($0); return Self.model.hits(s) && !Self.order.hits(s) && !Self.site.hits(s) && brands.find(in: $0) == nil }) { bill.name += " " + m }
        } else if near != nil, let t = letter(inside) ?? written(inside, Self.naming) ?? logo(inside, below: frame.floor) ?? written(inside, Self.plan) ?? title(inside, near: spot, many: false) { bill.name = t }
    }

    /// “商品名称”“サービス名”旁边写着的
    private func written(_ list: [Int], _ label: Pattern) -> String? {
        list.first { i in
            let c = cells[i], s = Self.bare(of: Fold.plain(c.raw))
            guard c.plain, !c.pitch, (2...40).contains(c.raw.count), c.raw.contains(where: \.isLetter), !Self.dull.hits(s), !Self.address.hits(s), !Self.model.hits(s), !Self.chore.hits(s), !Self.tier.hits(s) else { return false }
            return [left(i), above(i).flatMap { gap($0, i) < line * 1.2 ? $0 : nil }].compactMap(\.self).contains { l in cells[l].reads.contains { label.hits(Self.bare(of: $0.text)) } }
        }.map { Self.bare(of: cells[$0].raw) }
    }
    private static let naming = Pattern(#"^(?:product|service|subscription|package|item) name:?$|^(?:urun|hizmet) adi:?$|"# + Fold.plain("^(?:商品|产品|服务|业务|项目|订阅|自动续费)(?:名称?|项目|内容):?$|^(?:サービス|商品)名$"))
    /// 旁边写的是套餐：别处认不出名字时才用
    private static let plan = Pattern(#"^(?:product|service|plan|subscription|package|item)(?: name)?:?$|^(?:urun|hizmet|paket|produkt|tarif|bezeichnung|produit|offre|formule|forfait|producto|servicio|prodotto|produto):?$|"# + Fold.plain("^(?:套餐|会员)(?:名称?|类型)?:?$|^(?:ご)?(?:契约|利用)?(?:中の)?プラン(?:名)?$"))
    /// 光写着“专业版”“Premium”，看不出是什么
    private static let tier = Pattern(#"^(?:pro|plus|premium|basic|standard|starter|team|business|family|individual|personal|enterprise|max|ultra|gold|silver)(?: plan)?$|^.{1,3}(?:版|会员|套餐|プラン)$"#)

    /// 不认识的服务：页面左上角的大字，多半是它的标志
    private func logo(_ list: [Int], below floor: Double) -> String? {
        let list = list.filter { cells[$0].box.y > floor - line * 0.3 }, top = list.map { cells[$0].box.y }.min() ?? 0
        // 大屏幕上网页常常居中，从内容的左边算起，不是从图的左边
        let edge = list.map { cells[$0].box.x }.min() ?? 0, width = (cells.map(\.box.right).max() ?? 1) - edge
        let best = list.filter { i in let c = cells[i]; return c.plain && c.box.y < top + line * 5 && c.box.x - edge < width * 0.25 && c.box.h > line * 0.95 && (2...20).contains(c.raw.count) && c.raw.contains(where: \.isLetter) && !(menu(i) && left(i) != nil) && !c.reads.contains { Self.dull.hits(Self.bare(of: $0.text)) || Self.site.hits($0.text) || Self.chore.hits($0.text) || !$0.words.isEmpty || !$0.rhythms.isEmpty || Self.turned.hits($0.text) } }.min { cells[$0].box.y + cells[$0].box.x * 0.1 < cells[$1].box.y + cells[$1].box.x * 0.1 }
        guard let best else { return nil }
        let s = Self.bare(of: cells[best].raw)
        return s.count < 2 ? nil : s == s.lowercased() ? s.prefix(1).uppercased() + s.dropFirst() : s
    }
    /// 去掉前面的图标和圆点
    private static func bare(of s: String) -> String { String(s.drop { !$0.isLetter && !$0.isNumber }).trimmingCharacters(in: .whitespaces) }
    /// 收据邮件的标题：“Your receipt for Bear Pro”
    private static let mail = Pattern(#"(?:[Rr]eceipt|[Ii]nvoice|[Oo]rder|[Ss]ubscription|[Tt]rial|[Ww]elcome|[Mm]embership) (?:for|to|of|from) ((?:[A-Z][\p{L}\d+.']*)(?: [A-Z][\p{L}\d+.']*){0,2})"#)
    private func letter(_ list: [Int]) -> String? { list.lazy.compactMap { i in Self.mail.first(in: cells[i].raw)?.groups[1] ?? Self.sender.first(in: cells[i].raw)?.groups[1] }.first }
    /// 中文邮件和短信开头的【喜马拉雅】
    private static let sender = Pattern(#"【(?![^】]*(?:提醒|通知|提示|重要|公告|账单|帳單|优惠|活动|订单|验证))([^】]{2,16})】"#)
    /// 按钮、链接、邮箱里的工具栏、表格里的标签，都不是名字
    private static let chore = Pattern(#"[›»→>]$|(?:期限|方式|时间|日期|状态|编号|名称|渠道|周期|金额|号码|类型|说明|明细|详情|规格|配置|地域|系统|内存|带宽)$|(?<![a-z])(?:date|method|status|type|number|id|period|term|frequency|address|details)$|回复|转发|删除|标记为|收件|发件|写信|草稿|垃圾邮件|(?<![a-z])(?:reply|forward|inbox|compose|drafts|spam|unsubscribe|archive|snooze)(?![a-z])"#)
}

private extension Cycle {
    /// 大约多少天，只用来比长短
    var span: Int { count * (unit == .week ? 7 : unit == .month ? 30 : 365) }
}
