import Foundation

/// 一行字里能认出来的东西：金额、日期、周期。都带着在这行字里的位置
struct Price {
    var amount: Decimal
    /// 空着是写了 $、¥ 这类几个国家都在用的符号，mark 记下是哪个
    var currency: String?, mark = ""
    /// 金额后面紧跟着的“/月”“每年”
    var cycle: Cycle?
    /// 后面写着“+ 税”
    var plusTax = false
    /// 写成负数、打了折扣的
    var minus = false
    /// 后面的字说明它不是要扣的那个
    var other = false
    /// 两种读法的数字对得上
    var sure = true
    var range: NSRange
}

struct Moment {
    /// 1/8 这样分不清月和日的，两种都列着，月在前的放第一个
    var days: [Day]
    /// 没写年份
    var yearless = false
    /// “12 天后”“每月 15 号”，从今天推算出来的
    var counted = false
    var slash = false
    /// “每月 31 日”里的 31
    var monthDay: Int?
    /// “从几号到几号”里的头和尾
    var start = false, end = false
    var sure = true
    var range: NSRange
}

struct Rhythm {
    var cycle: Cycle
    /// 说的是多久付一次钱，不是套餐叫什么
    var billing: Bool
    var range: NSRange
}

enum Facts {
    // MARK: 金额

