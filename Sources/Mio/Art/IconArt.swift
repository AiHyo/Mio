#if DEBUG || REHEARSAL
import MioCore
import SwiftUI

/// 应用图标：小灰耳的脸。只在开发版里，scripts/icon.sh 用它生成 AppIcon.icns。
enum IconArt {
    /// 只放两倍图。带着 16 或 32 像素的，系统在 32 像素以下就给图标垫一块灰底；带着 128 的，普通屏上的小图标就拿它去缩，缩得很碎。
    /// 都不带，32 像素以下用的是 64 的这张
    static func save(to folder: String) {
        for (name, side) in [("32x32@2x", 64), ("128x128@2x", 256), ("256x256@2x", 512), ("512x512@2x", 1024)] {
            guard let g = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
            Brush(g: g, unit: CGFloat(side) / 1024).draw()
            guard let image = g.makeImage(), let out = CGImageDestinationCreateWithURL(URL(filePath: "\(folder)/icon_\(name).png") as CFURL, "public.png" as CFString, 1, nil) else { return }
            CGImageDestinationAddImage(out, image, nil); CGImageDestinationFinalize(out)
        }
    }
}

/// 在 1024 见方的画布上画，左上角为原点，unit 是一格合几个像素
private struct Brush {
    let g: CGContext, unit: CGFloat
    private let fur = Fur(.patch), top = Fur.hex(0x8D9DB3), bottom = Fur.hex(0x66778F)

    private func fill(_ p: CGPath, _ c: CGColor) { g.addPath(p); g.setFillColor(c); g.fillPath() }
    private func line(_ p: CGPath, _ width: CGFloat) { g.addPath(p); g.setStrokeColor(fur.line); g.setLineWidth(width); g.strokePath() }
    private func within(_ act: () -> Void) { g.saveGState(); act(); g.restoreGState() }
    private func dot(_ x: CGFloat, _ y: CGFloat, _ rx: CGFloat, _ ry: CGFloat) -> CGPath { CGPath(ellipseIn: CGRect(x: x - rx, y: y - ry, width: rx * 2, height: ry * 2), transform: nil) }

    func draw() {
        g.scaleBy(x: unit, y: -unit); g.translateBy(x: 0, y: -1024); g.setLineCap(.round); g.setLineJoin(.round)
        tile(); unit < 0.1 ? small() : large()
    }

    private func large() {
        head(512, 548, 7, 23)
        g.translateBy(x: 512, y: 548); g.scaleBy(x: 7, y: 7)
        for x in [-1.0, 1] { fill(dot(x * 28.7, 11.9, 5.3, 3.5), fur.blush); fill(dot(x * 18.2, 4.1, 5.2, 5.8), fur.line); fill(dot(x * 18.2 - 1, 1.8, 1.9, 1.9), .white) }
        g.translateBy(x: 0, y: -0.9); g.scaleBy(x: 1.1, y: 1.1); fill(CatShape.nose, fur.line); line(CatShape.Mouth.calm.path, 1.6)
    }

    /// 64 像素的这张还要缩到 32 和 16：线条和五官粗一点，摆在双数像素上，缩一半正好落在格子里
    private func small() {
        g.scaleBy(x: 16, y: 16); head(32, 35.5, 0.4646, 2)
        for x in [23.0, 41] { fill(dot(x + (x < 32 ? -4.6 : 4.6), 42.4, 2.6, 1.7), fur.blush); fill(dot(x, 38, 3, 4), fur.line); fill(dot(x, 37, 1.1, 1.1), .white) }
        fill(dot(32, 41, 2, 1.2), fur.line); line(SVG.path("M27 43C27.6 45.6 30.6 45.6 32 43.2C33.4 45.6 36.4 45.6 37 43"), 1.7)
    }

    /// 头和耳朵，头的正中在 (x, y)
    private func head(_ x: CGFloat, _ y: CGFloat, _ k: CGFloat, _ width: CGFloat) {
        within {
            g.translateBy(x: x, y: y); g.scaleBy(x: k, y: k)
            fill(CatShape.skull, fur.fur); if let marks = fur.marks { fill(marks, fur.mark) }; line(CatShape.skull, width / k)
            for (flip, color) in [(1.0, fur.fur), (-1, fur.mark)] { within { g.scaleBy(x: flip, y: 1); fill(CatShape.ear, color); line(CatShape.ear, width / k) } }
        }
    }

    /// 圆角方块：四边留 100，圆角 185，和系统自己的图标一样大
    private func tile() {
        let shape = Path(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), cornerRadius: 185, style: .continuous).cgPath
        func shade(_ a: CGColor, _ b: CGColor) { g.drawLinearGradient(CGGradient(colorsSpace: nil, colors: [a, b] as CFArray, locations: nil)!, start: CGPoint(x: 0, y: 100), end: CGPoint(x: 0, y: 924), options: []) }
        within { g.setShadow(offset: CGSize(width: 0, height: -12 * unit), blur: 28 * unit, color: CGColor(gray: 0, alpha: 0.35)); fill(shape, bottom) }
        within { g.addPath(shape); g.clip(); shade(top, bottom) }
        within { g.addPath(shape); g.clip(); g.addPath(shape); g.setLineWidth(10); g.replacePathWithStrokedPath(); g.clip(); shade(CGColor(gray: 1, alpha: 0.7), CGColor(gray: 1, alpha: 0.1)) }
    }
}
#endif
