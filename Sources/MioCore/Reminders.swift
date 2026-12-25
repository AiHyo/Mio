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
    /// 提醒到哪一天了。算出来时就定下，等它送到的工夫改了提醒时间、换了时区，也不会记错
    public let reached: Day?

    public init(subscription: UUID, charge: Charge, date: Date, reached: Day? = nil) { self.subscription = subscription; self.charge = charge; self.date = date; self.reached = reached }
}

/// 系统通知已经弹过的一条：哪个订阅、哪一期、什么时候弹的
public struct Shown: Hashable, Sendable {
    public let id: UUID, due: Day, at: Date
    public init(id: UUID, due: Day, at: Date) { self.id = id; self.due = due; self.at = at }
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

    /// 那一天的提醒时刻。夜里不打扰时，太早的等到八点半，太晚的提前到十一点之前，总归是同一天
    private func morning(_ day: Day) -> Date {
        day.date(atMinute: !quiet ? remindAt : remindAt >= Quiet.start ? Quiet.start - 1 : max(remindAt, Quiet.end), in: zone)
    }

    /// 某一期还没送到的提醒时刻，已经处理或正在“稍后”的不算
    private func moments(_ s: Subscription, _ charge: Charge) -> [Date] {
        guard s.ended == nil, s.handled != charge.day, s.paid != charge.day else { return [] }
        let told = s.told.flatMap { $0.due == charge.day ? $0.on : nil }
        let regular = s.leads.map { charge.day - $0 }.filter { d in told.map { d > $0 } ?? true }.map(morning).filter { $0 > s.since }
        guard let snooze = s.snooze, snooze.due == charge.day else { return regular }
        return regular.filter { $0 > snooze.until } + [snooze.until]
    }

    private func reminder(_ s: Subscription, _ charge: Charge, _ date: Date) -> Reminder {
        Reminder(subscription: s.id, charge: charge, date: date, reached: s.leads.map { charge.day - $0 }.filter { morning($0) <= date }.max())
    }

    /// 现在该弹出的提醒，每个订阅最多一条。已经过了扣款日的不补。
    public func due(_ all: [Subscription], now: Date) -> [Reminder] {
        let today = Day(now, in: zone)
        return all.compactMap { s in
            let charge = s.next(from: today)
            return moments(s, charge).filter { $0 <= now }.max().map { reminder(s, charge, $0) }
        }.sorted { ($0.charge.day, $0.date) < ($1.charge.day, $1.date) }
    }

    /// 该弹的里面，系统通知已经替我们弹过的。之后又到了新的提醒日，就不算
    public func covered(_ due: [Reminder], by shown: [Shown]) -> [Reminder] {
        due.filter { r in shown.contains { $0.id == r.subscription && $0.due == r.charge.day && $0.at >= r.date } }
    }

    /// 送到了：记下这一期提醒到哪一天，到点的“稍后”也用掉了。日期已经改过的，旧提醒不算数。
    /// popped 是弹出来的那一天：补弹的是前几天的，当天晚些时候本来还有一条，就不用再弹了
    public func tell(_ s: inout Subscription, _ r: Reminder, now: Date, popped: Day? = nil) {
        guard s.next(from: Day(now, in: zone)).day == r.charge.day else { return }
        let days = popped.map { p in s.leads.map { r.charge.day - $0 }.filter { $0 <= p } } ?? []
        if let reached = (days + [r.reached].compactMap { $0 }).max(), s.told.map({ $0.due != r.charge.day || $0.on < reached }) ?? true { s.told = .init(due: r.charge.day, on: reached) }
        if let z = s.snooze, z.due == r.charge.day, z.until <= r.date { s.snooze = nil }
    }

    /// 之后的提醒，按时间排好，同一时刻的放在一起。看一年多，年付的也排得进来
    public func upcoming(_ all: [Subscription], after now: Date, days: Int = 400, limit: Int = 60) -> [(date: Date, items: [Reminder])] {
        let today = Day(now, in: zone), end = today + days
        var groups: [Date: [Reminder]] = [:]
        for s in all where s.ended == nil {
            var charge = s.next(from: today)
            while charge.day - max(0, s.longestLead) <= end {
                for date in Set(moments(s, charge)) where date > now { groups[date, default: []].append(reminder(s, charge, date)) }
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

    /// 从今天算到第 days - 1 天，每一笔分别计入，周付可能有四五笔。已经付过的那期不算
    public static func upcoming(_ all: [Subscription], today: Day, days: Int = 30) -> [Total] {
        add(all.lazy.filter { $0.ended == nil }.flatMap { s in
            var out: [(Decimal, String)] = [], charge = s.coming(from: today)
            while charge.day - today < days { out.append((s.amount, s.currency)); charge = s.charge(charge.index + 1) }
            return out
        })
    }

    public static func yearly(_ all: some Sequence<Subscription>) -> [Total] { add(all.map { ($0.perYear, $0.currency) }) }
}
