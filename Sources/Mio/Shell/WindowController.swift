import AppKit
import SwiftUI

/// 管理窗口。和面板一样，打开才搭，关掉就拆。开着的时候 Mio 会出现在程序坞和 ⌘Tab 里。
final class WindowController: NSObject, NSWindowDelegate {
    private let model: Model
    private let service: Service
    private var window: NSWindow?
    private let stage = ManageStage()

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
        host.sizingOptions = []; w.contentView = host
        w.center()
        if !Shelf.quiet { w.setFrameAutosaveName("Mio") }
        window = w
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
