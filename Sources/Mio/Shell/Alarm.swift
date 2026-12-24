import AppKit
import MioCore

/// 决定什么时候提醒。平时只挂着一个定时器，等下一条；到点、唤醒、解锁、启动时才算一次，没有轮询。
final class Alarm {
    private let model: Model
    private let cards: CardController
    private let system: SystemNotes
    private var timer: (any DispatchSourceTimer)?
    private var armed: Date?
    /// 下一次醒来的时间
    var next: Date? { timer == nil ? nil : armed }
    var panelIsOpen: () -> Bool = { false }

    init(model: Model, cards: CardController, system: SystemNotes) {
        self.model = model; self.cards = cards; self.system = system
    }

    /// 用系统通知的前提是用户允许了；没允许就还是让猫来送，免得漏掉
    private var bySystem: Bool { model.settings.noteStyle == .system && system.allowed }

    /// 该弹的弹出来，再安排下一次
    func check() {
        let now = Now.date, plan = model.plan, due = plan.due(model.subs, after: model.db.reminded, now: now)
        if !due.isEmpty, !holds(now) {
            if !bySystem, !panelIsOpen() { cards.show(Note(charges: due, model: model, on: model.today)); system.clearDelivered() }
            model.reminded()
        }
        replan()
    }

    /// 夜里和锁屏时先不弹，提醒不算送到
    private func holds(_ now: Date) -> Bool { (model.settings.quiet && Quiet.contains(now, in: model.plan.zone)) || Presence.locked }

    /// 用户改了东西：人就在面板前，已经到点的不用再弹
    func edited() { if !holds(Now.date) { model.reminded(save: false) }; replan() }

    /// 重新安排下一次，并让系统里排着的后备保持一致
    func replan() {
        let now = Now.date, plan = model.plan, waiting = !plan.due(model.subs, after: model.db.reminded, now: now).isEmpty
        let groups = plan.upcoming(model.subs, after: waiting ? model.db.reminded : now)
        var next = groups.first { $0.date > now }?.date
        // 夜里压着的，早上一起弹；锁屏压着的，解锁时会再来
        if waiting, !Presence.locked { next = min(next ?? .distantFuture, plan.quiet ? Quiet.after(now, in: plan.zone) : now) }
        arm(next, now)
        // 猫来送的时候，系统通知晚一分钟，作为后备；猫送到了就撤掉
        let delay: TimeInterval = bySystem ? 0 : 60
        system.sync(groups.map { (date: $0.date.addingTimeInterval(delay), note: Note(charges: $0.items, model: model, on: Day($0.date, in: plan.zone))) }.filter { $0.date > now }, now: now)
    }

    private func arm(_ date: Date?, _ now: Date) {
        guard date != armed || timer == nil else { return }
        timer?.cancel(); timer = nil; armed = date
        guard let date else { return }
        // 按墙上的钟走，睡眠和改时间都不影响；strict 不会被系统为省电而推迟
        let t = DispatchSource.makeTimerSource(flags: .strict, queue: .main)
        t.schedule(wallDeadline: .now() + max(0.05, date.timeIntervalSince(now)), leeway: .milliseconds(500))
        t.setEventHandler { [weak self] in MainActor.assumeIsolated { self?.timer?.cancel(); self?.timer = nil; self?.armed = nil; self?.check() } }
        t.resume(); timer = t
    }
}
