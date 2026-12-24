import AppKit
import MioCore
import UserNotifications

/// macOS 的通知中心。扣款提醒提前交给它一份，Mio 没在运行也能弹出来。
final class SystemNotes: NSObject, UNUserNotificationCenterDelegate {
    private let model: Model
    private let center: UNUserNotificationCenter?
    /// 已经交给系统的：编号和内容。内容没变就不重复提交。
    private var given: [String: [String]] = [:]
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
        setCategories()
    }

    /// 启动时先问清楚：能不能发通知，Mio 没开的时候系统已经替我们弹过哪些。三秒问不到就不等了。
    func begin(_ ready: @escaping ([Shown]) -> Void) {
        guard let center else { ready([]); return }
        onReady = ready
        center.getDeliveredNotifications { [weak self] list in
            let shown = list.map { ($0.request.content.userInfo["items"] as? [String] ?? [], $0.date) }
            UNUserNotificationCenter.current().getNotificationSettings { s in
                let ok = Self.ok(s), no = s.authorizationStatus == .denied
                DispatchQueue.main.async { MainActor.assumeIsolated { self?.settle(ok, no); self?.start(shown.flatMap { items, date in items.compactMap(Self.item).map { Shown(id: $0.0, due: $0.1, at: date) } }) } }
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak self] in self?.start([]) }
    }

    private var onReady: (([Shown]) -> Void)?
    private func start(_ shown: [Shown]) { let ready = onReady; onReady = nil; ready?(shown) }

    func setCategories() {
        func action(_ id: String, _ title: String) -> UNNotificationAction { UNNotificationAction(identifier: id, title: title) }
        func category(_ id: String, _ actions: [UNNotificationAction]) -> UNNotificationCategory { UNNotificationCategory(identifier: id, actions: actions, intentIdentifiers: []) }
        let ok = action("ok", T("知道了")), two = action("two", T("2 小时后")), tomorrow = action("tomorrow", T("明天再提醒"))
        // 来不及的“稍后”不给，所以分四种
        center?.setNotificationCategories([
            category("due", [ok]), category("due-two", [ok, two]), category("due-tomorrow", [ok, tomorrow]), category("due-two-tomorrow", [ok, two, tomorrow]),
            category("dues", [action("ok", T("全部知道了"))]), category("mail", [action("read", T("标为已读")), action("open", T("打开"))]),
        ])
    }

    func refresh() {
        center?.getNotificationSettings { [weak self] s in
            let ok = Self.ok(s), no = s.authorizationStatus == .denied
            DispatchQueue.main.async { MainActor.assumeIsolated { self?.settle(ok, no) } }
        }
    }

    private nonisolated static func ok(_ s: UNNotificationSettings) -> Bool { s.authorizationStatus == .authorized || s.authorizationStatus == .provisional }

    private func settle(_ ok: Bool, _ no: Bool) {
        guard ok != allowed || no != denied else { return }
        allowed = ok; denied = no; given = [:]; onChange()
    }

    /// 第一次加订阅、或选了“系统通知”时问一次。已经回答过的，系统不会再弹。
    func ask() {
        guard let center, !allowed, !denied else { return }
        center.requestAuthorization(options: [.alert, .sound]) { [weak self] _, _ in DispatchQueue.main.async { MainActor.assumeIsolated { self?.refresh() } } }
    }

    /// 让系统里排着的和 list 一致。day 是弹出的那一天
    func sync(_ list: some Sequence<(date: Date, items: [Reminder], day: Day)>, now: Date) {
        guard let center, allowed else { return }
        var want: [String: [String]] = [:]
        for (date, items, day) in list where date > now {
            let id = "due-\(Int(date.timeIntervalSince1970))", c = content(Note(charges: items, model: model, on: day), at: date)
            let mark = [c.title, c.body, c.categoryIdentifier] + (c.userInfo["items"] as? [String] ?? [])
            want[id] = mark
            guard given[id] != mark else { continue }
            let when = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second], from: date)
            // 系统没收下的，下次再交一遍
            center.add(UNNotificationRequest(identifier: id, content: c, trigger: UNCalendarNotificationTrigger(dateMatching: when, repeats: false))) { [weak self] error in
                if error != nil { DispatchQueue.main.async { MainActor.assumeIsolated { self?.given[id] = nil } } }
            }
        }
        let gone = given.keys.filter { want[$0] == nil }
        if !gone.isEmpty { center.removePendingNotificationRequests(withIdentifiers: gone) }
        given = want
    }

    /// 马上弹一条。系统没收下时调用 failed
    func post(now note: Note, failed: @escaping @MainActor () -> Void) {
        guard let center, allowed else { failed(); return }
        center.add(UNNotificationRequest(identifier: note.id.uuidString, content: content(note, at: Now.date), trigger: nil)) { error in
            if error != nil { DispatchQueue.main.async { MainActor.assumeIsolated { failed() } } }
        }
    }

    private func content(_ note: Note, at date: Date) -> UNMutableNotificationContent {
        let c = UNMutableNotificationContent()
        c.title = note.title; c.body = note.lines.joined(separator: "\n"); c.sound = .default; c.threadIdentifier = note.isMail ? "mail" : "due"
        c.userInfo = ["mail": note.isMail]
        // 演示用的不带按钮，点了也不碰真的数据
        guard !note.demo else { return c }
        if note.isMail { c.categoryIdentifier = "mail"; c.userInfo["letters"] = note.letters.map(Self.key); return c }
        c.userInfo["items"] = note.charges.map { "\($0.subscription.uuidString)|\($0.charge.day.iso)" }
        c.categoryIdentifier = note.charges.count > 1 ? "dues" : "due" + model.plan.laterOptions(note.charges[0].charge, now: date).map { $0.0 == .twoHours ? "-two" : "-tomorrow" }.joined()
        return c
    }

    /// 猫送到了，或者用户打开了面板，通知中心里就不用再留一份。mail 为假时只清扣款的
    func clearDelivered(mail: Bool) {
        guard let center else { return }
        if mail { center.removeAllDeliveredNotifications(); return }
        center.getDeliveredNotifications { list in UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: list.filter { $0.request.content.threadIdentifier == "due" }.map(\.request.identifier)) }
    }

    // MARK: 用户点了通知

    private static func key(_ m: Letter) -> String { "\(m.id)|\(m.thread)" }
    private static func item(_ text: String) -> (UUID, Day)? { let p = text.split(separator: "|").map(String.init); return p.count == 2 ? UUID(uuidString: p[0]).flatMap { id in Day(iso: p[1]).map { (id, $0) } } : nil }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions { [.banner, .list, .sound] }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let info = response.notification.request.content.userInfo, action = response.actionIdentifier
        await act(action, info["items"] as? [String] ?? [], info["letters"] as? [String] ?? [], mail: info["mail"] as? Bool ?? false)
    }

    /// 编号和会话都对得上才算同一封，换过账号的旧通知不会动到别的邮件
    private func act(_ action: String, _ items: [String], _ keys: [String], mail: Bool) {
        model.refreshDay()
        let charges = items.compactMap(Self.item), letters = model.mail.letters.filter { keys.contains(Self.key($0)) }
        switch action {
        case "ok": for (id, day) in charges { model.handle(id, due: day, in: nil) }
        case "two", "tomorrow":
            for (id, day) in charges {
                guard let s = model.sub(id) else { continue }
                let want: Later = action == "two" ? .twoHours : .tomorrow
                // 隔了很久才点，已经来不及推迟的，打开面板让人看见
                if let date = model.plan.laterOptions(s.next(from: model.today), now: Now.date).first(where: { $0.0 == want })?.1 { model.snooze(id, due: day, until: date, in: nil) } else { onOpen(false) }
            }
        case "read": model.mail.mark(letters.map(\.id), unread: false); model.onChange()
        case "open": if letters.count == 1 { model.open(letters[0]) } else { onOpen(true) }
        case UNNotificationDismissActionIdentifier: break
        default: onOpen(mail)
        }
    }
}
