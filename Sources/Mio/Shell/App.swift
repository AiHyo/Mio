import AppKit
import MioCore
import MioMail
import SwiftUI

typealias MioTheme = MioCore.Theme

/// 常驻的部分只有这里：一个菜单栏图标、一份数据、一个定时器。没有轮询。
final class App: NSObject, NSApplicationDelegate {
    private var model: Model!
    private var status: StatusItem!
    private var panel: PanelController!
    private var cards: CardController!
    private var system: SystemNotes!
    private var alarm: Alarm!
    private var service: Service!
    private var window: WindowController!
    private let hotkey = Hotkey(id: 1), scanKey = Hotkey(id: 2)
    private var ready = false
    /// 已经生效的设置，和它比才知道哪几项变了
    private var applied = Settings()

    static var folder: URL {
        if let path = ProcessInfo.processInfo.environment["MIO_HOME"] { return URL(filePath: path, directoryHint: .isDirectory) }
        return URL.applicationSupportDirectory.appending(path: "Mio", directoryHint: .isDirectory)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard takeOver() else { return }
        let store = Store(folder: Self.folder), (saved, from) = store.load()
        if from == .newer || from == .stuck { refuse(from, store.file); return }
        model = Model(store: store, saved: saved, from: from)
        status = StatusItem()
        panel = PanelController(model: model, status: status)
        cards = CardController(model: model, status: status)
        system = SystemNotes(model: model)
        alarm = Alarm(model: model, cards: cards, system: system)
        alarm.sight = { [weak self] in guard let self, panel.isOpen else { return .closed }; return model.atHome ? .home : .away }
        system.onChange = { [weak self] in guard let self else { return }; Motion.run { self.model.notes = self.system.access }; alarm.replan() }
        service = Service(model: model, cards: cards, system: system, hotkey: hotkey, scanKey: scanKey)
        window = WindowController(model: model, service: service)
        model.openNotes = { [weak self] in self?.service.openNotes() }
        model.openLogin = { [weak self] in self?.service.setLogin(true) ?? nil }
        panel.openPane = { [weak self] in self?.openWindow($0) }
        hotkey.onPress = { [weak self] in self?.panel.toggle() }
        scanKey.onPress = { [weak self] in self?.scanWindow() }
        model.pickWindow = { [weak self] nav in self?.scan(for: nav) }
        // 选好了窗口，就把面板亮出来，让人看到正在认
        model.scanner.onShot = { [weak self] in self?.showReading($0) }
        model.scanner.onDone = { [weak self] in self?.scanned($0, $1) }
        MainMenu.install()
        cards.onOpen = { [weak self] in self?.openPanel(mail: $0, $1) }
        system.onOpen = { [weak self] in self?.openPanel(mail: $0, $1) }
        panel.onOpen = { [weak self] in self?.seen() }
        // 在别的页面时到点的，收起面板再弹
        panel.onClose = { [weak self] in self?.alarm.check() }
        status.onClick = { [weak self] in self?.panel.toggle() }
        status.menu = { [weak self] in self?.menu() ?? NSMenu() }
        model.onChange = { [weak self] in self?.updateIcon() }
        model.onEdit = { [weak self] in self?.edited() }
        model.onLanguage = { [weak self] in MainMenu.install(); self?.system.setCategories() }
        let center = NotificationCenter.default, refresh: @Sendable (Notification) -> Void = { [weak self] _ in MainActor.assumeIsolated { self?.wakeUp() } }
        for name in [Notification.Name.NSCalendarDayChanged, .NSSystemClockDidChange, .NSSystemTimeZoneDidChange] { center.addObserver(forName: name, object: nil, queue: .main, using: refresh) }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main, using: refresh)
        DistributedNotificationCenter.default().addObserver(forName: .init("com.apple.screenIsUnlocked"), object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.unlocked() } }
        center.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.screenBack() } }
        model.mail.onChange = { [weak self] in self?.updateIcon() }
        model.mail.onFresh = { [weak self] in self?.newMail($0) }
        model.mail.onLocked = { [weak self] in self?.explain() }
        model.mail.start(model.settings.mailAccount, primaryOnly: model.settings.primaryOnly); Secrets.shared.tidy(keeping: model.settings.mailAccount)
        apply(); ready = true; updateIcon()
        // 先弄清系统替我们弹过哪些，再看有没有该提醒的，免得同一条说两遍
        Task { await alarm.start(); service.look() }
        // 刚更新完，人还等着看，打开面板说一声
        if let word = model.updater.landed(service.version) { DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in self?.panel.open { self?.model.panel.say(word) } } }
        // 第一次打开时直接亮出面板，让人知道它在哪；等图标先在菜单栏里站好
        if model.fresh, !Shelf.staged { DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in self?.panel.open() } }
        #if DEBUG || REHEARSAL
        Rehearsal.start(.init(model: model, panel: panel, status: status, cards: cards, alarm: alarm, window: window, system: system))
        #endif
    }

    /// 手上还有没送出去的提醒，先留给系统再退出
    func applicationShouldTerminate(_ app: NSApplication) -> NSApplication.TerminateReply {
        guard let alarm, alarm.started, alarm.waiting, system.allowed else { return .terminateNow }
        Task { await alarm.leave(); app.reply(toApplicationShouldTerminate: true) }
        // 不管出什么岔子，到点就走，不能退不掉
        RunLoop.main.add(Timer(timeInterval: 6.5, repeats: false) { _ in MainActor.assumeIsolated { NSApp.reply(toApplicationShouldTerminate: true) } }, forMode: .common)
        return .terminateLater
    }

    func applicationWillTerminate(_ notification: Notification) { model?.scanner.cancel(); model?.updater.leave(); model?.save(); model?.mail.close(); Secrets.shared.finish() }

    /// 已经有一份 Mio 开着（比如旧版本），让它先存好退出，免得两份抢同一个数据文件。同时打开的，后开的留下。
    /// 返回假表示旧的没退出，这一份就不开了
    private func takeOver() -> Bool {
        guard !Shelf.staged, let id = Bundle.main.bundleIdentifier else { return true }
        func order(_ a: NSRunningApplication) -> (Date, pid_t) { (a.launchDate ?? .distantPast, a.processIdentifier) }
        let others = NSRunningApplication.runningApplications(withBundleIdentifier: id).filter { $0 != .current && order($0) < order(.current) }
        func gone(within seconds: Double) -> Bool {
            let limit = Date() + seconds
            while others.contains(where: { !$0.isTerminated }) { if Date() > limit { return false }; RunLoop.current.run(until: Date() + 0.05) }
            return true
        }
        others.forEach { $0.terminate() }
        if gone(within: 8) { return true }
        // 卡死了才强制退出，而且先问过用户
        let a = NSAlert()
        a.messageText = T("之前开着的 Mio 没有反应"); a.informativeText = T("可以强制退出它，再打开这一份。最后几秒的改动可能没存上。"); a.addButton(withTitle: T("强制退出")); a.addButton(withTitle: T("取消"))
        NSApp.activate()
        if a.runModal() == .alertFirstButtonReturn { others.forEach { $0.forceTerminate() }; if gone(within: 5) { return true } }
        NSApp.terminate(nil)
        return false
    }

    /// 数据动不得时说清楚就退出，不冒险覆盖
    private func refuse(_ why: Store.Source, _ file: URL) {
        let title = why == .newer ? T("数据来自更新版本的 Mio") : T("数据文件读不出来")
        let text = why == .newer ? T("这一版读不全，怕弄丢内容，所以没有动它。请打开新版的 Mio。") : T("文件坏了，又没法改名保留，所以没有动它。检查一下这个文件夹的权限，再打开 Mio。")
        if Shelf.staged { print("打不开：\(title)") } else {
            let a = NSAlert()
            a.messageText = title; a.informativeText = text; a.addButton(withTitle: T("退出")); a.addButton(withTitle: T("在访达中显示"))
            NSApp.activate()
            if a.runModal() == .alertSecondButtonReturn { NSWorkspace.shared.activateFileViewerSelecting([file]) }
        }
        NSApp.terminate(nil)
    }

    /// 图标被挤掉或被别的工具挡住时，再打开一次 Mio 就能看到面板
    func applicationShouldHandleReopen(_ app: NSApplication, hasVisibleWindows: Bool) -> Bool { guard ready else { return false }; if !window.isOpen { panel.open() } else { window.open(nil) }; return false }
    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    /// 换了一天、改了时钟、唤醒、解锁：重新算今天，再看有没有该提醒的
    private func wakeUp() {
        alarm.check(); model.mail.check(force: true); lookForUpdate()
        // 等三秒，让在手机上读过的先核对掉
        if !held.isEmpty, !Presence.locked { let list = held; held = []; DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in self?.newMail(list) } }
    }

    private func lookForUpdate() { if model.settings.autoUpdate { model.updater.look() } }

    /// 解锁动画走完再说话。系统偶尔慢一拍才承认已经解锁，所以多看几次。
    private func unlocked(_ tries: Int = 3) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in
            if Presence.locked, tries > 0 { self?.unlocked(tries - 1) } else { self?.wakeUp() }
        }
    }

    /// 屏幕有变化：之前没地方放的，现在送
    private func screenBack() { cards.next(); if alarm.waiting || !held.isEmpty { wakeUp() } }

    /// 锁屏时来的新邮件，先留着，解锁后一起说
    private var held: [Letter] = []

    /// 夜里、面板正开着邮件页、或者发件人设成了不提醒，都只亮小点。
    /// cat 是系统没收下，这回由猫来送；等回音的工夫情形可能变了，所以从头再看一遍
    private func newMail(_ letters: [Letter], cat: Bool = false) {
        let list = letters.filter { m in !model.settings.muted.contains(m.address) && model.mail.now(m)?.unread == true }
        guard let newest = list.first, !(model.settings.quiet && Quiet.contains(Now.date, in: .current)) else { return }
        if Presence.locked { held += list; return }
        guard panel.isOpen else {
            let note = Note(letters: list, details: model.settings.mailDetails)
            if model.settings.noteStyle == .system, !cat { Task { if !(await system.post(now: note)) { newMail(list, cat: true) } } } else if !cards.show(note) { held += list }
            return
        }
        // 面板开着就在面板里说一声，不再叠一张卡片
        if model.tab == .subs, model.panel.toast?.undo == nil { model.panel.say(list.count > 1 ? T("来了 %d 封新邮件", list.count) : model.settings.mailDetails ? T("%@ 发来新邮件", newest.from) : T("来了一封新邮件")) }
    }

    /// 打开面板，卡片就收起来。扣款要首页露出来了，才算看到
    private func seen() {
        cards.close(all: true); service.look(); system.clear(.mail); lookForUpdate()
        if model.atHome { alarm.seen() }
    }

    /// 打开窗口时面板自动收起
    private func openWindow(_ pane: Pane?) { panel.close(); window.open(pane) }

    private func openPanel(mail: Bool, _ letter: Letter?) { panel.open { [model] in if mail { model?.tab = .mail }; if let letter { model?.panel.show(letter) } } }

    private func edited() { guard ready else { return }; apply(); alarm.check() }

    /// 刚更新过，macOS 要重新问一次能不能读密码。先由猫说清楚，点了“继续”才让系统弹窗
    private func explain() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in
            guard let self, let model = self.model, model.mail.state == .locked else { return }
            panel.open { model.tab = .mail }
            Motion.run { model.panel.ask = .init(title: T("Mio 更新好了"), text: Unlock.text, choices: [.init(title: T("以后再说")) {}, .init(title: T("继续"), kind: .primary) { model.mail.unlock() }]) }
        }
    }

    // MARK: 看账单

    /// 请系统打开选窗口界面。面板先让开，免得挡着要选的窗口
    private func scan(for nav: Nav) { panel.close(); model.scanner.pick(for: nav) { [unowned self] in model.today } }

    /// 从管理窗口里开始的，结果也回到管理窗口
    private func showReading(_ nav: Nav) {
        if nav === model.window { if window.isOpen { NSApp.activate() }; return }
        panel.open { [nav = model.panel] in if nav.pages.last != .add { nav.rest(); nav.pages = [.add] } }
    }

    /// 看完了。还停在添加页的就填上，退回去了就是不要了；人已经走开的，留到下次点开
    private func scanned(_ bills: [Bill]?, _ nav: Nav) {
        guard nav === model.window ? window.isOpen : panel.isOpen else { model.land(bills); status.bump(); return }
        if nav.pages.last == .add { model.deliver(bills, to: nav) }
    }

    /// 让变了的设置生效。在窗口里改、导入备份，走的都是这里。
    private func apply() {
        let new = model.settings, old = applied
        applied = new
        NSApp.appearance = new.theme.appearance
        let ok = Hotkey.settle([(hotkey, new.hotkey), (scanKey, new.scanKey.isEmpty ? nil : new.scanKey)])
        model.scanner.shortcut = Hotkey.title(ok[1] ? new.scanKey : scanKey.current ?? "")
        if ok.contains(false) {
            model.window.say(T("这个快捷键被别的应用占用了"))
            // 设置里写着的，要和真正管用的一样。没改过、只是一直没登记上的不动，也许下次就能用了
            if ready {
                model.set {
                    if !ok[0], hotkey.current != nil || new.hotkey != old.hotkey { $0.hotkey = hotkey.current }
                    if !ok[1], scanKey.current != nil || new.scanKey != old.scanKey { $0.scanKey = scanKey.current ?? "" }
                }
            }
        }
        if new.primaryOnly != old.primaryOnly { model.mail.show(primaryOnly: new.primaryOnly) }
    }

    private func updateIcon() { status.update(due: model.due.count, unread: model.mail.unread.count, stuck: model.mail.stuck, count: model.settings.showCount, coat: model.settings.coat) }

    private func menu() -> NSMenu {
        let m = NSMenu()
        func add(_ title: String, _ key: String = "", _ action: Selector) { let i = NSMenuItem(title: title, action: action, keyEquivalent: key); i.target = self; m.addItem(i) }
        add(T("添加订阅"), "", #selector(addSubscription)); add(T("选账单窗口，自动填"), "", #selector(scanWindow)); add(T("设置…"), ",", #selector(openSettings)); m.addItem(.separator()); add(T("退出 Mio"), "q", #selector(quit))
        return m
    }

    @objc private func addSubscription() { panel.open { [nav = model.panel] in if nav.pages.last != .add, nav.pages.last != .new { nav.add() } } }
    /// 管理窗口正开在添加页，就填到那里；不然都用面板
    @objc private func scanWindow() { scan(for: window.isOpen && model.window.pages.last == .add ? model.window : model.panel) }
    @objc private func openSettings() { openWindow(.remind) }
    @objc private func quit() { NSApp.terminate(nil) }
}
