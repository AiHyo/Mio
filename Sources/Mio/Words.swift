import Foundation
import MioCore

enum Lang: String, CaseIterable {
    case zhHans = "zh-Hans", zhHant = "zh-Hant", enUS = "en-US", enGB = "en-GB", ja

    var title: String {
        switch self { case .zhHans: "简体中文"; case .zhHant: "繁體中文"; case .enUS: "English (US)"; case .enGB: "English (UK)"; case .ja: "日本語" }
    }
}

/// 界面文字。简体中文原文就是键，其他语言从 Resources/Languages 读，没翻译的显示中文。
/// 键后面加 “|1” 的是数量为 1 时的说法，只有英语用得到。
enum Words {
    private(set) static var lang = Lang.zhHans
    private static var table: [String: String] = [:]

    /// 已经翻译好的语言
    static var ready: [Lang] { Lang.allCases.filter { $0 == .zhHans || file($0) != nil } }

    /// remember 为真时告诉系统一声，下次启动后存储面板、右键菜单也用这种语言
    static func use(_ choice: String, remember: Bool = false) {
        let pick = Lang(rawValue: choice)
        if remember, !Shelf.staged { if let pick { UserDefaults.standard.set([pick.rawValue], forKey: "AppleLanguages") } else { UserDefaults.standard.removeObject(forKey: "AppleLanguages") } }
        lang = pick ?? system()
        // 英式英语只写和美式不同的
        table = lang == .enGB ? load(.enUS).merging(load(.enGB)) { $1 } : load(lang)
    }

    private static func load(_ l: Lang) -> [String: String] {
        guard l != .zhHans, let url = file(l), let data = try? Data(contentsOf: url) else { return [:] }
        return (try? JSONDecoder().decode([String: String].self, from: data)) ?? [:]
    }

    static func text(_ key: String, count: Int? = nil) -> String { (count == 1 ? table[key + "|1"] : nil) ?? table[key] ?? key }

    private static func file(_ l: Lang) -> URL? { Bundle.main.url(forResource: l.rawValue, withExtension: "json", subdirectory: "Languages") }

    private static func system() -> Lang {
        for id in Locale.preferredLanguages {
            let found: Lang? = if id.hasPrefix("zh-Hant") || id.hasPrefix("zh-TW") || id.hasPrefix("zh-HK") { .zhHant } else if id.hasPrefix("zh") { .zhHans } else if id.hasPrefix("ja") { .ja } else if id.hasPrefix("en-GB") || id.hasPrefix("en-AU") || id.hasPrefix("en-NZ") || id.hasPrefix("en-IE") { .enGB } else if id.hasPrefix("en") { .enUS } else { nil }
            if let found, ready.contains(found) { return found }
        }
        return .zhHans
    }
}

func T(_ key: String, _ args: any CVarArg...) -> String {
    args.isEmpty ? Words.text(key) : String(format: Words.text(key, count: args.lazy.compactMap { $0 as? Int }.first), arguments: args)
}

/// 日期和周期的说法
enum Say {
    static var english: Bool { Words.lang == .enUS || Words.lang == .enGB }
    private static let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    static func relative(_ days: Int) -> String {
        switch days {
        case 0: T("今天")
        case 1: T("明天")
        case 2: T("后天")
        default: T("%d 天后", days)
        }
    }

    /// 列表里名字下面那一行
    static func line(_ s: Subscription, today: Day) -> String {
        let next = s.next(from: today), soon = relative(next.day - today)
        switch s.status(on: today) {
        case .due: return next.trialEnd ? T("%@试用到期", soon) : T("%@扣款", soon)
        case .handled: return next.trialEnd ? T("%@试用到期，不再提醒", soon) : T("%@扣款，不再提醒", soon)
        case .paid(let c, let after): return paid(c, then: after, today: today)
        case .passed(let last, _): return T("%@，已过预计扣款日", date(last.day, from: today))
        case .waiting, .ended: return next.trialEnd ? T("%@试用到期", date(next.day, from: today)) : T("%@，%@", date(next.day, from: today), every(s.cycle))
        }
    }

    static func paid(_ c: Charge, then next: Charge, today: Day) -> String { T("%@已付，下次 %@", date(c.day, from: today), date(next.day, from: today)) }

