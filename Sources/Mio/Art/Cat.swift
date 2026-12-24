import AppKit
import MioCore
import SwiftUI

/// 猫的状态：醒着、睡着、开心、叼着信、难过
enum Pose: Equatable { case awake, sleep, joy, mail, sad }

/// 猫。每个部位是一个独立图层，动作交给系统的图形服务去跑，应用自己不逐帧计算。
/// 出现时动一小会儿就静下来，之后只偶尔眨眼，窗口关掉就全部停下。
final class CatNSView: NSView {
    enum Part { case whole, head }

    private let part: Part
    private let stage = CALayer()
    private var paint: [() -> Void] = []
    private var fur = Fur.of(.orange, dark: false)
    private(set) var coat = Coat.orange
    private(set) var pose = Pose.awake
    private var blinkTimer: Timer?
    private var peekUntil = Date.distantPast

    // 会动的部位
    private let tail = CALayer(), torso = CALayer(), paws = CALayer(), chest = CAShapeLayer(), spot = CAShapeLayer()
    private let head = CALayer(), bob = CALayer(), earL = CALayer(), earR = CALayer(), eyeL = CALayer(), eyeR = CALayer(), lookL = CALayer(), lookR = CALayer()
    private let shutL = CAShapeLayer(), shutR = CAShapeLayer(), joyEyes = CAShapeLayer(), mouth = CAShapeLayer(), openMouth = CAShapeLayer(), frown = CAShapeLayer()
    private let blush = CALayer(), letter = CALayer(), body = CAShapeLayer(), bodyMask = CAShapeLayer(), dreams = [CAShapeLayer(), CAShapeLayer()]
    private var tailStrokes: [CAShapeLayer] = []

    private static let size = CGSize(width: 140, height: 116)
    private static let headBox = CGRect(x: 14, y: 2, width: 104, height: 84)
    static func height(width: CGFloat, part: Part = .whole) -> CGFloat { part == .whole ? width * 116 / 140 : width * 84 / 104 }

    init(part: Part = .whole) {
        self.part = part
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = false
        build()
    }

    required init?(coder: NSCoder) { nil }
    override var isFlipped: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
    override var wantsUpdateLayer: Bool { true }
    override func updateLayer() {}

    override func layout() {
        super.layout()
        CATransaction.begin(); CATransaction.setDisableActions(true)
        let box = part == .whole ? CGRect(origin: .zero, size: Self.size) : Self.headBox, k = bounds.width / box.width
        stage.transform = CATransform3DConcat(CATransform3DMakeTranslation(-box.minX, -box.minY, 0), CATransform3DMakeScale(k, k, 1))
        CATransaction.commit()
    }

    // MARK: 画

