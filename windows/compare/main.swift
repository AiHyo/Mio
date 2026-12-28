// 和 Mac 版的规则一起编译，对同样的题目写出 Mac 版的答案，给 Windows 版核对。用法见 scripts/compare.sh
import Foundation

setvbuf(stdout, nil, _IOFBF, 1 << 20)
let args = CommandLine.arguments
let names = ["GMT", "Asia/Shanghai", "America/New_York", "Europe/London", "Australia/Lord_Howe", "America/Sao_Paulo", "Asia/Tehran", "Africa/Casablanca", "Pacific/Apia", "America/St_Johns", "Asia/Beirut"]
func at(_ s: Int) -> Date { Date(timeIntervalSince1970: TimeInterval(s)) }
func secs(_ d: Date) -> Int { Int(d.timeIntervalSince1970) }

if args[1] == "zones" {
    for name in names {
        let z = TimeZone(identifier: name)!, off = { (t: Int) in z.secondsFromGMT(for: at(t)) }
        var t = 1_262_304_000, now = off(t), out = ["\(t):\(now)"]
        while t < 2_366_841_600 {
            let next = t + 21_600
            if off(next) != now {
                var (a, b) = (t, next); while b - a > 1 { let m = (a + b) / 2; if off(m) == now { a = m } else { b = m } }
                now = off(b); out.append("\(b):\(now)"); if off(next) != now { fatalError("\(name) 六小时里变了两次") }
            }
            t = next
        }
        print(name, out.joined(separator: ","), separator: "\t")
    }
    exit(0)
}

let zones = names.map { TimeZone(identifier: $0)! }
let brands = Brands(contentsOf: URL(filePath: args[1]))
let compact = JSONEncoder(); compact.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]; compact.dateEncodingStrategy = .iso8601

func show(_ c: Charge?) -> String { c.map { "\($0.index):\($0.day.iso):\($0.trialEnd ? "t" : "-")" } ?? "nil" }
func show(_ s: Status) -> String {
    switch s {
    case .due(let c): "due " + show(c)
    case .waiting(let c): "waiting " + show(c)
    case .handled(let c): "handled " + show(c)
    case .paid(let a, let b): "paid " + show(a) + " " + show(b)
    case .passed(let a, let b): "passed " + show(a) + " " + show(b)
    case .ended(let d): "ended " + d.iso
    }
}
func show(_ s: Subscription) -> String { String(decoding: try! compact.encode(s), as: UTF8.self) }
func totals(_ t: [Total]) -> String { t.map { Money.text($0.amount, $0.currency) }.joined(separator: "+") }

func subscriptions(_ f: [String]) -> String {
    let zone = zones[Int(f[1])!], now = at(Int(f[2])!), plan = ReminderPlan(remindAt: Int(f[3])!, quiet: f[4] == "1", zone: zone), seed = Int(f[5])!
    let all = try! Store.decode(Data(f[6].utf8)).subscriptions, today = Day(now, in: zone), popped = seed % 3 == 0 ? today : nil
    let order = Dictionary(uniqueKeysWithValues: all.enumerated().map { ($1.id, $0) })
    func tell(_ r: Reminder) -> String { "\(order[r.subscription]!)/\(show(r.charge))/\(secs(r.date))/\(r.reached?.iso ?? "nil")" }
    var out = [today.iso]
    for s in all {
        let next = s.next(from: today)
        out += [show(s.status(on: today)), show(next), show(s.coming(from: today)), show(s.payable(on: today)), show(s.payable(on: today, due: next.day)), show(s.payable(on: today, due: s.charge(next.index + 1).day)), show(s.settled(on: today))]
        out.append(plan.laterOptions(next, now: now).map { "\($0 == .twoHours ? "2h" : "tomorrow")@\(secs($1))" }.joined(separator: " "))
        for k in 0..<7 {
            var c = s
            switch k {
            case 0: c.setCycle([.weekly, .monthly, .quarterly, .halfYearly, .yearly, Cycle(2, .week), Cycle(5, .month)][seed % 7], today: today, now: now)
            case 1: c.setTrial(seed % 2 == 0, today: today, now: now)
            case 2: c.setDate(today + seed % 40 - 5, now: now)
            case 3: c.revive(now: now)
            case 4: out.append("\(c.graduate(on: today, from: [3, 1], to: [7, 1]))")
            case 5: c.pay(c.coming(from: today))
            default: if let r = plan.due([c], now: now).first { plan.tell(&c, r, now: now, popped: popped) }
            }
            out.append(show(c))
        }
    }
    let due = plan.due(all, now: now)
    out.append(due.map(tell).joined(separator: " "))
    out.append(plan.covered(due, by: due.enumerated().map { Shown(id: $1.subscription, due: $1.charge.day, at: $1.date + ($0 % 2 == 0 ? 0 : -1)) }).map(tell).joined(separator: " "))
    out.append(plan.upcoming(all, after: now, limit: 8).map { "\(secs($0.date))=" + $0.items.map(tell).joined(separator: ",") }.joined(separator: " "))
    out.append(totals(Ledger.upcoming(all, today: today))); out.append(totals(Ledger.yearly(all.filter { $0.ended == nil })))
    return out.joined(separator: "|")
}

