import Foundation

/// 从账单页上认出来的一个订阅。没把握的都空着，让人自己填
public struct Bill: Codable, Equatable, Sendable {
    /// cycle 只在几个金额的周期不一样时才写：选了哪个，周期就跟着哪个
    public struct Offer: Codable, Hashable, Sendable { public var amount: Decimal, currency: String?, cycle: Cycle? = nil }
    public var name = "", brand: String?
    public var amount: Decimal?, currency: String?, cycle: Cycle?, day: Day?
    /// 写着“每月 31 日”的，记住原来是几号：2 月只有 28 天，3 月还要回到 31 号
    public var monthDay: Int?
    /// day 是试用到期、第一次扣款的日子
    public var trial = false
    /// 页面上写着不会再自动扣款
    public var stopped = false
    /// 有两三个都像、分不出哪个对的，让人点
    public var amounts: [Offer] = [], days: [Day] = []
    /// 页面上写着用哪张卡付。看不出是哪种卡的，只能拿去和存过的对
    public var cards: [Card] = []

    public init() {}
    public var isEmpty: Bool { amount == nil && day == nil && amounts.isEmpty && days.isEmpty && !stopped }

    /// 页面上只有一个订阅就返回一个，并排列着几个就都返回，什么都没看出来返回空
    public static func read(_ scan: Scan, today: Day, brands: Brands) -> [Bill] { Page(scan, today: today, brands: brands).bills() }
}

/// 金额和日期旁边的字，说明它是什么
enum Word: Int, CaseIterable {
    /// 下次扣款、续订、试用到期、应付、到期、出账、价格、合计；后面四种出现就说明不是要找的：过去的、只付一次的、不相干的、税
    case next, renew, trial, due, expiry, statement, price, total, past, once, aside, tax
    /// 说的是接下来要扣的钱
    var ahead: Bool { self == .next || self == .renew }

    var good: Bool { rawValue < Word.past.rawValue }

