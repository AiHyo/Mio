import AppKit
import MioCore
import SwiftUI

typealias MioTheme = MioCore.Theme

/// 常驻的部分只有这里：一个菜单栏图标、一份数据、一个定时器。没有轮询。
final class App: NSObject, NSApplicationDelegate {
    private var model: Model!
    private var status: StatusItem!
    private var panel: PanelController!

    static var folder: URL {
        if let path = ProcessInfo.processInfo.environment["MIO_HOME"] { return URL(filePath: path, directoryHint: .isDirectory) }
        return URL.applicationSupportDirectory.appending(path: "Mio", directoryHint: .isDirectory)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        model = Model(folder: Self.folder)
        status = StatusItem()
        panel = PanelController(model: model, status: status)
        status.onClick = { [weak self] in self?.panel.toggle() }
        status.menu = { [weak self] in self?.menu() ?? NSMenu() }
        model.onChange = { [weak self] in self?.changed() }
        let center = NotificationCenter.default, refresh: @Sendable (Notification) -> Void = { [weak self] _ in MainActor.assumeIsolated { self?.model.refreshDay() } }
        for name in [Notification.Name.NSCalendarDayChanged, .NSSystemClockDidChange, .NSSystemTimeZoneDidChange] { center.addObserver(forName: name, object: nil, queue: .main, using: refresh) }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main, using: refresh)
        changed()
        #if DEBUG || REHEARSAL
        Rehearsal.start(.init(model: model, panel: panel, status: status))
        #endif
    }

    func applicationWillTerminate(_ notification: Notification) { model.save() }
    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    private func changed() { status.update(due: model.due.count, unread: model.mail.unread.count, count: model.settings.showCount) }

    private func menu() -> NSMenu {
        let m = NSMenu()
        func add(_ title: String, _ key: String = "", _ action: Selector) { let i = NSMenuItem(title: title, action: action, keyEquivalent: key); i.target = self; m.addItem(i) }
        add(T("添加订阅"), "", #selector(addSubscription)); m.addItem(.separator()); add(T("退出 Mio"), "q", #selector(quit))
        return m
    }

    @objc private func addSubscription() { panel.open(); model.panel.push(.add) }
    @objc private func quit() { NSApp.terminate(nil) }
}
