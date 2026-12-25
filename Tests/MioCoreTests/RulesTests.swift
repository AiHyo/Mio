import Foundation
import Testing
@testable import MioCore

let tokyo = TimeZone(identifier: "Asia/Tokyo")!, newYork = TimeZone(identifier: "America/New_York")!, shanghai = TimeZone(identifier: "Asia/Shanghai")!
func at(_ day: Day, _ h: Int, _ m: Int = 0, _ zone: TimeZone = shanghai) -> Date { day.date(atMinute: h * 60 + m, in: zone) }
func sub(_ name: String, _ amount: Decimal, _ currency: String, _ cycle: Cycle, _ day: Day) -> Subscription {
    Subscription(name: name, amount: amount, currency: currency, cycle: cycle, anchor: day, leads: [3, 1])
}
func sub(_ name: String, _ amount: Decimal, _ day: Day) -> Subscription { sub(name, amount, "USD", .monthly, day) }
func sub(_ day: Day, leads: [Int] = [3, 1]) -> Subscription { sub("测试", cycle: .monthly, day, leads: leads) }
func sub(cycle: Cycle, _ day: Day) -> Subscription { sub("测试", cycle: cycle, day) }
func sub(_ name: String, cycle: Cycle = .monthly, _ day: Day, leads: [Int] = [3, 1]) -> Subscription {
    Subscription(name: name, amount: 10, cycle: cycle, anchor: day, leads: leads)
}

@Suite struct 日期 {
    @Test func 与系统日历一致() {
        var c = Calendar(identifier: .gregorian); c.timeZone = .gmt
        for n in stride(from: -40_000, to: 60_000, by: 37) {
            let day = Day(number: n), date = Date(timeIntervalSince1970: Double(n) * 86_400), p = day.parts
            let q = c.dateComponents([.year, .month, .day, .weekday], from: date)
            #expect(p.year == q.year && p.month == q.month && p.day == q.day && day.weekday == q.weekday! - 1)
            #expect(Day(p.year, p.month, p.day) == day && Day(iso: day.iso) == day)
        }
    }

    @Test func 月底从最初的日期推算() {
        let start = Day(2027, 1, 31)
        #expect((0...5).map { Cycle.monthly.day($0, from: start).iso } == ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30", "2027-05-31", "2027-06-30"])
        #expect(Cycle.quarterly.day(1, from: Day(2026, 11, 30)) == Day(2027, 2, 28))
        #expect(Cycle.quarterly.day(2, from: Day(2026, 11, 30)) == Day(2027, 5, 30))
    }

    @Test func 闰年() {
        let leap = Day(2028, 2, 29)
        #expect((1...4).map { Cycle.yearly.day($0, from: leap).iso } == ["2029-02-28", "2030-02-28", "2031-02-28", "2032-02-29"])
        #expect(Day.length(ofMonth: 2, in: 2100) == 28 && Day.length(ofMonth: 2, in: 2000) == 29)
        #expect(Day(iso: "2027-02-29") == nil && Day(iso: "2027-13-01") == nil && Day(iso: "乱写") == nil)
    }

    @Test func 下一期永远不早于今天() {
        for cycle in [Cycle.weekly, .monthly, .quarterly, .halfYearly, .yearly, Cycle(2, .week), Cycle(5, .month), Cycle(3, .year)] {
            let s = sub(cycle: cycle, Day(2024, 1, 31))
            for n in stride(from: 0, to: 4000, by: 13) {
                let today = Day(2024, 1, 31) + n, next = s.next(from: today)
                #expect(next.day >= today && (next.index == 0 || s.charge(next.index - 1).day < today))
            }
        }
    }

