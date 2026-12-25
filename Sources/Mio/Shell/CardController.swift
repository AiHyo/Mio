import AppKit
import MioCore
import SwiftUI

/// 猫咪卡片：从菜单栏的猫那里掉下来，展开；看完再缩回去。
final class CardController: NSObject {
    private let model: Model
    private let status: StatusItem
    private var window: KeyPanel?
    private var stage: CardStage?
    private var line: [Note] = []
    private var timer: Timer?
    /// 人不在电脑前时，等鼠标动一下
    private var watcher: Any?
    private(set) var showing: Note?
    var onOpen: (_ mail: Bool) -> Void = { _ in }
    /// 扣款卡片看得见了。正要弹的、排着队的都不算
    var onShown: (Note) -> Void = { _ in }
    /// 刚才扣款的没轮到，现在空出来了
    var onFree: () -> Void = {}
    private var owed = false

    init(model: Model, status: StatusItem) { self.model = model; self.status = status }

    /// 返回假表示没有屏幕可放，没送出去。同类的并进正在显示的那张；扣款要紧，正显示的邮件先让开。
    func show(_ note: Note) -> Bool {
        guard status.screen != nil else { return false }
        let charge = !note.isMail && !note.demo
        guard let now = showing, let stage else { if charge { return present(note) }; queue(note); next(); return true }
        let up = stage.phase != .shrink && stage.phase != .gone
        if up, now.demo || (!note.demo && now.isMail == note.isMail) {
            let new = now.demo ? note : merge(now, note)
            showing = new; Motion.run { stage.note = new }; countdown(); if stage.phase == .open { stage.settle() }
            return true
        }
        // 扣款的不排队，轮到时再算该弹什么：等的工夫可能已经处理了
        guard charge else { queue(note); return true }
        owed = true
        if up, now.isMail { queue(now); close() }
        return true
    }

    private func tell() { if let note = showing, !note.demo, !note.isMail { onShown(note) } }

    private func merge(_ old: Note, _ new: Note) -> Note {
        if old.isMail { return Note(letters: new.letters + old.letters.filter { m in !new.letters.contains { $0.id == m.id } }, details: model.settings.mailDetails) }
        return Note(charges: (new.charges + old.charges.filter { r in !new.charges.contains { $0.subscription == r.subscription } }).sorted { $0.charge.day < $1.charge.day }, model: model, on: model.today)
    }

    /// 排队，邮件并成一张
    private func queue(_ note: Note) {
        if !note.demo, let i = line.firstIndex(where: { !$0.demo }) { line[i] = merge(line[i], note) } else { line.append(note) }
    }

    /// 扣款的先说，再说排队的；刚接上屏幕时也来看一眼
    func next() {
        guard showing == nil, status.screen != nil else { return }
        if owed { owed = false; onFree() }
        if showing == nil, !line.isEmpty { _ = present(line.removeFirst()) }
    }

    private func present(_ note: Note) -> Bool {
        guard let screen = status.screen else { return false }
        let icon = status.frame ?? NSRect(x: screen.frame.maxX - 200, y: screen.visibleFrame.maxY, width: 30, height: 24)
        let w = CardMetrics.width, side = PanelMetrics.side, area = screen.visibleFrame, top = min(icon.minY, area.maxY)
        let left = min(max(icon.midX - w * 0.72, area.minX + 14), area.maxX - w - 14), height = CardMetrics.room
        let stage = CardStage(note: note, icon: icon.midX - left)
        let p = KeyPanel(contentRect: NSRect(x: left - side, y: top - height, width: w + side * 2, height: height), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.isReleasedWhenClosed = false; p.isOpaque = false; p.backgroundColor = .clear; p.hasShadow = false; p.isFloatingPanel = true; p.level = .overMenuBar; p.hidesOnDeactivate = false; p.becomesKeyOnlyIfNeeded = true
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]; p.animationBehavior = .none; p.title = T("Mio 通知")
        let host = FirstClickHost(rootView: CardView(model: model, stage: stage, act: { [weak self] in self?.act($0) }))
        host.sizingOptions = []; p.contentView = host
        window = p; self.stage = stage; showing = note
        stage.onLeave = { [weak self] in if self?.timer == nil { self?.countdown(2) } }
        stage.onSeen = { [weak self] in self?.tell() }
        if Shelf.quiet { p.level = Shelf.behind }
        p.orderFrontRegardless()
        status.bump()
        DispatchQueue.main.async { stage.drop() }
        NSAccessibility.post(element: p, notification: .announcementRequested, userInfo: [.announcement: ([note.title] + note.lines).joined(separator: T("，")), .priority: NSAccessibilityPriorityLevel.high.rawValue])
        countdown()
        return true
    }

    /// 停够时间就收起。指针停在上面，等它移开；人不在电脑前，等鼠标动了再从头数。都是等事件，不反复去看。
    private func countdown(_ time: TimeInterval? = nil) {
        rest()
        timer = Timer.scheduledTimer(withTimeInterval: time ?? (showing?.isMail == true ? 7 : 12), repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.expire() } }
        timer?.tolerance = 0.3
    }

    private func expire() {
        timer = nil
        guard let stage, !stage.hover else { return }
        guard Presence.idle > 20, !Shelf.quiet else { close(); return }
        watcher = NSEvent.addGlobalMonitorForEvents(matching: [.mouseMoved, .leftMouseDown, .rightMouseDown, .scrollWheel]) { [weak self] _ in MainActor.assumeIsolated { self?.countdown() } }
    }

    private func rest() { timer?.invalidate(); timer = nil; if let watcher { NSEvent.removeMonitor(watcher) }; watcher = nil }

    enum Act { case open, ok, paid, later(Date), read, view }

    private func act(_ a: Act) {
        guard let note = showing else { return }
        if case .open = a { close(); onOpen(note.isMail); return }
        guard !note.demo else { close(); return }
        switch a {
        case .open: break
        case .ok: for r in note.charges { model.handle(r.subscription, due: r.charge.day, in: nil) }; close()
        case .paid: for r in note.charges { model.pay(r.subscription, due: r.charge.day, in: nil) }; close()
        case .later(let date): for r in note.charges { model.snooze(r.subscription, due: r.charge.day, until: date, in: nil) }; close()
        case .read: model.mail.mark(note.letters.map(\.id), unread: false); model.onChange(); close()
        case .view: if note.letters.count == 1 { model.open(note.letters[0]); close() } else { close(); onOpen(true) }
        }
    }

    func close(all: Bool = false) {
        if all { line = [] }
        guard let p = window, let stage, stage.phase != .gone else { return }
        rest()
        stage.leave()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.36) { [weak self] in
            guard let self, window === p else { return }
            p.orderOut(nil); p.contentView = nil; p.close(); window = nil; self.stage = nil; showing = nil
            status.bump()
            if line.isEmpty, !owed { Memory.trim() } else { DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in self?.next() } }
        }
    }
}

/// 窗口没激活时，第一下点击也算数
final class FirstClickHost<Content: View>: NSHostingView<Content> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}