    private func build() {
        stage.anchorPoint = .zero; stage.bounds = CGRect(origin: .zero, size: Self.size); stage.position = .zero
        layer?.addSublayer(stage)
        let headShape = SVG.path("M66 20 C84.5 20 100.5 30.5 103.5 49 C105.5 63 98 75 85 79.2 C79 81 72.5 81.5 66 81.5 C59.5 81.5 53 81 47 79.2 C34 75 26.5 63 28.5 49 C31.5 30.5 47.5 20 66 20 Z")
        var mirror = CGAffineTransform(a: -1, b: 0, c: 0, d: 1, tx: 132, ty: 0)

        if part == .whole {
            group(tail, in: stage, origin: CGPoint(x: 91, y: 106))
            for (from, to, width, color) in [(0, 1, 14.5, \Fur.line), (0, 1, 10.8, \.dark), (0.26, 0.32, 10.8, \.stripe), (0.41, 0.47, 10.8, \.stripe), (0.56, 0.62, 10.8, \.stripe), (0.86, 1, 10.8, \.light)] as [(CGFloat, CGFloat, CGFloat, KeyPath<Fur, CGColor>)] {
                let s = shape(in: tail, Self.tailPath(sleeping: false), stroke: color, width: width)
                s.strokeStart = from; s.strokeEnd = to; s.lineCap = color == \.stripe ? .butt : .round
                tailStrokes.append(s)
            }
            group(torso, in: stage, origin: CGPoint(x: 66, y: 112))
            let coatFill = gradient(in: torso, CGRect(x: 28, y: 64, width: 102, height: 48), \.top, \.dark)
            bodyMask.path = Self.bodyPath(sleeping: false); bodyMask.frame = CGRect(x: -28, y: -64, width: 140, height: 116); coatFill.mask = bodyMask
            place(body, in: torso, Self.bodyPath(sleeping: false)); tint(body, stroke: \.line, width: 2)
            place(spot, in: torso, CGPath(ellipseIn: CGRect(x: 77, y: 88.5, width: 16, height: 17), transform: nil)); tint(spot, fill: \.patchL); pivot(spot, CGPoint(x: 84, y: 98))
            place(chest, in: torso, SVG.path("M66 82 C76 82 80.5 90 79 99 C77.5 107 72 109 66 109 C60 109 54.5 107 53 99 C51.5 90 56 82 66 82 Z")); tint(chest, fill: \.light)
            group(paws, in: torso, origin: .zero)
            shape(in: paws, SVG.path("M50 103 C50 97.5 63.5 97.5 63.5 103 V108 C63.5 113.8 50 113.8 50 108 Z M68.5 103 C68.5 97.5 82 97.5 82 103 V108 C82 113.8 68.5 113.8 68.5 108 Z"), fill: \.light, stroke: \.line, width: 2)
            shape(in: paws, SVG.path("M54.8 109 V112 M58.8 109 V112 M73.3 109 V112 M77.3 109 V112"), stroke: \.line, width: 1.5)
        }

        group(head, in: stage, origin: CGPoint(x: 66, y: 78))
        group(bob, in: head, origin: .zero)
        let ear = SVG.path("M32.5 41 C30 29 29 17 30.5 9 C31.1 6 34.5 5 36.9 7 C43.5 12.5 50.5 17.8 58 22.5 Z"), inner = SVG.path("M36.5 32 C35 25 34.5 18.5 35.3 13.5 C40.5 17.8 45.5 21.2 51 24.2 C45.5 25.8 40.5 28.5 36.5 32 Z")
        group(earL, in: bob, origin: CGPoint(x: 44, y: 32)); shape(in: earL, ear, fill: \.earL, stroke: \.line, width: 2); shape(in: earL, inner, fill: \.earInside)
        group(earR, in: bob, origin: CGPoint(x: 88, y: 32)); shape(in: earR, ear.copy(using: &mirror)!, fill: \.earR, stroke: \.line, width: 2); shape(in: earR, inner.copy(using: &mirror)!, fill: \.earInside)

        let face = gradient(in: bob, CGRect(x: 28, y: 20, width: 76, height: 61.5), \.top, \.dark), faceMask = CAShapeLayer()
        faceMask.path = headShape; faceMask.frame = CGRect(x: -28, y: -20, width: 140, height: 116); face.mask = faceMask
        let marks = CALayer(), clip = CAShapeLayer()
        group(marks, in: bob, origin: .zero); clip.path = headShape; clip.frame = marks.bounds; marks.mask = clip
        shape(in: marks, SVG.path("M18 8 H61 C64 24 60 38 58.5 46 C56 62 44 68 22 66 Z"), fill: \.patchL)
        shape(in: marks, SVG.path("M80 8 C77 22 80 34 88 39 C94 43 104 44 116 42 V8 Z"), fill: \.patchR)
        shape(in: marks, SVG.path("M66 62 C75 61 85.5 66 86.5 74 C87 82 77 88 66 88 C55 88 45 82 45.5 74 C46.5 66 57 61 66 62 Z"), fill: \.light)
        shape(in: marks, SVG.path("M66 16 V32.5 M56 17 L57.8 29.5 M76 17 L74.2 29.5 M24 47.5 L35.5 50 M24.5 56 L34.5 56.8 M108 47.5 L96.5 50 M107.5 56 L97.5 56.8"), stroke: \.stripe, width: 4)
        var tilt = CGAffineTransform(translationX: 54, y: 30).rotated(by: -18 * .pi / 180)
        let shine = shape(in: marks, CGPath(ellipseIn: CGRect(x: -17, y: -7, width: 34, height: 14), transform: &tilt), fill: \.white); shine.opacity = 0.16
        shape(in: bob, headShape, stroke: \.line, width: 2)

        group(blush, in: bob, origin: .zero); blush.opacity = 0.34
        for x in [38.0, 94] { shape(in: blush, CGPath(ellipseIn: CGRect(x: x - 5.6, y: 62.7, width: 11.2, height: 6.6), transform: nil), fill: \.cheek) }
        for (eye, look, x) in [(eyeL, lookL, 50.0), (eyeR, lookR, 82)] {
            func oval(_ cx: CGFloat, _ cy: CGFloat, _ rx: CGFloat, _ ry: CGFloat) -> CGPath { CGPath(ellipseIn: CGRect(x: cx - rx, y: cy - ry, width: rx * 2, height: ry * 2), transform: nil) }
            group(eye, in: bob, origin: CGPoint(x: x, y: 55))
            shape(in: eye, oval(x, 55, 7.7, 9), fill: \.eyeRim)
            group(look, in: eye, origin: .zero)
            let iris = gradient(in: look, CGRect(x: x - 6.3, y: 48.2, width: 12.6, height: 15), \.eyeTop, \.eyeBottom), round = CAShapeLayer()
            round.path = CGPath(ellipseIn: iris.bounds, transform: nil); iris.mask = round; iris.locations = [0.15, 1]
            shape(in: look, oval(x, 55, 3.1, 4.8), fill: \.pupil)
            shape(in: look, oval(x - 2.4, 51.3, 2.7, 2.7), fill: \.white)
            shape(in: look, oval(x + 2.6, 59.3, 1.3, 1.3), fill: \.white).opacity = 0.85
        }
        for (layer, d) in [(shutL, "M43 55.5 Q50 61.5 57 55.5"), (shutR, "M75 55.5 Q82 61.5 89 55.5"), (joyEyes, "M43 58 Q50 48.5 57 58 M75 58 Q82 48.5 89 58")] { place(layer, in: bob, SVG.path(d)); tint(layer, stroke: \.line, width: 2.5); layer.opacity = 0 }
        shape(in: bob, SVG.path("M63 64.3 h6 c1 0 1.5 1.1 .8 1.8 l-2.7 2.5 c-.6 .6-1.6 .6-2.2 0 l-2.7-2.5 c-.7-.7-.2-1.8 .8-1.8Z"), fill: \.nose)
        place(openMouth, in: bob, SVG.path("M60.8 70.4 Q66 72.5 71.2 70.4 Q71 78 66 78 Q61 78 60.8 70.4 Z")); tint(openMouth, fill: \.mouth, stroke: \.line, width: 1.6); openMouth.opacity = 0
        place(mouth, in: bob, SVG.path("M59.3 70 Q62.9 74 66 69.9 Q69.1 74 72.7 70")); tint(mouth, stroke: \.line, width: 1.9)
        place(frown, in: bob, SVG.path("M61 74 Q66 69.8 71 74")); tint(frown, stroke: \.line, width: 1.9); frown.opacity = 0
        shape(in: bob, SVG.path("M31 63.5 L17.5 61 M31.5 69 L18.5 71.5 M101 63.5 L114.5 61 M100.5 69 L113.5 71.5"), stroke: \.line, width: 1.2).opacity = 0.5
        if part == .whole {
            group(letter, in: bob, origin: CGPoint(x: 66, y: 74))
            shape(in: letter, CGPath(roundedRect: CGRect(x: 48, y: 70, width: 36, height: 24), cornerWidth: 4, cornerHeight: 4, transform: nil), fill: \.white, stroke: \.ink, width: 1.8)
            shape(in: letter, SVG.path("M50 73.5 L66 84.5 L82 73.5"), stroke: \.ink, width: 1.8)
            shape(in: letter, SVG.path("M66 88.3 c-3.8-2.5-4.4-5-2.7-6.2 c1.2-.8 2.3 0 2.7 .9 c.4-.9 1.5-1.7 2.7-.9 c1.7 1.2 1.1 3.7-2.7 6.2Z"), fill: \.heart)
            letter.transform = CATransform3DMakeScale(0.001, 0.001, 1)
            for (z, at) in zip(dreams, [(111.0, 53.0, 0.85), (120, 40, 1.1)]) {
                place(z, in: stage, SVG.path("M0 0 H6.2 L0 7 H6.2")); tint(z, stroke: \.sleepy, width: 1.7)
                z.bounds = CGRect(x: 0, y: 0, width: 7, height: 7); z.position = CGPoint(x: at.0 + 3, y: at.1 + 3); z.transform = CATransform3DMakeScale(at.2, at.2, 1); z.opacity = 0
            }
        }
        repaint()
    }