    @Test func 夏令时前后都是上午九点() {
        // 纽约 2027-03-14 拨快一小时，2027-11-07 拨慢一小时
        for d in [Day(2027, 3, 13), Day(2027, 3, 14), Day(2027, 3, 15), Day(2027, 11, 6), Day(2027, 11, 7), Day(2027, 11, 8)] {
            let nine = d.date(atMinute: 540, in: newYork)
            #expect(Clock.minute(of: nine, in: newYork) == 540 && Day(nine, in: newYork) == d)
        }
        // 拨快那天没有两点半，往后顺延，不能提前
        #expect(Clock.minute(of: Day(2027, 3, 14).date(atMinute: 150, in: newYork), in: newYork) == 210)
        #expect(Clock.minute(of: Day(2027, 3, 28).date(atMinute: 90, in: TimeZone(identifier: "Europe/London")!), in: TimeZone(identifier: "Europe/London")!) == 150)
    }
}

@Suite struct 状态 {
    let today = Day(2026, 12, 24)

    @Test func 到提醒日才标红() {
        let s = sub(Day(2026, 12, 27))
        #expect(!s.status(on: today - 1).isDue)
        #expect(s.status(on: today).isDue && s.status(on: Day(2026, 12, 27)).isDue)
        #expect(!s.status(on: Day(2026, 12, 28)).isDue)
    }

    @Test func 知道了只影响这一期() {
        var s = sub(Day(2026, 12, 25))
        s.handled = Day(2026, 12, 25)
        #expect(s.status(on: today) == .handled(s.charge(0)))
        #expect(s.status(on: Day(2026, 12, 26)) == .waiting(s.charge(1)))
        #expect(s.status(on: Day(2027, 1, 22)).isDue)
    }

    @Test func 这期已付_直接看下一期() {
        var s = sub(Day(2026, 12, 29)); let next = s.charge(1)
        #expect(s.payable(on: today) == s.charge(0))
        s.pay(s.charge(0))
        #expect(s.status(on: today) == .paid(s.charge(0), next: next) && s.coming(from: today) == next && s.payable(on: today) == nil)
        #expect(!s.status(on: Day(2026, 12, 28)).isDue && !s.status(on: Day(2026, 12, 29)).isDue)
        // 过了这一天就和平常一样，一月照常提醒
        #expect(s.status(on: Day(2026, 12, 30)) == .waiting(next) && s.status(on: Day(2027, 1, 26)).isDue)
        #expect(Ledger.upcoming([s], today: today).isEmpty && Ledger.upcoming([s], today: Day(2026, 12, 31)) == [Total(currency: "USD", amount: 10)])
        #expect(Ledger.yearly([s]) == [Total(currency: "USD", amount: 120)])
        let plan = ReminderPlan(zone: shanghai)
        #expect(plan.due([s], now: at(Day(2026, 12, 28), 10)).isEmpty && plan.upcoming([s], after: at(today, 8)).first?.date == at(Day(2027, 1, 26), 9))
    }

    @Test func 扣款失败后才付的_标的是过去那一期() {
        var s = sub(Day(2026, 12, 20))
        #expect(s.status(on: today) == .passed(s.charge(0), next: s.charge(1)) && s.payable(on: today) == s.charge(0))
        s.pay(s.charge(0))
        #expect(s.status(on: today) == .waiting(s.charge(1)) && s.coming(from: today) == s.charge(1))
    }

    @Test func 标错了能撤销() {
        // 过了扣款日才付的，那一期七天内都能撤销；约好的“稍后”还在
        var s = sub(Day(2026, 12, 20)); s.snooze = .init(due: Day(2027, 1, 20), until: at(Day(2027, 1, 18), 20)); s.pay(s.charge(0))
        #expect(s.settled(on: today) == s.charge(0) && s.settled(on: Day(2026, 12, 27)) != nil && s.settled(on: Day(2026, 12, 28)) == nil)
        s.pay(s.charge(1)); let plan = ReminderPlan(zone: shanghai), late = at(Day(2027, 1, 19), 10)
        #expect(s.settled(on: Day(2027, 1, 19)) == s.charge(1) && plan.due([s], now: late).isEmpty); s.paid = nil; #expect(plan.due([s], now: late).count == 1)
        // 周付的刚补付完上一期，先不问下一期，等到了提醒的日子再问
        var w = sub("周付", cycle: .weekly, Day(2026, 12, 20), leads: [1]); w.pay(w.charge(0))
        #expect(w.payable(on: today) == nil && w.settled(on: today) == w.charge(0) && w.payable(on: Day(2026, 12, 26)) == w.charge(1))
        // 没设提醒的，等到扣款当天
        w.leads = []; #expect(w.payable(on: Day(2026, 12, 26)) == nil && w.payable(on: Day(2026, 12, 27)) == w.charge(1))
    }

