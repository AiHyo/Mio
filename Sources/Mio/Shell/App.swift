import AppKit
import MioCore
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
    private let hotkey = Hotkey()
    private var ready = false

    static var folder: URL {
        if let path = ProcessInfo.processInfo.environment["MIO_HOME"] { return URL(filePath: path, directoryHint: .isDirectory) }
        return URL.applicationSupportDirectory.appending(path: "Mio", directoryHint: .isDirectory)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        model = Model(folder: Self.folder)
        status = StatusItem()
        panel = PanelController(model: model, status: status)
        cards = CardController(model: model, status: status)
        system = SystemNotes(model: model)
        alarm = Alarm(model: model, cards: cards, system: system)
        alarm.panelIsOpen = { [weak self] in self?.panel.isOpen ?? false }
        system.onChange = { [weak self] in guard let self else { return }; model.notesDenied = system.denied; alarm.replan() }
        service = Service(model: model, cards: cards, system: system, hotkey: hotkey)
        window = WindowController(model: model, service: service)
        panel.openPane = { [weak self] in self?.openWindow($0) }
        hotkey.onPress = { [weak self] in self?.panel.toggle() }
        _ = hotkey.use(model.settings.hotkey)
        MainMenu.install()
        cards.onOpen = { [weak self] in self?.openPanel(mail: $0) }
        system.onOpen = { [weak self] in self?.openPanel(mail: $0) }
        panel.onOpen = { [weak self] in self?.seen() }
        status.onClick = { [weak self] in self?.panel.toggle() }
        status.menu = { [weak self] in self?.menu() ?? NSMenu() }
        model.onChange = { [weak self] in self?.updateIcon() }
        model.onEdit = { [weak self] in self?.edited() }
        model.onLanguage = { [weak self] in MainMenu.install(); self?.system.setCategories() }
        let center = NotificationCenter.default, refresh: @Sendable (Notification) -> Void = { [weak self] _ in MainActor.assumeIsolated { self?.wakeUp() } }
        for name in [Notification.Name.NSCalendarDayChanged, .NSSystemClockDidChange, .NSSystemTimeZoneDidChange] { center.addObserver(forName: name, object: nil, queue: .main, using: refresh) }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main, using: refresh)
        DistributedNotificationCenter.default().addObserver(forName: .init("com.apple.screenIsUnlocked"), object: nil, queue: .main, using: refresh)
        NSApp.appearance = model.settings.theme.appearance
        model.mail.onChange = { [weak self] in self?.updateIcon() }
        model.mail.onFresh = { [weak self] in self?.newMail($0) }
        model.mail.start(model.settings.mailAccount, primaryOnly: model.settings.primaryOnly)
        ready = true; updateIcon(); alarm.check(); askOnce()
        // 第一次打开时直接亮出面板，让人知道它在哪；等图标先在菜单栏里站好
        if model.fresh, !Shelf.staged { DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { [weak self] in self?.panel.open() } }
        #if DEBUG || REHEARSAL
        Rehearsal.start(.init(model: model, panel: panel, status: status, cards: cards, alarm: alarm, window: window))
        #endif
    }

    func applicationWillTerminate(_ notification: Notification) { model.save(); model.mail.save() }
    /// 图标被挤掉或被别的工具挡住时，再打开一次 Mio 就能看到面板
    func applicationShouldHandleReopen(_ app: NSApplication, hasVisibleWindows: Bool) -> Bool { if !window.isOpen { panel.open() } else { window.open(nil) }; return false }
    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    /// 换了一天、改了时钟、唤醒、解锁：重新算今天，再看有没有该提醒的
    private func wakeUp() {
        model.refreshDay(); alarm.check(); model.mail.check(force: true)
        // 等三秒，让在手机上读过的先核对掉
        if !held.isEmpty, !Presence.locked { let list = held; held = []; DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in self?.newMail(list) } }
    }

    /// 锁屏时来的新邮件，先留着，解锁后一起说
    private var held: [Letter] = []

    /// 夜里、面板正开着邮件页、或者发件人设成了不提醒，都只亮小点
    private func newMail(_ letters: [Letter]) {
        let list = letters.filter { m in !model.settings.muted.contains(m.address) && model.mail.letters.first { $0.id == m.id }?.unread != false }
        guard let newest = list.first, !(model.settings.quiet && Quiet.contains(Now.date, in: .current)) else { return }
        if Presence.locked { held += list; return }
        guard panel.isOpen else { service.deliver(list); return }
        // 面板开着就在面板里说一声，不再叠一张卡片
        if model.tab == .subs, model.panel.toast?.undo == nil { model.panel.say(list.count > 1 ? T("来了 %d 封新邮件", list.count) : model.settings.mailDetails ? T("%@ 发来新邮件", newest.from) : T("来了一封新邮件")) }
    }

    /// 打开面板就等于看到了
    private func seen() { cards.close(all: true); model.reminded(); system.clearDelivered(); system.refresh() }

    /// 打开窗口时面板自动收起
    private func openWindow(_ pane: Pane?) { panel.close(); window.open(pane) }

    private func openPanel(mail: Bool) { panel.open(); if mail { model.tab = .mail } }

    private func edited() { NSApp.appearance = model.settings.theme.appearance; if ready { alarm.edited(); askOnce() } }

    /// 有了要提醒的订阅，才向系统要通知权限
    private func askOnce() { if model.active.contains(where: { !$0.leads.isEmpty }) { system.ask() } }

    private func updateIcon() { status.update(due: model.due.count, unread: model.mail.unread.count, count: model.settings.showCount) }

    private func menu() -> NSMenu {
        let m = NSMenu()
        func add(_ title: String, _ key: String = "", _ action: Selector) { let i = NSMenuItem(title: title, action: action, keyEquivalent: key); i.target = self; m.addItem(i) }
        add(T("添加订阅"), "", #selector(addSubscription)); add(T("设置…"), ",", #selector(openSettings)); m.addItem(.separator()); add(T("退出 Mio"), "q", #selector(quit))
        return m
    }

    @objc private func addSubscription() { panel.open(); model.panel.push(.add) }
    @objc private func openSettings() { openWindow(.remind) }
    @objc private func quit() { NSApp.terminate(nil) }
}
