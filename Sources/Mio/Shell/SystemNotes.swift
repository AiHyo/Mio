import AppKit
import MioCore
import UserNotifications

/// macOS 的通知中心。扣款提醒提前交给它一份，Mio 没在运行也能弹出来。
final class SystemNotes: NSObject, UNUserNotificationCenterDelegate {
    private let model: Model
    private let center: UNUserNotificationCenter?
    /// 已经交给系统的：编号和内容。内容没变就不重复提交。
    private var given: [String: String] = [:]
    private(set) var allowed = false
    private(set) var denied = false
    var onOpen: (_ mail: Bool) -> Void = { _ in }
    /// 允许或关闭了通知
    var onChange: () -> Void = {}

    /// 演练时不碰真的通知中心
    init(model: Model) {
        self.model = model
        center = Shelf.staged || Bundle.main.bundleIdentifier == nil ? nil : .current()
        super.init()
        guard let center else { return }
        center.delegate = self
        // 上次留下的一律重排，免得内容过期
        center.removeAllPendingNotificationRequests()
        setCategories(); refresh()
    }

    func setCategories() {
        func action(_ id: String, _ title: String, front: Bool = false) -> UNNotificationAction { UNNotificationAction(identifier: id, title: title, options: front ? .foreground : []) }
        center?.setNotificationCategories([
            UNNotificationCategory(identifier: "due", actions: [action("ok", T("知道了")), action("two", T("2 小时后")), action("tomorrow", T("明天再提醒"))], intentIdentifiers: []),
            UNNotificationCategory(identifier: "dues", actions: [action("ok", T("全部知道了"))], intentIdentifiers: []),
            UNNotificationCategory(identifier: "mail", actions: [action("read", T("标为已读")), action("open", T("打开"))], intentIdentifiers: []),
        ])
    }

    func refresh() {
        center?.getNotificationSettings { [weak self] s in
            let ok = s.authorizationStatus == .authorized || s.authorizationStatus == .provisional, no = s.authorizationStatus == .denied
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.settle(ok, no) } }
        }
    }

    private func settle(_ ok: Bool, _ no: Bool) {
        guard ok != allowed || no != denied else { return }
        allowed = ok; denied = no; given = [:]; onChange()
    }

    /// 第一次加订阅、或选了“系统通知”时问一次。已经回答过的，系统不会再弹。
    func ask() {
        guard let center, !allowed, !denied else { return }
        center.requestAuthorization(options: [.alert, .sound]) { [weak self] _, _ in DispatchQueue.main.async { MainActor.assumeIsolated { self?.refresh() } } }
    }

    /// 让系统里排着的和 list 一致
    func sync(_ list: [(date: Date, note: Note)], now: Date) {
        guard let center, allowed else { return }
        var want: [String: String] = [:]
        for (date, note) in list {
            let id = "due-\(Int(date.timeIntervalSince1970))", mark = ([note.title] + note.lines).joined(separator: "\n")
            want[id] = mark
            guard given[id] != mark, date > now else { continue }
            let c = content(note); c.categoryIdentifier = note.charges.count == 1 ? "due" : "dues"
            c.userInfo = ["items": note.charges.map { "\($0.subscription.uuidString)|\($0.charge.day.iso)" }]
            center.add(UNNotificationRequest(identifier: id, content: c, trigger: UNCalendarNotificationTrigger(dateMatching: Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second], from: date), repeats: false)))
        }
        let gone = given.keys.filter { want[$0] == nil }
        if !gone.isEmpty { center.removePendingNotificationRequests(withIdentifiers: gone) }
        given = want
    }

    /// 马上弹一条：新邮件，或者“试试效果”
    func post(now note: Note) {
        guard let center, allowed else { return }
        let c = content(note)
        if note.isMail { c.categoryIdentifier = "mail"; c.userInfo = ["letters": note.letters.map { Int($0.id) }] }
        center.add(UNNotificationRequest(identifier: note.id.uuidString, content: c, trigger: nil))
    }

    private func content(_ note: Note) -> UNMutableNotificationContent {
        let c = UNMutableNotificationContent()
        c.title = note.title; c.body = note.lines.joined(separator: "\n"); c.sound = .default; c.threadIdentifier = note.isMail ? "mail" : "due"
        return c
    }

    /// 猫送到了，或者用户打开了面板，通知中心里就不用再留一份
    func clearDelivered() { center?.removeAllDeliveredNotifications() }

    // MARK: 用户点了通知

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions { [.banner, .list, .sound] }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo, action = response.actionIdentifier
        let items = (info["items"] as? [String] ?? []), letters = (info["letters"] as? [Int] ?? []).map(UInt32.init)
        await act(action, items, letters)
    }

    private func act(_ action: String, _ items: [String], _ letters: [UInt32]) {
        let charges = items.compactMap { t -> (UUID, Day)? in let p = t.split(separator: "|").map(String.init); return p.count == 2 ? UUID(uuidString: p[0]).flatMap { id in Day(iso: p[1]).map { (id, $0) } } : nil }
        switch action {
        case "ok": for (id, day) in charges { model.handle(id, due: day, in: nil) }
        case "two", "tomorrow":
            for (id, day) in charges {
                guard let s = model.sub(id) else { continue }
                let want: Later = action == "two" ? .twoHours : .tomorrow
                if let date = model.plan.laterOptions(s.next(from: model.today), now: Now.date).first(where: { $0.0 == want })?.1 { model.snooze(id, due: day, until: date, in: nil) }
            }
        case "read": model.mail.mark(letters, unread: false); model.onChange()
        case "open": if let m = model.mail.letters.first(where: { letters.contains($0.id) }) { model.open(m) }
        case UNNotificationDismissActionIdentifier: break
        default: onOpen(!letters.isEmpty)
        }
    }
}