    @Test func 离扣款还远的不给标_免得标错一期() {
        // 刚扣过，下一期还有一个月：人说的“付过了”是刚过去的那一期
        #expect(sub(Day(2027, 1, 23)).payable(on: today) == nil && sub(Day(2027, 1, 7)).payable(on: today) != nil)
        #expect(sub(cycle: .yearly, Day(2027, 1, 23)).payable(on: today) != nil && sub(cycle: .yearly, Day(2027, 1, 24)).payable(on: today) == nil)
        #expect(sub(cycle: .weekly, Day(2026, 12, 30)).payable(on: today) == nil && sub(cycle: .weekly, Day(2026, 12, 27)).payable(on: today) != nil)
        // 提醒上写明是哪一期的，不看远近，但只认那一期
        let far = sub(Day(2027, 1, 23)); #expect(far.payable(on: today, due: Day(2027, 1, 23)) == far.charge(0) && far.payable(on: today, due: Day(2026, 12, 23)) == nil)
        // 试用还没开始付钱，退订了的不用付
        var trial = sub(Day(2026, 12, 26)); trial.trial = true
        var gone = sub(Day(2026, 12, 26)); gone.ended = today
        #expect(trial.payable(on: today) == nil && gone.payable(on: today) == nil)
    }

    @Test func 付过之后改周期_看到的下次日期不变() {
        var s = sub(Day(2026, 12, 31)); s.pay(s.charge(0))
        s.setCycle(.quarterly, today: today, now: at(today, 9))
        #expect(s.paid == nil && (0...1).map { s.charge($0).day.iso } == ["2027-01-31", "2027-04-30"])
        var t = sub(Day(2026, 12, 29)); t.pay(t.charge(0)); t.setDate(Day(2027, 1, 30), now: at(today, 9))
        #expect(t.paid == nil && t.coming(from: today).day == Day(2027, 1, 30))
        // 退订又恢复，付过的还是付过的
        var r = sub(Day(2026, 12, 29)); r.pay(r.charge(0)); r.ended = today; r.revive(now: at(today, 10))
        #expect(r.status(on: today) == .paid(r.charge(0), next: r.charge(1)))
    }

    @Test func 过期未处理保留七天() {
        let s = sub(Day(2026, 12, 25))
        #expect(s.status(on: Day(2026, 12, 26)) == .passed(s.charge(0), next: s.charge(1)))
        #expect(s.status(on: Day(2027, 1, 1)) == .passed(s.charge(0), next: s.charge(1)))
        #expect(s.status(on: Day(2027, 1, 2)) == .waiting(s.charge(1)))
        #expect(Subscription.passedDays == 7)
    }

    @Test func 从来不提醒的不标红也不算过期() {
        let s = sub(Day(2026, 12, 25), leads: [])
        #expect(s.status(on: Day(2026, 12, 25)) == .waiting(s.charge(0)))
        #expect(s.status(on: Day(2026, 12, 26)) == .waiting(s.charge(1)))
    }

    @Test func 试用到期就是首次扣款日() {
        var s = sub(Day(2026, 12, 26)); s.trial = true
        #expect(s.status(on: today).charge?.trialEnd == true)
        #expect(s.next(from: Day(2026, 12, 27)) == Charge(index: 1, day: Day(2027, 1, 26), trialEnd: false))
    }

    @Test func 退订后停止提醒和统计_重新启用顺延() {
        var s = sub(Day(2026, 1, 31)); s.ended = Day(2026, 11, 2)
        #expect(s.status(on: today) == .ended(Day(2026, 11, 2)))
        #expect(Ledger.upcoming([s], today: today).isEmpty)
        s.revive(now: at(today, 12))
        #expect(s.status(on: today).charge?.day == Day(2026, 12, 31))
    }

