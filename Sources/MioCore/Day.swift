import Foundation

/// 日历上的一天，不带时区。只是一个从 1970-01-01 数起的整数，比较和加减都很便宜。
public struct Day: Hashable, Comparable, Sendable {
    public let number: Int

    public init(number: Int) { self.number = number }

    public init(_ year: Int, _ month: Int, _ day: Int) {
        let y = month <= 2 ? year - 1 : year
        let era = (y >= 0 ? y : y - 399) / 400
        let yoe = y - era * 400
        let doy = (153 * (month + (month > 2 ? -3 : 9)) + 2) / 5 + day - 1
        number = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    /// 某个时刻在某个时区里是哪一天
    public init(_ date: Date, in zone: TimeZone) {
        let local = date.timeIntervalSince1970 + Double(zone.secondsFromGMT(for: date))
        number = Int((local / 86_400).rounded(.down))
    }

    public init?(iso: String) {
        let p = iso.split(separator: "-").compactMap { Int($0) }
        guard p.count == 3, (1...9999).contains(p[0]), (1...12).contains(p[1]), (1...Day.length(ofMonth: p[1], in: p[0])).contains(p[2]) else { return nil }
        self.init(p[0], p[1], p[2])
    }

    public var parts: (year: Int, month: Int, day: Int) {
        let z = number + 719_468
        let era = (z >= 0 ? z : z - 146_096) / 146_097
        let doe = z - era * 146_097
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
        let mp = (5 * doy + 2) / 153
        let month = mp < 10 ? mp + 3 : mp - 9
        return (yoe + era * 400 + (month <= 2 ? 1 : 0), month, doy - (153 * mp + 2) / 5 + 1)
    }

    /// 0 是周日
    public var weekday: Int { ((number + 4) % 7 + 7) % 7 }

    public var iso: String {
        let p = parts
        return String(format: "%04d-%02d-%02d", p.year, p.month, p.day)
    }

    public static func length(ofMonth month: Int, in year: Int) -> Int {
        switch month {
        case 2: return year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) ? 29 : 28
        case 4, 6, 9, 11: return 30
        default: return 31
        }
    }

    /// 日子超出当月时取当月最后一天
    public static func clamped(_ year: Int, _ month: Int, _ day: Int) -> Day {
        let m = month - 1, y = year + (m >= 0 ? m / 12 : (m - 11) / 12), mm = (m % 12 + 12) % 12 + 1
        return Day(y, mm, min(day, length(ofMonth: mm, in: y)))
    }

    public func adding(months: Int) -> Day {
        let p = parts
        return .clamped(p.year, p.month + months, p.day)
    }

    /// 这一天的某个钟点对应的时刻。minute 从零点数起。
    /// 夏令时开始那天有一小时不存在，落在里面的往后顺延，不会提前。
    public func date(atMinute minute: Int, in zone: TimeZone) -> Date {
        let wall = Double(number * 86_400 + minute * 60)
        func shift(_ t: Double) -> Double { Double(zone.secondsFromGMT(for: Date(timeIntervalSince1970: t))) }
        let first = wall - shift(wall), second = wall - shift(first)
        return Date(timeIntervalSince1970: shift(second) == shift(first) ? second : max(first, second))
    }

    public static func < (a: Day, b: Day) -> Bool { a.number < b.number }
    public static func - (a: Day, b: Day) -> Int { a.number - b.number }
    public static func + (a: Day, n: Int) -> Day { Day(number: a.number + n) }
    public static func - (a: Day, n: Int) -> Day { Day(number: a.number - n) }
}

extension Day: Codable {
    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer(), text = try c.decode(String.self)
        guard let day = Day(iso: text) else { throw DecodingError.dataCorruptedError(in: c, debugDescription: "不是日期：\(text)") }
        self = day
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        try c.encode(iso)
    }
}
