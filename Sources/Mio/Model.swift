import AppKit
import MioCore
import Observation

enum Tab { case subs, mail }
/// 系统的一项许可：允许了、关掉了、还没问过
enum Access: String { case allowed, denied, unasked }

/// 面板或窗口里的一叠页面，加上提示和确认框
@Observable final class Nav {
    enum Page: Hashable {
        case add, new, edit(UUID)
    }
    struct Toast: Identifiable { let id = UUID(); let text: String; let undo: (() -> Void)? }
    struct Ask: Identifiable {
        struct Choice: Identifiable { let id = UUID(); let title: String; var kind = Pill.Kind.plain; var out = false; let act: () -> Void }
        let id = UUID(); let title: String; let text: String; var cat = true; let choices: [Choice]
    }

    /// 正在新建、还没点“添加”的订阅
    struct Draft { var sub: Subscription; var dated = false }

    var pages: [Page] = []
    var draft: Draft?
    /// 添加页里写的字
    var query = ""
    var toast: Toast?
    var ask: Ask?
    private var toastTimer: Timer?
    /// 面板收起时还没填完的新订阅。草稿一直留着；只在搜索框里写了几个字的，留十分钟
    @ObservationIgnored private var kept: (pages: [Page], draft: Draft?, query: String, until: Date)?

    func push(_ page: Page) { closeToast(); Motion.run { pages.append(page) } }
    /// 点加号：有没填完的就接着填
    func add() { closeToast(); Motion.run { if kept?.draft == nil || !resume() { pages.append(.add) } } }
    /// 退回上一页。退到底就是不要了
    func pop() { Motion.run { _ = pages.popLast(); if pages.isEmpty { clear() } } }
    func clear() { pages = []; draft = nil; query = "" }

    /// 收起面板：点到外面、切去别的应用都会走到这里。编辑是随改随存的，不用留
    func rest() {
        if pages.last == .new, let draft { kept = (pages, draft, query, .distantFuture) }
        else if pages.last == .add, !query.allSatisfy(\.isWhitespace), kept?.draft == nil { kept = (pages, nil, query, Date() + 600) }
        reset()
    }

    /// 接着填上次没填完的。没有就返回假
    @discardableResult func resume() -> Bool {
        guard let k = kept else { return false }
        kept = nil
        guard Date() < k.until else { return false }
        pages = k.pages; draft = k.draft; query = k.query
        return true
    }

    func say(_ text: String, undo: (() -> Void)? = nil) {
        toastTimer?.invalidate()
        Motion.run(Motion.pop) { toast = Toast(text: text, undo: undo) }
        toastTimer = Timer.scheduledTimer(withTimeInterval: undo == nil ? 3.2 : 6, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.closeToast() } }
    }

    func closeToast() { toastTimer?.invalidate(); toastTimer = nil; if toast != nil { Motion.run { toast = nil } } }
    func reset() { toastTimer?.invalidate(); toastTimer = nil; clear(); toast = nil; ask = nil }
}

/// 全部数据和操作。界面只读它、调它，不自己存东西。
@Observable final class Model {
    private(set) var db: Database
    private(set) var today: Day
    var tab = Tab.subs
    /// 猫正在开心
    private(set) var joyful = false
    /// 刚加的那条，列表滚过去让人看见
    private(set) var revealed: UUID?
    /// 键盘上下键选中的那条
    var cursor: UUID?
    /// 系统让不让弹通知、登录时开不开。空着是还不知道
    var notes: Access?
    var login: Bool?
    /// 让猫看向某处（面板坐标），平时为空
    var gaze: CGPoint?
    let panel = Nav(), window = Nav()
    let mail: MailBox

    /// 第一次打开，什么都还没有
    @ObservationIgnored let fresh: Bool
    @ObservationIgnored let brands: Brands
    @ObservationIgnored private let store: Store
    @ObservationIgnored private var joyTimer: Timer?
    @ObservationIgnored private var saveTimer: Timer?
    /// 数量变了：重画菜单栏图标
    @ObservationIgnored var onChange: () -> Void = {}
    /// 用户改了订阅或设置：重新安排提醒
    @ObservationIgnored var onEdit: () -> Void = {}
    /// 换了语言：系统替我们保管的文字也要换
    @ObservationIgnored var onLanguage: () -> Void = {}
    /// 去打开系统通知、登录时打开。返回给用户看的问题，没问题就是空
    @ObservationIgnored var openNotes: () -> Void = {}
    @ObservationIgnored var openLogin: () -> String? = { nil }

