import AppKit
import MioCore
import MioMail
import ServiceManagement
import UniformTypeIdentifiers

/// 设置页要用的系统功能：通知、登录启动、快捷键、备份
final class Service {
    private let model: Model, cards: CardController, system: SystemNotes, hotkey: Hotkey, scanKey: Hotkey

    init(model: Model, cards: CardController, system: SystemNotes, hotkey: Hotkey, scanKey: Hotkey) { self.model = model; self.cards = cards; self.system = system; self.hotkey = hotkey; self.scanKey = scanKey }

    // MARK: 通知

    /// 重新看一眼系统那边的开关。人可能刚在系统设置里改过
    func look() {
        system.refresh()
        guard !Shelf.staged else { return }
        Task { let on = await Task.detached { SMAppService.mainApp.status == .enabled }.value; if model.login != on { Motion.run { model.login = on } } }
    }

    func askNotes() { system.ask() }
    /// 没问过的让系统问；已经关掉的，只能去系统设置里打开
    func openNotes() { if model.notes == .denied { openNoteSettings() } else { system.ask() } }
    private func openNoteSettings() { if Shelf.staged { print("去系统设置") } else if let url = URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=\(Bundle.main.bundleIdentifier ?? "")") { NSWorkspace.shared.open(url) } }

    /// 拿最近的一个订阅演示，不影响真正的提醒。一个都没有，就用示例
    func tryCharge() {
        let s = model.active.first ?? Subscription(name: T("示例订阅"), amount: 10, anchor: model.today + 1)
        var note = Note(charges: [Reminder(subscription: s.id, charge: s.next(from: model.today), date: Now.date)], model: model, on: model.today, sample: s)
        note.demo = true
        send(note)
    }

    func tryLetter() {
        var note = Note(letters: [model.mail.letters.first ?? Letter(id: 0, thread: 0, from: "Mio", address: "", subject: T("新邮件会这样提醒你"), snippet: T("点一下就能打开它"), date: Now.date, unread: true)], details: model.settings.mailDetails)
        note.demo = true
        send(note)
    }

    /// 按用户选的方式送出去。系统没收下的由猫来送
    private func send(_ note: Note) {
        Task { if model.settings.noteStyle == .system, await system.post(now: note) { return }; _ = cards.show(note) }
    }

    // MARK: 登录时打开

    /// 出错时返回给用户看的话
    func setLogin(_ on: Bool) -> String? {
        guard !Shelf.staged else { model.login = on; return nil }
        defer { model.login = SMAppService.mainApp.status == .enabled }
        do { if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() } } catch { return T("没有设置成功：%@", error.localizedDescription) }
        if on, SMAppService.mainApp.status == .requiresApproval { SMAppService.openSystemSettingsLoginItems(); return T("还要在“登录项”里允许 Mio") }
        return nil
    }

    func setHotkey(_ text: String?) -> Bool { hotkey.use(text) }
    func setScanKey(_ text: String?) -> Bool { scanKey.use(text) }

    var version: String { Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "" }

    // MARK: 备份

    func export(_ nav: Nav) {
        let p = NSSavePanel()
        p.nameFieldStringValue = "Mio \(model.today.iso).json"; p.allowedContentTypes = [.json]
        guard p.runModal() == .OK, let url = p.url else { return }
        do { try model.exportData().write(to: url, options: .atomic); nav.say(T("已导出 %d 个订阅", model.subs.count)) } catch { nav.say(T("没有存上：%@", error.localizedDescription)) }
    }

    func restore(_ nav: Nav) {
        let p = NSOpenPanel()
        p.allowedContentTypes = [.json]; p.allowsMultipleSelection = false
        guard p.runModal() == .OK, let url = p.url else { return }
        let data: Data, new: Database
        do { data = try Data(contentsOf: url); new = try Store.decode(data) } catch Store.Problem.newer { nav.say(T("这份备份来自更新版本的 Mio，请先更新")); return } catch { nav.say(T("这不是 Mio 的备份文件")); return }
        Motion.run {
            nav.ask = .init(title: T("用备份替换现在的订阅？"), text: T("备份里有 %d 个，现在有 %d 个。替换前会先把现在的留一份。", new.subscriptions.count, model.subs.count), cat: false, choices: [.init(title: T("取消")) {}, .init(title: T("替换"), kind: .primary) { [model] in
                do { nav.closeToast(); try model.importData(data); if nav.toast == nil { nav.say(T("已导入 %d 个订阅", new.subscriptions.count)) } } catch { nav.say(T("没有导入成功：%@", error.localizedDescription)) }
            }])
        }
    }
}
