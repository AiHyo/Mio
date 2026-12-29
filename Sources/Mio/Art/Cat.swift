import AppKit
import MioCore
import SwiftUI

/// 猫的状态：醒着、睡着、开心、叼着信、难过
enum Pose: Equatable { case awake, sleep, joy, mail, sad }

/// 猫。每个部位是一个独立图层，动作交给系统的图形服务去跑，应用自己不逐帧计算。
/// 出现时动一小会儿就静下来，之后只偶尔眨眼，窗口关掉就全部停下。
final class CatNSView: NSView {
    /// peek 是趴在卡片后面的那只，有身子没有尾巴
    enum Part { case whole, head, peek }
    /// 被摸着：往一边靠（1 是右，-1 是左），或者笑开了
    enum Touch: Equatable { case lean(CGFloat), laugh }

    private let part: Part
    private let stage = CALayer()
    private var paint: [() -> Void] = [], fur = Fur(.patch)
    private(set) var coat = Coat.patch, pose = Pose.awake, touch: Touch?
    private var pats = 0, visit = 0, looking = false, blinkTimer: Timer?, peekUntil = Date.distantPast

    // 会动的部位
    private let tail = CAShapeLayer(), body = CAShapeLayer(), outline = CAShapeLayer(), head = CALayer(), bob = CALayer(), under = CALayer(), sway = CALayer(), rim = CAShapeLayer(), marks = CAShapeLayer()
    private let earL = CAShapeLayer(), earR = CAShapeLayer(), innerL = CAShapeLayer(), innerR = CAShapeLayer()
    private let face = CALayer(), blush = CAShapeLayer(), eyeL = CAShapeLayer(), eyeR = CAShapeLayer(), lidL = CAShapeLayer(), lidR = CAShapeLayer(), brows = CAShapeLayer(), tears = CAShapeLayer()
    private let jaw = CAShapeLayer(), mouth = CAShapeLayer(), letter = CAShapeLayer(), wrap = CAShapeLayer(), mitts = CAShapeLayer(), dreams = [CAShapeLayer(), CAShapeLayer()]

    private static let size = CGSize(width: 140, height: 116), middle = CGPoint(x: 64, y: 50)
    private static let headBox = CGRect(x: 12, y: 1, width: 104, height: 84)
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
        let line = CatShape.line, thin: CGFloat = 1.6
        if part == .whole { add(tail, to: stage, CatShape.tail, fill: \.mark, line: line, pivot: CGPoint(x: 94, y: 108)) }
        if part != .head {
            // 下巴的线垫在身子后面，跟着头一起动：头和身子怎么错开，轮廓都是连着的
            group(under, in: stage, pivot: .zero); under.position = Self.middle; group(sway, in: under, pivot: CGPoint(x: 0, y: 26)); add(CAShapeLayer(), to: sway, CatShape.chin, line: line)
            add(body, to: stage, CatShape.seated.fill, fill: \.fur, pivot: CGPoint(x: 64, y: 112)); add(outline, to: body, CatShape.seated.line, line: line)
        }
        // 从这里往里，坐标都以头的正中为原点
        group(head, in: stage, pivot: .zero); head.position = Self.middle
        group(bob, in: head, pivot: CGPoint(x: 0, y: 26))
        add(CAShapeLayer(), to: bob, CatShape.scalp, fill: \.fur)
        add(CAShapeLayer(), to: bob, CatShape.muzzle, fill: \.light)
        add(marks, to: bob, nil, fill: \.mark)
        add(rim, to: bob, CatShape.skull, line: line)
        let flip = CALayer(); flip.transform = CATransform3DMakeScale(-1, 1, 1)
        add(earL, to: bob, CatShape.ear, fill: \.fur, line: line, pivot: CGPoint(x: -26, y: -25)); add(innerL, to: earL, CatShape.inner, fill: \.inner)
        group(flip, in: bob, pivot: .zero)
        add(earR, to: flip, CatShape.ear, fill: { $0.patched ? $0.mark : $0.fur }, line: line, pivot: CGPoint(x: -26, y: -25)); add(innerR, to: earR, CatShape.inner, fill: \.inner)