    @Test func 改周期时下次扣款日不变_也不丢掉三十一号() {
        var s = sub(Day(2027, 1, 31))
        s.setCycle(.quarterly, today: Day(2027, 2, 10), now: at(Day(2027, 2, 10), 9))
        #expect((0...3).map { s.charge($0).day.iso } == ["2027-02-28", "2027-05-31", "2027-08-31", "2027-11-30"])
        s.setDate(Day(2027, 3, 15), now: at(Day(2027, 2, 10), 9))
        #expect(s.charge(1).day == Day(2027, 6, 15))
    }

    @Test func 周付改月付_从下一次扣款日算起() {
        var s = sub(cycle: .weekly, Day(2027, 1, 1))
        s.setCycle(.monthly, today: Day(2027, 1, 5), now: at(Day(2027, 1, 5), 9))
        #expect((0...2).map { s.charge($0).day.iso } == ["2027-01-08", "2027-02-08", "2027-03-08"])
        // 误点成周付又点回来，31 号不能丢
        var end = sub(Day(2027, 1, 31))
        for c in [Cycle.quarterly, .weekly, .monthly] { end.setCycle(c, today: Day(2027, 2, 10), now: at(Day(2027, 2, 10), 9)) }
        #expect((0...1).map { end.charge($0).day.iso } == ["2027-02-28", "2027-03-31"])
    }

    @Test func 试用结束后变成普通订阅() {
        var s = sub(cycle: .yearly, Day(2026, 12, 20)); s.trial = true
        func tidy(_ day: Day) -> Bool { s.graduate(on: day, from: [3, 1], to: [14, 3, 1]) }
        #expect(!tidy(Day(2026, 12, 20)) && !tidy(today), "没到期，和刚过期的 7 天里都不动")
        #expect(tidy(Day(2026, 12, 28)) && !s.trial && s.leads == [14, 3, 1] && s.next(from: today).day == Day(2027, 12, 20))
        #expect(!tidy(Day(2026, 12, 29)))
        #expect(s.anchor == Day(2026, 12, 20), "起点不动：时钟一时走错又拨回来，原来的日子还在")
        // 自己改过提醒天数的，不动它
        var own = sub("自己改过", cycle: .yearly, Day(2026, 12, 20), leads: [7]); own.trial = true
        #expect(own.graduate(on: Day(2026, 12, 28), from: [3, 1], to: [14, 3, 1]) && own.leads == [7])
    }

    @Test func 改日期清掉确认_改金额不清() {
        var s = sub(Day(2026, 12, 25)); s.handled = Day(2026, 12, 25)
        s.amount = 99; s.leads = [7, 1]
        #expect(s.handled != nil)
        s.setDate(Day(2026, 12, 26), now: at(today, 12))
        #expect(s.handled == nil && s.status(on: today).isDue)
    }

    @Test func 已过期的试用改周期后变成普通订阅() {
        var s = sub(Day(2026, 11, 30)); s.trial = true
        s.setCycle(.yearly, today: today, now: at(today, 9))
        #expect(!s.trial && s.next(from: today).day == Day(2026, 12, 30))
    }

    @Test func 提前天数必须小于间隔() {
        let weekly = sub(cycle: .weekly, today)
        #expect(weekly.allows(lead: 3) && !weekly.allows(lead: 7) && !sub(cycle: .monthly, today).allows(lead: 28))
        var settings = Settings(); settings.leads["month"] = [30, 7, 3, -1, .min]
        #expect(settings.defaultLeads(for: .monthly, trial: false) == [7, 3])
        #expect(settings.defaultLeads(for: .weekly, trial: false) == [1])
        #expect(settings.defaultLeads(for: Cycle(5, .month), trial: false) == [7, 1])
        #expect(settings.defaultLeads(for: Cycle(2, .week), trial: false) == [3, 1])
        #expect(settings.defaultLeads(for: .yearly, trial: false) == [14, 3, 1] && settings.defaultLeads(for: .yearly, trial: true) == [3, 1])
    }
}

@Suite struct 提醒 {
    let today = Day(2026, 12, 24), plan = ReminderPlan(zone: shanghai)

