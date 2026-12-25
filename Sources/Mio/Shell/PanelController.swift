import AppKit
import SwiftUI

/// 能接收键盘输入、但不会把前面的应用挤到后面去的面板
final class KeyPanel: NSPanel {
    /// 演练时不拿键盘，不然用电脑的人正在打的字会落进来
    override var canBecomeKey: Bool { !Shelf.quiet }
    override var canBecomeMain: Bool { false }
}

extension NSWindow.Level {
    /// 和系统的下拉菜单同一层。有些工具会在菜单栏下面盖一层透明窗口，比它低就点不到了
    static let overMenuBar = NSWindow.Level.popUpMenu
}

/// 打开时才搭界面，关掉就整个拆掉，不在后台占内存
final class PanelController: NSObject, NSWindowDelegate {
    private let model: Model
    private let status: StatusItem
    private var window: KeyPanel?
    private var stage: PanelStage?
    private var monitors: [Any] = []
    private var closing = false
    var openPane: (Pane?) -> Void = { _ in }
    var onOpen: () -> Void = {}
    /// 收起来了
    var onClose: () -> Void = {}

    init(model: Model, status: StatusItem) { self.model = model; self.status = status }

    var isOpen: Bool { window != nil && !closing }

    /// 点图标时，面板可能刚因为“点到外面”收起了，这一下就不能再弹开
    private var left = Date.distantPast
    private func leave() { left = Date(); close() }

    func toggle() { if isOpen { close() } else if Date().timeIntervalSince(left) > 0.35 { open() } }

    /// 平常打开会接着上次没填完的；写了 first 就是专门来看某一页的，在亮出来之前先翻过去
    func open(_ first: (() -> Void)? = nil) {
        guard !isOpen else { first?(); if let window { Shelf.present(window) }; return }
        if window != nil { teardown() }
        if let first { first() } else { model.resume() }
        guard let screen = status.screen else { return }
        let icon = status.frame ?? NSRect(x: screen.frame.maxX - 300, y: screen.visibleFrame.maxY, width: 30, height: 24)
        let side = PanelMetrics.side, area = screen.visibleFrame, top = min(icon.minY, area.maxY) - 6
        let left = min(max(icon.midX - PanelMetrics.width * 0.78, area.minX + 8), area.maxX - PanelMetrics.width - 8)
        let height = min(top - area.minY, 780 + PanelMetrics.below), stage = PanelStage()
        stage.anchor = UnitPoint(x: (icon.midX - left) / PanelMetrics.width, y: 0); stage.limit = height - PanelMetrics.below

        let w = KeyPanel(contentRect: NSRect(x: left - side, y: top - height, width: PanelMetrics.width + side * 2, height: height), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        w.isReleasedWhenClosed = false; w.isOpaque = false; w.backgroundColor = .clear; w.hasShadow = false; w.isFloatingPanel = true; w.level = .overMenuBar; w.hidesOnDeactivate = false
        w.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]; w.animationBehavior = .none; w.title = "Mio"; w.delegate = self
        let host = NSHostingView(rootView: PanelView(model: model, stage: stage) { [weak self] in self?.openPane($0) })
        host.sizingOptions = []
        w.contentView = host
        window = w; self.stage = stage; closing = false
        model.refreshDay(); onOpen(); model.mail.check()
        Shelf.present(w)
        status.highlight(true); if !Shelf.quiet { watch() }
        DispatchQueue.main.async { Motion.run { stage.shown = true } }
    }

    func close() {
        guard let w = window, let stage, !closing else { return }
        // 趁首页还露着就记下看到了哪些：正收起时才到点的，没人看见
        if model.atHome { model.reminded() }
        closing = true; unwatch(); status.highlight(false); model.save()
        withAnimation(.easeOut(duration: Motion.calm ? 0.08 : 0.15)) { stage.shown = false }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.18) { [weak self] in
            guard let self, window === w else { return }
            teardown(); onClose()
        }
    }

    private func teardown() {
        unwatch()
        window?.orderOut(nil); window?.contentView = nil; window?.delegate = nil; window?.close(); window = nil; stage = nil; closing = false
        model.panel.rest(); model.mail.rest(); model.cursor = nil; model.tab = .subs
        Memory.trim()
    }

    // MARK: 键盘和点到外面

    private func watch() {
        monitors.append(NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown]) { [weak self] _ in MainActor.assumeIsolated { self?.leave() } } as Any)
        monitors.append(NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] e in
            nonisolated(unsafe) let event = e
            return MainActor.assumeIsolated { self?.key(event) ?? false } ? nil : e
        } as Any)
    }

    private func unwatch() { monitors.forEach(NSEvent.removeMonitor); monitors = [] }

    func windowDidResignKey(_ notification: Notification) {
        // 弹出的菜单和日历也属于面板；真的切到别处才收起
        DispatchQueue.main.async { [weak self] in
            guard let self, isOpen, !Shelf.quiet, let w = window, NSApp.keyWindow !== w else { return }
            if let key = NSApp.keyWindow, key.parent === w || w.childWindows?.contains(key) == true { return }
            leave()
        }
    }

    func key(_ e: NSEvent) -> Bool {
        guard let w = window, isOpen, e.window === w || e.window?.parent === w else { return false }
        let nav = model.panel, text = w.firstResponder as? NSTextView
        if text?.hasMarkedText() == true { return false }
        // 在首页、没在打字，方向键和回车才归列表用
        let home = text == nil && nav.pages.isEmpty && nav.ask == nil
        switch e.keyCode {
        case 53: // esc
            if e.window !== w || nav.naming { return false }
            if nav.ask != nil { Motion.run { nav.ask = nil } } else if !nav.pages.isEmpty { nav.pop() } else { close() }
            return true
        case 125 where home && model.tab == .subs, 126 where home && model.tab == .subs:
            let ids = (model.due + model.active.filter { s in !model.due.contains { $0.id == s.id } }).map(\.id)
            guard !ids.isEmpty else { return true }
            let step = e.keyCode == 125 ? 1 : -1, i = model.cursor.flatMap(ids.firstIndex) ?? (step == 1 ? -1 : ids.count)
            model.cursor = ids[min(max(i + step, 0), ids.count - 1)]; model.reveal(model.cursor!)
            return true
        case 36 where home:
            guard let id = model.cursor else { return false }
            nav.push(.edit(id)); return true
        case 13 where e.modifierFlags.contains(.command): close(); return true
        case _ where e.isPaste: return model.pasteImage(into: nav)
        default: return false
        }
    }
}

extension NSEvent {
    /// 按的是 ⌘V
    var isPaste: Bool { modifierFlags.intersection([.command, .option, .control, .shift]) == .command && charactersIgnoringModifiers?.lowercased() == "v" }
}

extension MioTheme {
    var appearance: NSAppearance? { switch self { case .light: NSAppearance(named: .aqua); case .dark: NSAppearance(named: .darkAqua); case .auto: nil } }
}
