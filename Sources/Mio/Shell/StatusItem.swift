import AppKit
import MioCore

/// 菜单栏上的猫。没事时闭眼，有事时睁眼并亮一个小点：红色是快扣款，蓝色是有新邮件，或者邮箱停着等人处理。
final class StatusItem: NSObject {
    let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let dotView = NSView(frame: NSRect(x: 0, y: 0, width: 6, height: 6))
    private var look: NSKeyValueObservation?
    /// dot：0 没有，1 蓝，2 红
    private(set) var shown: (dot: Int, count: Int, coat: Coat)?
    var onClick: () -> Void = {}
    var menu: () -> NSMenu = { NSMenu() }

    override init() {
        super.init()
        guard let button = item.button else { return }
        button.target = self; button.action = #selector(clicked); button.sendAction(on: [.leftMouseDown, .rightMouseDown])
        button.imagePosition = .imageLeading; button.font = .monospacedDigitSystemFont(ofSize: 13, weight: .medium)
        // 系统会记住上次可不可见，每次都明确说一遍
        item.isVisible = !Shelf.quiet
        dotView.wantsLayer = true; dotView.layer?.cornerRadius = 3; button.addSubview(dotView)
        // 菜单栏的深浅跟着壁纸走，和系统、应用的深浅都不是一回事
        look = button.observe(\.effectiveAppearance) { [weak self] _, _ in MainActor.assumeIsolated { self?.paint() } }
        update(due: 0, unread: 0, stuck: false, count: false, coat: .patch)
    }

    @objc private func clicked() {
        let e = NSApp.currentEvent
        if e?.type == .rightMouseDown || e?.modifierFlags.contains(.control) == true { item.menu = menu(); item.button?.performClick(nil); item.menu = nil } else { onClick() }
    }

    func update(due: Int, unread: Int, stuck: Bool, count: Bool, coat: Coat) {
        let kind = due > 0 ? 2 : unread > 0 || stuck ? 1 : 0, n = count ? due + unread : 0
        guard let button = item.button else { return }
        button.setAccessibilityLabel(T("Mio，%d 项快扣款，%d 封未读邮件", due, unread) + (stuck ? T("、") + T("邮箱停着，等你处理") : ""))
        guard shown == nil || shown! != (kind, n, coat) else { return }
        shown = (kind, n, coat)
        paint()
        button.title = n > 0 ? " \(n)" : ""
        dotView.isHidden = kind == 0
        dotView.layer?.backgroundColor = (kind == 2 ? NSColor.systemRed : .systemBlue).cgColor
        button.needsLayout = true; button.layoutSubtreeIfNeeded()
        DispatchQueue.main.async { [weak self] in self?.placeDot() }
    }

    private func paint() {
        guard let button = item.button, let shown else { return }
        button.image = BarIcon.image(shown.coat, awake: shown.dot > 0, dark: button.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)
    }

    private func placeDot() {
        guard let button = item.button, let cell = button.cell as? NSButtonCell else { return }
        let r = cell.imageRect(forBounds: button.bounds)
        dotView.frame.origin = NSPoint(x: r.minX + BarIcon.dot.minX, y: button.isFlipped ? r.minY + BarIcon.dot.minY : r.maxY - BarIcon.dot.maxY)
    }

    /// 图标弹一下，像是猫把通知送出去了。图层的位置归系统管，这里只加一段变形，不改它的中心和位置，不然弹完就歪了
    func bump() {
        guard !Motion.calm, let layer = item.button?.layer else { return }
        let big = 1.25, x = layer.bounds.width * (0.5 - layer.anchorPoint.x), y = layer.bounds.height * (0.5 - layer.anchorPoint.y), a = Motion.pop.animation("transform")
        // 放大后挪回来一点，看起来就是从正中间弹的
        a.fromValue = NSValue(caTransform3D: CATransform3DConcat(CATransform3DMakeScale(big, big, 1), CATransform3DMakeTranslation(x * (1 - big), y * (1 - big), 0)))
        a.toValue = NSValue(caTransform3D: CATransform3DIdentity)
        layer.add(a, forKey: "bump")
    }

    func highlight(_ on: Bool) { DispatchQueue.main.async { [weak self] in self?.item.button?.highlight(on) } }

    /// 图标在屏幕上的位置；菜单栏放不下、图标没露出来时为空
    var frame: NSRect? {
        guard item.isVisible, let button = item.button, let w = button.window else { return nil }
        let r = w.convertToScreen(button.convert(button.bounds, to: nil))
        return NSScreen.screens.contains { $0.frame.contains(CGPoint(x: r.midX, y: r.midY)) } ? r : nil
    }
    /// 图标所在的屏幕
    var screen: NSScreen? { Shelf.blind ? nil : frame.flatMap { r in NSScreen.screens.first { $0.frame.contains(CGPoint(x: r.midX, y: r.midY)) } } ?? .main }
}
