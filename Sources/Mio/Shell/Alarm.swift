import AppKit
import MioCore

/// 决定什么时候提醒。平时只挂着一个定时器，等下一条；到点、唤醒、解锁、启动时才算一次，没有轮询。
/// 真的亮出来了，或者系统真的收下了，才算提醒过；在那之前，每次都按当下的情形重新算。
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
    /// 正交给系统、还没有回音的：哪个订阅的哪一期。一次只交一批
    private var sending: [UUID: Day] = [:]
    private var handing: Task<Void, Never>?
    /// 弄清了系统替我们弹过哪些，才开始干活；在那之前也不碰它手上的后备
    private(set) var started = false
    /// 要退出了，不再自己弹
    private var leaving = false
    /// 下一次醒来的时间
    var next: Date? { timer == nil ? nil : armed }
    var sight: () -> Sight = { .closed }

    init(model: Model, cards: CardController, system: SystemNotes) {
        self.model = model; self.cards = cards; self.system = system
        // 猫把卡片亮出来了，通知中心里就不用再留一份
        cards.onShown = { [weak self] in self?.model.reminded($0, popped: true); self?.replan(); self?.system.clear(.charges) }
        // 本来就轮到猫来送的，不再去问系统
        cards.onFree = { [weak self] in self?.check(cat: true) }
    }

    func start() async {
        let shown = await system.begin()
        started = true; model.reminded(model.plan.covered(due, by: shown)); check()
    }

    /// 到点了还没送到的，压着不弹的也算
    private var due: [Reminder] { model.plan.due(model.subs, now: Now.date) }
    private func handed(_ r: Reminder) -> Bool { sending[r.subscription] == r.charge.day }
    var waiting: Bool { !due.isEmpty }

    /// 夜里和锁屏时先不弹；面板停在别的页面时，等它收起来
    private func holds(_ now: Date) -> Bool { night(now) || Presence.locked || sight() == .away }
    private func night(_ now: Date) -> Bool { model.settings.quiet && Quiet.contains(now, in: model.plan.zone) }

    /// 该弹的弹出来，再安排下一次。cat 是系统没收下，这回由猫来送
    func check(cat: Bool = false) {
        guard started else { return }
        model.refreshDay()
        if sight() == .home, !Presence.locked { seen(); return }
        let list = leaving || holds(Now.date) ? [] : due.filter { !handed($0) }
        if !list.isEmpty { deliver(list, cat) }
        replan()
    }

    /// 订阅首页露出来了，该处理的就摆在最上面，都算看到了
    func seen() { model.reminded(); system.clear(.charges); replan() }

    private func deliver(_ list: [Reminder], _ cat: Bool) {
        // 用系统通知的前提是用户允许了，没允许就由猫来送
        guard !cat, model.settings.noteStyle == .system, system.allowed else { _ = cards.show(Note(charges: list, model: model, on: model.today)); return }
        // 上一批还没有回音，等它完了会再来看
        guard sending.isEmpty else { return }
        for r in list { sending[r.subscription] = r.charge.day }
        handing = Task { await hand() }
    }

    /// 把 sending 里的交给系统。等回音的工夫可能锁了屏、开了面板、或者已经处理了，所以每等一次都重新看
    private func hand() async {
        // 电脑刚睡醒时，系统可能已经把后备弹出来了，那就不再发一条。这几条的后备已经先撤掉，问到的才准
        let shown = await system.shown()
        model.reminded(model.plan.covered(due.filter(handed), by: shown ?? []))
        let list = leaving || holds(Now.date) || sight() == .home ? [] : due.filter(handed)
        // 问它都没有回音，就不指望它了
        var ok = shown != nil
        if ok, !list.isEmpty { ok = await system.post(now: Note(charges: list, model: model, on: model.today)); if ok { model.reminded(list, popped: true) } }
        sending = [:]; check(cat: !ok)
    }

    /// 重新安排下一次，并让系统里排着的后备保持一致
    func replan() {
        guard started else { return }
        let now = Now.date, plan = model.plan
        // 到点了还没亮出来的，比如没接屏幕，后备先留着；压着不弹的、正交给系统的，不留。要退出时，来得及的都留着
        let groups = plan.upcoming(model.subs, after: night(now) || (holds(now) && !leaving) ? now : now - Self.spare)
        var next = groups.first { $0.date > now }?.date
        // 夜里压着的，早上一起弹；锁屏压着的，解锁时会再来；没有屏幕的，接上时会再来
        if night(now), waiting { next = min(next ?? .distantFuture, Quiet.after(now, in: plan.zone)) }
        arm(next, now)
        var spares = groups.map { g in (date: g.date + Self.spare, items: g.items.filter { g.date > now || !handed($0) }, day: Day(g.date, in: plan.zone)) }
        if leaving {
            // 后备已经来不及的，马上弹，夜里的等到早上；那天本来还有一条的，就并成这一条
            let soon = now + 3, date = model.settings.quiet ? Quiet.after(soon, in: plan.zone) : soon, day = Day(date, in: plan.zone)
            let kept = groups.filter { $0.date <= now }.flatMap(\.items), rest = due.filter { !kept.contains($0) && $0.charge.day >= day }
            for i in spares.indices where spares[i].day == day { spares[i].items.removeAll { r in rest.contains { $0.subscription == r.subscription } } }
            spares.append((date, rest, day))
        }
        system.sync(spares.filter { !$0.items.isEmpty }, now: now)
    }

    /// 要退出了：手上还没送出去的，正交着的、锁屏和夜里压着的，都留给系统去弹，夜里的等到早上
    func leave() async {
        leaving = true
        await handing?.value
        // 睡过了头又锁着屏时，系统可能已经替我们弹过了
        let shown = await system.shown()
        model.reminded(model.plan.covered(due, by: shown ?? []))
        replan()
        // 再等它回一句，说明前面交的都收到了。刚才就没有回音的，不用再等
        if shown != nil { _ = await system.shown() }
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
