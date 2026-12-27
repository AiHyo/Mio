import AppKit
import MioCore
import MioMail
import Observation

enum Tab { case subs, mail }
/// 系统的一项许可：允许了、关掉了、还没问过
enum Access: String { case allowed, denied, unasked }

/// 面板或窗口里的一叠页面，加上提示和确认框
@Observable final class Nav {
    enum Page: Hashable {
        case add, new, found, edit(UUID), letter(Letter)
        /// 空着是新建一张
        case card(Card.ID?)
    }
    struct Toast: Identifiable { let id = UUID(); let text: String; let undo: (() -> Void)? }
    struct Ask: Identifiable {
        struct Choice: Identifiable { let id = UUID(); let title: String; var kind = Pill.Kind.plain; var out = false; let act: () -> Void }
        let id = UUID(); let title: String; let text: String; var cat = true; let choices: [Choice]
    }

    /// 正在新建、还没点“添加”的订阅。dated、cycled、priced 是日期、周期、货币定下来没有；bill 是从账单页上认出来的原样
    /// chosen 是自己在菜单里选的货币。截图里的金额没写是哪种货币时，只认这个
    struct Draft { var sub: Subscription; var dated = false, cycled = true, priced = true; var bill: Bill?, chosen: String? }
    /// 一张截图里认出来好几个订阅时，一个一个地加
    struct Found: Identifiable { let id = UUID(); let bill: Bill; var added = false }

    var pages: [Page] = []
    var draft: Draft?
    /// 正在新建、还没点“添加”的卡，和是在哪一页点的“＋”：加好了就选给那一页的订阅
    var card: Card?
    @ObservationIgnored private(set) var payer: Page?
    /// 正在当场写一个新分组。这时按 Esc 只退掉它，不退回上一页
    @ObservationIgnored var naming = false
    /// 添加页里写的字
    var query = ""
    var found: [Found] = []
    var toast: Toast?
    var ask: Ask?
    private var toastTimer: Timer?
    /// 面板收起时还没填完的新订阅，后放下的先拿起来。草稿一直留着；只在搜索框里写了几个字的，留十分钟
    @ObservationIgnored private var kept: [(pages: [Page], draft: Draft?, card: Card?, payer: Page?, query: String, found: [Found], until: Date)] = []
    /// 正在看的信。去浏览器填个验证码再回来，两分钟内打开还停在这封
    @ObservationIgnored private var glance: (letter: Letter, until: Date)?
    /// 自己离开了，不是收起面板：正在看的账单也不要了
    @ObservationIgnored var onLeave: () -> Void = {}

    /// 已经在下面的，退回到那一页，不再叠一层
    func push(_ page: Page) { closeToast(); Motion.run { if let i = pages.firstIndex(of: page) { pages.removeSubrange((i + 1)...) } else { pages.append(page) } } }
    func addCard() { payer = pages.last; card = Card(kind: .credit); push(.card(nil)) }
    /// 点加号：有没填完的就接着填
    func add() { closeToast(); Motion.run { if !keeping || !pickUp() { pages.append(.add) } } }
    private var keeping: Bool { kept.contains { $0.pages != [.add] } }
    /// 退回上一页。退到底就是不要了
    func pop() { let left = pages.last; Motion.run { _ = pages.popLast(); if pages.isEmpty { wipe() } }; if left == .add { onLeave() }; if left == .card(nil) { card = nil } }
    func clear() { wipe(); onLeave() }
    private func wipe() { pages = []; draft = nil; card = nil; query = ""; found = [] }
    /// 这几页的东西没了。收着的那几份里也去掉
    func forget(_ gone: (Page) -> Bool) {
        if pages.contains(where: gone) { Motion.run { pages.removeAll(where: gone) } }
        for i in kept.indices { kept[i].pages.removeAll(where: gone) }
        kept.removeAll { $0.pages.isEmpty }
    }