    static let table: [(Word, Pattern)] = [
        (.next, Pattern(words: #"next (?:[a-z]+ ){0,2}(?:payments?|bill(?:ing)?|charges?|invoice|renewal|debit|order|instal+ment|date|cycle|collection|withdrawal|deduction|transaction)(?: date)?|next due(?: date)?|upcoming (?:payment|invoice|charge|bill|renewal)|(?:will|to|you'll) be (?:automatically )?(?:charged|billed|debited|collected|deducted|taken|withdrawn|processed)|(?:we'll|we will|will) (?:automatically )?(?:charge|bill|debit|collect)|we (?:collect|take|charge|debit)|auto-?pay|scheduled (?:for|on)|billing date|charge(?:d|s)? (?:on|automatically)|sonraki (?:odeme|fatura|cekim|yenile|tahsil|ucret|otomatik|taksit|kez|sefer)[a-z]*(?: tarihi)?|tahsil edil[a-z]*|ucretlendiril[a-z]*|cekilecek[a-z]*|nachste[rsn]? (?:automatische[a-z]* )?(?:zahlung|abrechnung|rechnung|abbuchung|belastung|verlangerung|lastschrift|rate|beitrag|falligkeit|einzug)[a-z]*|abgebucht|eingezogen|prochain[a-z]* (?:paiement|prelevement|factur|renouvellement|echeance|debit|date|reglement|cotisation)[a-z]*|sera (?:preleve|facture|debite)[a-z]*|proxim[oa]s? (?:pago|cobro|factura|renova|cargo|vencimiento|fecha|cuota|pagamento|cobranca|fatura|debito|data|mensalidade)[a-z]*|cobrara|prossim[oa] (?:pagament|addebit|fattur|rinnov|data|scadenz|rata)[a-z]*|volgende (?:betaling|factuur|afschrijving|incasso|verlenging)[a-z]*"#,
            #"下(?:一)?(?:次|期|个月|个周期|周期)(?!备份|运行|执行|登录|同步|重置|检查|抽奖|计划(?!扣|付|续))(?:的)?(?:自动)?(?:扣款|扣费|续费|续订|付款|支付|账单|帐单|收费|结算|计费|出账|缴费|还款|更新|收取)?(?:日期?|时间|金额)?|扣[款费](?!方式|账|渠道|失败|规则|记录|成功|说明|协议|服务|顺序|商户|前|后|提醒|通知)(?:日期?|时间|金额)?|预计扣款?|计划扣款?|(?:将|会)(?:于|在|自动|从)[^,。]{0,12}?(?:扣款|扣费|扣除|收取|扣取|代扣)|收取|扣取|次回(?:の)?(?:ご|お)*(?:請求|支払い?|更新|決済|課金|引き?落とし)?(?:予定)?(?:日|金額|額)?|[請清]求(?:予定)?日|[請清]求(?:され|いた|し)|決済(?:予定)?日|支払い?(?:予定)?日|引き?落とし日"#)),
        (.renew, Pattern(words: #"(?:auto(?:matically)?[- ]?)?renew(?:s|al|ing|ed)?(?: date| price| amount| fee)?|recurring (?:amount|payment|charge|price)|continues? at|then|after(?:wards| that| the trial| trial)?|yenile(?:n|me|ir)[a-z]*|verlanger[a-z]+|danach|renouvel[a-z]+|puis|renueva[a-z]*|renovacion|renovara|despues|renova(?:cao|r)?[a-z]*|depois|rinnov[a-z]+|poi|verleng[a-z]+"#,
            #"(?:自动)?续(?:费|订|约|期)(?:日期?|时间|价格?|金额|费用)?|(?:将|会)(?:于|在|自动|从)|预计(?:将)?(?:于|在)|次[年月]起|第二年起|之后每|自動更新日?|更新(?:日|予定日?|料金?)|以降|その後|(?:体験|お試し|トライアル)(?:期間)?(?:の)?終了後"#)),
        (.trial, Pattern(words: #"(?:free )?trial(?: period)?(?: will)?(?: ends?| expires?| ending)?(?: on)?|deneme(?: [a-z]+)?|probe(?:zeit|abo|monat)[a-z]*|(?:periode d')?essai(?: gratuit)?|prueba(?: gratuita)?|teste gratis|periodo de teste|prova gratuita|proef[a-z]+"#, #"(?:免费)?试用(?:期)?(?:结束|到期|截止)?|免费(?:体验|使用)?期|体验期|免费体验|無料(?:体験|トライアル|期間)|トライアル|お試し"#)),
        (.due, Pattern(words: #"(?:payment |amount |invoice )?(?:is )?due(?: date| on| by)?|payable (?:on|by)|son odeme tarihi|vade[a-z]*|fallig[a-z]*|echeance"#, #"付款截止|缴费截止|截止(?:日期?|时间)|应付(?:日期?|金额|款)?|待支付|付款日期?|付款期限|支払い?期限|振替日"#)),
        (.expiry, Pattern(words: #"expir[a-z]+(?: date| on)?|valid (?:until|through|thru|till|to)|(?:access|active|available|paid) (?:up )?(?:until|through|till|to)|(?:ends?|ending)(?: on)?|until|through|bitis(?: [a-z]+)?|sona er[a-z]+|gecerlilik(?: [a-z]+)?|lauft|ablauf[a-z]*|gultig bis|endet|valable jusqu[a-z']*|jusqu[a-z']*|vence|vencimiento|caduca|valid[oa] hasta|hasta|scad[a-z]+|verloopt|geldig tot"#, #"到期(?:日期?|时间)?|有效期(?:至|到|截止|限)?|(?:使用|会员|服务|权益|套餐)(?:期限|截止(?:日期?|时间)?)|失效|过期|满期|有効期限|満了日?|終了日|まで"#)),
        (.statement, Pattern(words: #"statement(?: date)?|closing date"#, #"出账日期?|账单日|締め日"#)),
        (.price, Pattern(words: #"pric(?:e|ing)|costs?|fee|amount|rate|charge|billed|paying|fiyat[a-z]*|ucret[a-z]*|tutar[a-z]*|preis[a-z]*|betrag|kosten|gebuhr|prix|montant|tarif|cout|precio|importe|monto|cuota|preco|valor|prezzo|importo|costo|prijs|bedrag"#, #"价格?|费用|金额|资费|月费|年费|售价|单价|收费|料金|月額|年額|価格|金額|会費"#)),
        (.total, Pattern(words: #"(?:grand )?total|toplam[a-z]*|gesamt[a-z]*|summe|totaal|totale"#, #"合计|总计|总额|共计|総額"#)),
        (.past, Pattern(words: #"last (?:payment|bill[a-z]*|charged?|invoice|paid)(?: date)?|previous[a-z]*|paid(?! (?:monthly|annual|yearly|quarterly|weekly|every|each|per))(?: on)?|since|registered|registration(?: date)?|created|creation|started?(?: on| date)?|purchased?(?: on| date)?|ordered|order date|joined|activated|activation|subscribed|invoice date|(?<!be )issued?(?: date)?|period|son odeme|baslangic[a-z]*|kayit[a-z]*|olusturul[a-z]*|fatura tarihi|letzte[a-z]* [a-z]+|[a-z]*beginn|seit|rechnungsdatum|dernier[a-z]* [a-z]+|depuis|debut|ultim[oa] [a-z]+|desde|inicio"#,
            #"上(?:一)?[次期](?:扣款|扣费|付款|支付|账单|续费|缴费)?(?:日期?|时间|金额)?|已[付扣]|已支付|已扣款|注册|创建|开通|购买|下单|订购|成立|生效|激活|加入|开始|起始|账单日期|前回|登録日|開始日|契約日|加入日|購入日|発行日"#)),
        (.once, Pattern(words: #"(?:due )?(?:today|now)(?:'s)?|first (?:payment|month|year|bill|invoice|charge|\d+ [a-z]+)|initial|set-?up|one[- ]time|introductory|bugun|ilk (?:ay|odeme|yil)|heute|erste[a-z]* [a-z]+|einmalig|aujourd'hui|premier[a-z]* [a-z]+|hoy|primer[a-z]* [a-z]+"#, #"今[日天]|本次|首[次年月期单]|一次性|初装|当前支付|初回|初月|本日|今回|初期費用"#)),
        (.aside, Pattern(words: #"balance|credits?|wallet|discount[a-z]*|sav(?:e|ings?)|saved(?! (?:payment|card|credit|debit|method))|off|equivalent|equals|works out|starts? (?:at|from)|starting (?:at|from)|as low as|instead of|coupon|promo[a-z]*|offers?|sale|deal|refund[a-z]*|rewards?|earn[a-z]*|gift|referral|deposit|sub-?total|usage|used|limits?|budget|quota|spend[a-z]*|spent|reset[a-z]*|commitment[a-z]*|contract|maintenance|was|originally|regular(?:ly)?|shipping|overage|upgrade|bakiye|indirim[a-z]*|iade|kota|kupon|guthaben|rabatt[a-z]*|gutschein|erstattung|zwischensumme|verbrauch|solde|remise|reduction|remboursement|sous-total|saldo|descuento|reembolso|per (?:seat|user|member|editor|gb|million|token)"#,
            #"余额|抵扣|优惠|立减|折扣?|已省|节省|券|红包|返现|退款|小计|用量|已用|已使用|消费|限额|预算|配额|额度|重置|原价|划线价|日常价|门市价|押金|积分|流量|合同|活动|促销|限时|升级|补差|相当于|折合|平均每?|低至|残高|割引|クーポン|返金|小計|使用量|上限|リセット|通常価格|キャンペーン|ポイント"#)),
        (.tax, Pattern(words: #"(?<!(?:incl|inkl|inc|including|include|includes|dahil) )(?<!(?:incl|inkl|inc)\. )(?:sales )?tax(?:es)?|vat|gst|hst|mwst|tva|iva|kdv(?! dahil)"#, "(?<!含)税(?!込|别|別|抜|后|後|前)")),
    ]
}

/// 一种读法读出来的一行字，和里面能认出来的东西
struct Reading {
    struct Hit { let word: Word, range: NSRange }
    let text: String
    var words: [Hit] = [], prices: [Price] = [], moments: [Moment] = [], rhythms: [Rhythm] = []
    /// 一句话在哪里断开
    private var cuts: [Int] = [], stops: [Int] = []
    private static let marks = Pattern(#"[;,。、!?|·•()]|\.(?= |$)| [-/~] |(?<![a-z])(?:then|and then|puis|danach|poi)(?![a-z])|相当于|折合"#)

    init(_ text: String, today: Day) {
        self.text = text
        moments = Facts.moments(in: text, today: today); prices = Facts.prices(in: text, avoiding: moments); rhythms = Facts.rhythms(in: text, avoiding: moments)
        let facts = moments.map(\.range) + prices.map(\.range)
        var all = Word.table.flatMap { w, p in p.all(in: text).map { Hit(word: w, range: $0.range) } }
        // “sub-total” 里的 total、“next due date” 里的 due，都归更长的那个
        all.sort { $0.range.length > $1.range.length }
        for h in all where !words.contains(where: { NSIntersectionRange($0.range, h.range).length > 0 }) { words.append(h) }
        words.sort { $0.range.location < $1.range.location }
        // “12 月 5 日 - 1 月 5 日”：前一个是开始，后一个才是结束
        for (a, b) in zip(moments.indices, moments.indices.dropFirst()) where moments[a].days[0] < moments[b].days[0] {
            let from = NSMaxRange(moments[a].range), to = moments[b].range.location
            if to > from, to - from <= 9, Self.span.hits((text as NSString).substring(with: NSRange(location: from, length: to - from))) { moments[a].start = true; moments[b].end = true }
        }
        cuts = Self.marks.all(in: text).map(\.range.location).filter { c in !facts.contains { NSLocationInRange(c, $0) } }
        stops = Self.stop.all(in: text).map(\.range.location).filter { c in !facts.contains { NSLocationInRange(c, $0) } }
    }

    /// 半句里没说清的，看整句：“从 1 月 14 日起，你的订阅会自动续费”
    private func sentence(_ r: NSRange) -> NSRange {
        let from = stops.last { $0 < r.location } ?? 0, to = stops.first { $0 >= NSMaxRange(r) } ?? (text as NSString).length
        return NSRange(location: from, length: to - from)
    }
    private static let stop = Pattern(#"[。!?|·•]|\.(?= |$)"#)
    private static let span = Pattern(#"^ ?(?:-|~|to|through|thru|until|till|bis|au|al|ile|至|到|から|->|→|>) ?$"#)

    /// 这个位置所在的那半句
    func clause(_ r: NSRange) -> NSRange {
        let from = cuts.last { $0 < r.location } ?? 0, to = cuts.first { $0 >= NSMaxRange(r) } ?? (text as NSString).length
        return NSRange(location: from, length: to - from)
    }
    /// 日子后面紧跟着“开始”“开通”“扣款成功”的，说的是已经有过的事
    func began(_ r: NSRange) -> Bool { Self.did.hits((text as NSString).substring(from: NSMaxRange(r))) }
    private static let did = Pattern(#"^ ?(?:\d{1,2}:\d{2}(?::\d{2})? ?)?(?:に|から|より)?(?:开始|开通|生效|加入|登录|购入|购买|创建|(?:扣款|扣费|支付|付款|续费)成功)"#)

    /// 说明这个数的词：先看前面离得最近的，一路往前都是好词就取分量最重的；前面没有再看后面。后面的“+ 税”不算
    func role(_ r: NSRange) -> Word? { role(r, in: clause(r)) ?? { let w = role(r, in: sentence(r)); return w?.ahead == true ? w : nil }() }
    private func role(_ r: NSRange, in c: NSRange) -> Word? {
        let near = words.filter { NSIntersectionRange($0.range, c).length > 0 && NSIntersectionRange($0.range, r).length == 0 }
        return Self.best(near.filter { $0.range.location < r.location }.reversed().map(\.word)) ?? Self.best(near.filter { $0.range.location > r.location && $0.word != .tax }.map(\.word))
    }
    /// 离得最近的不是好词，就是它；是好词，一直看到不好的词为止，取最靠前的一种。
    /// “金额”“合计”这种什么都能说的，前面带着“首次”“优惠”就听前面的
    static func best(_ list: [Word]) -> Word? {
        guard let first = list.first else { return nil }
        guard first.good else { return first }
        let kind = list.prefix { $0.good }, top = kind.min { $0.rawValue < $1.rawValue }!
        // “承诺期 9 月 9 日续签”“优惠券 3 月到期”说的也不是扣款
        guard let other = list.dropFirst(kind.count).first, [.price, .total].contains(top) ? other != .tax : [.renew, .expiry].contains(top) && other == .aside else { return top }
        return other
    }
    /// 整行当标签看时，说的是什么
    var label: Word? { Self.best(words.reversed().map(\.word)) }
}
