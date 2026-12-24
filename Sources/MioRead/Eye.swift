import Foundation
import MioCore
import Vision

/// 认一张图里的字，再把看出来的订阅写到标准输出
enum Eye {
    nonisolated private static let han = ["zh-Hans", "en-US"], latin = ["tr-TR", "en-US", "de-DE", "fr-FR"]

    /// 一行字，和它在整张图里的位置。spin 是系统把它当成倒着的了，单独一串数字时会这样
    private struct Line: Sendable { var scrap: Scrap, spin: Bool }
    nonisolated private static func lines(_ image: CGImage, _ languages: [String], in area: CGRect) async throws -> [Line] {
        var request = RecognizeTextRequest()
        request.recognitionLevel = .accurate; request.usesLanguageCorrection = true; request.automaticallyDetectsLanguage = false
        request.recognitionLanguages = languages.map { Locale.Language(identifier: $0) }
        // 不设的话，按图的高度算，图越高越看不见小字
        request.minimumTextHeightFraction = Float(8 / Double(image.height))
        return try await request.perform(on: image).compactMap { o in
            let b = o.boundingBox.cgRect
            return o.topCandidates(1).first.map { Line(scrap: Scrap(text: $0.string, x: area.minX + b.minX * area.width, y: area.minY + (1 - b.maxY) * area.height, w: b.width * area.width, h: b.height * area.height), spin: o.topLeft.x > o.topRight.x) }
        }
    }

    /// 图上的一块。left 这些是那一边正好切在字上
    private struct Piece: Sendable { var area: CGRect, left = false, right = false, top = false, bottom = false }