    init(store: Store, saved: Database, from: Store.Source) {
        self.store = store; db = saved; fresh = from == .fresh
        today = Day(Now.date, in: .current)
        brands = Brands(contentsOf: Bundle.main.url(forResource: "brands", withExtension: "json") ?? URL(filePath: "/dev/null"))
        mail = MailBox(folder: store.folder)
        Words.use(db.settings.language)
        // 下次打开面板时告诉用户，数据是从备份里找回来的
        if case .backup(let name) = from, let day = Day(iso: String(name.dropFirst(4).dropLast(5))) {
            panel.ask = .init(title: T("数据文件坏了，已用备份恢复"), text: T("用的是%@那份，之后改过的内容要再看一眼。坏的文件也留着。", Say.date(day, from: today)), cat: false, choices: [.init(title: T("知道了"), kind: .primary) {}])
        }
    }

    // MARK: 读

    var subs: [Subscription] { db.subscriptions }
    var settings: Settings { db.settings }
    var active: [Subscription] { subs.filter { $0.ended == nil }.sorted(by: soonest) }
    var ended: [Subscription] { subs.filter { $0.ended != nil }.sorted { ($0.ended!, $0.name) > ($1.ended!, $1.name) } }
    var due: [Subscription] { active.filter { $0.status(on: today).isDue } }
    /// 分组名别太长：汉字算两格，最多 24 格
    static func short(_ s: String) -> String { var room = 24; return String(s.prefix { c in room -= c.isASCII ? 1 : 2; return room >= 0 }) }
    var groups: [String] { var seen: [String] = []; for s in subs where !s.group.isEmpty && !seen.contains(s.group) { seen.append(s.group) }; return seen }
    var plan: ReminderPlan { ReminderPlan(remindAt: settings.remindAt, quiet: settings.quiet) }
    /// 面板停在订阅首页，该处理的扣款就摆在最上面
    var atHome: Bool { tab == .subs && panel.pages.isEmpty }

    func sub(_ id: UUID) -> Subscription? { subs.first { $0.id == id } }
    /// 没记图标的按名字认，以后图标表变大了，旧数据也能用上
    func brand(_ s: Subscription) -> Brand? { brands[s.icon] ?? brands.match(s.name) }

    /// 过期没处理的排在前面，其余按下一次扣款日
    private func soonest(_ a: Subscription, _ b: Subscription) -> Bool { (order(a), a.name) < (order(b), b.name) }
    private func order(_ s: Subscription) -> Int { if case .passed(let c, _) = s.status(on: today) { c.day.number } else { s.next(from: today).day.number } }

    /// 默认货币用最常用的那个
    var usualCurrency: String {
        var count: [String: Int] = [:]
        for s in subs { count[s.currency, default: 0] += 1 }
        return count.max { ($0.value, $1.key) < ($1.value, $0.key) }?.key ?? "USD"
    }

    // MARK: 写

    /// 日期变了、唤醒了、换时区了
    func refreshDay() {
        let d = Day(Now.date, in: .current)
        if d != today { today = d }
        // 试用早就转成正常扣款的，从下一期起当普通订阅
        var all = subs
        for i in all.indices { let c = all[i].cycle; _ = all[i].graduate(on: today, from: settings.defaultLeads(for: c, trial: true), to: settings.defaultLeads(for: c, trial: false)) }
        if all != subs { db.subscriptions = all; save() }
        onChange()
    }

    func change(_ id: UUID, soon: Bool = false, _ edit: (inout Subscription) -> Void) {
        guard let i = db.subscriptions.firstIndex(where: { $0.id == id }) else { return }
        // 先改副本再放回去：改的过程中可能还要读别的数据
        let old = db.subscriptions[i], now = Now.date
        var s = old; edit(&s)
        guard s != old else { return }
        // 因为这一改才到点的，改的人就在眼前，不用再弹。本来就该弹的不受影响
        if plan.due([old], now: now).isEmpty, let r = plan.due([s], now: now).first { plan.tell(&s, r, now: now) }
        db.subscriptions[i] = s; changed(soon: soon)
    }