    @Test func 按提前天数在九点提醒() {
        let s = sub(Day(2026, 12, 27))
        let dates = plan.upcoming([s], after: at(today - 1, 12), days: 5).map(\.date)
        #expect(dates == [at(today, 9), at(Day(2026, 12, 26), 9)])
    }

    @Test func 同一时刻合并_每个订阅一条() {
        let a = sub("甲", Day(2026, 12, 27)), b = sub("乙", Day(2026, 12, 25)), c = sub("丙", Day(2027, 1, 20))
        let due = plan.due([a, b, c], now: at(today, 9))
        #expect(due.map(\.subscription) == [b.id, a.id])
        #expect(plan.upcoming([a, b, c], after: at(today, 8))[0].items.count == 2)
    }

    @Test func 离开几天后只补一条_过了扣款日的不补() {
        let old = sub("已扣", Day(2026, 12, 22)), soon = sub("快扣", Day(2026, 12, 25))
        let due = plan.due([old, soon], now: at(today, 20))
        #expect(due.map(\.subscription) == [soon.id] && due[0].date == at(today, 9))
    }

    @Test func 点过知道了就安静_下一期照常() {
        var s = sub(Day(2026, 12, 25)); s.handled = Day(2026, 12, 25)
        #expect(plan.due([s], now: at(today, 10)).isEmpty)
        #expect(plan.upcoming([s], after: at(today, 8)).first?.date == at(Day(2027, 1, 22), 9))
    }

    @Test func 新加的已经错过提醒时间就不补弹() {
        var s = sub(Day(2026, 12, 25)); s.since = at(today, 15)
        #expect(plan.due([s], now: at(today, 15, 1)).isEmpty)
        #expect(s.status(on: today).isDue)
    }

    @Test func 稍后期间不重复打扰_到点只发一条() {
        var s = sub(Day(2026, 12, 25)); s.snooze = .init(due: Day(2026, 12, 25), until: at(today, 10, 30))
        #expect(plan.due([s], now: at(today, 9, 30)).isEmpty)
        let due = plan.due([s], now: at(today, 10, 30))
        #expect(due.count == 1)
        var done = s; plan.tell(&done, due[0], now: at(today, 10, 30))
        #expect(done.snooze == nil && plan.due([done], now: at(today, 10, 31)).isEmpty)
        s.snooze = .init(due: Day(2026, 12, 25), until: at(today, 9))
        #expect(plan.upcoming([s], after: at(today, 8)).first?.items.count == 1)
        #expect(plan.due([s], now: at(today, 9)).count == 1)
    }

    @Test func 送到以后不重复_换时区改时钟也一样() {
        var s = sub(Day(2026, 12, 25)); let other = sub("另一个", Day(2026, 12, 25))
        let first = plan.due([s, other], now: at(today, 9))
        #expect(first.count == 2)
        plan.tell(&s, first.first { $0.subscription == s.id }!, now: at(today, 9))
        // 只送到一条，另一条还在
        #expect(plan.due([s, other], now: at(today, 9, 1)).map(\.subscription) == [other.id])
        // 从上海飞到纽约，当地又到了同一天的九点
        #expect(ReminderPlan(zone: newYork).due([s], now: at(today, 9, 0, newYork)).isEmpty)
        // 时钟错拨到下个月弹过一次，拨回来以后，这个月的照常提醒
        s.told = .init(due: Day(2027, 1, 25), on: Day(2027, 1, 24))
        #expect(plan.due([s], now: at(today, 9)).count == 1)
        // 三天前提醒过，前一天还要再提醒
        s.told = .init(due: Day(2026, 12, 25), on: Day(2026, 12, 22))
        #expect(plan.due([s], now: at(today, 8, 59)).isEmpty && plan.due([s], now: at(today, 9)).count == 1)
    }