    static func date(_ day: Day, from today: Day) -> String {
        let p = day.parts, far = abs(day - today) > 300
        switch Words.lang {
        case .enUS: return "\(months[p.month - 1]) \(p.day)" + (far ? ", \(p.year)" : "")
        case .enGB: return "\(p.day) \(months[p.month - 1])" + (far ? " \(p.year)" : "")
        default: return (far ? "\(p.year)年" : "") + "\(p.month)月\(p.day)日"
        }
    }

    static var weekdays: [String] {
        switch Words.lang {
        case .enUS, .enGB: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        case .ja: ["日", "月", "火", "水", "木", "金", "土"]
        default: ["日", "一", "二", "三", "四", "五", "六"]
        }
    }

    static func dateWithWeekday(_ day: Day, from today: Day) -> String {
        let name = weekdays[day.weekday]
        switch Words.lang {
        case .enUS, .enGB: return "\(name), \(date(day, from: today))"
        case .ja: return "\(date(day, from: today))（\(name)）"
        case .zhHant: return "\(date(day, from: today)) 週\(name)"
        case .zhHans: return "\(date(day, from: today)) 周\(name)"
        }
    }

    static func month(_ year: Int, _ month: Int) -> String { english ? "\(months[month - 1]) \(year)" : "\(year)年\(month)月" }

    static func every(_ c: Cycle) -> String {
        switch c {
        case .weekly: T("每周")
        case .monthly: T("每月")
        case .quarterly: T("每季")
        case .halfYearly: T("每半年")
        case .yearly: T("每年")
        default:
            switch c.unit { case .week: T("每 %d 周", c.count); case .month: T("每 %d 个月", c.count); case .year: T("每 %d 年", c.count) }
        }
    }

    /// 某一刻，例如 14:05；美国习惯写 2:05 PM
    static func clock(_ date: Date) -> String {
        let m = Clock.minute(of: date, in: .current)
        return Words.lang == .enUS ? clock(minute: m) : String(format: "%d:%02d", m / 60, m % 60)
    }

    /// 每天的几点，中文带上午、下午
    static func clock(minute m: Int) -> String {
        let twelve = "\((m / 60 + 11) % 12 + 1):" + String(format: "%02d", m % 60)
        switch Words.lang {
        case .enUS: return "\(twelve) \(m < 720 ? "AM" : "PM")"
        case .enGB, .ja: return String(format: "%d:%02d", m / 60, m % 60)
        case .zhHans, .zhHant: return "\(m < 360 ? "凌晨" : m < 720 ? "上午" : m < 780 ? "中午" : m < 1080 ? "下午" : "晚上") \(twelve)"
        }
    }

    /// 接在名字后面的半句话，英文首字母要小写：“Claude Pro due tomorrow”
    static func inline(_ s: String) -> String { english ? s.prefix(1).lowercased() + s.dropFirst() : s }

    /// 列表里邮件的时间：今天写钟点，昨天写昨天，更早写日期
    static func when(_ date: Date, today: Day) -> String {
        let day = Day(date, in: .current)
        return day == today ? clock(date) : day == today - 1 ? T("昨天") : Say.date(day, from: today)
    }

    /// 卡的短名字，如“万事达 1234”
    static func card(_ c: Card) -> String { [c.brand.isEmpty ? c.kind.map(kind) ?? T("付款卡") : mark(c.brand), c.last4].filter { !$0.isEmpty }.joined(separator: " ") }
    /// 读出来的、搜索时比对的，都是这一句
    static func spoken(_ c: Card) -> String { [[mark(c.brand), c.kind.map { c.brand.isEmpty ? kind($0) : inline(kind($0)) } ?? ""].filter { !$0.isEmpty }.joined(separator: " "), c.last4.isEmpty ? "" : T("尾号 %@", c.last4), c.group].filter { !$0.isEmpty }.joined(separator: T("，")) }
    static func kind(_ k: Card.Kind) -> String { switch k { case .credit: T("信用卡"); case .debit: T("借记卡"); case .virtual: T("虚拟卡") } }
    static func mark(_ key: String) -> String { switch key { case "visa": "Visa"; case "mastercard": T("万事达"); case "unionpay": T("银联"); case "amex": T("美国运通"); case "jcb": "JCB"; case "discover": "Discover"; default: key } }

    static func ahead(_ subs: [Subscription], today: Day) -> String { let sum = Ledger.upcoming(subs, today: today); return sum.isEmpty ? T("未来 30 天不扣款") : T("未来 30 天 %@", total(sum)) }

    static func total(_ list: [Total]) -> String { list.map { Money.text($0.amount, $0.currency) }.joined(separator: " + ") }
}
