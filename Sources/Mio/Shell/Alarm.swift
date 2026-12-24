import AppKit
import MioCore

/// 决定什么时候提醒。平时只挂着一个定时器，等下一条；到点、唤醒、解锁、启动时才算一次，没有轮询。
final class Alarm {
    /// 系统通知排在正点后一分钟，Mio 没能送到时才轮到它
    private static let spare: TimeInterval = 60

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

    /// 到点了但还没送出去的
    var waiting: Bool { !model.plan.due(model.subs, now: Now.date).isEmpty }

    /// 该弹的弹出来，再安排下一次。真的送出去了才算提醒过。
    func check() {
        model.refreshDay()
        let now = Now.date, due = holds(now) ? [] : model.plan.due(model.subs, now: now)
        if !due.isEmpty, panelIsOpen() || deliver(due) { model.reminded(due) }
        replan()
    }

    private func deliver(_ due: [Reminder]) -> Bool {
        let note = Note(charges: due, model: model, on: model.today)
        // 用系统通知的前提是用户允许了；没允许、或者系统没收下，就由猫来送
        if model.settings.noteStyle == .system, system.allowed { system.post(now: note) { [cards] in _ = cards.show(note) }; return true }
        guard cards.show(note) else { return false }
        system.clearDelivered(mail: false)
        return true
    }

    /// 夜里和锁屏时先不弹，提醒不算送到
    private func holds(_ now: Date) -> Bool { night(now) || Presence.locked }
    private func night(_ now: Date) -> Bool { model.settings.quiet && Quiet.contains(now, in: model.plan.zone) }

    /// 用户改了东西：人就在面板前，已经到点的不用再弹
    func edited() { if !holds(Now.date) { model.reminded(save: false) }; replan() }

    /// 重新安排下一次，并让系统里排着的后备保持一致
    func replan() {
        let now = Now.date, plan = model.plan, groups = plan.upcoming(model.subs, after: now)
        var next = groups.first?.date
        // 夜里压着的，早上一起弹；锁屏压着的，解锁时会再来；没有屏幕的，接上时会再来
        if night(now), waiting { next = min(next ?? .distantFuture, Quiet.after(now, in: plan.zone)) }
        arm(next, now)
        system.sync(groups.lazy.map { (date: $0.date + Self.spare, items: $0.items, day: Day($0.date, in: plan.zone)) }, now: now)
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