    @Test func 等送到的工夫改了设置或日期_也不会记错() {
        var s = sub(Day(2026, 12, 25)); let r = plan.due([s], now: at(today, 9))[0]
        // 正弹着，提醒时间改成了十点；或者从上海飞到了纽约
        for later in [ReminderPlan(remindAt: 600, zone: shanghai), ReminderPlan(zone: newYork)] {
            var one = s; later.tell(&one, r, now: at(today, 9))
            #expect(one.told == .init(due: Day(2026, 12, 25), on: today) && later.due([one], now: at(today, 23, 0, newYork)).isEmpty)
        }
        // 扣款日改到了后天，新日期的提醒已经看过；旧的那条才送到，不能把它冲掉
        s.anchor = Day(2026, 12, 26); s.told = .init(due: Day(2026, 12, 26), on: Day(2026, 12, 23)); let before = s
        plan.tell(&s, r, now: at(today, 9))
        #expect(s == before)
    }

    @Test func 补弹过的_当天不再弹第二条() {
        // 三天前那条没弹成，前一天早上八点半才补上；九点那条就不用了。只在面板里看到的，九点照常弹
        let s = sub(Day(2026, 12, 25)), r = plan.due([s], now: at(today, 8, 30))[0]
        #expect(r.date == at(Day(2026, 12, 22), 9))
        for (popped, count) in [(today, 0), (nil, 1)] { var one = s; plan.tell(&one, r, now: at(today, 8, 30), popped: popped); #expect(plan.due([one], now: at(today, 9)).count == count) }
        // 昨晚零点前弹的，过了零点才有回音，今天的不能算说过了
        var late = s; plan.tell(&late, r, now: at(today, 0, 0), popped: today + -1); #expect(plan.due([late], now: at(today, 9)).count == 1)
    }

    @Test func 系统替我们弹过的不再弹_新的提醒日照常() {
        let s = sub(Day(2026, 12, 25)), other = sub("另一个", Day(2026, 12, 25)), due = plan.due([s, other], now: at(today, 14))
        func shown(_ day: Day, _ due: Day = Day(2026, 12, 25)) -> [Shown] { [Shown(id: s.id, due: due, at: at(day, 9, 1))] }
        #expect(plan.covered(due, by: shown(today)).map(\.subscription) == [s.id])
        // 三天前弹过的那条还留在通知中心里，今天这条要照常弹；别的期数也不算
        #expect(plan.covered(due, by: shown(Day(2026, 12, 22))).isEmpty && plan.covered(due, by: shown(today, Day(2027, 1, 25))).isEmpty)
    }

    @Test func 一年后才扣款的也排得进来() {
        let s = sub("年付", cycle: .yearly, today + 380, leads: [14, 3, 1])
        #expect(plan.upcoming([s], after: at(today, 9)).first?.date == at(today + 366, 9))
    }

    @Test func 稍后只给来得及的选项() {
        let two = Charge(index: 0, day: today + 2, trialEnd: false), one = Charge(index: 0, day: today + 1, trialEnd: false), now = Charge(index: 0, day: today, trialEnd: false)
        #expect(plan.laterOptions(two, now: at(today, 11, 45)).map(\.1) == [at(today, 13, 45), at(today + 1, 9)])
        #expect(plan.laterOptions(one, now: at(today, 11, 45)).map(\.0) == [.twoHours])
        // 晚上十点半的两小时后落在夜里，顺延到早上；明天就扣款的来不及，不显示
        #expect(plan.laterOptions(two, now: at(today, 22, 30)).map(\.1) == [at(today + 1, 8, 30), at(today + 1, 9)])
        #expect(plan.laterOptions(one, now: at(today, 22, 30)).isEmpty)
        #expect(plan.laterOptions(now, now: at(today, 11)).map(\.0) == [.twoHours])
        #expect(plan.laterOptions(now, now: at(today, 22, 30)).isEmpty)
    }

    @Test func 夜间顺延到早上八点半() {
        #expect(Quiet.after(at(today, 23), in: shanghai) == at(today + 1, 8, 30))
        #expect(Quiet.after(at(today, 0, 30), in: shanghai) == at(today, 8, 30))
        #expect(Quiet.after(at(today, 8, 30), in: shanghai) == at(today, 8, 30) && Quiet.after(at(today, 22, 59), in: shanghai) == at(today, 22, 59))
    }

    @Test func 提醒时间设在夜里时_挪到同一天里不打扰的时候() {
        let s = sub(Day(2026, 12, 25), leads: [1])
        #expect(ReminderPlan(remindAt: 7 * 60, zone: shanghai).upcoming([s], after: at(today - 1, 12))[0].date == at(today, 8, 30))
        #expect(ReminderPlan(remindAt: 7 * 60, quiet: false, zone: shanghai).upcoming([s], after: at(today - 1, 12))[0].date == at(today, 7))
        // 晚上十一点半的提前一点，不能拖到第二天，那时可能已经扣完了
        #expect(ReminderPlan(remindAt: 23 * 60 + 30, zone: shanghai).upcoming([sub(today, leads: [0])], after: at(today, 9))[0].date == at(today, 22, 59))
    }

    @Test func 换时区后仍在当地九点() {
        let s = sub(Day(2026, 12, 25), leads: [1])
        for zone in [tokyo, newYork, shanghai] {
            let next = ReminderPlan(zone: zone).upcoming([s], after: at(today - 1, 0, 0, zone)).first!.date
            #expect(Clock.minute(of: next, in: zone) == 540 && Day(next, in: zone) == today)
        }
    }

    @Test func 一次最多安排六十条() {
        let many = (0..<40).map { sub("订阅\($0)", cycle: .weekly, today + $0 % 7, leads: [1, 3, 5]) }
        #expect(plan.upcoming(many, after: at(today, 0), days: 200).count == 60)
    }
}

@Suite struct 金额 {
    let today = Day(2026, 12, 24)

