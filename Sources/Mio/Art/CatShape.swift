import CoreGraphics
import MioCore

/// 小猫的形状和毛色。面板里的猫、卡片边上的爪子、菜单栏图标、应用图标都从这里拿，永远是同一只。
/// 身子画在 140×116 的画布上，中线 x = 64，脚踩在 y = 112。头和脸以头的正中为原点。
enum CatShape {
    static let line: CGFloat = 3

    // MARK: 头

    /// 从正下方起，顺时针绕一圈回来，所以可以只描其中一段，把下巴空出来
    static let skull = SVG.path("M0 33.4C-24.96 33.4 -45.2 18.45 -45.2 0C-45.2 -20.77 -24.96 -37.6 0 -37.6C24.96 -37.6 45.2 -20.77 45.2 0C45.2 18.45 24.96 33.4 0 33.4Z")
    /// 头的毛色，往里收半条线
    static let scalp = SVG.path("M0 32C-24.2 32 -43.8 17.7 -43.8 0C-43.8 -20 -24.2 -36.2 0 -36.2C24.2 -36.2 43.8 -20 43.8 0C43.8 17.7 24.2 32 0 32Z")
    /// 头下半圈的线，垫在身子后面
    static let chin = SVG.path("M45.2 0C45.2 18.45 24.96 33.4 0 33.4C-24.96 33.4 -45.2 18.45 -45.2 0")
    static let ear = SVG.path("M-40.4 -15.1C-41.8 -22.2 -41.2 -30 -39.2 -34.9C-36.9 -40.8 -33.9 -44.6 -28.8 -44.6C-22.3 -44.6 -15.4 -40.2 -10.9 -35.4")
    static let droop = SVG.path("M-34.6 -10.6C-38.6 -7.6 -44.6 -6.6 -48 -10C-52.4 -14.4 -50.4 -21.8 -44 -27C-34 -35.2 -24 -41 -10.9 -35.4")
    static let inner = SVG.path("M-35.6 -19.6C-36.9 -26 -36 -33.6 -32.4 -37.3C-29.8 -39.9 -24.6 -37.7 -20.6 -34.3C-26.6 -31.2 -31.8 -26.2 -35.6 -19.6Z")
    static let muzzle = SVG.path("M0 3.4C9.4 3.4 17.4 8.4 17.4 16.4C17.4 23.4 9.6 27.6 0 27.6C-9.6 27.6 -17.4 23.4 -17.4 16.4C-17.4 8.4 -9.4 3.4 0 3.4Z")
    static let nose = SVG.path("M-2.6 7.2C-2.6 6.2 -1.3 5.9 0 5.9C1.3 5.9 2.6 6.2 2.6 7.2C2.6 8.5 1.3 9.5 0 9.5C-1.3 9.5 -2.6 8.5 -2.6 7.2Z")
    static let blush = SVG.path("M-32.7 11.5a4.8 3.2 0 1 0 9.6 0a4.8 3.2 0 1 0 -9.6 0ZM23.1 11.5a4.8 3.2 0 1 0 9.6 0a4.8 3.2 0 1 0 -9.6 0Z")
    static let brows = SVG.path("M-14.8 -5.6Q-18.2 -4.9 -20.8 -3.2M14.8 -5.6Q18.2 -4.9 20.8 -3.2")

    enum Mouth: String {
        case calm = "M-6.5 11.1C-5.3 13.9 -1.6 13.9 0 11.2C1.6 13.9 5.3 13.9 6.5 11.1", bite = "M-6.5 10.6C-5.3 13.4 -1.6 13.4 0 10.7C1.6 13.4 5.3 13.4 6.5 10.6"
        case laugh = "M-7.6 10.2C-6 12.7 -2 12.7 0 9.8C2 12.7 6 12.7 7.6 10.2", frown = "M-4 14.4C-2.8 12.6 -1.4 11.8 0 11.8C1.4 11.8 2.8 12.6 4 14.4"
        var path: CGPath { SVG.path(rawValue) }
    }
    static let jaw = SVG.path("M-6 11.4C-6 17.4 -3.4 21 0 21C3.4 21 6 17.4 6 11.4"), tongue = SVG.path("M-6 11.4C-6 17.4 -3.4 21 0 21C3.4 21 6 17.4 6 11.4L0 10.4Z")

    /// 闭着的眼，中间是弯的
    enum Lid: String {
        case flat = "M-5.4 4.4Q0 4.4 5.4 4.4", smile = "M-5.9 2.8Q0 -4 5.9 2.8", doze = "M-5.4 3.6Q0 9.2 5.4 3.6"
        var path: CGPath { SVG.path(rawValue) }
    }

    // MARK: 身子

