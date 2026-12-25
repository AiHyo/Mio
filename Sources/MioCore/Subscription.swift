import Foundation

/// 多久扣一次
public struct Cycle: Hashable, Codable, Sendable {
    public enum Unit: String, Codable, Sendable, CaseIterable { case week, month, year }
    public var count: Int
    public var unit: Unit

    public init(_ count: Int, _ unit: Unit) { self.count = max(1, count); self.unit = unit }

    public static let weekly = Cycle(1, .week), monthly = Cycle(1, .month), quarterly = Cycle(3, .month)
    public static let halfYearly = Cycle(6, .month), yearly = Cycle(1, .year)
    public static let presets = [monthly, quarterly, halfYearly, yearly]

    /// 第几期的日子。始终从最初的日期推算，所以 1 月 31 日之后是 2 月 28 日，再下一期回到 3 月 31 日。
    /// monthDay 是用户最初选的几号，当月没有这一天时才取月底。
    public func day(_ index: Int, from anchor: Day, monthDay: Int? = nil) -> Day {
        if unit == .week { return anchor + index * count * 7 }
        let p = anchor.parts
        return .clamped(p.year, p.month + index * count * (unit == .year ? 12 : 1), monthDay ?? p.day)
    }

    public var shortestDays: Int {
        switch unit { case .week: 7 * count; case .month: 28 * count; case .year: 365 * count }
    }

    public func perYear(_ amount: Decimal) -> Decimal {
        let times: Decimal = switch unit { case .week: 52; case .month: 12; case .year: 1 }
        return amount * times / Decimal(count)
    }

    /// 设置里默认提前天数用的键
    public var key: String {
        switch self {
        case .monthly: "month"
        case .quarterly: "quarter"
        case .halfYearly: "half"
        case .yearly: "year"
        default: "other"
        }
    }
}

public struct Subscription: Identifiable, Hashable, Sendable {
    public struct Snooze: Hashable, Codable, Sendable {
        public var due: Day
        public var until: Date
        public init(due: Day, until: Date) { self.due = due; self.until = until }
    }

    /// 某一期已经提醒到哪一天。按日历日记，换时区、改时钟都不会重复，也不会漏。
    public struct Told: Hashable, Codable, Sendable {
        public var due: Day
        public var on: Day
        public init(due: Day, on: Day) { self.due = due; self.on = on }
    }

    public var id = UUID()
    public var name = ""
    /// 内置图标的键
    public var icon: String?
    public var amount: Decimal = 0
    public var currency = "USD"
    public var cycle = Cycle.monthly
    /// 用户填的那个扣款日，之后每一期都从它推算
    public var anchor: Day
    /// 最初选的是几号。只有改过周期、起点落在被截短的月底时才需要另外记。
    public var monthDay: Int?
    /// 试用中：anchor 既是试用到期日，也是首次扣款日
    public var trial = false
    /// 提前几天提醒
    public var leads: [Int] = []
    /// 用哪张卡付
    public var card: Card.ID?
    public var group = ""
    /// 点过“知道了”的那一期
    public var handled: Day?
    /// 已经付过钱的那一期：不再提醒，也不再算进合计
    public var paid: Day?
    public var snooze: Snooze?
    public var told: Told?
    /// 标记为已退订的日期
    public var ended: Day?
    /// 新建、改日期或重新启用的时间。更早的提醒不补发。
    public var since = Date.distantPast

    public init(name: String = "", amount: Decimal = 0, currency: String = "USD", cycle: Cycle = .monthly, anchor: Day, leads: [Int] = []) {
        self.name = name; self.amount = amount; self.currency = currency; self.cycle = cycle; self.anchor = anchor; self.leads = leads
    }
}

extension Subscription: Codable {
    private enum Key: String, CodingKey { case id, name, icon, amount, currency, cycle, anchor, monthDay, trial, leads, card, group, handled, paid, snooze, told, ended, since }