    private static func bodyPath(sleeping: Bool) -> CGPath {
        SVG.path(sleeping ? "M44 78 C37 85 32 94 32 103 C32 109 36 112 42 112 L112 112 C120 112 125 107 125 98 C124.5 80 110 67.5 92 66 C74 64.5 54 67 44 78 Z"
            : "M48 72 C40 83 34.5 95 34.5 105 C34.5 109.5 37.5 112 42 112 L90 112 C94.5 112 97.5 109.5 97.5 105 C97.5 95 92 83 84 72 C78 66 54 66 48 72 Z")
    }

    private static func tailPath(sleeping: Bool) -> CGPath {
        SVG.path(sleeping ? "M114 97 C129 108 113 115 98 112.5 C89 111 83 107.5 76 109.5" : "M91 106 C107 109 121 99 119.5 84 C118.5 74.5 110 72 106.5 77.5")
    }

    // MARK: 搭图层的小工具

    private func group(_ g: CALayer, in parent: CALayer, origin: CGPoint) {
        g.bounds = CGRect(origin: .zero, size: Self.size); parent.addSublayer(g); pivot(g, origin)
    }

    private func pivot(_ g: CALayer, _ origin: CGPoint) {
        g.anchorPoint = CGPoint(x: origin.x / Self.size.width, y: origin.y / Self.size.height); g.position = origin
    }

