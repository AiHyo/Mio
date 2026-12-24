import Foundation

/// 夜间 23:00 到次日 8:30 不弹出
public enum Quiet {
    public static let start = 23 * 60, end = 8 * 60 + 30

    public static func contains(_ date: Date, in zone: TimeZone) -> Bool {
        let minute = Clock.minute(of: date, in: zone)
        return minute >= start || minute < end
    }

    /// 落在夜间的顺延到早上，其他时间不变
    public static func after(_ date: Date, in zone: TimeZone) -> Date {
        guard contains(date, in: zone) else { return date }
        let day = Day(date, in: zone)
        return (Clock.minute(of: date, in: zone) >= start ? day + 1 : day).date(atMinute: end, in: zone)
    }
}

public enum Clock {
    /// 当地时间从零点起的分钟数
    public static func minute(of date: Date, in zone: TimeZone) -> Int {
        let local = date.timeIntervalSince1970 + Double(zone.secondsFromGMT(for: date))
        return Int((local - (local / 86_400).rounded(.down) * 86_400) / 60)
    }
}

/// 一条该弹出的提醒
public struct Reminder: Hashable, Sendable {
    public let subscription: UUID
    public let charge: Charge
    public let date: Date

    public init(subscription: UUID, charge: Charge, date: Date) { self.subscription = subscription; self.charge = charge; self.date = date }
}

public enum Later: Hashable, Sendable { case twoHours, tomorrow }

/// 什么时候提醒、提醒什么。只算，不计时，也不弹通知。
public struct ReminderPlan: Sendable {
    public var remindAt: Int
    public var quiet: Bool
    public var zone: TimeZone

    public init(remindAt: Int = 9 * 60, quiet: Bool = true, zone: TimeZone = .current) {
        self.remindAt = remindAt; self.quiet = quiet; self.zone = zone
    }

    /// 那一天的提醒时刻，落在夜间的顺延到早上
    private func morning(_ day: Day) -> Date {
        let date = day.date(atMinute: remindAt, in: zone)
        return quiet ? Quiet.after(date, in: zone) : date
    }

    /// 某一期的所有提醒时刻，已经处理或正在“稍后”的不算
    private func moments(_ s: Subscription, _ charge: Charge) -> [Date] {
        guard s.ended == nil, s.handled != charge.day else { return [] }
        let regular = s.leads.map { morning(charge.day - $0) }.filter { $0 > s.since }
        guard let snooze = s.snooze, snooze.due == charge.day else { return regular }
        return regular.filter { $0 > snooze.until } + [snooze.until]
    }

    /// 从 last 到 now 之间该弹出的提醒，每个订阅最多一条。已经过了扣款日的不补。
    public func due(_ all: [Subscription], after last: Date, now: Date) -> [Reminder] {
        let today = Day(now, in: zone)
        return all.compactMap { s in
            let charge = s.next(from: today)
            guard let date = moments(s, charge).filter({ $0 > last && $0 <= now }).max() else { return nil }
            return Reminder(subscription: s.id, charge: charge, date: date)
        }.sorted { ($0.charge.day, $0.date) < ($1.charge.day, $1.date) }
    }

    /// 之后的提醒，按时间排好，同一时刻的放在一起
    public func upcoming(_ all: [Subscription], after now: Date, days: Int = 62, limit: Int = 60) -> [(date: Date, items: [Reminder])] {
        let today = Day(now, in: zone), end = today + days
        var groups: [Date: [Reminder]] = [:]
        for s in all where s.ended == nil {
            var charge = s.next(from: today)
            while charge.day - max(0, s.longestLead) <= end {
                for date in Set(moments(s, charge)) where date > now { groups[date, default: []].append(Reminder(subscription: s.id, charge: charge, date: date)) }
                charge = s.charge(charge.index + 1)
            }
        }
        return groups.sorted { $0.key < $1.key }.prefix(limit).map { ($0.key, $0.value.sorted { $0.charge.day < $1.charge.day }) }
    }

    /// “稍后”能选的时间。只给扣款日之前的；当天扣款的，只给当天之内的。
    public func laterOptions(_ charge: Charge, now: Date) -> [(Later, Date)] {
        let today = Day(now, in: zone)
        func ok(_ date: Date) -> Bool {
            let day = Day(date, in: zone)
            return day < charge.day || (day == charge.day && today == charge.day)
        }
        let soon = Date(timeIntervalSince1970: ((now.timeIntervalSince1970 + 7_200) / 60).rounded(.down) * 60)
        let options: [(Later, Date)] = [
            (.twoHours, quiet ? Quiet.after(soon, in: zone) : soon),
            (.tomorrow, morning(today + 1)),
        ]
        return options.filter { ok($0.1) }
    }
}

public struct Total: Hashable, Sendable {
    public let currency: String
    public let amount: Decimal
}

public enum Ledger {
    /// 各币种分开合计，不换算。美元排第一，其余按金额从大到小。
    public static func add(_ items: some Sequence<(Decimal, String)>) -> [Total] {
        var sums: [String: Decimal] = [:]
        for (amount, currency) in items { sums[currency, default: 0] += amount }
        return sums.map { Total(currency: $0.key, amount: $0.value) }.sorted {
            ($0.currency == "USD" ? 0 : 1, -$0.amount, $0.currency) < ($1.currency == "USD" ? 0 : 1, -$1.amount, $1.currency)
        }
    }

    /// 从今天算到第 days - 1 天，每一笔分别计入，周付可能有四五笔
    public static func upcoming(_ all: [Subscription], today: Day, days: Int = 30) -> [Total] {
        add(all.lazy.filter { $0.ended == nil }.flatMap { s in
            var out: [(Decimal, String)] = [], charge = s.next(from: today)
            while charge.day - today < days { out.append((s.amount, s.currency)); charge = s.charge(charge.index + 1) }
            return out
        })
    }

    public static func yearly(_ all: some Sequence<Subscription>) -> [Total] { add(all.map { ($0.perYear, $0.currency) }) }
}
