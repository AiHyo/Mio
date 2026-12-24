import AppKit
import MioCore

/// 决定什么时候提醒。平时只挂着一个定时器，等下一条；到点、唤醒、解锁、启动时才算一次，没有轮询。
final class Alarm {
    /// 后备的系统通知晚这么久，Mio 没能送到时才轮到它。不满一分钟，就不会跨进夜里
    private static let spare: TimeInterval = 45
    /// 面板现在露出来的是什么
    enum Sight { case closed, home, away }

    private let model: Model
    private let cards: CardController
    private let system: SystemNotes
    private var timer: (any DispatchSourceTimer)?
    private var armed: Date?
    /// 正交给系统、还没有回音的
    private var sending: Set<Reminder> = []
    /// 下一次醒来的时间
    var next: Date? { timer == nil ? nil : armed }
    var sight: () -> Sight = { .closed }

    init(model: Model, cards: CardController, system: SystemNotes) {
        self.model = model; self.cards = cards; self.system = system
        cards.onShown = { [weak self] in self?.told($0) }
    }

    /// 到点了但还没送出去的
    var waiting: Bool { !model.plan.due(model.subs, now: Now.date).isEmpty }

    /// 该弹的弹出来，再安排下一次。真的亮出来了，或者系统真的收下了，才算提醒过。
    func check() {
        model.refreshDay()
        let now = Now.date, due = holds(now) ? [] : model.plan.due(model.subs, now: now)
        if sight() == .home { model.reminded(due) } else if !due.isEmpty { deliver(due) }
        replan()
    }

    /// 夜里和锁屏时先不弹；面板停在别的页面时，等它收起来
    private func holds(_ now: Date) -> Bool { night(now) || Presence.locked || sight() == .away }
    private func night(_ now: Date) -> Bool { model.settings.quiet && Quiet.contains(now, in: model.plan.zone) }

    private func deliver(_ due: [Reminder]) {
        // 用系统通知的前提是用户允许了，没允许就由猫来送
        guard model.settings.noteStyle == .system, system.allowed else { _ = cards.show(Note(charges: due, model: model, on: model.today)); return }
        let new = due.filter { !sending.contains($0) }
        guard !new.isEmpty else { return }
        sending.formUnion(new)
        Task { await post(new) }
    }

    /// 猫把卡片亮出来了，通知中心里就不用再留一份
    private func told(_ list: [Reminder]) { model.reminded(list); replan(); system.clear(.charges) }

    /// 交给系统。电脑刚睡醒时，它可能已经把后备弹出来了，那就不再发一条。这几条的后备先撤掉再问，问到的才准。
    private func post(_ list: [Reminder]) async {
        let shown = await system.shown(), due = model.plan.due(model.subs, now: Now.date).filter(list.contains)
        let old = model.plan.covered(due, by: shown), new = due.filter { !old.contains($0) }
        var sent = old
        if !new.isEmpty {
            let note = Note(charges: new, model: model, on: model.today)
            // 系统没收下的由猫来送，亮出来了它自己会记
            if await system.post(now: note) { sent += new } else { _ = cards.show(note) }
        }
        sending.subtract(list); model.reminded(sent); replan()
    }

    /// 重新安排下一次，并让系统里排着的后备保持一致
    func replan() {
        let now = Now.date, plan = model.plan
        // 到点了还没亮出来的，比如没接屏幕，后备先留着；压着不弹的、正交给系统的，不留
        let groups = plan.upcoming(model.subs, after: holds(now) ? now : now - Self.spare)
        var next = groups.first { $0.date > now }?.date
        // 夜里压着的，早上一起弹；锁屏压着的，解锁时会再来；没有屏幕的，接上时会再来
        if night(now), waiting { next = min(next ?? .distantFuture, Quiet.after(now, in: plan.zone)) }
        arm(next, now)
        system.sync(groups.map { (date: $0.date + Self.spare, items: $0.items.filter { !sending.contains($0) }, day: Day($0.date, in: plan.zone)) }.filter { !$0.items.isEmpty }, now: now)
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