    /// 收起面板：点到外面、切去别的应用都会走到这里。编辑是随改随存的，不用留
    func rest() {
        glance = if case .letter(let m) = pages.last { (m, Now.date + 120) } else { nil }
        dropLetters()
        if let i = pages.lastIndex(where: unfinished) { kept.append((Array(pages[...i]), draft, card, payer, query, found, .distantFuture)) }
        else if pages.last == .add, !query.allSatisfy(\.isWhitespace) { kept.removeAll { $0.pages == [.add] }; kept.append((pages, nil, nil, nil, query, [], Date() + 600)) }
        reset()
    }
    /// 有没填完的东西。它上面随改随存的那几页不用留
    private func unfinished(_ page: Page) -> Bool {
        switch page { case .new: draft != nil; case .found: true; case .card(nil): card.map { $0.kind != .credit || !($0.brand + $0.last4 + $0.group).isEmpty } ?? false; default: false }
    }

    /// 面板收着时填好的，先收起来等人回来
    func keep(_ page: Page, draft: Draft? = nil, found: [Found] = []) { kept.append(([.add, page], draft, nil, nil, "", found, .distantFuture)) }

    private func dropLetters() { pages.removeAll { if case .letter = $0 { true } else { false } } }
    /// 换了邮箱，原来那个邮箱的信不能再留着
    func forgetLetters() { glance = nil; dropLetters() }

    func show(_ letter: Letter) {
        if case .letter(let m) = pages.last, m.same(as: letter) { return }
        closeToast(); Motion.run { dropLetters(); pages.append(.letter(letter)) }
    }

    /// 接着看刚才那封信，或者接着填上次没填完的
    func resume() {
        if let g = glance, g.until > Now.date { glance = nil; pages = [.letter(g.letter)] } else { pickUp() }
    }

    /// 没有没填完的就返回假
    @discardableResult private func pickUp() -> Bool {
        kept.removeAll { $0.until <= Date() }
        guard let k = kept.popLast() else { return false }
        pages = k.pages; draft = k.draft; card = k.card; payer = k.payer; query = k.query; found = k.found
        return true
    }

    func say(_ text: String, undo: (() -> Void)? = nil) {
        toastTimer?.invalidate()
        Motion.run(Motion.pop) { toast = Toast(text: text, undo: undo) }
        toastTimer = Timer.scheduledTimer(withTimeInterval: undo == nil ? 3.2 : 6, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.closeToast() } }
    }

    func closeToast() { toastTimer?.invalidate(); toastTimer = nil; if toast != nil { Motion.run { toast = nil } } }
    func reset() { toastTimer?.invalidate(); toastTimer = nil; wipe(); toast = nil; ask = nil }
}

/// 全部数据和操作。界面只读它、调它，不自己存东西。
@Observable final class Model {
    private(set) var db: Database
    private(set) var today: Day
    var tab = Tab.subs
    /// 猫正在开心
    private(set) var joyful = false
    /// 上次写进硬盘的时间。没写进去就空着
    private(set) var written: Date?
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
    let scanner = Scanner(), updater: Updater
    /// 打开系统的选窗口界面，看选中的那个窗口
    @ObservationIgnored var pickWindow: (Nav) -> Void = { _ in }