    // 每半边一列数字，是离中线多远、有多高：从头底下起，出脖子，过腰，到地面。藏在头底下的那一段，是给头弹起来时露出来用的。
    // 往一边靠时，一侧抬高、一侧压低
    private static let sit: [CGFloat] = [22.1, 68, 24.1, 70.7, 26.1, 73.3, 28.1, 76, 32.5, 82, 35.2, 89, 35.2, 95.6, 35.2, 104.6, 29, 110, 14.5, 110]
    private static let low: [CGFloat] = [22.8, 70.8, 24.8, 73.4, 26.8, 76, 28.8, 78.6, 33, 84, 35.8, 90, 35.8, 96.2, 35.8, 104.8, 29.4, 110, 14.5, 110]
    private static let raised: [CGFloat] = [26.7, 60.4, 27.9, 63.5, 29.1, 66.5, 30.3, 69.6, 33.2, 77, 33.8, 86, 32.6, 92.4, 31, 102.6, 25, 110, 14.5, 110]
    private static let pressed: [CGFloat] = [25.6, 71.2, 27.8, 73.7, 30, 76.3, 32.2, 78.8, 35.8, 83, 37.8, 88, 37.8, 94.2, 37.8, 104.4, 31, 110, 14.5, 110]
    // 趴在卡片后面时直着身子，停下来正好藏在爪子后面
    private static let upright: [CGFloat] = [22.1, 68, 24.1, 70.7, 26.1, 73.3, 28.1, 76, 28.1, 82, 27.6, 89, 27.6, 95.6, 27.6, 104.6, 25, 110, 14.5, 110]
    // 接着描一条腿再回来，然后是爪子
    private static let leg: [CGFloat] = [16.85, 107.7, 18, 103.7, 18, 98.6, 18, 107, 15, 112, 9, 112, 3.4, 112, 0, 109.6, 0, 105]
    private static let rest: [CGFloat] = [84, 104, 86, 110, 91, 110, 94, 110, 105, 110, 112.8, 104, 112.8, 95, 112.8, 88.6, 108.8, 83.5, 103.4, 83.5, 99, 83.5, 94, 88, 91, 95]
    private static let aside: [CGFloat] = [84, 104, 88, 110, 94, 110, 98, 110, 110, 110, 118.6, 103.4, 118.6, 94, 118.6, 87.4, 114.4, 82.8, 109, 82.8, 104, 82.8, 98, 87, 95, 94]

    // 蜷着睡：前半截藏在头和爪子后面
    private static let nap: [CGFloat] = [40, 60, 39, 66, 38, 72, 37, 78, 36, 84, 35, 88, 35, 92, 35, 100, 40, 107, 47, 107, 49, 107, 51, 107, 53, 107, 55, 107, 57, 107, 59, 107, 61, 107, 63, 107, 65, 107, 66.5, 107, 68, 107, 69.5, 107, 69.5, 107, 69.5, 107, 69.5, 107,
        72, 107, 74, 107, 77, 107, 79, 107, 81, 107, 83, 107.4, 85, 107.8, 88, 110.6, 91, 110.8, 108, 111, 122.6, 101, 122.6, 83.6, 122.6, 63, 109, 44.6, 87, 42.4, 84.6, 42.2, 82, 42.6, 80, 43]

    /// 身子。每个姿势的段数都一样，中间才能平滑地变
    struct Torso {
        let fill, line: CGPath
        fileprivate init(_ n: [CGFloat]) {
            fill = curve(n)
            // 线在腿根和爪缝拐回头的地方断开，分四笔画。原路折返的线动起来，显卡会描出刺来
            let p = CGMutablePath()
            for (from, to) in [(0, 4), (4, 7), (8, 10), (10, 14)] { p.addPath(curve(Array(n[from * 6..<to * 6 + 2]))) }
            line = p
        }
    }

    static let seated = torso(sit, sit), perched = torso(upright, upright), slumped = torso(low, low), loaf = Torso(nap), tail = curve(rest)
    static let tailUp = SVG.path("M84 104C86 110 91 110 94 110C106.6 110 115.6 102 115.6 90.6C115.6 82.4 111 77 105.4 77C100 77 95 83 92 92")
    /// 往 side 那边靠过去几成，1 是右，-1 是左
    static func leaning(_ side: CGFloat, _ amount: CGFloat) -> (torso: Torso, tail: CGPath) {
        let up = mix(sit, raised, amount), down = mix(sit, pressed, amount)
        return side > 0 ? (torso(up, down), curve(mix(rest, aside, amount))) : (torso(down, up), tail)
    }

    private static func mix(_ a: [CGFloat], _ b: [CGFloat], _ k: CGFloat) -> [CGFloat] { zip(a, b).map { $0 + ($1 - $0) * k } }

    private static func curve(_ n: [CGFloat]) -> CGPath {
        let p = CGMutablePath(); p.move(to: CGPoint(x: n[0], y: n[1]))
        for i in stride(from: 2, to: n.count, by: 6) { p.addCurve(to: CGPoint(x: n[i + 4], y: n[i + 5]), control1: CGPoint(x: n[i], y: n[i + 1]), control2: CGPoint(x: n[i + 2], y: n[i + 3])) }
        return p
    }

