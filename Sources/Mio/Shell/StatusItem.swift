import AppKit

/// 菜单栏上的猫。没事时闭眼，有事时睁眼并亮一个小点：红色是快扣款，蓝色是有新邮件，或者邮箱停着等人处理。
final class StatusItem: NSObject {
    let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let dot = CALayer()
    private let dotView = NSView(frame: NSRect(x: 0, y: 0, width: 7, height: 7))
    /// dot：0 没有，1 蓝，2 红
    private(set) var shown: (dot: Int, count: Int)?
    var onClick: () -> Void = {}
    var menu: () -> NSMenu = { NSMenu() }

    override init() {
        super.init()
        guard let button = item.button else { return }
        button.target = self; button.action = #selector(clicked); button.sendAction(on: [.leftMouseDown, .rightMouseDown])
        button.imagePosition = .imageLeading; button.font = .monospacedDigitSystemFont(ofSize: 13, weight: .medium)
        // 系统会记住上次可不可见，每次都明确说一遍
        item.isVisible = !Shelf.quiet
        dotView.wantsLayer = true; dotView.layer?.cornerRadius = 3.5; button.addSubview(dotView)
        update(due: 0, unread: 0, stuck: false, count: false)
    }

    @objc private func clicked() {
        let e = NSApp.currentEvent
        if e?.type == .rightMouseDown || e?.modifierFlags.contains(.control) == true { item.menu = menu(); item.button?.performClick(nil); item.menu = nil } else { onClick() }
    }

    func update(due: Int, unread: Int, stuck: Bool, count: Bool) {
        let kind = due > 0 ? 2 : unread > 0 || stuck ? 1 : 0, n = count ? due + unread : 0
        guard let button = item.button else { return }
        button.setAccessibilityLabel(T("Mio，%d 项快扣款，%d 封未读邮件", due, unread) + (stuck ? T("、") + T("邮箱停着，等你处理") : ""))
        guard shown == nil || shown! != (kind, n) else { return }
        shown = (kind, n)
        button.image = Self.image(awake: kind > 0, notch: kind > 0)
        button.title = n > 0 ? " \(n)" : ""
        dotView.isHidden = kind == 0
        dotView.layer?.backgroundColor = (kind == 2 ? NSColor.systemRed : .systemBlue).cgColor
        button.needsLayout = true; button.layoutSubtreeIfNeeded()
        DispatchQueue.main.async { [weak self] in self?.placeDot() }
    }

    private func placeDot() {
        guard let button = item.button, let cell = button.cell as? NSButtonCell else { return }
        let r = cell.imageRect(forBounds: button.bounds)
        dotView.frame.origin = NSPoint(x: r.minX + 15.6, y: button.isFlipped ? r.minY - 0.4 : r.maxY - 6.6)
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

    private static func image(awake: Bool, notch: Bool) -> NSImage {
        let head = SVG.path("M3.3 1.5C3.2.7 4 .3 4.6.8L8 3.5a9.6 9.6 0 0 1 5 0L16.4.8c.6-.5 1.4-.1 1.3.7L17.4 5.8A7 7 0 0 1 18.8 10c0 4.200-3.700 7-8.300 7s-8.300-2.800-8.300-7c0-1.600.5-3 1.400-4.200Z")
        let image = NSImage(size: NSSize(width: 21, height: 18), flipped: true) { _ in
            guard let g = NSGraphicsContext.current?.cgContext else { return false }
            g.setFillColor(.black); g.addPath(head); g.fillPath()
            g.setBlendMode(.clear)
            for x in [7.3, 13.7] { let h = awake ? 1.9 : 0.42; g.fillEllipse(in: CGRect(x: x - 1.35, y: (awake ? 9.8 : 10.3) - h, width: 2.7, height: h * 2)) }
            g.addPath(SVG.path("M9.5 12.5h2l-1 1.200z")); g.fillPath()
            if notch { g.fillEllipse(in: CGRect(x: 14.2, y: -1.6, width: 9.6, height: 9.6)) }
            return true
        }
        image.isTemplate = true
        return image
    }
}