    func set(_ edit: (inout Settings) -> Void) {
        let old = settings
        var new = old; edit(&new)
        guard new != old else { return }
        db.settings = new
        if new.language != old.language { Words.use(new.language, remember: true); onLanguage() }
        changed()
    }

    /// 这些提醒送到了。不写是哪些，就是现在该弹的全部。popped 是弹出来的那一天，在面板里看到的不写
    func reminded(_ list: [Reminder]? = nil, popped: Day? = nil) {
        let plan = plan, now = Now.date
        var all = subs
        for r in list ?? plan.due(all, now: now) { if let i = all.firstIndex(where: { $0.id == r.subscription }) { plan.tell(&all[i], r, now: now, popped: popped) } }
        if all != subs { db.subscriptions = all; save() }
    }

    private func changed(soon: Bool = false) {
        onChange(); onEdit()
        saveTimer?.invalidate(); saveTimer = nil
        if soon { saveTimer = Timer.scheduledTimer(withTimeInterval: 0.6, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.save() } } } else { save() }
    }

    func save() {
        saveTimer?.invalidate(); saveTimer = nil
        do { try store.save(db, today: today) } catch { panel.say(T("没有存上：%@", error.localizedDescription)) }
    }

    /// 撤销只把这几条订阅的这几项改回去，中间变过的别的内容不受影响
    private func undo(_ ids: [UUID], _ put: @escaping (_ now: inout Subscription, _ old: Subscription) -> Void) -> () -> Void {
        let before = subs.filter { ids.contains($0.id) }
        return { [weak self] in
            guard let self else { return }
            Motion.run {
                for old in before { if let i = self.db.subscriptions.firstIndex(where: { $0.id == old.id }) { put(&self.db.subscriptions[i], old) } }
                self.changed()
            }
        }
    }

    /// due 是通知所属的那一期；日期后来改过的，旧通知就不再起作用
    func handle(_ id: UUID, due: Day? = nil, in nav: Nav?) {
        guard let s = sub(id), s.ended == nil, due == nil || due == s.next(from: today).day else { return }
        let back = undo([id]) { $0.handled = $1.handled; $0.snooze = $1.snooze }
        Motion.run { change(id) { $0.handled = $0.next(from: today).day; $0.snooze = nil } }
        smile()
        nav?.say(s.next(from: today).trialEnd ? T("试用到期前不再提醒") : T("这一期不再提醒"), undo: back)
    }

    func snooze(_ id: UUID, due: Day? = nil, until: Date, in nav: Nav?) {
        guard let s = sub(id), s.ended == nil, due == nil || due == s.next(from: today).day else { return }
        let back = undo([id]) { $0.snooze = $1.snooze }, day = Day(until, in: .current)
        Motion.run { change(id) { $0.snooze = .init(due: s.next(from: today).day, until: until) } }
        nav?.say(T("%@ %@ 再提醒", Say.relative(day - today), Say.clock(until)), undo: back)
    }

    /// 新建订阅的起点：默认货币、默认提前天数
    func draft(name: String = "", icon: String? = nil, from line: QuickLine? = nil) -> Nav.Draft {
        var s = Subscription(name: name, currency: line?.currency ?? usualCurrency, cycle: line?.cycle ?? .monthly, anchor: line?.day ?? today)
        s.icon = icon ?? line?.brand; s.amount = line?.amount ?? 0; s.monthDay = line?.monthDay; s.leads = settings.defaultLeads(for: s.cycle, trial: false)
        return Nav.Draft(sub: s, dated: line?.day != nil)
    }

    func add(_ draft: Subscription) {
        var s = draft
        s.name = s.name.trimmingCharacters(in: .whitespacesAndNewlines); s.since = Now.date
        db.subscriptions.append(s); changed(); smile(1.9)
    }

    func reveal(_ id: UUID) { revealed = nil; DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in self?.revealed = id } }
    /// 撤销刚才的添加
    func remove(_ id: UUID) { db.subscriptions.removeAll { $0.id == id }; changed() }

    func unsubscribe(_ id: UUID, in nav: Nav) {
        guard let s = sub(id) else { return }
        let back = undo([id]) { $0.ended = $1.ended; $0.snooze = $1.snooze }
        Motion.run { change(id) { $0.ended = today; $0.snooze = nil }; nav.pages.removeAll { $0 == .edit(id) } }
        smile(1.9); nav.say(T("一年少花 %@", Money.text(s.perYear, s.currency)), undo: back)
    }

    func revive(_ id: UUID, in nav: Nav) {
        guard let s = sub(id) else { return }
        let back = undo([id]) { $0.ended = $1.ended; $0.handled = $1.handled; $0.snooze = $1.snooze; $0.told = $1.told; $0.since = $1.since }
        Motion.run { change(id) { $0.revive(now: Now.date) }; nav.pages.removeAll { $0 == .edit(id) } }
        smile(); nav.say(T("%@ 已重新启用", s.name), undo: back)
    }

    func delete(_ id: UUID, in nav: Nav) {
        guard let s = sub(id) else { return }
        Motion.run { nav.pages.removeAll { $0 == .edit(id) }; db.subscriptions.removeAll { $0.id == id }; changed() }
        nav.say(T("已删除 %@", s.name))
    }

    func rename(group: String, to name: String) { for i in db.subscriptions.indices where db.subscriptions[i].group == group { db.subscriptions[i].group = name }; changed() }

    func dissolve(group: String, in nav: Nav) {
        let back = undo(subs.filter { $0.group == group }.map(\.id)) { $0.group = $1.group }
        Motion.run { rename(group: group, to: "") }
        nav.say(T("已解散“%@”", group), undo: back)
    }

    // MARK: 邮件

    /// 连上了才记下地址。返回给用户看的问题，没问题就是空
    func link(_ address: String, _ password: String) async -> String? {
        if let problem = await mail.connect(address, password: password, primaryOnly: settings.primaryOnly) { return problem }
        set { $0.mailAccount = address }; smile(1.9)
        return nil
    }

    func unlink(in nav: Nav) {
        let clean = mail.disconnect()
        set { $0.mailAccount = nil }
        if !clean { nav.say(T("密码没删掉，请到“钥匙串访问”里删掉“Mio”")) }
    }

    func open(_ letter: Letter) { mail.open(letter) }
    func mark(_ letter: Letter, unread: Bool) { Motion.run { mail.mark([letter.id], unread: unread) }; onChange() }

    func readAll(in nav: Nav) {
        let ids = mail.unread.map(\.id)
        Motion.run { mail.mark(ids, unread: false) }
        onChange(); smile(1.2)
        nav.say(T("全部标为已读"), undo: { [weak self] in Motion.run { self?.mail.mark(ids, unread: true) }; self?.onChange() })
    }

    func mute(_ letter: Letter, _ on: Bool, in nav: Nav) {
        set { $0.muted.removeAll { $0 == letter.address }; if on { $0.muted.append(letter.address) } }
        nav.say(on ? T("%@ 的新邮件不再弹通知", letter.from) : T("%@ 的新邮件会提醒你", letter.from))
    }

    func smile(_ seconds: Double = 1.5) {
        joyful = true; joyTimer?.invalidate()
        joyTimer = Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.joyful = false } }
    }

    // MARK: 备份

    func exportData() throws -> Data { var copy = db; copy.settings.mailAccount = nil; return try Store.encode(copy) }

    /// 导入会替换现有订阅和设置；邮箱连接保持不变
    func importData(_ data: Data) throws {
        var new = try Store.decode(data)
        new.settings.mailAccount = db.settings.mailAccount
        try store.keepCopy(db, name: "before-import-\(Int(Now.date.timeIntervalSince1970)).json")
        // 真的存进去了，才换掉现在的
        try store.save(new, today: today)
        db = new; Words.use(db.settings.language, remember: true); onLanguage(); changed()
    }
}

/// 现在几点。测试时可以整体挪动，例如 MIO_NOW=2026-12-25T08:59:50
enum Now {
    static var shift: TimeInterval = {
        guard let text = ProcessInfo.processInfo.environment["MIO_NOW"] else { return 0 }
        let f = DateFormatter(); f.locale = Money.plain; f.dateFormat = "yyyy-MM-dd'T'HH:mm:ss"
        return f.date(from: text)?.timeIntervalSinceNow ?? 0
    }()
    static var date: Date { Date().addingTimeInterval(shift) }
}