    private func place(_ s: CAShapeLayer, in parent: CALayer, _ path: CGPath) {
        s.path = path; s.bounds = CGRect(origin: .zero, size: Self.size); s.anchorPoint = .zero; s.position = .zero; parent.addSublayer(s)
    }

    private func tint(_ s: CAShapeLayer, fill: KeyPath<Fur, CGColor>? = nil, stroke: KeyPath<Fur, CGColor>? = nil, width: CGFloat = 0) {
        s.lineWidth = width; s.lineJoin = .round; s.lineCap = .round
        paint.append { [weak self, weak s] in guard let self, let s else { return }; s.fillColor = fill.map { self.fur[keyPath: $0] }; s.strokeColor = stroke.map { self.fur[keyPath: $0] } }
    }

    @discardableResult private func shape(in parent: CALayer, _ path: CGPath, fill: KeyPath<Fur, CGColor>? = nil, stroke: KeyPath<Fur, CGColor>? = nil, width: CGFloat = 0) -> CAShapeLayer {
        let s = CAShapeLayer(); place(s, in: parent, path); tint(s, fill: fill, stroke: stroke, width: width); return s
    }

    private func gradient(in parent: CALayer, _ frame: CGRect, _ top: KeyPath<Fur, CGColor>, _ bottom: KeyPath<Fur, CGColor>) -> CAGradientLayer {
        let g = CAGradientLayer(); g.frame = frame; parent.addSublayer(g)
        paint.append { [weak self, weak g] in guard let self else { return }; g?.colors = [self.fur[keyPath: top], self.fur[keyPath: bottom]] }
        return g
    }

    private func repaint() {
        CATransaction.begin(); CATransaction.setDisableActions(true); paint.forEach { $0() }; CATransaction.commit()
    }

    // MARK: 姿势

