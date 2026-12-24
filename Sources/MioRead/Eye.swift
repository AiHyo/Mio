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
        return try await request.perform(on: image).compactMap { o in
            let b = o.boundingBox.cgRect
            return o.topCandidates(1).first.map { Line(scrap: Scrap(text: $0.string, x: area.minX + b.minX * area.width, y: area.minY + (1 - b.maxY) * area.height, w: b.width * area.width, h: b.height * area.height), spin: o.topLeft.x > o.topRight.x) }
        }
    }

    /// 认两遍：一遍中文日文，一遍拉丁字母，数字互相核对。对不上的、认倒了的，放大了再看一眼
    nonisolated private static func read(_ image: CGImage, today: Day) async throws -> Scan {
        let all = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        async let first = lines(image, han, in: all), second = lines(image, latin, in: all)
        var scan = try await Scan(width: all.width, height: all.height, han: first.filter { !$0.spin }.map(\.scrap), latin: second.filter { !$0.spin }.map(\.scrap))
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
        guard !area.isEmpty, let part = image.cropping(to: area), let space = CGColorSpace(name: CGColorSpace.sRGB),
              let g = CGContext(data: nil, width: part.width * 2, height: part.height * 2, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        g.interpolationQuality = .high; g.draw(part, in: CGRect(x: 0, y: 0, width: g.width, height: g.height))
        return g.makeImage().map { ($0, area) }
    }

    static func answer(_ image: CGImage) async -> Never {
        let args = CommandLine.arguments
        guard args.count > 1, let today = Day(iso: args[1]), let scan = try? await read(image, today: today) else { exit(3) }
        #if DEBUG
        if args.contains("scan") { FileHandle.standardOutput.write(try! JSONEncoder().encode(scan)); exit(0) }
        #endif
        let brands = Brands(contentsOf: Bundle.main.url(forResource: "brands", withExtension: "json") ?? URL(filePath: "/dev/null"))
        guard let data = try? JSONEncoder().encode(Bill.read(scan, today: today, brands: brands)) else { exit(3) }
        FileHandle.standardOutput.write(data)
        exit(0)
    }
}