/// 自己新编的号每次都不一样，写成 new
func steady(_ text: String, given: String) -> String {
    Pattern("[0-9A-F]{8}(?:-[0-9A-F]{4}){3}-[0-9A-F]{12}").all(in: text).reversed().reduce(into: text) { t, m in if !given.contains(m.groups[0]) { t.replaceSubrange(Range(m.range, in: t)!, with: "new") } }
}

func answer(_ f: [String]) -> String {
    switch f[0] {
    case "D":
        let d = Day(Int(f[1])!, Int(f[2])!, Int(f[3])!), p = d.parts, n = Int(f[4])!
        return "\(d.number) \(p.year)-\(p.month)-\(p.day) \(d.weekday) \(d.iso) \(d.adding(months: n).iso) \(Day.clamped(p.year, p.month + n, 31).iso) \(Day(iso: d.iso) == d)"
    case "I": return Day(iso: f[1])?.iso ?? "nil"
    case "Z":
        let z = zones[Int(f[1])!], t = Day(number: Int(f[2])!).date(atMinute: Int(f[3])!, in: z)
        return "\(secs(t)) \(Day(t, in: z).iso) \(Clock.minute(of: t, in: z)) \(Quiet.contains(t, in: z)) \(secs(Quiet.after(t, in: z)))"
    case "M": return Money.parse(f[2]).map { "\(Money.text($0, f[1]))|\(Money.plainText($0, f[1]))|\(NSDecimalNumber(decimal: $0).description(withLocale: Money.plain))" } ?? "nil"
    case "C": return "\(Card.tail(f[1]))|\(Card.safe(f[1]))|" + (Card(text: f[1]).map { "\($0.brand)|\($0.kind?.rawValue ?? "")|\($0.last4)|\($0.group)|\($0.isComplete)" } ?? "nil")
    case "Q":
        guard let q = QuickLine(f[2], today: Day(iso: f[1])!, brands: brands) else { return "nil" }
        return "\(q.name)|\(q.brand ?? "nil")|\(q.amount.map { "\($0)" } ?? "nil")|\(q.currency ?? "nil")|\(q.cycle.count) \(q.cycle.unit)|\(q.saysCycle)|\(q.day?.iso ?? "nil")|\(q.monthDay ?? 0)"
    case "P": return "\(Fold.plain(f[1]))|\(brands.match(f[1])?.key ?? "nil")"
    case "S": return subscriptions(f)
    case "B":
        do { return steady(String(decoding: try compact.encode(Store.decode(Data(f[1].utf8))), as: UTF8.self), given: f[1]) } catch Store.Problem.newer { return "newer" } catch { return "broken" }
    case "A": return bills(f)
    default: return mail(f)
    }
}

while let line = readLine() { print(answer(line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init))) }