    func show(coat: Coat, pose: Pose) {
        let dark = effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua, next = Fur.of(coat, dark: dark)
        if self.coat != coat || fur.isDark != dark { self.coat = coat; fur = next; repaint() }
        guard self.pose != pose else { return }
        let before = self.pose
        self.pose = pose
        apply(animated: window != nil)
        if (before == .sleep) != (pose == .sleep) { stir() }
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        fur = Fur.of(coat, dark: effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua); repaint()
    }

    private func apply(animated: Bool) {
        let sleep = pose == .sleep, joy = pose == .joy, sad = pose == .sad, mail = pose == .mail, on = animated && !Motion.calm
        func turn(_ d: CGFloat, _ x: CGFloat = 0, _ y: CGFloat = 0) -> CATransform3D { CATransform3DRotate(CATransform3DMakeTranslation(x, y, 0), d * .pi / 180, 0, 0, 1) }
        if part == .whole {
            for l in [body, bodyMask] { move(l, "path", Self.bodyPath(sleeping: sleep), Motion.soft, on) }
            for l in tailStrokes { move(l, "path", Self.tailPath(sleeping: sleep), Motion.soft, on) }
            CATransaction.begin(); CATransaction.setDisableActions(true); pivot(tail, sleep ? CGPoint(x: 114, y: 97) : CGPoint(x: 91, y: 106)); pivot(torso, CGPoint(x: sleep ? 80 : 66, y: 112)); CATransaction.commit()
            move(paws, "transform", CATransform3DMakeTranslation(sleep ? -13 : 0, sleep ? 3 : 0, 0), Motion.soft, on)
            move(spot, "transform", sleep ? CATransform3DScale(CATransform3DMakeTranslation(17, -12, 0), 1.2, 1.2, 1) : CATransform3DIdentity, Motion.soft, on)
            fade(chest, sleep ? 0 : 1, on)
            move(letter, "transform", mail ? turn(-5) : CATransform3DScale(turn(-24), 0.001, 0.001, 1), Motion.pop, on)
            for (z, alpha) in zip(dreams, [Float(0.55), 0.4]) { fade(z, sleep ? alpha : 0, on) }
            move(head, "transform", sleep ? turn(-3, -14, 31.5) : sad ? turn(-4, 0, 2) : CATransform3DIdentity, Motion.soft, on)
        }
        move(earL, "transform", sleep ? turn(-9) : sad ? turn(-24, -1, 3) : CATransform3DIdentity, Motion.pop, on)
        move(earR, "transform", sleep ? turn(9) : sad ? turn(24, 1, 3) : CATransform3DIdentity, Motion.pop, on)
        for l in [eyeL, eyeR] { fade(l, sleep || joy ? 0 : 1, on) }
        for l in [shutL, shutR] { fade(l, sleep ? 1 : 0, on) }
        fade(joyEyes, joy ? 1 : 0, on); fade(openMouth, joy ? 1 : 0, on); fade(mouth, joy || mail || sad ? 0 : 1, on); fade(frown, sad ? 1 : 0, on); fade(blush, joy ? 0.6 : 0.34, on)
        if sad { gaze(CGPoint(x: 0, y: 1.8)) } else if sleep { gaze(.zero) }
    }

    private func move(_ l: CALayer, _ key: String, _ value: Any, _ spring: Motion.Spring, _ animated: Bool) {
        let from = l.presentation()?.value(forKeyPath: key) ?? l.value(forKeyPath: key)
        CATransaction.begin(); CATransaction.setDisableActions(true); l.setValue(value, forKeyPath: key); CATransaction.commit()
        guard animated else { l.removeAnimation(forKey: key); return }
        let a = spring.animation(key); a.fromValue = from; a.toValue = value; l.add(a, forKey: key)
    }

    private func fade(_ l: CALayer, _ alpha: Float, _ animated: Bool) {
        CATransaction.begin()
        if animated { CATransaction.setAnimationDuration(0.13) } else { CATransaction.setDisableActions(true) }
        l.opacity = alpha
        CATransaction.commit()
    }

    // MARK: 动一小会儿就静下来