    /// 除了日期都可以缺，旧文件和手改过的文件也读得进来。离谱的数字收到合理范围，免得后面一算就崩
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        anchor = try c.decode(Day.self, forKey: .anchor)
        id = try c.decodeIfPresent(UUID.self, forKey: .id) ?? UUID()
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        let money = Decimal(string: try c.decodeIfPresent(String.self, forKey: .amount) ?? "0", locale: Money.plain) ?? 0
        amount = money.isFinite && money > 0 ? money : 0
        currency = try c.decodeIfPresent(String.self, forKey: .currency) ?? "USD"
        let raw = try c.decodeIfPresent(Cycle.self, forKey: .cycle) ?? .monthly
        cycle = Cycle(min(raw.count, 99), raw.unit)
        monthDay = try c.decodeIfPresent(Int.self, forKey: .monthDay).flatMap { (1...31).contains($0) ? $0 : nil }
        trial = try c.decodeIfPresent(Bool.self, forKey: .trial) ?? false
        leads = Set(try c.decodeIfPresent([Int].self, forKey: .leads) ?? []).filter { $0 >= 0 && allows(lead: $0) }.sorted(by: >)
        card = try c.decodeIfPresent(String.self, forKey: .card).flatMap(UUID.init(uuidString:))
        group = try c.decodeIfPresent(String.self, forKey: .group) ?? ""
        handled = try c.decodeIfPresent(Day.self, forKey: .handled)
        paid = try c.decodeIfPresent(Day.self, forKey: .paid)
        snooze = try c.decodeIfPresent(Snooze.self, forKey: .snooze)
        told = try c.decodeIfPresent(Told.self, forKey: .told)
        ended = try c.decodeIfPresent(Day.self, forKey: .ended)
        since = try c.decodeIfPresent(Date.self, forKey: .since) ?? .distantPast
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Key.self)
        try c.encode(id, forKey: .id); try c.encode(name, forKey: .name); try c.encodeIfPresent(icon, forKey: .icon)
        try c.encode(NSDecimalNumber(decimal: amount).description(withLocale: Money.plain), forKey: .amount)
        try c.encode(currency, forKey: .currency); try c.encode(cycle, forKey: .cycle); try c.encode(anchor, forKey: .anchor)
        try c.encodeIfPresent(monthDay, forKey: .monthDay); try c.encode(trial, forKey: .trial); try c.encode(leads, forKey: .leads); try c.encodeIfPresent(card, forKey: .card); try c.encode(group, forKey: .group)
        try c.encodeIfPresent(handled, forKey: .handled); try c.encodeIfPresent(paid, forKey: .paid); try c.encodeIfPresent(snooze, forKey: .snooze); try c.encodeIfPresent(told, forKey: .told); try c.encodeIfPresent(ended, forKey: .ended)
        if since != .distantPast { try c.encode(since, forKey: .since) }
    }
}

/// 某一期扣款
public struct Charge: Hashable, Sendable {
    public let index: Int
    public let day: Day
    /// 这一天是试用到期，而不是普通续费
    public let trialEnd: Bool
}

public enum Status: Hashable, Sendable {
    /// 该处理了，标红
    case due(Charge)
    /// 还没到提醒的日子
    case waiting(Charge)
    /// 这一期点过“知道了”
    case handled(Charge)
    /// 这一期已经付过钱，等的是下一期
    case paid(Charge, next: Charge)
    /// 过了预计扣款日还没处理，保留 7 天
    case passed(Charge, next: Charge)
    case ended(Day)

    public var charge: Charge? {
        switch self { case .due(let c), .waiting(let c), .handled(let c), .paid(_, let c), .passed(_, let c): c; case .ended: nil }
    }
    public var isDue: Bool { if case .due = self { true } else { false } }
}

extension Subscription {
    public static let passedDays = 7

    public func charge(_ index: Int) -> Charge {
        Charge(index: index, day: cycle.day(index, from: anchor, monthDay: monthDay), trialEnd: trial && index == 0)
    }

    /// 第一个不早于某天的扣款日
    public func next(from day: Day) -> Charge {
        guard anchor < day else { return charge(0) }
        // 先估一个不会超过的期数，再往后数一两步
        let longest = switch cycle.unit { case .week: 7 * cycle.count; case .month: 31 * cycle.count; case .year: 366 * cycle.count }
        var k = (day - anchor) / longest
        while charge(k).day < day { k += 1 }
        return charge(k)
    }

    /// 下一次要付的。这一期付过了，就是再下一期
    public func coming(from today: Day) -> Charge { let next = next(from: today); return next.day == paid ? charge(next.index + 1) : next }

