import AppKit
import MioCore

/// 菜单栏图标：和面板里是同一张脸，五官单独画，这么小也看得清。
/// 浅色菜单栏上描边，深色菜单栏上实心：脸总是亮的，眼睛总是深的，高光才像高光。
enum BarIcon {
    static let size = NSSize(width: 24, height: 18)
    /// 右下角的小点，图标在它周围让出一圈
    static let dot = CGRect(x: 17, y: 12, width: 6, height: 6)

    static func image(_ coat: Coat, awake: Bool, dark: Bool) -> NSImage {
        let image = NSImage(size: size, flipped: true) { _ in
            guard let g = NSGraphicsContext.current?.cgContext else { return false }
            draw(g, coat, awake: awake, dark: dark)
            return true
        }
        image.isTemplate = true
        return image
    }

    static func draw(_ g: CGContext, _ coat: Coat, awake: Bool, dark: Bool) {
        // 模板图只看透明度：ink 是涂上，不然是擦掉
        func pen(_ ink: Bool, _ alpha: CGFloat = 1) { g.setBlendMode(ink ? .normal : .destinationOut); g.setAlpha(alpha) }
        func line(_ d: String, _ width: CGFloat) { g.addPath(SVG.path(d)); g.setLineWidth(width); g.strokePath() }
        let k = dark ? 0.2222 : 0.2135, fur = Fur(coat)
        func placed(_ p: CGPath, flip: CGFloat = 1) -> CGPath { var t = CGAffineTransform(a: k * flip, b: 0, c: 0, d: k, tx: 10.5, ty: dark ? 10 : 10.2); return p.copy(using: &t)! }
        let skull = placed(CatShape.skull), ears = [placed(CatShape.ear), placed(CatShape.ear, flip: -1)]
        g.setLineCap(.round); g.setLineJoin(.round)
        // 没有小点时放到正中间
        if !awake { g.translateBy(x: 1, y: 0) }

        if dark { for p in [skull] + ears { g.addPath(p); g.fillPath() } } else {
            g.setLineWidth(1.35); g.addPath(skull); g.strokePath()
            // 耳朵盖住的那段头顶的线擦干净，不然会留下几个灰点
            pen(false); for e in ears { g.addPath(e); g.closePath(); g.drawPath(using: .fillStroke) }
        }
        if fur.patched, let marks = fur.marks {
            pen(!dark, dark ? 0.45 : 0.36); g.beginTransparencyLayer(auxiliaryInfo: nil)
            for p in [placed(marks), ears[1]] { g.addPath(p); g.fillPath() }
            g.endTransparencyLayer()
        }
        let stripes = switch coat { case .cream: "M8.5 2.6V5M12.5 2.6V5"; case .apricot: "M7.5 3V5M10.5 2.4V6M13.5 3V5"; default: "" }
        pen(!dark, dark ? 0.6 : 0.7); line(stripes, 1.1)
        if !dark { pen(true); g.setLineWidth(1.35); for e in ears { g.addPath(e); g.strokePath() } }

        pen(!dark)
        if awake { for x in [5.0, 13] { g.addPath(CGPath(roundedRect: CGRect(x: x, y: 9, width: 3, height: 4.2), cornerWidth: 1.5, cornerHeight: 1.5, transform: nil)) }; g.fillPath() }
        else { line("M4.7 10.2Q6.5 12.9 8.3 10.2M12.7 10.2Q14.5 12.9 16.3 10.2", 1.15) }
        g.addPath(CGPath(roundedRect: CGRect(x: 9.4, y: 11.7, width: 2.2, height: 1.3), cornerWidth: 0.65, cornerHeight: 0.65, transform: nil)); g.fillPath()
        line("M8.2 13.4C8.5 14.7 10.2 14.7 10.5 13.5C10.8 14.7 12.5 14.7 12.8 13.4", 0.9)
        guard awake else { return }
        pen(dark); for x in [6.1, 14.1] { g.fillEllipse(in: CGRect(x: x - 0.72, y: 9.48, width: 1.44, height: 1.44)) }
        pen(false); g.fillEllipse(in: dot.insetBy(dx: -1.3, dy: -1.3))
    }
}