    /// 系统认字前会先把大图缩小，普通大小的字就看不见了。先裁掉四周的空白，还比一块屏幕大的，再切成几块来认
    nonisolated private static func cut(_ image: CGImage, _ scale: Double) -> [Piece] {
        let w = image.width, h = image.height, all = CGRect(x: 0, y: 0, width: w, height: h), whole = [Piece(area: all)]
        guard Double(w) > 1200 * scale || Double(h) > 1000 * scale, let g = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return whole }
        g.draw(image, in: all); guard let p = g.data?.assumingMemoryBound(to: UInt8.self) else { return whole }
        typealias Part = (range: Range<Int>, low: Bool, high: Bool)
        /// ink 是每一行、每一列上有多少笔画。在最空的那条缝正中间下刀。贯穿的表格线到处都有，所以“空”是和这一段里最空的地方比。
        /// 缝太窄就可能切在字上，那就让两块重叠一点，切坏的那半在另一块里是完整的
        func knives(_ ink: [Int], limit: Double, most: Double, overlap: Double) -> [Part] {
            guard let first = ink.firstIndex(where: { $0 > 0 }), let last = ink.lastIndex(where: { $0 > 0 }) else { return [] }
            var list: [Part] = [], from = max(0, first - Int(24 * scale)), dirty = false
            let end = min(ink.count, last + 1 + Int(24 * scale)), most = end - from > Int(limit * scale) ? Int(most * scale) : end - from
            while end - from > most {
                let range = from + most / 2...from + most, floor = ink[range].min()!
                var best = (size: 0, at: from + most), run = 0
                for i in range { run = ink[i] == floor ? run + 1 : 0; if run >= best.size, run > 0 { best = (run, i - run / 2) } }
                let narrow = Double(best.size) < 24 * scale
                list.append((from..<best.at, dirty, narrow)); dirty = narrow; from = best.at - (narrow ? Int(overlap * scale) : 0)
            }
            return list + [(from..<end, dirty, false)]
        }
        let rows = (0..<h).map { y in let r = p + y * w; var n = 0; for x in 1..<max(2, w) where abs(Int(r[x]) - Int(r[x - 1])) > 24 { n += 1 }; return n }
        let pieces = knives(rows, limit: 1300, most: 1100, overlap: 48).flatMap { band -> [Piece] in
            var columns = [Int](repeating: 0, count: w)
            for y in band.range.dropFirst() { let r = p + y * w; for x in 0..<w where abs(Int(r[x]) - Int(r[x - w])) > 24 { columns[x] += 1 } }
            return knives(columns, limit: 1920, most: 1900, overlap: 240).map { Piece(area: CGRect(x: $0.range.lowerBound, y: band.range.lowerBound, width: $0.range.count, height: band.range.count), left: $0.low, right: $0.high, top: band.low, bottom: band.high) }
        }
        return pieces.isEmpty ? whole : pieces
    }

    /// 一块一块地认。被刀切到的字不要，半个数比没有更糟。最后整张再认一遍，补上漏掉的：横跨刀口的长句子
    nonisolated private static func read(_ pieces: [Piece], of image: CGImage, _ languages: [String], _ scale: Double) async throws -> [Line] {
        let all = CGRect(x: 0, y: 0, width: image.width, height: image.height), near = 12 * scale
        var list: [Line] = []
        func box(_ l: Line) -> CGRect { CGRect(x: l.scrap.x, y: l.scrap.y, width: l.scrap.w, height: l.scrap.h) }
        func known(_ r: CGRect) -> Bool { list.contains { let b = box($0), o = r.intersection(b); return !o.isNull && o.width * o.height > min(r.width * r.height, b.width * b.height) * 0.4 } }
        for p in pieces {
            let a = p.area; guard let part = a == all ? image : copy(image, a, 1) else { continue }
            list += try await lines(part, languages, in: a).filter { l in
                let r = box(l)
                if p.left && r.minX < a.minX + near || p.right && r.maxX > a.maxX - near || p.top && r.minY < a.minY + 2 || p.bottom && r.maxY > a.maxY - 2 { return false }
                return !(p.left || p.top) || !known(r)
            }
        }
        if pieces.count > 1 { list += try await lines(image, languages, in: all).filter { !known(box($0)) } }
        return list
    }

    /// 认两遍：一遍中文日文，一遍拉丁字母，数字互相核对。对不上的、认倒了的，放大了再看一眼
    nonisolated private static func read(_ image: CGImage, _ scale: Double, today: Day) async throws -> Scan {
        let pieces = cut(image, scale)
        async let first = read(pieces, of: image, han, scale), second = read(pieces, of: image, latin, scale)
        var scan = try await Scan(width: Double(image.width), height: Double(image.height), han: first.filter { !$0.spin }.map(\.scrap), latin: second.filter { !$0.spin }.map(\.scrap))
        var spun: [CGRect] = []
        for l in try await first + second where l.spin { let r = CGRect(x: l.scrap.x, y: l.scrap.y, width: l.scrap.w, height: l.scrap.h); if !spun.contains(where: { $0.intersects(r) }) { spun.append(r) } }
        for r in spun.prefix(10) {
            guard let (part, area) = near(image, r) else { continue }
            async let a = lines(part, han, in: area), b = lines(part, latin, in: area)
            scan.han += try await a.filter { !$0.spin }.map(\.scrap); scan.latin += try await b.filter { !$0.spin }.map(\.scrap)
        }
        for r in scan.doubts(today: today) { if let (part, area) = near(image, r) { scan.close += try await lines(part, han, in: area).map(\.scrap) } }
        return scan
    }

    /// 剪下一小块，放大一倍
    nonisolated private static func near(_ image: CGImage, _ box: CGRect) -> (CGImage, CGRect)? {
        let area = box.insetBy(dx: -6, dy: -6).intersection(CGRect(x: 0, y: 0, width: image.width, height: image.height)).integral
        return area.isEmpty ? nil : copy(image, area, 2).map { ($0, area) }
    }

    /// 剪一块画到新的画布上。直接把剪下来的交给系统认，它会读过头，偶尔整个崩掉
    nonisolated private static func copy(_ image: CGImage, _ area: CGRect, _ zoom: Int) -> CGImage? {
        guard let part = image.cropping(to: area), let space = CGColorSpace(name: CGColorSpace.sRGB),
              let g = CGContext(data: nil, width: part.width * zoom, height: part.height * zoom, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        g.interpolationQuality = .high; g.draw(part, in: CGRect(x: 0, y: 0, width: g.width, height: g.height))
        return g.makeImage()
    }

    /// scale 是一个点有几个像素：高分屏上截的图是 2，字也大一倍
    static func answer(_ image: CGImage, scale: Double) async -> Never {
        let args = CommandLine.arguments
        guard args.count > 1, let today = Day(iso: args[1]), let scan = try? await read(image, scale, today: today) else { exit(3) }
        #if DEBUG
        if args.contains("scan") { FileHandle.standardOutput.write(try! JSONEncoder().encode(scan)); exit(0) }
        #endif
        let brands = Brands(contentsOf: Bundle.main.url(forResource: "brands", withExtension: "json") ?? URL(filePath: "/dev/null"))
        guard let data = try? JSONEncoder().encode(Bill.read(scan, today: today, brands: brands)) else { exit(3) }
        FileHandle.standardOutput.write(data)
        exit(0)
    }
}
