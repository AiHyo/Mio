import Foundation
import Synchronization
import UserNotifications

/// 通知中心里已经弹出来的一条
nonisolated struct Banner: Sendable { let id: String, thread: String, items: [String], date: Date }

/// 用到的几个系统动作。done 可能在任何线程被调用。演练时换成假的，真的一点也不碰。
class NoteCenter {
    private var real: UNUserNotificationCenter { .current() }
    init() {}

    func setUp(_ delegate: UNUserNotificationCenterDelegate) { real.delegate = delegate }
    func set(_ list: Set<UNNotificationCategory>) { real.setNotificationCategories(list) }

    /// ok 是允许了，no 是明确不许；都不是就是还没问过
    func permission(_ done: @escaping @Sendable (_ ok: Bool, _ no: Bool) -> Void) {
        real.getNotificationSettings { s in done(s.authorizationStatus == .authorized || s.authorizationStatus == .provisional, s.authorizationStatus == .denied) }
    }

    func ask(_ done: @escaping @Sendable () -> Void) { real.requestAuthorization(options: [.alert, .sound]) { _, _ in done() } }

    /// date 为空就是马上弹。系统收下了，done 收到真
    func add(_ id: String, _ content: UNNotificationContent, at date: Date?, _ done: @escaping @Sendable (Bool) -> Void) {
        let when = date.map { UNCalendarNotificationTrigger(dateMatching: Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second], from: $0), repeats: false) }
        real.add(UNNotificationRequest(identifier: id, content: content, trigger: when)) { done($0 == nil) }
    }

    /// 撤掉还没弹的
    func drop(_ ids: [String]) { real.removePendingNotificationRequests(withIdentifiers: ids) }
    func dropAll() { real.removeAllPendingNotificationRequests() }
    /// 撤掉一条，弹没弹都撤
    func withdraw(_ id: String) { drop([id]); real.removeDeliveredNotifications(withIdentifiers: [id]) }

    func delivered(_ done: @escaping @Sendable ([Banner]) -> Void) {
        real.getDeliveredNotifications { list in done(list.map { n in Banner(id: n.request.identifier, thread: n.request.content.threadIdentifier, items: n.request.content.userInfo["items"] as? [String] ?? [], date: n.date) }) }
    }

    /// 清掉已经弹出来的这几类
    func clear(_ threads: Set<String>) {
        real.getDeliveredNotifications { list in
            let ids = list.map(\.request).filter { threads.contains($0.content.threadIdentifier) }.map(\.identifier)
            if !ids.isEmpty { UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: ids) }
        }
    }
}

/// 只回一次话：系统的回音和期限，谁先到听谁的
nonisolated final class Once<T: Sendable>: Sendable {
    private let waiter: Mutex<CheckedContinuation<T, Never>?>
    private init(_ c: CheckedContinuation<T, Never>) { waiter = Mutex(c) }
    private func answer(_ value: T) { waiter.withLock { c in defer { c = nil }; return c }?.resume(returning: value) }

    /// 问系统一件事。过了期限没有回音就当是 late，不能一直卡着
    @MainActor static func wait(_ limit: Double = 2, or late: T, _ start: (@escaping @Sendable (T) -> Void) -> Void) async -> T {
        await withCheckedContinuation { c in
            let once = Once(c)
            start { once.answer($0) }
            DispatchQueue.main.asyncAfter(deadline: .now() + limit) { once.answer(late) }
        }
    }
}
