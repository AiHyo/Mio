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
    private(set) var showing: Note?
    var onOpen: (_ mail: Bool) -> Void = { _ in }

    init(model: Model, status: StatusItem) { self.model = model; self.status = status }

    func show(_ note: Note) {
        if let now = showing, let stage {
            // 新邮件接着来，就并进正在显示的这张；别的排队
            func merge(_ old: Note) -> Note { Note(letters: note.letters + old.letters.filter { m in !note.letters.contains { $0.id == m.id } }, details: model.settings.mailDetails) }
            if now.isMail, note.isMail, stage.phase == .open {
                let merged = merge(now)
                showing = merged; Motion.run { stage.note = merged }; countdown()
            } else if note.isMail, let i = line.firstIndex(where: \.isMail) { line[i] = merge(line[i]) } else { line.append(note) }
            return
        }
        present(note)
    }

    private func present(_ note: Note) {
        guard let screen = status.screen else { return }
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
        if Shelf.quiet { p.level = Shelf.behind }
        p.orderFrontRegardless()
        status.bump()
        DispatchQueue.main.async { stage.drop() }
        NSAccessibility.post(element: p, notification: .announcementRequested, userInfo: [.announcement: ([note.title] + note.lines).joined(separator: T("，")), .priority: NSAccessibilityPriorityLevel.high.rawValue])
        countdown()
    }

    /// 停够时间就收起。指针停在上面、或人不在电脑前，就先留着。
    private func countdown() {
        timer?.invalidate()
        let stay: TimeInterval = showing?.isMail == true ? 7 : 12
        func wait(_ t: TimeInterval) {
            timer = Timer.scheduledTimer(withTimeInterval: t, repeats: false) { [weak self] _ in MainActor.assumeIsolated { guard let self, let stage = self.stage else { return }; stage.hover || (Presence.idle > 20 && !Shelf.quiet) ? wait(2) : self.close() } }
        }
        wait(stay)
    }

    enum Act { case open, ok, later(Date), read, view }

    private func act(_ a: Act) {
        guard let note = showing else { return }
        switch a {
        case .open: close(); onOpen(note.isMail)
        case .ok: for r in note.charges { model.handle(r.subscription, due: r.charge.day, in: nil) }; close()
        case .later(let date): for r in note.charges { model.snooze(r.subscription, due: r.charge.day, until: date, in: nil) }; close()
        case .read: model.mail.mark(note.letters.map(\.id), unread: false); model.onChange(); close()
        case .view: if note.letters.count == 1 { model.open(note.letters[0]); close() } else { close(); onOpen(true) }
        }
    }

    func close(all: Bool = false) {
        if all { line = [] }
        guard let p = window, let stage, stage.phase != .gone else { return }
        timer?.invalidate(); timer = nil
        stage.leave()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.36) { [weak self] in
            guard let self, window === p else { return }
            p.orderOut(nil); p.contentView = nil; p.close(); window = nil; self.stage = nil; showing = nil
            status.bump()
            if line.isEmpty { Memory.trim() } else { let next = line.removeFirst(); DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in self?.showing == nil ? self?.present(next) : self?.line.insert(next, at: 0) } }
        }
    }
}

/// 窗口没激活时，第一下点击也算数
final class FirstClickHost<Content: View>: NSHostingView<Content> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}
