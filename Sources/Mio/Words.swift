import Foundation
import MioCore

enum Lang: String, CaseIterable {
    case zhHans = "zh-Hans", zhHant = "zh-Hant", enUS = "en-US", enGB = "en-GB", ja

    var title: String {
        switch self { case .zhHans: "简体中文"; case .zhHant: "繁體中文"; case .enUS: "English (US)"; case .enGB: "English (UK)"; case .ja: "日本語" }
    }
}

/// 界面文字。中文原文就是键，其他语言从 Resources/Languages 读，没翻译的显示中文。
enum Words {
    private(set) static var lang = Lang.zhHans
    private static var table: [String: String] = [:]

    /// 已经翻译好的语言
    static var ready: [Lang] { Lang.allCases.filter { $0 == .zhHans || file($0) != nil } }

    /// choice 为空时跟随系统
    static func use(_ choice: String?) {
        lang = choice.flatMap(Lang.init) ?? system()
        table = [:]
        guard lang != .zhHans, let url = file(lang), let data = try? Data(contentsOf: url), let t = try? JSONDecoder().decode([String: String].self, from: data) else { return }
        table = t
    }

    static func text(_ key: String) -> String { table[key] ?? key }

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
    args.isEmpty ? Words.text(key) : String(format: Words.text(key), arguments: args)
}

/// 日期和周期的说法
enum Say {
    private static var english: Bool { Words.lang == .enUS || Words.lang == .enGB }
    private static let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    static func relative(_ days: Int) -> String {
        switch days {
        case 0: T("今天")
        case 1: T("明天")
        case 2: T("后天")
        default: T("%d 天后", days)
        }
    }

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

    static func clock(_ date: Date) -> String {
        let m = Clock.minute(of: date, in: .current)
        return String(format: "%d:%02d", m / 60, m % 60)
    }

    static func clock(minute m: Int) -> String {
        if english { return String(format: "%d:%02d %@", (m / 60 + 11) % 12 + 1, m % 60, m < 720 ? "AM" : "PM") }
        let part = m < 360 ? "凌晨" : m < 720 ? "上午" : m < 780 ? "中午" : m < 1080 ? "下午" : "晚上"
        return "\(T(part)) \((m / 60 + 11) % 12 + 1):\(String(format: "%02d", m % 60))"
    }

    /// 列表里邮件的时间：今天写钟点，昨天写昨天，更早写日期
    static func when(_ date: Date, today: Day) -> String {
        let day = Day(date, in: .current)
        return day == today ? clock(date) : day == today - 1 ? T("昨天") : Say.date(day, from: today)
    }

    static func total(_ list: [Total]) -> String { list.map { Money.text($0.amount, $0.currency) }.joined(separator: " + ") }
}