    /// 现在能标成“已付”的那一期。离扣款还远的不给标：人说的多半是刚过去的那一期，标错了，下一期就漏提醒。
    /// 上一期刚标过的，等到该提醒了、或者就在扣款当天，才问下一期。due 是提醒上写明的那一期，只认它，不看远近
    public func payable(on today: Day, due: Day? = nil) -> Charge? {
        let status = status(on: today)
        let charge: Charge? = switch status {
        case .passed(let last, _): last
        case .due(let c), .handled(let c), .waiting(let c): !c.trialEnd && (due != nil || c.day - today <= min(30, cycle.shortestDays / 2) && (status.isDue || c.day == today || settled(on: today) == nil)) ? c : nil
        case .paid, .ended: nil
        }
        return due == nil || due == charge?.day ? charge : nil
    }

    /// 已经标成“已付”、还能撤销的那一期：就是这一期，或者刚过去七天之内的
    public func settled(on today: Day) -> Charge? {
        guard ended == nil, let paid else { return nil }
        let next = next(from: today)
        if next.day == paid { return next }
        guard next.index > 0, today - paid <= Self.passedDays else { return nil }
        let last = charge(next.index - 1)
        return last.day == paid ? last : nil
    }

    /// 约好的“稍后”先留着：付过了就不会再响，万一撤销，还照原来的提醒
    public mutating func pay(_ charge: Charge) { paid = charge.day }

    public var longestLead: Int { leads.max() ?? -1 }

    public func status(on today: Day) -> Status {
        if let ended { return .ended(ended) }
        let next = next(from: today)
        if next.day == paid { return .paid(next, next: charge(next.index + 1)) }
        if next.day - today <= longestLead { return handled == next.day ? .handled(next) : .due(next) }
        if handled == next.day { return .handled(next) }
        if next.index > 0, !leads.isEmpty {
            let last = charge(next.index - 1)
            if last.day != handled, last.day != paid, today - last.day <= Self.passedDays, last.day >= Day(since, in: .gmt) - 1 { return .passed(last, next: next) }
        }
        return .waiting(next)
    }

    public var perYear: Decimal { cycle.perYear(amount) }

    /// 提前天数必须小于扣款间隔，这样同一时间只有一期待处理
    public func allows(lead: Int) -> Bool { lead < cycle.shortestDays }

    public var isComplete: Bool { !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && amount > 0 }

    /// 改了日期：从新日期重新推算，旧的确认和稍后都作废
    public mutating func setDate(_ day: Day, now: Date) {
        anchor = day; monthDay = nil; paid = nil
        restart(now: now)
    }

    /// 改了周期：下一次扣款日不变，从那天开始按新周期走
    public mutating func setCycle(_ new: Cycle, today: Day, now: Date) {
        rebase(on: today)
        cycle = new
        leads = leads.filter(allows); paid = nil
        restart(now: now)
    }

    /// 打开试用后，下一个日期就是试用到期日
    public mutating func setTrial(_ on: Bool, today: Day, now: Date) {
        rebase(on: today)
        trial = on; paid = nil
        restart(now: now)
    }

    /// 重新启用：过去的扣款日顺延到下一个未来的日期
    public mutating func revive(now: Date) {
        ended = nil
        restart(now: now)
    }

    /// 试用早就转成正常扣款了：当普通订阅看。提醒天数还是试用默认值的，换成 paid。
    /// 刚过扣款日的 7 天里还要显示“已过预计扣款日”，先不动。日期始终不改，电脑的时钟一时走错，也不会丢了原来的日子。
    public mutating func graduate(on today: Day, from trialLeads: [Int], to paid: [Int]) -> Bool {
        guard trial, ended == nil, next(from: today).index > 0 else { return false }
        if case .passed = status(on: today) { return false }
        trial = false
        if leads == trialLeads { leads = paid }
        return true
    }

    /// 把起点挪到下一次扣款日，同时记住最初选的是几号。按周算的没有“几号”，以下一次的日子为准
    private mutating func rebase(on today: Day) {
        let next = coming(from: today)
        guard next.index > 0 else { return }
        let original = cycle.unit == .week ? next.day.parts.day : monthDay ?? anchor.parts.day
        anchor = next.day
        monthDay = original == next.day.parts.day ? nil : original
        trial = false
    }

    private mutating func restart(now: Date) { handled = nil; snooze = nil; told = nil; since = now }
}
