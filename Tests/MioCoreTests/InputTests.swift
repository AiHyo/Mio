import Foundation
import Testing
@testable import MioCore

let brands = Brands(contentsOf: URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../Resources/brands.json"))

@Suite struct 一句话 {
    let today = Day(2026, 12, 24)
    func read(_ s: String) -> QuickLine { QuickLine(s, today: today, brands: brands) ?? QuickLine() }

    @Test func 常见写法() {
        let gym = read("健身房 300元 每季 1月19日")
        #expect(gym.name == "健身房" && gym.amount == 300 && gym.currency == "CNY" && gym.cycle == .quarterly && gym.day == Day(2027, 1, 19) && gym.brand == nil)
        let claude = read("Claude 20 明天")
        #expect(claude.brand == "claude" && claude.name == "Claude" && claude.amount == 20 && claude.currency == nil && claude.day == today + 1)
        let one = read("1Password $35.88 每年 1月9日")
        #expect(one.brand == "1password" && one.name == "1Password" && one.amount == Decimal(string: "35.88")! && one.cycle == .yearly && one.day == Day(2027, 1, 9))
        let tube = read("YouTube ₺79.99 12月26日")
        #expect(tube.currency == "TRY" && tube.amount == Decimal(string: "79.99")! && tube.day == Day(2026, 12, 26))
    }

    @Test func 英文账单() {
        let c = read("Cursor Pro $20.00/mo Next payment January 6, 2027")
        #expect(c.name == "Cursor Pro" && c.amount == 20 && c.currency == "USD" && c.cycle == .monthly && c.day == Day(2027, 1, 6))
        #expect(read("Notion $96 / year renews on Mar 3").cycle == .yearly && read("Notion $96 / year renews on Mar 3").day == Day(2027, 3, 3))
    }

    @Test func 繁体英文日文() {
        func check(_ s: String, _ name: String, _ amount: Decimal, _ currency: String?, _ cycle: Cycle, _ day: Day?) {
            let q = read(s)
            #expect(q.name == name && q.amount == amount && q.currency == currency && q.cycle == cycle && q.day == day, "\(s) → \(q)")
        }
        check("健身房 900台幣 每季 1月19日", "健身房", 900, "TWD", .quarterly, Day(2027, 1, 19))
        check("串流 每3個月 270臺幣 後天", "串流", 270, "TWD", .quarterly, today + 2)
        check("Gym $30 monthly Jan 19", "Gym", 30, "USD", .monthly, Day(2027, 1, 19))
        check("Gym £30 monthly 19 Jan", "Gym", 30, "GBP", .monthly, Day(2027, 1, 19))
        check("Piano lessons 45 dollars every 2 weeks starting tomorrow", "Piano lessons", 45, "USD", Cycle(2, .week), today + 1)
        check("Storage unit €120 every 6 months on the 3rd", "Storage unit", 120, "EUR", .halfYearly, Day(2027, 1, 3))
        check("Dollar Shave Club $5 a month in 10 days", "Dollar Shave Club", 5, "USD", .monthly, today + 10)
        check("Marvel 12", "Marvel", 12, nil, .monthly, nil)
        check("ジム 3000円 毎月 1月19日", "ジム", 3000, "JPY", .monthly, Day(2027, 1, 19))
        check("新聞 月額1,490円 3日後", "新聞", 1490, "JPY", .monthly, today + 3)
        check("倉庫 ３か月ごと 9000円 明後日", "倉庫", 9000, "JPY", .quarterly, today + 2)
        check("牛乳 2週間ごと 800円 明日", "牛乳", 800, "JPY", Cycle(2, .week), today + 1)
    }

    /// 搜索框里写的示范，用户照着打必须全部认得出
    @Test func 示范的写法都认得() throws {
        let key = "搜索，或直接写“健身房 300元 每季 1月19日”"
        var samples = [key]
        for lang in ["zh-Hant", "en-US", "en-GB", "ja"] {
            let file = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../Resources/Languages/\(lang).json")
            samples.append(try #require(try JSONDecoder().decode([String: String].self, from: Data(contentsOf: file))[key]))
        }
        for s in samples {
            let q = read(String(s.split(whereSeparator: "“”「」".contains)[1]))
            #expect(q.name.count < 8 && !q.name.isEmpty && q.amount != nil && q.currency != nil && q.saysCycle && q.day == Day(2027, 1, 19), "\(s) → \(q)")
        }
    }

    @Test func 分不清的日期留空() {
        #expect(read("Vultr $6 1/8").day == nil && read("Vultr $6 1/15").day == Day(2027, 1, 15) && read("Vultr $6 25/12").day == Day(2026, 12, 25))
    }

    @Test func 货币() {
        for (text, code) in [("NT$300", "TWD"), ("A$12", "AUD"), ("CA$12", "CAD"), ("HK$38", "HKD"), ("€9.99", "EUR"), ("£8", "GBP"), ("1200日元", "JPY"), ("30块", "CNY"), ("￥25", "CNY"), ("12美金", "USD"), ("100 TL", "TRY"), ("20美元", "USD"), ("美元 20", "USD"), ("30元", "CNY"), ("30人民币", "CNY"), ("9欧元", "EUR"), ("38港元", "HKD"), ("12加元", "CAD"), ("12澳元", "AUD"), ("8英镑", "GBP"), ("80里拉", "TRY")] {
            #expect(read("某服务 \(text)").currency == code, "\(text)")
            #expect(read("某服务 \(text)").name == "某服务", "\(text)")
        }
    }

    @Test func 每月三十一号_二月也记得住() {
        let q = QuickLine("健身房 300元 每月31号", today: Day(2027, 2, 10), brands: brands)
        #expect(q?.day == Day(2027, 2, 28) && q?.monthDay == 31 && q?.name == "健身房")
        #expect(read("健身房 300元 每月31号").monthDay == nil && read("健身房 300元 每月31号").day == Day(2026, 12, 31))
    }

    @Test func 别的文字里的数字不会崩() {
        #expect(read("健身房 ٣天后").day == today + 3 && read("ジム ３０００円").amount == 3000 && read("test ۱۲月۳۰日 ५").amount == 5)
    }

    @Test func 没写的不编造() {
        let bare = read("某个服务")
        #expect(bare.amount == nil && bare.day == nil && !bare.saysCycle && bare.name == "某个服务")
        #expect(QuickLine("   ", today: today, brands: brands) == nil)
        #expect(read("2026年2月31日 A 5").day == Day(2026, 2, 28) && read("A 99月99日 5").day == nil)
    }

    @Test func 发件人的图标() {
        for (name, address, key) in [("DMIT, Inc.", "billing@dmit.io", "dmit"), ("PayPal", "service@intl.paypal.com", "paypal"), ("OpenAI", "noreply@tm.openai.com", "openai"), ("Anthropic", "team@mail.anthropic.com", "claude"), ("Amazon.co.jp", "auto-confirm@amazon.co.jp", "amazon"), ("someone", "notifications@github.com", "github"), ("Google One", "noreply@google.com", "googleone"), ("安全提醒", "no-reply@accounts.google.com", "google"), ("iCloud", "no_reply@email.apple.com", "icloud"), ("支付宝", "service@mail.alipay.com", "alipay"),
                                     ("PayPal", "service@paypa1.example.net", nil), ("PayPal", "a@paypal.example.net", nil), ("PayPal", "billing@pay-pal.example", nil), ("PayPal", "a@paypal.xyz", nil), ("Anna", "anna@icloud.com", nil), ("QQ音乐", "12345@qq.com", nil), ("Proton", "someone@proton.me", nil), ("Proton", "no-reply@notify.proton.me", "proton"), ("GitHub", "", nil)] as [(String, String, String?)] { #expect(brands.sender(name, address)?.key == key, "\(name) \(address)") }
    }

    @Test func 服务名不会误认() {
        #expect(brands.match("Promotion 工具") == nil && brands.match("my Notion") != nil && brands.match("YouTube Premium")?.key == "youtube" && brands.match("我的GitHub账号")?.key == "github")
        // 名字更具体的优先
        for (name, key) in [("YouTube Music", "youtubemusic"), ("Apple", "apple"), ("Apple Music 家庭版", "applemusic"), ("GitHub Copilot", "copilot"), ("Amazon Prime Video", "primevideo"), ("爱奇艺大会员", "iqiyi"), ("B站大会员", "bilibili"), ("Google One 2TB", "googleone"), ("淘宝88VIP", "taobao")] { #expect(brands.match(name)?.key == key, "\(name)") }
        for name in ["健身房", "房租", "Maximum", "Boxing Club", "Rendering", ""] { #expect(brands.match(name) == nil, "\(name)") }
    }

    @Test func 图标表没有重复和坏数据() {
        #expect(brands.all.count > 200 && Set(brands.all.map(\.key)).count == brands.all.count)
        let names = brands.all.flatMap(\.names)
        #expect(Set(names).count == names.count && names.allSatisfy { $0 == $0.lowercased() && !$0.isEmpty })
        for b in brands.all { #expect(b.color.count == 7 && UInt32(b.color.dropFirst(), radix: 16) != nil && (b.manage.map { URL(string: $0)?.scheme == "https" } ?? true), "\(b.key)") }
    }
}

@Suite struct 存储 {
    func temporary() -> Store { Store(folder: FileManager.default.temporaryDirectory.appending(path: "mio-test-\(UUID().uuidString)")) }
    func sample(_ n: Int = 1) -> Database { var d = Database(); d.subscriptions = (0..<n).map { sub("订阅\($0)", 10, Day(2026, 12, 25)) }; return d }

    @Test func 存了再读完全一样() throws {
        let store = temporary(); defer { try? FileManager.default.removeItem(at: store.folder) }
        var db = sample(3); db.subscriptions[0].handled = Day(2026, 12, 25); db.subscriptions[1].snooze = .init(due: Day(2026, 12, 25), until: Date(timeIntervalSince1970: 1_800_000_000))
        db.settings.hotkey = "768-46"; db.settings.setupSeen = true; db.settings.coat = .apricot; db.settings.muted = ["a@example.com"]; db.subscriptions[2].told = .init(due: Day(2026, 12, 25), on: Day(2026, 12, 24))
        try store.save(db, today: Day(2026, 12, 24))
        #expect(store.load().0 == db && store.load().1 == .file)
        let mode = try FileManager.default.attributesOfItem(atPath: store.file.path)[.posixPermissions] as? Int
        #expect(mode == 0o600)
    }

    @Test func 第一次打开是空的() { #expect(temporary().load() == (Database(), .fresh)) }

    @Test func 主文件坏了退到备份_坏文件留着() throws {
        let store = temporary(); defer { try? FileManager.default.removeItem(at: store.folder) }
        try store.save(sample(1), today: Day(2026, 12, 23))
        try store.save(sample(2), today: Day(2026, 12, 24))
        try Data("{坏掉".utf8).write(to: store.file)
        let (db, from) = store.load()
        #expect(db.subscriptions.count == 1 && from == .backup("mio-2026-12-24.json"))
        #expect(try FileManager.default.contentsOfDirectory(atPath: store.folder.path).contains { $0.hasPrefix("mio-damaged-") })
    }

    @Test func 更新版本写的只看不动() throws {
        let store = temporary(); defer { try? FileManager.default.removeItem(at: store.folder) }
        try store.save(sample(1), today: Day(2026, 12, 23))
        for text in [#"{"version":\#(Store.version + 1),"subscriptions":[{"anchor":"2026-12-25","name":"新"}],"tags":[1]}"#, #"{"version":9,"items":{}}"#] {
            try Data(text.utf8).write(to: store.file)
            #expect(store.load().1 == .newer)
            #expect(try String(contentsOf: store.file, encoding: .utf8) == text, "原来的文件不能动")
            #expect(throws: Store.Problem.newer) { _ = try Store.decode(Data(text.utf8)) }
        }
    }

    @Test func 读不出来又挪不开时只看不动() throws {
        let store = temporary(), fm = FileManager.default
        defer { try? fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: store.folder.path); try? fm.removeItem(at: store.folder) }
        try store.save(sample(1), today: Day(2026, 12, 23)); try store.save(sample(2), today: Day(2026, 12, 24))
        try fm.setAttributes([.posixPermissions: 0o000], ofItemAtPath: store.file.path)
        try fm.setAttributes([.posixPermissions: 0o500], ofItemAtPath: store.folder.path)
        let (db, from) = store.load()
        #expect(from == .stuck && db.subscriptions.count == 1)
    }

    @Test func 离谱的数字收到合理范围() throws {
        let wild = #"{"subscriptions":[{"id":"00000000-0000-0000-0000-000000000001","anchor":"2026-12-25","amount":"-5","leads":[-9223372036854775808,9223372036854775807,3,3,1],"monthDay":77,"cycle":{"count":9223372036854775807,"unit":"year"}},{"id":"00000000-0000-0000-0000-000000000001","anchor":"2026-12-25","amount":"NaN","leads":[40],"cycle":{"count":-3,"unit":"month"}}]}"#
        let all = try Store.decode(Data(wild.utf8)).subscriptions, today = Day(2026, 12, 24)
        #expect(all[0].leads == [3, 1] && all[0].amount == 0 && all[0].monthDay == nil && all[0].cycle.count == 99 && all[1].cycle.count == 1 && all[1].leads == [] && all[1].amount == 0)
        #expect(all[0].id != all[1].id, "编号不能重复")
        _ = ReminderPlan(zone: .gmt).upcoming(all, after: Date(timeIntervalSince1970: 1_798_000_000)); _ = Ledger.upcoming(all, today: today); _ = Ledger.yearly(all)
        #expect(throws: (any Error).self) { _ = try Store.decode(Data(#"{"subscriptions":[{"anchor":"99999999999-01-01"}]}"#.utf8)) }
    }

    @Test func 备份只留最近七份() throws {
        let store = temporary(); defer { try? FileManager.default.removeItem(at: store.folder) }
        for n in 0..<12 { try store.save(sample(n), today: Day(2026, 12, 1) + n) }
        #expect(store.backupNames().count == Store.keptBackups && store.backupNames().last == "mio-2026-12-12.json")
        // 导入前单独留的那份不算在内，也不会被清掉
        try store.keepCopy(sample(5), name: "before-import-1.json"); try store.save(sample(1), today: Day(2026, 12, 20))
        #expect(store.backupNames().count == Store.keptBackups)
        #expect(try Store.decode(Data(contentsOf: store.folder.appending(path: "Backups/before-import-1.json"))).subscriptions.count == 5)
    }

    @Test func 缺了字段的旧文件也能读() throws {
        let old = #"{"subscriptions":[{"anchor":"2026-12-25","name":"旧","amount":"9.99"}],"settings":{"coat":"calico","quiet":false,"pictures":true}}"#
        let db = try Store.decode(Data(old.utf8))
        #expect(db.subscriptions[0].amount == Decimal(string: "9.99")! && db.subscriptions[0].cycle == .monthly && db.settings.coat == .patch && !db.settings.quiet && db.settings.remindAt == 540)
        #expect(!db.settings.autoPictures, "以前默认取图，存下的那一项不算数")
    }
}