    @Test func 写法() {
        #expect(Money.text(1234.5, "USD") == "$1,234.50" && Money.text(1200, "JPY") == "JP¥1,200" && Money.text(Decimal(string: "79.99")!, "TRY") == "₺79.99")
        #expect(Money.text(1_299_000, "CNY") == "¥1,299,000.00" && Money.text(5, "HKD") == "HK$5.00" && Money.text(12, "CHF") == "CHF 12.00" && Money.text(0, "USD") == "$0.00")
        #expect(Money.plainText(Decimal(string: "35.88")!, "USD") == "35.88" && Money.plainText(0, "USD") == "" && Money.plainText(1200, "JPY") == "1200")
    }

    @Test func 手打的金额() {
        #expect(Money.parse("1,299.00") == 1299 && Money.parse(" 20 ") == 20 && Money.parse("２０．５") == Decimal(string: "20.5"))
        for bad in ["", "0", "-3", "abc", "1.234", "1.2.3", ".", "12元"] { #expect(Money.parse(bad) == nil, "\(bad)") }
    }

    @Test func 小数不走样() throws {
        let s = sub("A", Decimal(string: "20.99")!, today)
        #expect(Ledger.add((0..<100).map { _ in (s.amount, "USD") }).first?.amount == 2099)
        let copy = try JSONDecoder().decode(Subscription.self, from: JSONEncoder().encode(s))
        #expect(copy.amount == Decimal(string: "20.99")!)
    }

    @Test func 未来三十天逐笔计入_各币种分开() {
        let all = [sub("周付", 2, "USD", .weekly, today), sub("月付", 20, "USD", .monthly, today + 1), sub("里拉", 80, "TRY", .monthly, today + 29), sub("太远", 99, "EUR", .monthly, today + 30)]
        #expect(Ledger.upcoming(all, today: today) == [Total(currency: "USD", amount: 30), Total(currency: "TRY", amount: 80)])
    }

    @Test func 点过知道了仍计入_试用的首次扣款也计入() {
        var a = sub("A", 20, today + 1), b = sub("B", 5, today + 2)
        a.handled = today + 1; b.trial = true
        #expect(Ledger.upcoming([a, b], today: today) == [Total(currency: "USD", amount: 25)])
    }

    @Test func 一年合计() {
        #expect(sub("季付", Decimal(string: "36.90")!, "USD", .quarterly, today).perYear == Decimal(string: "147.6")!)
        #expect(sub("周付", 1, "USD", .weekly, today).perYear == 52 && sub("两年", 100, "USD", Cycle(2, .year), today).perYear == 50)
    }
}
