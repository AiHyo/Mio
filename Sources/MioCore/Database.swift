import Foundation

public enum NoteStyle: String, Codable, Sendable { case cat, system }
public enum Coat: String, Codable, Sendable, CaseIterable { case orange, black, white, calico }
public enum Theme: String, Codable, Sendable, CaseIterable { case light, dark, auto }

public struct Settings: Hashable, Sendable {
    /// 新建订阅时默认提前几天提醒
    public var leads: [String: [Int]] = ["month": [3, 1], "quarter": [7, 1], "half": [7, 1], "year": [14, 3, 1], "trial": [3, 1]]
    /// 每天几点提醒，从零点起的分钟数
    public var remindAt = 9 * 60
    public var quiet = true
    public var noteStyle = NoteStyle.cat
    public var coat = Coat.orange
    public var showCat = true
    public var theme = Theme.auto
    public var showCount = false
    /// 新邮件通知里写发件人、标题和摘要；关掉只说有新邮件
    public var mailDetails = true
    public var primaryOnly = true
    public var muted: [String] = []
    /// Gmail 地址。密码只在钥匙串里。
    public var mailAccount: String?
    /// 界面语言，例如 zh-Hans、en-US；“system” 是跟随系统
    public var language = "zh-Hans"
    /// 打开面板的全局快捷键，存成“修饰键-按键”，空的表示没设
    public var hotkey: String?
    /// “系统通知没开”的提示已经看过了
    public var hintSeen = false

    public init() {}

    public func defaultLeads(for cycle: Cycle, trial: Bool) -> [Int] {
        let days = cycle.shortestDays
        let list = trial ? leads["trial"] : leads[cycle.key]
        return (list ?? (days > 100 ? [7, 1] : days > 7 ? [3, 1] : [1])).filter { $0 < days }.sorted(by: >)
    }
}

extension Settings: Codable {
    private enum Key: String, CodingKey { case leads, remindAt, quiet, noteStyle, coat, showCat, theme, showCount, mailDetails, primaryOnly, muted, mailAccount, language, hotkey, hintSeen }

    /// 每一项都可以缺，缺了用默认值
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        func read<T: Decodable>(_ key: Key, _ fallback: T) -> T { (try? c.decodeIfPresent(T.self, forKey: key)) ?? fallback }
        leads = leads.merging(read(.leads, [:])) { $1 }
        remindAt = min(max(read(.remindAt, remindAt), 0), 24 * 60 - 1); quiet = read(.quiet, quiet); noteStyle = read(.noteStyle, noteStyle)
        coat = read(.coat, coat); showCat = read(.showCat, showCat); theme = read(.theme, theme); showCount = read(.showCount, showCount)
        mailDetails = read(.mailDetails, mailDetails); primaryOnly = read(.primaryOnly, primaryOnly); muted = read(.muted, muted)
        mailAccount = try? c.decodeIfPresent(String.self, forKey: .mailAccount); hotkey = try? c.decodeIfPresent(String.self, forKey: .hotkey)
        hintSeen = read(.hintSeen, hintSeen); language = read(.language, language)
    }
}

public struct Database: Codable, Hashable, Sendable {
    public var version = 1
    public var subscriptions: [Subscription] = []
    public var settings = Settings()
    /// 到这个时刻为止的提醒都已经处理过
    public var reminded = Date.distantPast

    public init() {}

    private enum Key: String, CodingKey { case version, subscriptions, settings, reminded }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        subscriptions = try c.decode([Subscription].self, forKey: .subscriptions)
        settings = try c.decodeIfPresent(Settings.self, forKey: .settings) ?? Settings()
        reminded = try c.decodeIfPresent(Date.self, forKey: .reminded) ?? .distantPast
    }
}

/// 一个 JSON 文件加最近几天的备份。只有自己能读。
public struct Store: Sendable {
    public let folder: URL
    public static let keptBackups = 7

    public init(folder: URL) { self.folder = folder }

    public var file: URL { folder.appending(path: "mio.json") }
    public var backups: URL { folder.appending(path: "Backups", directoryHint: .isDirectory) }

    public static func encode(_ database: Database) throws -> Data {
        let e = JSONEncoder()
        e.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]; e.dateEncodingStrategy = .iso8601
        return try e.encode(database)
    }

    public static func decode(_ data: Data) throws -> Database {
        let d = JSONDecoder()
        d.dateDecodingStrategy = .iso8601
        return try d.decode(Database.self, from: data)
    }

    public enum Source: Equatable, Sendable { case file, backup(String), fresh }

    /// 主文件读不出来时退到最近一份能读的备份，坏文件改名留着，不覆盖
    public func load() -> (Database, Source) {
        let fm = FileManager.default
        if let data = try? Data(contentsOf: file) {
            if let db = try? Self.decode(data) { return (db, .file) }
            try? fm.moveItem(at: file, to: folder.appending(path: "mio-damaged-\(Int(Date().timeIntervalSince1970)).json"))
        } else if !fm.fileExists(atPath: backups.path) { return (Database(), .fresh) }
        for name in backupNames().reversed() {
            if let data = try? Data(contentsOf: backups.appending(path: name)), let db = try? Self.decode(data) { return (db, .backup(name)) }
        }
        return (Database(), .fresh)
    }

    /// 导入备份之前，把现在的数据单独留一份
    public func keepCopy(_ database: Database, name: String) throws {
        try FileManager.default.createDirectory(at: backups, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try Self.encode(database).write(to: backups.appending(path: name), options: .atomic)
    }

    public func backupNames() -> [String] {
        ((try? FileManager.default.contentsOfDirectory(atPath: backups.path)) ?? []).filter { $0.hasPrefix("mio-") && $0.hasSuffix(".json") }.sorted()
    }

    /// 每天第一次改动前，先把改动前的文件留一份
    public func save(_ database: Database, today: Day) throws {
        let fm = FileManager.default, data = try Self.encode(database)
        try fm.createDirectory(at: backups, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let copy = backups.appending(path: "mio-\(today.iso).json")
        if fm.fileExists(atPath: file.path), !fm.fileExists(atPath: copy.path) {
            try? fm.copyItem(at: file, to: copy)
            for old in backupNames().dropLast(Self.keptBackups) { try? fm.removeItem(at: backups.appending(path: old)) }
        }
        try data.write(to: file, options: .atomic)
        try? fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    }
}