    private static let codes = "usd|eur|gbp|jpy|cny|rmb|try|tl|hkd|twd|ntd|cad|aud|nzd|sgd|krw|inr|thb|myr|rm|vnd|php|idr|rp|chf|sek|nok|dkk|pln|zl|czk|kc|huf|ft|ron|lei|uah|ils|aed|sar|brl|mxn|ars|clp|cop|zar|ngn|egp|rub|kr"
    private static let signs = #"us\$|hk\$|nt\$|ca\$|au\$|nz\$|mx\$|sg\$|r\$|c\$|a\$|s\$|\$|€|£|¥|₺|₩|₹|฿|₫|₱|₽|₴|₪|₦"#
    private static let after = Fold.plain("日元|日圆|円|圆|美元|美金|人民币|港币|港元|欧元|英镑|里拉|新台币|台币|加元|加币|澳元|澳币|新元|韩元|元|块|ドル|ユーロ|ポンド") + "|euros?|dollars?|pounds?|lira"
    private static let number = #"\d{1,3}(?:[.,' ]\d{3})+(?:[.,] ?\d{1,2})?|\d+(?:[.,] ?\d{1,2})?"#
    private static let named = Fold.plain("人民币|新台币|台币|港币|美元|日元|欧元|英镑")
    private static let money = Pattern(#"(?:(?<![a-z\d])((?:"# + codes + #")(?![a-z])|"# + named + #") ?)?(?:(?<![a-z\d.])((?:"# + signs + #") ?))?(?<![\d.,])("# + number + #")(?!\d|[.,][\da-z]?\d)(?: ?("# + signs + #")(?! ?\d))?(?: ?(?:("# + codes + #")(?![a-z])|("# + after + #")))?"#)
    private static let known: [String: String] = [
        "us$": "USD", "hk$": "HKD", "nt$": "TWD", "ca$": "CAD", "c$": "CAD", "au$": "AUD", "a$": "AUD", "nz$": "NZD", "mx$": "MXN", "sg$": "SGD", "s$": "SGD", "r$": "BRL",
        "€": "EUR", "£": "GBP", "₺": "TRY", "₩": "KRW", "₹": "INR", "฿": "THB", "₫": "VND", "₱": "PHP", "₽": "RUB", "₴": "UAH", "₪": "ILS", "₦": "NGN",
        "rmb": "CNY", "tl": "TRY", "ntd": "TWD", "rm": "MYR", "rp": "IDR", "zl": "PLN", "kc": "CZK", "ft": "HUF", "lei": "RON",
        "日元": "JPY", "日圆": "JPY", "円": "JPY", "圆": "JPY", "美元": "USD", "美金": "USD", "人民币": "CNY", "港币": "HKD", "港元": "HKD", "欧元": "EUR", "英镑": "GBP", "里拉": "TRY", "新台币": "TWD", "台币": "TWD",
        "加元": "CAD", "加币": "CAD", "澳元": "AUD", "澳币": "AUD", "新元": "SGD", "韩元": "KRW", "ドル": "USD", "ユーロ": "EUR", "ポンド": "GBP", "euro": "EUR", "euros": "EUR", "pound": "GBP", "pounds": "GBP", "lira": "TRY", "dollar": "USD", "dollars": "USD",
    ]
    private static let tax = Pattern(#"^ ?(?:\+|plus|excl(?:uding|\.)?|before|zzgl\.?|hors|ohne|不含|未含|另加)? ?(?:applicable )?(?:tax(?:es)?|vat|gst|mwst\.?|tva|iva|kdv|税)\b"#), included = Pattern(#"^ ?\(? ?(?:incl|inc\b|含税|税込|税别|inkl|ttc|dahil)"#)
    private static let taxed = Pattern(#"\+|plus|excl|before|zzgl|hors|ohne|不含|未含|另加|税别|税抜"#)

    private static let other = Pattern(#"^ ?(?:起(?![息始])|yerine(?![a-z])|~|から|(?:/ ?)?[a-z]{0,6}'?[dt][ae]n (?:baslayan|itibaren))"#), before = Pattern(#"(?<![a-z])(?:from|starting at|starts at|as low as|ab|des|a partir de|desde|instead of|statt|au lieu de) ?(?:only |just |nur )?$"#)

    static func prices(in s: String, avoiding days: [Moment]) -> [Price] {
        let text = s as NSString
        return money.all(in: s).compactMap { m in
            let g = m.groups, sign = g[2].trimmingCharacters(in: .whitespaces), signs = [g[1], g[5], g[6], sign, g[4]].filter { !$0.isEmpty }
            guard !signs.isEmpty, !days.contains(where: { NSIntersectionRange($0.range, m.range).length > 0 }), let value = amount(g[3]) else { return nil }
            let end = NSMaxRange(m.range), rest = text.substring(from: end), lead = text.substring(to: m.range.location)
            // “20 GB”“50% off” 里的不是钱；“kr”“$” 前面贴着减号的是退款或优惠
            if g[5] == "ft" || g[5] == "kr", signs.count == 1, rest.first?.isLetter == true { return nil }
            var p = Price(amount: value, range: m.range)
            p.currency = signs.lazy.compactMap { known[$0] ?? ($0.count == 3 && $0.allSatisfy(\.isLetter) && $0.first!.isASCII ? $0.uppercased() : nil) }.first
            if p.currency == nil { p.mark = signs.contains("$") ? "$" : signs.contains("¥") ? "¥" : signs.contains("kr") ? "kr" : signs.contains("元") || signs.contains("块") ? "元" : signs[0] }
            p.minus = lead.hasSuffix("-") && !(lead.dropLast().last?.isNumber ?? false) && !(lead.hasSuffix(" -") && lead.dropLast(2).last?.isNumber == true)
            p.cycle = unit(after: rest) ?? unit(before: lead)
            // “¥24 起”“99 TL yerine”：起步价，或者被换掉的旧价
            p.other = other.hits(rest) || before.hits(lead)
            p.plusTax = taxed.hits(String(rest.prefix(14))) && tax.hits(rest)
            return p
        }
    }

    /// 1,299.00、1.299,00、1 299,00、1'299.00 都是一千两百九十九。逗号或点后面正好三位的，算千分位
    static func amount(_ raw: String) -> Decimal? {
        let s = raw.replacingOccurrences(of: ". ", with: ".").replacingOccurrences(of: ", ", with: ",").replacingOccurrences(of: " ", with: "").replacingOccurrences(of: "'", with: "")
        guard let cut = s.lastIndex(where: { $0 == "." || $0 == "," }) else { return s.count <= 9 ? Decimal(string: s, locale: Money.plain) : nil }
        let tail = s[s.index(after: cut)...], head = s[..<cut].filter(\.isNumber)
        if tail.count == 3 { return head.first == "0" ? nil : Decimal(string: head + tail, locale: Money.plain) }
        return head.count <= 9 ? Decimal(string: head + "." + tail, locale: Money.plain) : nil
    }

    // MARK: 日期

    private static let names: [(Int, String)] = [
        (1, "january|januar[iy]?|janv(?:ier)?|jan|ocak|oca|enero|ene|janeiro|gennaio|gen"), (2, "february|februar[iy]?|febrero|febbraio|feb|fevrier|fevereiro|fevr?|subat|sub"), (3, "march|marzo?|maerz|mart|mars|marco|maart|mar|mrt"),
        (4, "april|aprile|avril|avr|abril|abr|apr|nisan|nis"), (5, "may|mai|mayis|mayo|maio|maggio|mag|mei"), (6, "june|juni|juin|junio|junho|jun|haziran|haz|giugno|giu"), (7, "july|juli|juillet|juil|julio|julho|jul|temmuz|tem|luglio|lug"),
        (8, "august|augustus|aug|agustos|agu|aout|agosto|ago"), (9, "september|septembre|septiembre|setembro|settembre|sept|sep|set|eylul|eyl"), (10, "october|oktober|octobre|octubre|outubro|ottobre|oct|okt|out|ott|ekim|eki"),
        (11, "november|novembre|noviembre|novembro|nov|kasim|kas"), (12, "december|dezember|decembre|diciembre|dezembro|dicembre|dec|dez|dic|aralik|ara"),
    ]
    private static let month = "(" + names.map(\.1).joined(separator: "|") + ")"
    private static let whole = names.map { ($0.0, Pattern("^(?:" + $0.1 + ")$")) }
    private static func number(of month: String) -> Int? { whole.first { $0.1.hits(month) }?.0 }

    private static let ymd = Pattern(#"(?<!\d)(20\d\d) ?[-/.年] ?(\d{1,2}) ?[-/.月] ?(\d{1,2})(?!\d)(?: ?日)?"#)
    private static let mdy = Pattern("(?<![a-z])" + month + #"\.? ?(\d{1,2})(?:st|nd|rd|th)?(?: ?, ?| )(20\d\d)(?!\d)"#)
    private static let dmy = Pattern(#"(?<!\d)(\d{1,2})(?:st|nd|rd|th|er|\.|º)? ?(?:de |of )?"# + month + #"\.?,? ?(?:de |del )?(20\d\d)(?!\d)"#)
    private static let digits = Pattern(#"(?<![\d./-])(\d{1,2}) ?([./-]) ?(\d{1,2}) ?\2 ?(20\d\d|\d\d)(?![\d/]|[.-]\d)"#)
    private static let md = Pattern("(?<![a-z])" + month + #"\.? ?(\d{1,2})(?:st|nd|rd|th)?(?![\d:]|[.,]\d|,? ?20\d\d)"#), dm = Pattern(#"(?<![\d.,/:-])(\d{1,2})(?:st|nd|rd|th|\.)? ?(?:de |of )?"# + month + #"(?![a-z]|\.?,? ?(?:de |del )?20\d\d)"#), cjk = Pattern(#"(?<![年\d])(\d{1,2}) ?月 ?(\d{1,2}) ?日"#)
    private static let later = Pattern(#"(?<![a-z])in (\d{1,3}) days?(?![a-z])|(?<!\d)(\d{1,3}) ?(?:天|日)(?:之?后|後)|(?:还有|还剩|剩余|剩|あと) ?(\d{1,3}) ?(?:天|日)|(\d{1,3}) gun (?:sonra|kaldi)|(?<![a-z])(\d{1,3}) days? (?:left|remaining|from now)"#)
    private static let monthly = Pattern(#"每个?月 ?(\d{1,2}) ?[日号]|毎月 ?(\d{1,2}) ?日|(?<![a-z])(?:on|every) (?:the )?(\d{1,2})(?:st|nd|rd|th) (?:day )?(?:of (?:each|every|the) month|every month|monthly)|(?<![a-z])every month on the (\d{1,2})(?:st|nd|rd|th)"#)

    static func moments(in s: String, today: Day) -> [Moment] {
        var found: [Moment] = []
        func add(_ range: NSRange, _ days: [Day?], _ set: (inout Moment) -> Void = { _ in }) {
            let days = days.compactMap(\.self); guard !days.isEmpty, !found.contains(where: { NSIntersectionRange($0.range, range).length > 0 }) else { return }
            var m = Moment(days: days.count == 2 && days[0] == days[1] ? [days[0]] : days, range: range); set(&m); found.append(m)
        }
        func date(_ y: Int?, _ m: Int?, _ d: Int?) -> Day? { guard let y, let m, let d, (2000...2060).contains(y), (1...12).contains(m), d >= 1, d <= Day.length(ofMonth: m, in: y) else { return nil }; return Day(y, m, d) }
        /// 没写年份的，取今天或之后最近的那天
        func coming(_ m: Int?, _ d: Int?) -> Day? { guard let m, let d else { return nil }; return [0, 1].lazy.compactMap { date(today.parts.year + $0, m, d) }.first { $0 >= today } }
        for m in ymd.all(in: s) { let g = m.groups.map { Int($0) }; add(m.range, [date(g[1], g[2], g[3])]) }
        for m in mdy.all(in: s) { add(m.range, [date(Int(m.groups[3]), number(of: m.groups[1]), Int(m.groups[2]))]) }
        for m in dmy.all(in: s) { add(m.range, [date(Int(m.groups[3]), number(of: m.groups[2]), Int(m.groups[1]))]) }
        for m in digits.all(in: s) {
            let a = Int(m.groups[1]), b = Int(m.groups[3]), y = Int(m.groups[4]).map { $0 < 100 ? 2000 + $0 : $0 }
            // 用点隔开的总是日在前；斜杠和短横，美国月在前，别处日在前
            add(m.range, m.groups[2] == "." ? [date(y, b, a)] : [date(y, a, b), date(y, b, a)]) { $0.slash = m.groups[2] != "." }
        }
        for m in cjk.all(in: s) { add(m.range, [coming(Int(m.groups[1]), Int(m.groups[2]))]) { $0.yearless = true } }
        for m in md.all(in: s) { add(m.range, [coming(number(of: m.groups[1]), Int(m.groups[2]))]) { $0.yearless = true } }
        for m in dm.all(in: s) { add(m.range, [coming(number(of: m.groups[2]), Int(m.groups[1]))]) { $0.yearless = true } }
        for m in later.all(in: s) { if let n = m.groups.dropFirst().compactMap({ Int($0) }).first, n < 800 { add(m.range, [today + n]) { $0.counted = true } } }
        for m in monthly.all(in: s) {
            if let d = m.groups.dropFirst().compactMap({ Int($0) }).first, (1...31).contains(d) { let p = today.parts, this = Day.clamped(p.year, p.month, d); add(m.range, [this < today ? .clamped(p.year, p.month + 1, d) : this]) { $0.counted = true; $0.monthDay = d } }
        }
        return found.sorted { $0.range.location < $1.range.location }
    }

    // MARK: 周期

    private static let units: [(Cycle, String)] = [
        (.halfYearly, #"semi-? ?annual(?:ly)?|half-? ?year(?:ly)?|bi-?annual(?:ly)?|(?:6|six)[ -]months?|halbjahr\w*|semestr\w+|(?:6|alti) ay\w*|6 mois|6 meses|[每毎]?半年[付度]?|[6六] ?个月|6 ?[かヶケカ]月"#),
        (.quarterly, #"quarter(?:ly|s)?|(?:3|three)[ -]months?|vierteljahr\w*|quartal\w*|trimestr\w+|(?:3|uc) ay\w*|3 mois|3 meses|kwartaal|[每毎]?季度?[付费]?|包季|[3三] ?个月|3 ?[かヶケカ]月|四半期"#),
        (.yearly, #"annual(?:ly)?|annum|(?<!new )year(?:ly)?|yr|(?:12|twelve)[ -]months?|yil(?:lik)?|jahr(?:e|es|lich\w*)?|par an|/ ?ans?|1 an|un an|chaque annee|annee|annuel\w*|ano|anual\w*|anno|annual[ei]|jaar(?:lijks)?|(?:12|on iki) ay\w*|[每毎一包按1] ?年|年[付费度额間]|年払い?|12 ?个月|十二个月|12 ?[かヶケカ]月"#),
        (.monthly, #"month(?:ly)?|mo|mth|aylik|ay|monat(?:lich\w*)?|mois|mensuel\w*|al mes|por mes|cada mes|un mes|1 mes|/ ?mes|mensual\w*|mensal\w*|mese|mensile|maand(?:elijks)?|[每毎]个?月|月[付费额々]|月払い?|[包按] ?月|1 ?个月"#),
        (.weekly, #"week(?:ly)?|wk|hafta(?:lik)?|woche|wochentlich\w*|semaine|semana(?:l)?|settiman\w+|[每毎][周週]|周[付费]|按周"#),
    ]
    private static let spans: [(Cycle, Pattern)] = units.map { cycle, source in
        // 前半段是拉丁字母的写法，后半段是中文日文的
        let parts = source.split(separator: "|", omittingEmptySubsequences: true), latin = parts.filter { $0.unicodeScalars.allSatisfy { $0.value < 0x2E80 } }, han = parts.filter { !$0.unicodeScalars.allSatisfy { $0.value < 0x2E80 } }
        return (cycle, Pattern(words: latin.joined(separator: "|"), han.joined(separator: "|")))
    }
    private static let counts = ["two": 2, "other": 2, "second": 2, "three": 3, "third": 3, "four": 4, "six": 6, "twelve": 12, "zwei": 2, "drei": 3, "vier": 4, "sechs": 6, "deux": 2, "trois": 3, "quatre": 4, "dos": 2, "tres": 3, "cuatro": 4, "seis": 6, "iki": 2, "uc": 3, "dort": 4, "alti": 6, "due": 2, "tre": 3, "quattro": 4, "sei": 6, "二": 2, "两": 2, "三": 3, "四": 4, "六": 6, "十二": 12]
    private static let every = Pattern(#"(?<![a-z])(?:every|each|per|/|alle|her|tous les|cada|ogni) ?(\d{1,2}|"# + counts.keys.filter { $0.first!.isASCII }.sorted().joined(separator: "|") + #")[ -]?(month|mo|year|yr|week|ay|yil|hafta|monat|jahr|woche|mois|an|semaine|mes|ano|mese|anno)[a-z]*|(?:每|毎) ?(\d{1,2}|十二|[二两三四六]) ?(个?月|[かヶケカ]月|年|周|週)|(?:/|(?<=\D) ) ?(\d{1,2}) ?(ay|个月|months?|[かヶケカ]月|years?|年)"#)
    /// 金额后面隔着的 “/”“per”“每”
    private static let joint = Pattern(#"^[ *]*(?:\((?:税[込别抜]|incl[^)]*|含税)\))? ?(?:/|per |a |an |for (?:another|one|1|a|the next) |each |every |par |pro |im |al |por |il |je |p\.|each)? ?"#), slashed = Pattern(#"^ ?/ ?(月|年|季|周|半年|m|y|q)(?![a-z])"#)

    static func rhythms(in s: String, avoiding days: [Moment]) -> [Rhythm] {
        let text = s as NSString
        var list: [Rhythm] = []
        func add(_ c: Cycle, _ r: NSRange) { if !days.contains(where: { NSIntersectionRange($0.range, r).length > 0 }), !list.contains(where: { NSIntersectionRange($0.range, r).length > 0 }) { list.append(Rhythm(cycle: c, billing: false, range: r)) } }
        // “包年包月”是预付的统称，不是周期
        for m in both.all(in: s) { list.append(Rhythm(cycle: .monthly, billing: false, range: m.range)) }
        for m in every.all(in: s) { let g = m.groups.filter { !$0.isEmpty }; if g.count >= 3, let n = Int(g[1]) ?? counts[g[1]], n > 0 { add(span(n, g[2]), m.range) } }
        for (cycle, pattern) in spans { for m in pattern.all(in: s) { add(cycle, m.range) } }
        list.removeAll { r in
            let before = text.substring(to: r.range.location), own = text.substring(with: r.range)
            return both.hits(own) || bygone.hits(before) || (passing.hits(before) && !manner.hits(own))
        }
        for i in list.indices {
            let r = list[i].range, before = text.substring(to: r.location), rest = text.substring(from: NSMaxRange(r)), own = text.substring(with: r)
            list[i].billing = paying.hits(before) || paid.hits(rest) || Self.own.hits(own) || (cjkPay.hits(before) && Fold.plain(own).count <= 3)
        }
        return list.sorted { $0.range.location < $1.range.location }
    }
    private static let both = Pattern("包年包月|包月包年|年付月付|月付年付|monthly(?:/| or | and )(?:annual(?:ly)?|yearly)|(?:annual|yearly)(?:/| or | and )monthly")
    /// “这个月”“去年”“头一年”说的是日子，不是多久付一次；“下一笔月付”是
    private static let passing = Pattern(#"(?<![a-z])(?:this|current|next|first|rest of the|diesen?|ce|este|bu) $"#)
    /// 以前那笔是怎么付的，管不着下一笔
    private static let bygone = Pattern(#"(?<![a-z])(?:last|past|previous|earlier this|letzte[nrs]?|vorherige[nrs]?|dernier|derniere|ultim[oa]|gecen|onceki) $"#)
    private static let manner = Pattern(#"(?:ly|annual[ei]?|lich\w*|lik|uel\w*|ual\w*|nsal\w*|nsile|lijks|iel\w*|nal[ei]?)$"#)
    private static let paying = Pattern(#"(?<![a-z])(?:billed|bills?|paid|pay|payable|charged|invoiced|renew(?:s|ed|ing)?|facture\w*|factur\w*|cobr\w*|zahl\w*|fatturat\w*)(?: [a-z$€£\d.,]+){0,2} ?$"#)
    private static let paid = Pattern(#"^(?: olarak)? ?(?:billing|billed(?! (?:annual|year|quarter|month|week|every|once|semi|bi))|payments?|renewals?|charges?|invoic\w+|installments?|abgerechnet|zahl\w*|abrechnung|faturalandir\w*|odeme\w*|abbuchung)"#), own = Pattern(#"^(?:每?(?:半年|[月季年周])付|[月年]払い?|[包按] ?[月季年周])$"#), cjkPay = Pattern(#"(?:连续|自动续费|按)$"#)

    private static func span(_ n: Int, _ unit: String) -> Cycle {
        let year = Pattern("^(?:y|jahr|an|ano|anno|年)").hits(unit), week = Pattern("^(?:w|hafta|sem|周|週)").hits(unit)
        return year ? Cycle(n, .year) : week ? Cycle(n, .week) : n == 12 ? .yearly : Cycle(n, .month)
    }

    /// 金额前面紧挨着的周期：“每年 NT$650”“月額 600 円”“每 3 个月扣费 45 元”“billed annually at $96”
    static func unit(before lead: String) -> Cycle? { rhythms(in: lead, avoiding: []).last.flatMap { tail.hits((lead as NSString).substring(from: NSMaxRange($0.range))) ? $0.cycle : nil } }
    private static let tail = Pattern("^[ :]*(?:仅需|只需|只要|约|共|扣款|扣费|收取|自动扣款|费用|费|价格|料金|は|が|の|会费|会员费|利用料|fee|price|cost|total|payment|amount|at|-| )*[ :]*(?:约|仅)?$")

    /// 金额后面紧跟着的周期：“/月”“per month”“/ 3 ay”“每年”
    static func unit(after rest: String) -> Cycle? {
        if let m = slashed.first(in: rest) { return ["月": .monthly, "m": .monthly, "年": .yearly, "y": .yearly, "季": .quarterly, "q": .quarterly, "周": .weekly, "半年": .halfYearly][m.groups[1]] }
        guard let j = joint.first(in: rest) else { return nil }
        let r = rhythms(in: rest, avoiding: []).first
        return r.flatMap { $0.range.location <= j.range.length ? $0.cycle : nil }
    }
}