    /// 从左边脖子到右边脖子，中间上去下来是爪缝，右半边倒着走
    private static func torso(_ left: [CGFloat], _ right: [CGFloat]) -> Torso {
        func half(_ s: [CGFloat], _ side: CGFloat) -> [CGPoint] { let n = s + leg; return stride(from: 0, to: n.count, by: 2).map { CGPoint(x: 64 + side * n[$0], y: n[$0 + 1]) } }
        let crease = [102.6, 100.2, 97.8, 100.2, 102.6].map { CGPoint(x: 64, y: $0) }
        return Torso((half(left, -1) + crease + half(right, 1).reversed()).flatMap { [$0.x, $0.y] })
    }

    /// 睡觉时绕到身前的尾巴。最前面一小段是毛色的边，不描线
    static let wrap = SVG.path("M122.6 83.6C119.6 79.6 112.4 78.4 108.4 82.6C104 89.4 98.6 91.4 90.6 92.8C79.6 94.7 72.4 99 72.4 105C72.4 110 78 112 87 112C108.4 112 122.6 101.6 122.6 83.6")
    static let unwrapped = SVG.path("M122.6 83.6C122.6 86.4 122.2 89.6 121.6 92C121.4 94 121 95.6 120.2 97.4C119.4 99.4 118.6 100.6 117.6 101.8C116.8 102.8 116.4 103 116 103.4C119.6 100 122.6 93.6 122.6 83.6")
    static let mitts: CGPath = {
        let p = CGMutablePath(), one = SVG.path("M0 6.6C0 2.6 4.8 0 10.7 0C16.6 0 21.4 2.6 21.4 6.6C21.4 11.2 17 12.6 10.7 12.6C4.4 12.6 0 11.2 0 6.6Z")
        for x in [30.4, 51.8] { p.addPath(one, transform: .init(translationX: x, y: 99.4)) }
        return p
    }()

    /// 搭在卡片边上的一只爪子，边从正中穿过
    static let paw = SVG.path("M-9.6 1C-9.6 -4.6 -5 -7.4 0 -7.4C5 -7.4 9.6 -4.6 9.6 1C9.6 5 5.4 6.6 0 6.6C-5.4 6.6 -9.6 5 -9.6 1Z")
    static let heart = SVG.path("M0 6.4C-4.4 3.6 -7 .8 -7 -2.2C-7 -4.6 -5.2 -6 -3.4 -6C-1.8 -6 -.6 -5.2 0 -3.8C.6 -5.2 1.8 -6 3.4 -6C5.2 -6 7 -4.6 7 -2.2C7 .8 4.4 3.6 0 6.4Z")
}

/// 毛色。一只猫只用一组相近的颜色，加一个深色描线
struct Fur {
    let fur, mark, line, blush, tongue, heart: CGColor, inner, light: CGColor?
    /// 头上的花纹
    let marks: CGPath?
    /// 右耳和花纹同色
    let patched: Bool

    static func hex(_ v: UInt32) -> CGColor { CGColor(srgbRed: CGFloat(v >> 16 & 255) / 255, green: CGFloat(v >> 8 & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1) }

    init(_ coat: Coat) {
        let colors: [UInt32], pattern: String?
        switch coat {
        case .patch:
            colors = [0xFDF5EE, 0xB6A59B, 0x5E4B43, 0xF9CDBE, 0xFCC6B5, 0xF0A28E]
            pattern = "M9.6 -37C9 -22 24 -10.4 43.4 -11.2C39 -26 26 -36 9.6 -37Z"
        case .cream:
            colors = [0xFBE6D1, 0xE8C19C, 0x6D4B3A, 0xF7BFA6, 0xFBB9A4, 0xF0A08A, 0xF1D3B6]
            pattern = "M-9.2 -36.6V-28.4C-9.2 -25 -3.4 -25 -3.4 -28.4V-37.4ZM3.4 -37.4V-28.4C3.4 -25 9.2 -25 9.2 -28.4V-36.6Z"
        case .apricot:
            colors = [0xFBCFA4, 0xEFA877, 0x653A27, 0xF7A98C, 0xFBB49F, 0xEE9378, 0xF3B48A, 0xFEE6CF]
            pattern = "M-2.9 -37.6V-23.4C-2.9 -19.6 2.9 -19.6 2.9 -23.4V-37.6ZM-13.4 -36V-28.8C-13.4 -25.2 -7.8 -25.2 -7.8 -28.8V-37ZM7.8 -37V-28.8C7.8 -25.2 13.4 -25.2 13.4 -28.8V-36ZM-45.2 -1.6H-38.6C-35 -1.6 -35 3.8 -38.6 3.8H-45.2ZM45.2 -1.6H38.6C35 -1.6 35 3.8 38.6 3.8H45.2Z"
        case .grey:
            colors = [0xB9BFCC, 0x959CAE, 0x3E4352, 0xD9B3B6, 0xF0B3AC, 0xE2A3A0, 0x9AA1B2, 0xD3D7E0]
            pattern = nil
        }
        let c = colors.map(Self.hex)
        (fur, mark, line, blush, tongue, heart, inner, light) = (c[0], c[1], c[2], c[3], c[4], c[5], c.count > 6 ? c[6] : nil, c.count > 7 ? c[7] : nil)
        marks = pattern.map(SVG.path); patched = coat == .patch
    }
}
