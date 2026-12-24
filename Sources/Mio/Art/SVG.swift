import CoreGraphics

/// 把 SVG 的 d 属性变成 CGPath。支持图标和猫用到的全部命令，包括圆弧。
nonisolated enum SVG {
    private struct Reader {
        let bytes: [UInt8]
        var i = 0

        private mutating func skip() { while i < bytes.count, bytes[i] == 0x20 || bytes[i] == 0x2C || bytes[i] == 0x0A { i += 1 } }

        mutating func command() -> UInt8? {
            skip()
            guard i < bytes.count, (bytes[i] | 0x20) >= 0x61, (bytes[i] | 0x20) <= 0x7A else { return nil }
            i += 1
            return bytes[i - 1]
        }

        mutating func number() -> CGFloat? {
            skip()
            let start = i
            func digit() -> Bool { i < bytes.count && bytes[i] >= 0x30 && bytes[i] <= 0x39 }
            if i < bytes.count, bytes[i] == 0x2D || bytes[i] == 0x2B { i += 1 }
            while digit() { i += 1 }
            if i < bytes.count, bytes[i] == 0x2E { i += 1; while digit() { i += 1 } }
            if i < bytes.count, bytes[i] | 0x20 == 0x65 { i += 1; if i < bytes.count, bytes[i] == 0x2D { i += 1 }; while digit() { i += 1 } }
            guard i > start, let v = Double(String(decoding: bytes[start..<i], as: UTF8.self)) else { i = start; return nil }
            return v
        }

        /// 同一个命令后面还跟着数字，就继续按这个命令读
        var hasNumber: Bool { var peek = self; return peek.number() != nil }

        /// 圆弧的两个开关可以连着写，例如 a1 1 0 01.5.5
        mutating func flag() -> Bool? {
            skip()
            guard i < bytes.count, bytes[i] == 0x30 || bytes[i] == 0x31 else { return nil }
            i += 1
            return bytes[i - 1] == 0x31
        }

        mutating func point() -> CGPoint? {
            guard let x = number(), let y = number() else { return nil }
            return CGPoint(x: x, y: y)
        }
    }

    static func path(_ d: String) -> CGPath {
        let path = CGMutablePath()
        var r = Reader(bytes: Array(d.utf8)), here = CGPoint.zero, start = CGPoint.zero, lastC: CGPoint?, lastQ: CGPoint?
        while let c = r.command() {
            let relative = c >= 0x61, kind = Character(UnicodeScalar(c & 0xDF))
            func real(_ p: CGPoint) -> CGPoint { relative ? CGPoint(x: here.x + p.x, y: here.y + p.y) : p }
            func mirror(_ p: CGPoint?) -> CGPoint { p.map { CGPoint(x: 2 * here.x - $0.x, y: 2 * here.y - $0.y) } ?? here }
            if kind == "Z" { path.closeSubpath(); here = start; lastC = nil; lastQ = nil; continue }
            var first = true
            repeat {
                var c2: CGPoint?, q1: CGPoint?
                switch kind {
                case "M":
                    guard let p = r.point() else { return path }
                    here = real(p)
                    if first { path.move(to: here); start = here } else { path.addLine(to: here) }
                case "L":
                    guard let p = r.point() else { return path }
                    here = real(p); path.addLine(to: here)
                case "H":
                    guard let x = r.number() else { return path }
                    here.x = relative ? here.x + x : x; path.addLine(to: here)
                case "V":
                    guard let y = r.number() else { return path }
                    here.y = relative ? here.y + y : y; path.addLine(to: here)
                case "C":
                    guard let a = r.point(), let b = r.point(), let p = r.point() else { return path }
                    let end = real(p); c2 = real(b); path.addCurve(to: end, control1: real(a), control2: c2!); here = end
                case "S":
                    guard let b = r.point(), let p = r.point() else { return path }
                    let end = real(p), a = mirror(lastC); c2 = real(b); path.addCurve(to: end, control1: a, control2: c2!); here = end
                case "Q":
                    guard let a = r.point(), let p = r.point() else { return path }
                    let end = real(p); q1 = real(a); path.addQuadCurve(to: end, control: q1!); here = end
                case "T":
                    guard let p = r.point() else { return path }
                    let end = real(p); q1 = mirror(lastQ); path.addQuadCurve(to: end, control: q1!); here = end
                case "A":
                    guard let rx = r.number(), let ry = r.number(), let turn = r.number(), let large = r.flag(), let sweep = r.flag(), let p = r.point() else { return path }
                    let end = real(p); arc(path, from: here, to: end, rx: abs(rx), ry: abs(ry), turn: turn * .pi / 180, large: large, sweep: sweep); here = end
                default: return path
                }
                lastC = c2; lastQ = q1; first = false
            } while r.hasNumber
        }
        return path
    }

    private static func arc(_ path: CGMutablePath, from a: CGPoint, to b: CGPoint, rx: CGFloat, ry: CGFloat, turn: CGFloat, large: Bool, sweep: Bool) {
        guard rx > 0, ry > 0, a != b else { path.addLine(to: b); return }
        let c = cos(turn), s = sin(turn), dx = (a.x - b.x) / 2, dy = (a.y - b.y) / 2
        let x = c * dx + s * dy, y = c * dy - s * dx, grow = max(1, ((x * x) / (rx * rx) + (y * y) / (ry * ry)).squareRoot()), rx = rx * grow, ry = ry * grow
        let top = max(0, rx * rx * ry * ry - rx * rx * y * y - ry * ry * x * x), bottom = rx * rx * y * y + ry * ry * x * x
        let k = (large == sweep ? -1 : 1) * (bottom == 0 ? 0 : (top / bottom).squareRoot()), cx = k * rx * y / ry, cy = -k * ry * x / rx
        let from = atan2((y - cy) / ry, (x - cx) / rx), to = atan2((-y - cy) / ry, (-x - cx) / rx)
        let place = CGAffineTransform(translationX: c * cx - s * cy + (a.x + b.x) / 2, y: s * cx + c * cy + (a.y + b.y) / 2).rotated(by: turn).scaledBy(x: rx, y: ry)
        path.addArc(center: .zero, radius: 1, startAngle: from, endAngle: to, clockwise: !sweep, transform: place)
    }
}