    private func keys(_ l: CALayer, _ key: String, _ values: [CGFloat], _ times: [Double], _ duration: Double, delay: Double = 0) {
        let a = CAKeyframeAnimation(keyPath: key)
        a.values = values; a.keyTimes = times.map { NSNumber(value: $0) }; a.duration = duration; a.isAdditive = key.contains("rotation") || key.contains("translation")
        a.timingFunctions = Array(repeating: CAMediaTimingFunction(name: .easeInEaseOut), count: values.count - 1)
        if delay > 0 { a.beginTime = CACurrentMediaTime() + delay; a.fillMode = .backwards }
        l.add(a, forKey: "life." + key)
    }

    /// 打开面板、换姿势、被摸的时候动一下：尾巴摆一次、呼吸一次，然后完全静止
    func stir() {
        guard window != nil, !Motion.calm, part == .whole else { return }
        let d = CGFloat.pi / 180
        if pose == .sleep {
            keys(torso, "transform.scale.x", [1, 1.012, 1], [0, 0.5, 1], 2.8); keys(torso, "transform.scale.y", [1, 1.045, 1], [0, 0.5, 1], 2.8)
            keys(bob, "transform.translation.y", [0, -1.1, 0], [0, 0.5, 1], 2.8)
            for (i, z) in dreams.enumerated() { keys(z, "transform.translation.y", [14, 0], [0, 1], 1.5, delay: Double(i) * 0.7); keys(z, "opacity", [0, CGFloat(z.opacity)], [0, 1], 1.5, delay: Double(i) * 0.7) }
        } else {
            keys(tail, "transform.rotation.z", [0, -7 * d, 8 * d, 0], [0, 0.3, 0.68, 1], 2.6)
            keys(torso, "transform.scale.x", [1, 1.008, 1], [0, 0.5, 1], 2.6); keys(torso, "transform.scale.y", [1, 1.018, 1], [0, 0.5, 1], 2.6)
        }
    }

    func squash() { guard !Motion.calm else { return }; keys(stage, "transform.translation.y", [0, 5, 0], [0, 0.3, 1], 0.34) }

    private func blink() {
        guard !Motion.calm else { return }
        let d = CGFloat.pi / 180
        if pose == .awake || pose == .mail || pose == .sad, Double.random(in: 0...1) < 0.7 {
            for l in [eyeL, eyeR] { keys(l, "transform.scale.y", [1, 0.06, 0.06, 1], [0, 0.35, 0.55, 1], 0.24) }
        } else if pose != .joy {
            Bool.random() ? keys(earL, "transform.rotation.z", [0, -13 * d, 0], [0, 0.4, 1], 0.4) : keys(earR, "transform.rotation.z", [0, 13 * d, 0], [0, 0.4, 1], 0.4)
        }
    }

    private func scheduleBlink() {
        blinkTimer?.invalidate(); blinkTimer = nil
        guard window != nil else { return }
        let t = Timer(timeInterval: .random(in: 4.5...9.5), repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.blink(); self?.scheduleBlink() } }
        t.tolerance = 1.5
        RunLoop.main.add(t, forMode: .common); blinkTimer = t
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil { blinkTimer?.invalidate(); blinkTimer = nil } else { show(coat: coat, pose: pose); scheduleBlink(); DispatchQueue.main.async { [weak self] in self?.stir() } }
    }

    /// 眼睛看向某个方向，单位是画布上的点
    func gaze(_ p: CGPoint) {
        for l in [lookL, lookR] { move(l, "transform", CATransform3DMakeTranslation(p.x, p.y, 0), Motion.quick, window != nil && !Motion.calm) }
    }

    /// 眼睛和头跟着指针转一点。point 用自己的坐标系。
    func follow(_ point: CGPoint) {
        guard pose == .awake || pose == .mail, !Motion.calm else { return }
        let dx = point.x - bounds.width * 0.47, dy = point.y - bounds.height * 0.45, far = max(1, hypot(dx, dy)), k = min(1, far / 200), x = dx / far * k, y = dy / far * k
        gaze(CGPoint(x: x * 2.3, y: y * 2))
        guard part == .whole else { return }
        move(head, "transform", CATransform3DRotate(CATransform3DMakeTranslation(x * 1.8, y * 1.3, 0), x * 3 * .pi / 180, 0, 0, 1), Motion.soft, true)
    }

    /// 睡着时鼠标移过来，睁一只眼看看
    func peek() {
        guard pose == .sleep, Date() > peekUntil else { return }
        peekUntil = Date().addingTimeInterval(1.6)
        CATransaction.begin(); CATransaction.setDisableActions(true); eyeR.transform = CATransform3DMakeScale(1, 0.62, 1); CATransaction.commit()
        fade(eyeR, 1, true); fade(shutR, 0, true)
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.3) { [weak self] in
            guard let self else { return }
            if pose == .sleep { fade(eyeR, 0, true); fade(shutR, 1, true) }
            CATransaction.begin(); CATransaction.setDisableActions(true); eyeR.transform = CATransform3DIdentity; CATransaction.commit()
        }
    }
}