        group(face, in: bob, pivot: .zero)
        add(blush, to: face, CatShape.blush, fill: \.blush); blush.opacity = 0.86
        for (eye, x) in [(eyeL, -18.2), (eyeR, 18.2)] {
            add(eye, to: face, Self.oval(x, 4.1, 4.7, 5.3), fill: \.line, pivot: CGPoint(x: x, y: 4.4))
            add(CAShapeLayer(), to: eye, Self.oval(x - 0.9, 2, 1.75, 1.75), fill: { _ in .white })
        }
        for (lid, x) in [(lidL, -18.2), (lidR, 18.2)] { add(lid, to: face, CatShape.Lid.flat.path, line: 2.7); lid.position.x = x; lid.opacity = 0 }
        add(brows, to: face, CatShape.brows, line: 1.7); brows.opacity = 0
        let drops = CGMutablePath(); drops.addPath(Self.oval(-16.6, 6.6, 1, 1)); drops.addPath(Self.oval(19.8, 6.6, 1, 1))
        add(tears, to: face, drops, fill: { _ in .white }); tears.opacity = 0
        add(CAShapeLayer(), to: face, CatShape.nose, fill: \.line)
        // 嘴张开时从上嘴唇往下长
        add(jaw, to: face, CatShape.tongue, fill: \.tongue, pivot: CGPoint(x: 0, y: 11)); add(CAShapeLayer(), to: jaw, CatShape.jaw, line: thin); jaw.opacity = 0; jaw.transform = Self.closed
        add(mouth, to: face, CatShape.Mouth.calm.path, line: thin)
        guard part == .whole else { repaint(); return apply(animated: false) }
        add(letter, to: face, CGPath(roundedRect: CGRect(x: -17, y: 14.8, width: 34, height: 22), cornerWidth: 3.4, cornerHeight: 3.4, transform: nil), fill: { _ in .white }, line: 2, pivot: CGPoint(x: 0, y: 15))
        add(CAShapeLayer(), to: letter, SVG.path("M-15.6 17.2L-1.6 26Q0 27 1.6 26L15.6 17.2"), line: 2); letter.transform = Self.folded
        add(wrap, to: stage, CatShape.unwrapped, fill: \.mark, line: line); wrap.strokeStart = 0.105; wrap.opacity = 0
        add(mitts, to: stage, CatShape.mitts, fill: \.fur, line: line); mitts.opacity = 0; mitts.transform = CATransform3DMakeTranslation(12.1, 0, 0)
        for (z, d) in zip(dreams, ["M0 0H5.4L0 6.2H5.4", "M0 0H7L0 8H7"]) { add(z, to: stage, SVG.path(d), line: 1.8); z.opacity = 0 }
        paint.append { [weak self] in guard let self, effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua else { return }; dreams.forEach { $0.strokeColor = Fur.hex(0xD5DAE0) } }
        repaint(); apply(animated: false)
    }

    private static func oval(_ x: CGFloat, _ y: CGFloat, _ rx: CGFloat, _ ry: CGFloat) -> CGPath { CGPath(ellipseIn: CGRect(x: x - rx, y: y - ry, width: rx * 2, height: ry * 2), transform: nil) }
    /// 眼睛眯成一条线、嘴合上、信收起来的样子
    private static let squint = CATransform3DMakeScale(1, 0.1, 1), closed = CATransform3DMakeScale(0.7, 0.01, 1), folded = CATransform3DMakeScale(0.05, 0.05, 1)
    private static let wince = Motion.Spring(response: 0.14, damping: 1), leaning = Motion.Spring(response: 0.62, damping: 0.76), rubbing = Motion.Spring(response: 0.5, damping: 0.95)

    // MARK: 搭图层的小工具

    private func group(_ g: CALayer, in parent: CALayer, pivot: CGPoint) {
        g.bounds = CGRect(origin: .zero, size: Self.size); g.anchorPoint = CGPoint(x: pivot.x / Self.size.width, y: pivot.y / Self.size.height); g.position = pivot; parent.addSublayer(g)
    }

    private func add(_ s: CAShapeLayer, to parent: CALayer, _ path: CGPath?, fill: @escaping (Fur) -> CGColor? = { _ in nil }, line: CGFloat = 0, pivot: CGPoint = .zero) {
        group(s, in: parent, pivot: pivot); s.path = path; s.lineWidth = line; s.lineJoin = .round; s.lineCap = .round
        paint.append { [weak self, weak s] in guard let self, let s else { return }; s.fillColor = fill(fur); s.strokeColor = line > 0 ? fur.line : nil }
    }

    private func repaint() {
        CATransaction.begin(); CATransaction.setDisableActions(true); marks.path = fur.marks; paint.forEach { $0() }; CATransaction.commit()
    }

    override func viewDidChangeEffectiveAppearance() { super.viewDidChangeEffectiveAppearance(); repaint() }

    // MARK: 姿势

    func show(coat: Coat, pose: Pose) {
        if self.coat != coat { self.coat = coat; fur = Fur(coat); repaint() }
        if self.pose != pose { visit += 1; pats = 0; change { self.pose = pose; touch = nil } }
    }

    /// 摸着的时候是醒着的样子，叼着的信不松口
    private var mood: Pose { switch touch { case nil: pose; case .laugh: .joy; case .lean: pose == .mail ? .mail : .awake } }
    /// 身子和耳朵的姿势。减弱动态效果时不往哪边靠，摸着只换表情，睡着的不会突然坐起来
    var posture: Pose { touch == .lean(0) ? pose : mood }
    private var side: CGFloat { if case .lean(let s) = touch { s } else { 0 } }

    private func change(_ act: () -> Void) {
        let before = posture; act(); apply(animated: window != nil, from: before)
        if posture == .joy { cheer() } else if (before == .sleep) != (posture == .sleep) { stir() }
    }

    private func apply(animated: Bool, from before: Pose = .awake) {
        let nap = posture == .sleep, joy = mood == .joy, sad = posture == .sad, mail = mood == .mail, shut = nap || joy || touch != nil, on = animated && !Motion.calm
        if part != .head { stand(1, side != 0 ? Self.leaning : joy && before != .sleep ? Motion.pop : Motion.soft, on) }
        if part == .whole {
            if looking { looking = false; turn(CATransform3DIdentity, on) }
            move(letter, "transform", mail ? CATransform3DMakeRotation((side == 0 ? -3 : side > 0 ? -15 : 13) * .pi / 180, 0, 0, 1) : Self.folded, mail ? Motion.pop : Motion.quick, on)
            fade(letter, mail ? 1 : 0, animated, over: 0.04, after: on && !mail ? 0.14 : 0)
            fade(wrap, nap ? 1 : 0, animated, over: nap ? 0.13 : 0.07, after: on ? nap ? 0.31 : 0.02 : 0); move(wrap, "path", nap ? CatShape.wrap : CatShape.unwrapped, nap ? Motion.soft : Motion.base, on, after: nap ? 0.26 : 0)
            fade(mitts, nap ? 1 : 0, animated, after: on ? nap ? 0.05 : 0.1 : 0); move(mitts, "transform", CATransform3DMakeTranslation(nap ? 0 : 12.1, 0, 0), Motion.soft, on)
            for (z, at) in zip(dreams, [(100.0, 33.0, 8.0, Float(0.5)), (109, 20, 12, 0.36)]) {
                fade(z, nap ? at.3 : 0, animated, over: nap ? 0.35 : 0.08, after: on && nap ? 0.3 : 0); move(z, "transform", Self.place(at.0, at.1 + (nap ? 0 : at.2), -6), Motion.soft, on, after: nap ? 0.3 : 0)
            }
        }
        for (ear, inner) in [(earL, innerL), (earR, innerR)] { move(ear, "path", sad ? CatShape.droop : CatShape.ear, Motion.pop, on); fade(inner, sad ? 0 : 1, animated) }
        // 眼睛先眯成一条线，再弯起来；睁开时反过来。眯眼要快，慢了像翻白眼
        for (eye, lid) in [(eyeL, lidL), (eyeR, lidR)] {
            move(eye, "transform", shut ? Self.squint : CATransform3DIdentity, shut ? Self.wince : Motion.pop, on, after: shut ? 0 : 0.04)
            move(lid, "path", (nap && touch == nil ? CatShape.Lid.doze : shut ? .smile : .flat).path, Motion.pop, on, after: shut ? 0.05 : 0)
            for (l, alpha) in [(eye, shut ? 0 : 1), (lid, shut ? 1 : 0)] as [(CALayer, Float)] { fade(l, alpha, animated, over: 0.03, after: on ? shut ? 0.08 : 0.02 : 0) }
        }
        move(mouth, "path", (joy ? CatShape.Mouth.laugh : mood == .sad ? .frown : mail ? .bite : .calm).path, Motion.pop, on)
        move(jaw, "transform", joy ? CATransform3DIdentity : Self.closed, joy ? Motion.pop : Motion.quick, on, after: joy ? 0.06 : 0); fade(jaw, joy ? 1 : 0, animated, over: 0.04, after: on ? joy ? 0.07 : mail ? 0 : 0.1 : 0)
        for l in [brows, tears] { fade(l, mood == .sad ? 1 : 0, animated) }; fade(blush, joy || touch != nil ? 1 : 0.86, animated)
        move(face, "transform", CATransform3DMakeTranslation(0, sad ? 1.4 : 0, 0), Motion.quick, on)
    }

    /// 头、身子、尾巴用同一条弹簧一起动。amount 是往旁边靠过去几成
    private func stand(_ amount: CGFloat, _ spring: Motion.Spring, _ on: Bool) {
        let k = side * amount, lean = CatShape.leaning(side, amount), nap = posture == .sleep, joy = mood == .joy, sad = posture == .sad
        for h in [head, under] { move(h, "transform", nap ? Self.place(-10, 29.2, -10, 0.92) : Self.place(2.4 * k, joy ? -1.2 : sad ? 2.6 : -0.6 * abs(k), 19 * k), spring, on) }
        // 下巴这一段由身子后面那条线来画；趴下时下巴压在爪子上，要画在前面
        move(rim, "strokeStart", nap ? 0 : 0.2, spring, on); move(rim, "strokeEnd", nap ? 1 : 0.8, spring, on)
        let torso = nap ? CatShape.loaf : sad ? CatShape.slumped : side != 0 ? lean.torso : part == .peek ? CatShape.perched : CatShape.seated
        move(body, "path", torso.fill, spring, on); move(outline, "path", torso.line, spring, on)
        move(tail, "path", joy ? CatShape.tailUp : side == 0 ? CatShape.tail : lean.tail, joy ? Motion.soft : spring, on)
    }

    private static func place(_ x: CGFloat, _ y: CGFloat, _ degrees: CGFloat, _ size: CGFloat = 1) -> CATransform3D {
        CATransform3DScale(CATransform3DRotate(CATransform3DMakeTranslation(x, y, 0), degrees * .pi / 180, 0, 0, 1), size, size, 1)
    }

    /// 耳朵尖往里歪，负数是往外。只推耳朵尖，耳朵根留在头的线上
    private static func tip(_ k: CGFloat) -> CATransform3D { CATransform3DMakeAffineTransform(CGAffineTransform(a: 1 - 0.467 * k, b: 0.321 * k, c: -0.679 * k, d: 1 + 0.467 * k, tx: 0, ty: 0)) }

    private func move(_ l: CALayer, _ key: String, _ value: Any, _ spring: Motion.Spring, _ animated: Bool, after delay: Double = 0) {
        let from = l.presentation()?.value(forKeyPath: key) ?? l.value(forKeyPath: key)
        CATransaction.begin(); CATransaction.setDisableActions(true); l.setValue(value, forKeyPath: key); CATransaction.commit()
        guard animated else { l.removeAnimation(forKey: key); return }
        let a = spring.animation(key); a.fromValue = from; a.toValue = value; wait(a, delay); l.add(a, forKey: key)
    }

    private func fade(_ l: CALayer, _ alpha: Float, _ animated: Bool, over time: Double = 0.13, after delay: Double = 0) {
        let a = CABasicAnimation(keyPath: "opacity"); a.fromValue = l.presentation()?.opacity ?? l.opacity; a.toValue = alpha; a.duration = time; wait(a, delay)
        CATransaction.begin(); CATransaction.setDisableActions(true); l.opacity = alpha; CATransaction.commit()
        animated ? l.add(a, forKey: "opacity") : l.removeAnimation(forKey: "opacity")
    }

    /// 晚一点开始，开始之前停在原来的样子
    private func wait(_ a: CAAnimation, _ delay: Double) {
        if delay > 0 { a.beginTime = CACurrentMediaTime() + delay; a.fillMode = .backwards }
    }

    // MARK: 动一小会儿就静下来

    private func keys(_ l: CALayer, _ key: String, _ values: [CGFloat], _ times: [Double], _ duration: Double) {
        let a = CAKeyframeAnimation(keyPath: key)
        a.values = values; a.keyTimes = times.map { NSNumber(value: $0) }; a.duration = duration; a.isAdditive = !key.contains("scale")
        a.timingFunctions = Array(repeating: CAMediaTimingFunction(name: .easeInEaseOut), count: values.count - 1)
        l.add(a, forKey: "life." + key)
    }

    /// 打开面板、睡下、醒来的时候动一下：尾巴摆一次、呼吸一次，然后完全静止
    func stir() {
        guard window != nil, !Motion.calm, part == .whole else { return }
        let nap = posture == .sleep, d = CGFloat.pi / 180, time = nap ? 2.8 : 2.6, deep = nap ? 0.022 : 0.014
        keys(body, "transform.scale.x", [1, 1 - deep / 2, 1], [0, 0.5, 1], time); keys(body, "transform.scale.y", [1, 1 + deep, 1], [0, 0.5, 1], time)
        for b in [bob, sway] { keys(b, "transform.translation.y", [0, nap ? -1.5 : -1, 0], [0, 0.5, 1], time) }
        if !nap { keys(tail, "transform.rotation.z", [0, -9 * d, 3 * d, -5 * d, 0], [0, 0.28, 0.55, 0.8, 1], time) }
    }

    /// 高兴：身子往下一缩再弹起来，头、耳朵、尾巴一个比一个晚一点
    private func cheer() {
        guard window != nil, !Motion.calm else { return }
        for (ear, late) in [(earL, 0.03), (earR, 0.05)] { nudge(ear, Motion.Spring(response: 0.36, damping: 0.26), after: late) { Self.tip(-0.22 * $0) } }
        drop(4.4, Motion.Spring(response: 0.44, damping: 0.32))
        guard part != .head else { return }
        squash(0.055, Motion.Spring(response: 0.42, damping: 0.34))
        nudge(tail, Motion.Spring(response: 0.8, damping: 0.2), after: 0.06) { Self.place(0, 0, -9 * $0) }
    }

    /// 身子往下一缩，头跟着低一点
    private func squash(_ amount: CGFloat, _ spring: Motion.Spring) {
        nudge(body, spring) { CATransform3DMakeScale(1 + amount / 2 * $0, 1 - amount * $0, 1) }
        drop(34 * amount, spring)
    }

    /// 头往下一点
    private func drop(_ far: CGFloat, _ spring: Motion.Spring) { for b in [bob, sway] { nudge(b, spring) { Self.place(0, far * $0, 0) } } }

    /// 碰一下就弹回来的动作，按弹簧受力之后的样子算好。只叠加、不替换，连着摸几下也接得上。shape 收到的是偏离了几成
    private func nudge(_ l: CALayer, _ spring: Motion.Spring, after delay: Double = 0, _ shape: (CGFloat) -> CATransform3D) {
        let w = 2 * Double.pi / spring.response, fall = spring.damping * w, ring = w * (1 - spring.damping * spring.damping).squareRoot(), time = 4.6 / fall, n = Int(time * 60)
        let peak = atan2(ring, fall) / ring, top = exp(-fall * peak) * sin(ring * peak)
        let a = CAKeyframeAnimation(keyPath: "transform")
        a.values = (0...n).map { i in let t = time * Double(i) / Double(n); return NSValue(caTransform3D: shape(i == n ? 0 : exp(-fall * t) * sin(ring * t) / top)) }
        a.duration = time; a.isAdditive = true; wait(a, delay); l.add(a, forKey: nil)
    }

    // MARK: 摸一摸

    /// 整只往手这边靠，眯着眼蹭两下；连着摸就笑开。嘴里叼着信就不张嘴，减弱动态效果时只眯眼
    func pet(from side: CGFloat = 1) {
        guard window != nil else { return }
        visit += 1; pats += 1
        let mine = visit, laugh = pose != .mail && pats > 2 && !Motion.calm, next = laugh ? Touch.laugh : .lean(Motion.calm ? 0 : side)
        func later(_ delay: Double, _ act: @escaping () -> Void) { DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in if self?.visit == mine { act() } } }
        if touch != next { change { touch = next } } else if laugh { cheer() } else { stand(1, Self.leaning, !Motion.calm) }
        later(laugh ? 1.5 : 1.75) { [weak self] in self?.pats = 0; self?.change { self?.touch = nil } }
        guard !Motion.calm else { return }
        hearts()
        guard !laugh else { return }
        for (at, amount) in [(0.42, 0.62), (0.72, 1), (1.02, 0.68), (1.3, 1)] { later(at) { [weak self] in self?.stand(amount, Self.rubbing, true) } }
        let press = Motion.Spring(response: 0.36, damping: 0.5)
        squash(0.03, press); drop(1.6, press)
        nudge(side > 0 ? earR : earL, Motion.Spring(response: 0.5, damping: 0.4), after: 0.14) { Self.tip(0.12 * $0) }
    }

    /// 冒几颗爱心：大小、快慢、飘的路线都不一样，飘没了就拿掉。面板的工具栏离头顶只有二十来格，飘再高会被它切掉
    private func hearts() {
        // 不关掉默认的动作，加一层、减一层，整只猫都会淡一下
        func quietly(_ act: () -> Void) { CATransaction.begin(); CATransaction.setDisableActions(true); act(); CATransaction.commit() }
        for (i, (x, size, delay)) in [(20.0, 1.0, 0.14), (-24, 0.78, 0.24), (0, 0.6, 0.4)].enumerated() {
            let h = CAShapeLayer(), float = CAKeyframeAnimation(keyPath: "transform"), glow = CAKeyframeAnimation(keyPath: "opacity"), all = CAAnimationGroup()
            let a = Double.random(in: -4...4), b = Double.random(in: -3...3), c = x + Double.random(in: -9...9), sway = Double.random(in: -8...8)
            h.path = CatShape.heart; h.fillColor = fur.heart; h.strokeColor = fur.heart; h.lineWidth = 1.6; h.lineJoin = .round; h.opacity = 0
            float.values = (0...30).map { n in
                let p = Double(n) / 30, grow = p < 0.16 ? p * 7.5 : p < 0.32 ? 1.4 - p * 1.25 : 1.032 - p * 0.1
                return NSValue(caTransform3D: Self.place(64 + c * (0.9 + 0.6 * sin(p * 2.6)) + a * p, 22 - 35 * (1 - pow(1 - p, 2.2)) + b * p, sway * cos(p * 5), max(0.001, 0.62 * size * grow)))
            }
            glow.values = [0, 1, 1, 0]; glow.keyTimes = [0, 0.1, 0.55, 1]
            all.animations = [float, glow]; all.duration = 1.25 + Double(i) * 0.14 + Double.random(in: -0.1...0.1); wait(all, delay)
            quietly { stage.addSublayer(h) }
            CATransaction.begin(); CATransaction.setCompletionBlock { quietly { h.removeFromSuperlayer() } }; h.add(all, forKey: nil); CATransaction.commit()
        }
    }

    // MARK: 眨眼、看人

    private func blink() {
        guard !Motion.calm, touch == nil, pose != .joy else { return }
        if pose != .sleep, Double.random(in: 0...1) < 0.7 {
            for eye in [eyeL, eyeR] { keys(eye, "transform.scale.y", [1, 0.08, 0.08, 1], [0, 0.35, 0.5, 1], 0.22) }
        } else {
            let a = CAKeyframeAnimation(keyPath: "transform"); a.values = [0, -0.2, 0].map { NSValue(caTransform3D: Self.tip($0)) }; a.keyTimes = [0, 0.4, 1]; a.duration = 0.4; a.isAdditive = true
            a.timingFunctions = [CAMediaTimingFunction(name: .easeInEaseOut), CAMediaTimingFunction(name: .easeInEaseOut)]; (Bool.random() ? earL : earR).add(a, forKey: nil)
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
        if window == nil { blinkTimer?.invalidate(); blinkTimer = nil } else { scheduleBlink(); DispatchQueue.main.async { [weak self] in self?.stir() } }
    }

    /// 眼睛和头跟着指针转一点。point 用自己的坐标系。
    func follow(_ point: CGPoint) {
        guard touch == nil, pose == .awake || pose == .mail, !Motion.calm else { return }
        let dx = point.x - bounds.width * Self.middle.x / Self.size.width, dy = point.y - bounds.height * Self.middle.y / Self.size.height, far = max(1, hypot(dx, dy)), k = min(1, far / 200), x = dx / far * k, y = dy / far * k
        move(face, "transform", CATransform3DMakeTranslation(x * 2.4, y * 1.7, 0), Motion.base, true)
        looking = true; turn(Self.place(x * 0.3, y * 0.9, x * 2.2), true)
    }
    private func turn(_ to: CATransform3D, _ on: Bool) { for b in [bob, sway] { move(b, "transform", to, Motion.soft, on) } }

    /// 睡着时鼠标移过来，睁一只眼看看
    func peek() {
        guard mood == .sleep, Date() > peekUntil else { return }
        peekUntil = Date().addingTimeInterval(1.6)
        look(ajar: true)
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.3) { [weak self] in if self?.mood == .sleep { self?.look(ajar: false) } }
    }

    private func look(ajar: Bool) {
        move(eyeR, "transform", ajar ? CATransform3DMakeScale(1, 0.7, 1) : Self.squint, ajar ? Motion.pop : Self.wince, !Motion.calm)
        fade(eyeR, ajar ? 1 : 0, true); fade(lidR, ajar ? 0 : 1, true)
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
