import AppKit
import SwiftUI

/// 管理窗口。和面板一样，打开才搭，关掉就拆。开着的时候 Mio 会出现在程序坞和 ⌘Tab 里。
final class WindowController: NSObject, NSWindowDelegate {
    private let model: Model
    private let service: Service
    private var window: NSWindow?
    private let stage = ManageStage()
    private var monitor: Any?

    init(model: Model, service: Service) { self.model = model; self.service = service }

    var isOpen: Bool { window != nil }

    /// pane 为空时回到上次看的那一项
    func open(_ pane: Pane?) {
        if let pane { stage.pane = pane; stage.search = ""; if pane == .subs { stage.ended = false } }
        model.refreshDay(); service.look()
        guard window == nil else { model.window.reset(); front(); return }
        let w = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 764, height: 578), styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        w.isReleasedWhenClosed = false; w.title = "Mio"; w.titleVisibility = .hidden; w.titlebarAppearsTransparent = true; w.isMovableByWindowBackground = true
        // 空的工具栏让红黄绿按钮落在侧栏里面合适的位置
        w.toolbar = NSToolbar(); w.toolbarStyle = .unified; w.titlebarSeparatorStyle = .none
        w.contentMinSize = NSSize(width: 660, height: 420); w.tabbingMode = .disallowed; w.delegate = self; w.collectionBehavior = [.fullScreenNone, .moveToActiveSpace]
        let host = NSHostingView(rootView: ManageView(model: model, stage: stage, service: service))
        // 标题是自己画的，不让滚动的内容钻到标题栏里去
        host.sizingOptions = []; host.safeAreaRegions = []; w.contentView = host
        w.center()
        if !Shelf.quiet { w.setFrameAutosaveName("Mio") }
        window = w
        // 在“订阅”那一页按 ⌘V，剪贴板里是图就拿去看账单
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] e in
            nonisolated(unsafe) let event = e
            return MainActor.assumeIsolated { () -> Bool in
                guard let self, let w = self.window, event.window === w, event.isPaste, self.stage.pane == .subs else { return false }
                return self.model.pasteImage(into: self.model.window)
            } ? nil : e
        }
        front()
        // 一打开不选中搜索框
        DispatchQueue.main.async { w.makeFirstResponder(nil) }
    }

    private func front() {
        guard let w = window else { return }
        if !Shelf.quiet { NSApp.setActivationPolicy(.regular); NSApp.activate() }
        Shelf.present(w)
        // 刚从“只在菜单栏”变成普通应用，要等一拍系统才肯把窗口放到最前
        if !Shelf.quiet { DispatchQueue.main.async { NSApp.activate(ignoringOtherApps: true); w.makeKeyAndOrderFront(nil) } }
    }

    func close() { window?.close() }

    /// 从系统设置回来了，再看一眼那边的开关
    func windowDidBecomeKey(_ notification: Notification) { service.look() }

    func windowWillClose(_ notification: Notification) {
        guard let w = window else { return }
        window = nil; model.save(); model.window.reset()
        if let m = monitor { NSEvent.removeMonitor(m) }; monitor = nil
        w.delegate = nil
        // 等关闭动画走完再拆
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            w.contentView = nil
            // 刚关又马上打开的，程序坞图标要留着
            guard self?.window == nil else { return }
            if !Shelf.quiet { NSApp.setActivationPolicy(.accessory) }
            Memory.trim()
        }
    }
}