    init(store: Store, saved: Database, from: Store.Source) {
        self.store = store; db = saved; fresh = from == .fresh
        today = Day(Now.date, in: .current)
        brands = Brands(contentsOf: Bundle.main.url(forResource: "brands", withExtension: "z") ?? URL(filePath: "/dev/null"))
        mail = MailBox(folder: store.folder); updater = Updater(folder: store.folder)
        Words.use(db.settings.language)
        for nav in [panel, window] { nav.onLeave = { [weak self, weak nav] in if let self, let nav, scanner.target === nav { scanner.cancel() } } }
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
    var groups: [String] { Self.names(subs.map(\.group)) }
    var cardGroups: [String] { Self.names(db.cards.map(\.group)) }
    private static func names(_ all: [String]) -> [String] { var seen: [String] = []; for g in all where !g.isEmpty && !seen.contains(g) { seen.append(g) }; return seen }
    /// 按分组排好的卡，没分组的在最后
    var cards: [Card] { (cardGroups + [""]).flatMap { g in db.cards.filter { $0.group == g } } }
    var plan: ReminderPlan { ReminderPlan(remindAt: settings.remindAt, quiet: settings.quiet) }
    /// 面板停在订阅首页，该处理的扣款就摆在最上面
    var atHome: Bool { tab == .subs && panel.pages.isEmpty }

    func sub(_ id: UUID) -> Subscription? { subs.first { $0.id == id } }
    func card(_ id: Card.ID?) -> Card? { db.cards.first { $0.id == id } }
    func subs(on card: Card.ID) -> [Subscription] { active.filter { $0.card == card } }
    /// 没记图标的按名字认，以后图标表变大了，旧数据也能用上
    func brand(_ s: Subscription) -> Brand? { brands[s.icon] ?? brands.match(s.name) }

    /// 过期没处理的排在前面，其余按下一次扣款日
    private func soonest(_ a: Subscription, _ b: Subscription) -> Bool { (order(a), a.name) < (order(b), b.name) }
    private func order(_ s: Subscription) -> Int { if case .passed(let c, _) = s.status(on: today) { c.day.number } else { s.coming(from: today).day.number } }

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
        do { try store.save(db, today: today); written = Date() } catch {
            written = nil
            // 晚一步说，免得被紧跟着的“已添加”盖掉
            DispatchQueue.main.async { [weak self] in if let self { for n in [panel, window] { n.say(T("没有存上：%@", error.localizedDescription)) } } }
        }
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

    /// 这一期的钱已经付了。和“知道了”不同：不再算进合计，直接看下一期
    func pay(_ id: UUID, due: Day? = nil, in nav: Nav?) {
        guard let s = sub(id), let charge = s.payable(on: today, due: due) else { return }
        let back = undo([id]) { $0.paid = $1.paid }
        Motion.run { change(id) { $0.pay(charge) } }
        smile(1.9)
        nav?.say(T("%@这期已付", Say.date(charge.day, from: today)), undo: back)
    }

    func unpay(_ id: UUID) { Motion.run { change(id) { $0.paid = nil } } }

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

    /// 不知道是哪种货币的，只写数
    static func price(_ a: Decimal, _ code: String?) -> String { code.map { Money.text(a, $0) } ?? "\(a)" }

    /// 从账单页上认出来的：认出来几项填几项，没把握的空着
    func draft(from b: Bill) -> Nav.Draft {
        var s = Subscription(name: b.name, amount: b.amount ?? 0, currency: b.currency ?? usualCurrency, cycle: b.cycle ?? .monthly, anchor: b.day ?? today)
        s.icon = b.brand ?? brands.match(b.name)?.key; s.monthDay = b.monthDay; s.leads = settings.defaultLeads(for: s.cycle, trial: b.trial); s.trial = b.trial
        if b.cards.count == 1 { s.card = db.card(like: b.cards[0])?.id }
        return Nav.Draft(sub: s, dated: b.day != nil, cycled: b.cycle != nil, priced: b.currency != nil || (b.amount == nil && b.amounts.isEmpty), bill: b)
    }

    /// 在订阅列表或添加页按 ⌘V，剪贴板里是图：拿去看账单
    func pasteImage(into nav: Nav) -> Bool {
        guard nav.ask == nil, nav.pages.isEmpty ? nav === window || tab == .subs : nav.pages.last == .add, Clip.isImage else { return false }
        paste(into: nav); return true
    }

    func paste(into nav: Nav) {
        guard Clip.hasImage else { nav.say(T("剪贴板里没有图。先按 ⌃⇧⌘4 截下账单，再来粘贴")); return }
        guard let image = Clip.image() else { nav.say(T("没拿到剪贴板里的图。系统问能不能粘贴时，点“允许”")); return }
        if nav.pages.last != .add { nav.push(.add) }
        scanner.read(image, today: today, for: nav)
    }

    /// 面板收着的时候看完了，有话要说：没看成、没看出来、已经不扣款了
    @ObservationIgnored private var landed: [Bill]??

    /// 面板收着的时候看完的。认出来的先当草稿收好，等人回来
    func land(_ bills: [Bill]?) {
        landed = nil  // 前一张没看成的话，不用再说了
        if let bills, bills.count > 1 { panel.keep(.found, found: bills.map { .init(bill: $0) }) }
        else if let b = bills?.first, !b.stopped { panel.keep(.new, draft: draft(from: b)) }
        else { landed = .some(bills) }
    }

    /// 打开面板：先接着看账单，再接着上次没填完的
    func resume() {
        if scanner.reading, scanner.target === panel { panel.pages = [.add] } else if let bills = landed { landed = nil; panel.pages = [.add]; deliver(bills, to: panel) } else { panel.resume(); if case .letter = panel.pages.last { tab = .mail } }
    }

    /// 截图看完了。什么都没保存，只是把“新建订阅”页填好
    func deliver(_ bills: [Bill]?, to nav: Nav) {
        nav.found = []; if nav === panel { landed = nil }
        guard let bills else { nav.say(T("这张图没看成，再试一次")); return }
        func fill(_ b: Bill) { nav.draft = draft(from: b); nav.push(.new) }
        guard let first = bills.first else { nav.say(T("没看出订阅信息。截图里要有名称、金额或扣款日")); return }
        if bills.count > 1 { nav.found = bills.map { Nav.Found(bill: $0) }; nav.push(.found); return }
        guard first.stopped else { fill(first); return }
        Motion.run { nav.ask = .init(title: T("这个订阅不会再扣款了"), text: T("页面上写着已经取消，或者关掉了自动续费。"), choices: [.init(title: T("还是要记")) { fill(first) }, .init(title: T("不用记了"), kind: .primary) {}]) }
    }

    func add(_ draft: Subscription) {
        var s = draft
        s.name = s.name.trimmingCharacters(in: .whitespacesAndNewlines); s.since = Now.date
        // 草稿收着的时候，那张卡可能删掉了
        s.card = card(s.card)?.id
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
        for n in [panel, window] { n.forget { $0 == .edit(id) } }
        Motion.run { db.subscriptions.removeAll { $0.id == id }; changed() }
        nav.say(T("已删除 %@", s.name))
    }

    func rename(group: String, to name: String) { for i in db.subscriptions.indices where db.subscriptions[i].group == group { db.subscriptions[i].group = name }; changed() }

    func dissolve(group: String, in nav: Nav) {
        let back = undo(subs.filter { $0.group == group }.map(\.id)) { $0.group = $1.group }
        Motion.run { rename(group: group, to: "") }
        nav.say(T("已解散“%@”", group), undo: back)
    }

    // MARK: 银行卡

    /// 存下新卡，顺手选给要加它的那个订阅
    func addCard(in nav: Nav) {
        guard var c = nav.card, c.isComplete else { return }
        c.brand = c.brand.trimmingCharacters(in: .whitespaces)
        let n = db.cards.count
        nav.pop()
        let id = keep(c), new = db.cards.count > n
        switch nav.payer {
        case .new: nav.draft?.sub.card = id
        case .edit(let s) where sub(s) != nil: change(s) { $0.card = id }
        default: nav.say(new ? T("已添加 %@", Say.card(c)) : T("已经有这张卡了"), undo: new ? { [weak self] in self?.drop(card: id) } : nil)
        }
    }

    /// 这个订阅用这张卡付
    func pay(_ id: UUID, with card: Card.ID, in nav: Nav) {
        guard let s = sub(id) else { return }
        // 后来又选了别的卡的，不动它
        let back = undo([id]) { if $0.card == card { $0.card = $1.card } }
        Motion.run { change(id) { $0.card = card } }
        nav.say(T("已记下，%@ 用这张付", s.name), undo: back)
    }

    /// 存下一张卡，返回它的编号。已经有的就是原来那张
    func keep(_ c: Card) -> Card.ID { Motion.run { let id = db.keep(c); changed(); return id } }

    func change(card id: Card.ID, soon: Bool = false, _ edit: (inout Card) -> Void) {
        guard let i = db.cards.firstIndex(where: { $0.id == id }) else { return }
        var c = db.cards[i]; edit(&c)
        if c != db.cards[i] { Motion.run { db.cards[i] = c }; changed(soon: soon) }
    }

    private func drop(card id: Card.ID) {
        for n in [panel, window] { n.forget { $0 == .card(id) } }
        Motion.run {
            db.cards.removeAll { $0.id == id }
            for i in db.subscriptions.indices where db.subscriptions[i].card == id { db.subscriptions[i].card = nil }
            changed()
        }
    }

    func delete(card id: Card.ID, in nav: Nav) {
        guard let i = db.cards.firstIndex(where: { $0.id == id }) else { return }
        let c = db.cards[i], users = subs.filter { $0.card == id }.map(\.id)
        drop(card: id)
        nav.say(T("已删除 %@", Say.card(c)), undo: { [weak self] in
            guard let self, card(id) == nil else { return }
            Motion.run {
                self.db.cards.insert(c, at: min(i, self.db.cards.count))
                // 这中间选了别的卡的，不动它
                for i in self.db.subscriptions.indices where users.contains(self.db.subscriptions[i].id) && self.db.subscriptions[i].card == nil { self.db.subscriptions[i].card = id }
                self.changed()
            }
        })
    }

    func rename(cardGroup old: String, to name: String) { for i in db.cards.indices where db.cards[i].group == old { db.cards[i].group = name }; changed() }

    func dissolve(cardGroup name: String, in nav: Nav) {
        let ids = db.cards.filter { $0.group == name }.map(\.id)
        Motion.run { rename(cardGroup: name, to: "") }
        nav.say(T("已解散“%@”", name), undo: { [weak self] in
            guard let self else { return }
            Motion.run { for i in self.db.cards.indices where ids.contains(self.db.cards[i].id) && self.db.cards[i].group.isEmpty { self.db.cards[i].group = name }; self.changed() }
        })
    }

    // MARK: 邮件

    /// 连上了才记下地址。返回给用户看的问题，没问题就是空
    func link(_ address: String, _ password: String, in nav: Nav) async -> String? {
        let old = settings.mailAccount
        if let problem = await mail.connect(address, password: password, primaryOnly: settings.primaryOnly) { return problem }
        set { $0.mailAccount = address }; smile(1.9)
        if let old, old != address { leave(old, in: nav, ask: false) }
        return nil
    }

    func unlink(in nav: Nav) {
        let old = settings.mailAccount
        mail.disconnect(); set { $0.mailAccount = nil }
        if let old { leave(old, in: nav, ask: true) }
    }

    /// 不再用这个邮箱了：它的信和密码都不留。用户自己要断开的，才让 macOS 弹窗问
    private func leave(_ account: String, in nav: Nav, ask: Bool) {
        panel.forgetLetters(); window.forgetLetters()
        Task { if await !Secrets.shared.delete(account, ask: ask) { nav.say(T("密码没删掉，请到“钥匙串访问”里删掉“Mio”")) } }
    }

    /// 正文到了，人看到了，才算读过
    func read(_ letter: Letter) { if mail.now(letter)?.unread == true { mark(letter, unread: false) } }

    /// 现在不处理，留成未读，退回列表
    func setAside(_ letter: Letter, in nav: Nav) { mark(letter, unread: true); nav.pop() }

    /// 寄信的商家有哪几个订阅，只要这期能标“已付”的和已经标过的
    func subs(about letter: Letter) -> [Subscription] {
        Array(active.filter { ($0.payable(on: today) ?? $0.settled(on: today)) != nil && letter.comes(from: $0, brands) }.prefix(3))
    }

    func mark(_ letter: Letter, unread: Bool) { if mail.now(letter) != nil { Motion.run { mail.mark([letter.id], unread: unread) }; onChange() } }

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
        for n in [panel, window] { n.forget { switch $0 { case .edit(let id): sub(id) == nil; case .card(let id?): card(id) == nil; default: false } } }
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