/// 毛色
private struct Fur {
    var top, dark, light, stripe, line, earInside, eyeTop, eyeBottom, nose, cheek, patchL, patchR, earL, earR: CGColor
    var sleepy: CGColor
    var isDark = false
    let white = CGColor(gray: 1, alpha: 1), eyeRim = hex(0x2A1D22), pupil = hex(0x1C1418), mouth = hex(0xA63A44), ink = hex(0x3A4A5C), heart = hex(0xF0566A)

    static func hex(_ v: UInt32) -> CGColor { CGColor(srgbRed: CGFloat(v >> 16 & 255) / 255, green: CGFloat(v >> 8 & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1) }

    static func of(_ coat: Coat, dark: Bool) -> Fur {
        let none = CGColor(gray: 1, alpha: 0)
        func make(_ c: [UInt32], stripe: UInt32? = nil, patches: (UInt32, UInt32)? = nil) -> Fur {
            Fur(top: hex(c[0]), dark: hex(c[1]), light: hex(c[2]), stripe: stripe.map(hex) ?? none, line: hex(c[3]), earInside: hex(c[4]), eyeTop: hex(c[5]), eyeBottom: hex(c[6]), nose: hex(c[7]), cheek: hex(c[8]),
                patchL: patches.map { hex($0.0) } ?? none, patchR: patches.map { hex($0.1) } ?? none, earL: hex(patches?.0 ?? c[1]), earR: hex(patches?.1 ?? c[1]), sleepy: dark ? hex(0xCFD6DE) : hex(c[3]), isDark: dark)
        }
        switch coat {
        case .orange: return make([0xFFC07A, 0xF59A45, 0xFFF1DE, 0x7A3D17, 0xFFB3A7, 0x3B2417, 0xC9782C, 0xE2716F, 0xFF7D70], stripe: 0xD9731F)
        case .black: return make(dark ? [0x6A7083, 0x474C5B, 0x5B6072, 0x12141A, 0xA77C8B, 0x6B4A10, 0xFFD25E, 0xC98A93, 0xFF8F8F] : [0x565B6B, 0x353945, 0x4A4F5E, 0x1B1D25, 0xA77C8B, 0x6B4A10, 0xFFD25E, 0xC98A93, 0xFF8F8F])
        case .white: return make([0xFFFFFF, 0xF1EDEA, 0xFFFFFF, 0x81787F, 0xFFC4C4, 0x1F4A78, 0x7CC6F5, 0xEE9299, 0xFF9C9C])
        case .calico: return make([0xFFFFFF, 0xF4EFE9, 0xFFFFFF, 0x6D5A52, 0xFFBDB2, 0x3C4A1C, 0xB5C95A, 0xE98484, 0xFF7D70], patches: (0xF39A47, 0x474650))
        }
    }
}

/// 在 SwiftUI 里用的猫
struct Cat: NSViewRepresentable {
    var coat: Coat
    var pose: Pose
    var part: CatNSView.Part = .whole
    var link: CatLink?

    func makeNSView(context: Context) -> CatNSView { let v = CatNSView(part: part); v.show(coat: coat, pose: pose); link?.view = v; return v }
    func updateNSView(_ v: CatNSView, context: Context) { v.show(coat: coat, pose: pose); link?.view = v }
}

/// 从外面让猫动一动
final class CatLink { weak var view: CatNSView? }
