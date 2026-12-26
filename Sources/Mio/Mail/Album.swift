import AppKit
import MioAsk
import MioMail

/// 一封信里的图。信里自己带着的，点开信就取；网上的，答应了才取。取到一张摆一张；只在内存里，不写进硬盘
@Observable final class Album {
    /// 网上的图取到哪一步：一张不取、取谁来都一样的、全取。追踪用的早就拿掉了，哪一步都没有
    enum Reach: Comparable, CaseIterable { case none, common, all }

    /// 一张图。先知道多大，再有样子
    @Observable final class Shot {
        fileprivate(set) var size: CGSize?
        fileprivate(set) var image: CGImage?
        fileprivate(set) var missing = false
        /// 透明的图，看得见的部分有多亮，0 到 255；不透明的是 -1
        @ObservationIgnored fileprivate(set) var tone = -1
    }

    @ObservationIgnored let shots: [Shot]
    /// 已经有要紧的图露出来了
    private(set) var started = false
    /// 这次看信答应到哪一步，再往后的一张都不取
    @ObservationIgnored var reach = Reach.none
    @ObservationIgnored private let telling: Set<Int>
    /// 每张要到哪一步才取
    @ObservationIgnored private let needs: [Reach]
    /// 一封信的图最多占这么多内存，再来的不要
    fileprivate static let most = 100_000_000

    /// personal 是从私人邮箱寄来的。这种信只寄给你一个人，网上的图不管叫什么，来取的都只会是你
    init(_ body: MailBody, personal: Bool) {
        shots = body.pictures.map { _ in Shot() }; telling = Set(body.telling.map(\.id))
        needs = body.pictures.map { if case .web = $0.source { personal || $0.common == nil ? .all : .common } else { .none } }
    }

    /// 没答应取，也没有现成的
    func shut(_ p: MailBody.Picture, _ reach: Reach) -> Bool { needs[p.id] > reach && shots[p.id].image == nil }
    /// 不画图，只写说明：没答应取，或者没取到
    func gone(_ p: MailBody.Picture, _ reach: Reach) -> Bool { shots[p.id].missing || shut(p, reach) }
    /// 可能认得出你的，还有几张没取
    var risky: Int { needs.indices.count { needs[$0] == .all && shots[$0].image == nil } }
    /// 接下来该问放到哪一步，空着是不用问。一张都没答应的时候，只差几个小图标的也不问
    func next(_ reach: Reach) -> Reach? {
        if reach == .common { return risky > 0 ? .all : nil }
        let want = telling.filter { needs[$0] > reach && shots[$0].image == nil }
        return want.isEmpty ? nil : want.contains { needs[$0] == .common } ? .common : .all
    }
    /// 答应取的里面，有要紧的
    func due(_ reach: Reach) -> Bool { telling.contains { needs[$0] <= reach } }

    subscript(_ p: MailBody.Picture) -> Shot { shots[p.id] }
    var weight: Int { shots.reduce(0) { $0 + ($1.image.map { $0.bytesPerRow * $0.height } ?? 0) } }

    /// 图放掉，只记得多大。下次点开，位置先留好
    func rest() { for s in shots { s.image = nil; s.missing = false }; started = false; reach = .none }

    private static func order(_ p: MailBody.Picture, _ r: (room: Double, inner: Double), _ scale: Double, from: String = "") -> PictureOrder {
        PictureOrder(id: p.id, from: from, width: p.width, height: p.height, most: p.most, tallest: p.tallest, free: p.free, room: r.room, inner: r.inner, scale: scale)
    }

    /// 画多大。还没取来的先按信里写的留位置，没写的猜一个
    func size(_ p: MailBody.Picture, _ r: (room: Double, inner: Double), _ scale: Double) -> CGSize {
        if let s = shots[p.id].size { return s }
        let w = p.width ?? p.height.map { $0 * 3 } ?? 600, f = Self.order(p, r, scale).fit(w, p.height ?? (p.small ? w : w / 3))
        return CGSize(width: f.width, height: f.height)
    }

    /// 取这一步的图，已经有的不再取。一步用一个小进程，后答应的不打断先取的；离开这封信就取消，小进程马上关掉。
    /// 信里自己带着的，由 attached 去邮箱里取。回要紧的有几张没取到，取消了的不算
    func load(_ body: MailBody, _ step: Reach, card: CGFloat, inner: CGFloat, scale: CGFloat, attached: @escaping (PicturePart) async -> [UInt8]?) async -> Int? {
        guard step <= reach else { return nil }
        var web: [PictureOrder] = [], own: [(PictureOrder, PicturePart)] = []
        for b in body.blocks where !b.pictures.isEmpty {
            for (p, r) in zip(b.pictures, b.rooms(card, inner)) where shots[p.id].image == nil && needs[p.id] == step {
                switch p.source {
                case .web(let url): web.append(Self.order(p, r, scale, from: (p.common ?? url).absoluteString))
                case .part(let part): own.append((Self.order(p, r, scale), part))
                case .cid: break
                }
            }
        }
        guard !web.isEmpty || !own.isEmpty else { return 0 }
        for o in web.map(\.id) + own.map(\.0.id) { shots[o].missing = false }
        let courier = await Courier.hire()
        guard !Task.isCancelled else { courier?.stop(); return nil }
        guard let courier else { return finish(step) }
        let sending = Task { [web, own] in await send(web, own, to: courier, attached) }
        await withTaskCancellationHandler { for await (r, image) in courier.replies { if !Task.isCancelled { place(r, image) } } } onCancel: { sending.cancel(); courier.stop() }
        sending.cancel(); courier.stop()
        return Task.isCancelled ? nil : finish(step)
    }

    /// 网上的一起说，信里带着的取到一张说一张，一次最多取这么多字节，剩下的点“再试一次”接着取。都说完了，小进程做完就自己走
    private func send(_ web: [PictureOrder], _ own: [(PictureOrder, PicturePart)], to courier: Courier, _ attached: (PicturePart) async -> [UInt8]?) async {
        for o in web { await courier.ask(o) }
        var room = 32_000_000
        for (order, part) in own {
            guard !Task.isCancelled else { break }
            guard part.size <= min(room, PicturePart.most) else { continue }
            let data = await attached(part)
            // 事先说的大小不一定准
            room -= max(part.size, data?.count ?? 0)
            if let data { await courier.ask(order, data) }
        }
        courier.done()
    }

    private func place(_ r: PictureReply, _ image: CGImage?) {
        guard shots.indices.contains(r.id) else { return }
        let s = shots[r.id], size = CGSize(width: r.width, height: r.height)
        if r.width == 0 { Motion.run { s.missing = true }; return }
        // 一开始就知道多大的，摆上就行，不用动别的
        if s.size != size { if s.size == nil { Motion.run { s.size = size } } else { s.size = size } }
        guard let image, weight + image.bytesPerRow * image.height <= Self.most else { return }
        s.tone = r.tone; s.image = image
        if !started, telling.contains(r.id) { started = true }
    }

    private func finish(_ step: Reach) -> Int {
        Motion.run { for (i, s) in shots.enumerated() where s.image == nil && !s.missing && needs[i] == step { s.missing = true } }
        return telling.count { let s = shots[$0]; return needs[$0] == step && s.image == nil && s.size.map { min($0.width, $0.height) > 2 } != false }
    }
}

/// 和取图小进程说话。它自己把自己关在沙盒里，见 Sources/MioPic/main.swift
private nonisolated final class Courier: Sendable {
    /// 要哪张、多大
    private let into: FileHandle, line = DispatchQueue(label: "取图")
    nonisolated(unsafe) private let process = Process()
    let replies: AsyncStream<(PictureReply, CGImage?)>

    /// 开一个小进程要几毫秒，放到后面去做，别卡着翻页
    @concurrent static func hire() async -> Courier? { Courier() }

    private init?() {
        guard let tool = Bundle.main.url(forAuxiliaryExecutable: "MioPic") else { return nil }
        let input = Pipe(), output = Pipe(), read = output.fileHandleForReading
        process.executableURL = tool; process.standardInput = input; process.standardOutput = output; process.standardError = FileHandle.nullDevice; process.qualityOfService = .userInitiated
        into = input.fileHandleForWriting
        // 小进程万一先退出了，写不进去也不能连累这边
        _ = fcntl(into.fileDescriptor, F_SETNOSIGPIPE, 1)
        replies = AsyncStream { c in
            DispatchQueue.global(qos: .userInitiated).async {
                func take(_ n: Int) -> Data? { var all = Data(capacity: n); while all.count < n { guard let more = try? read.read(upToCount: n - all.count), !more.isEmpty else { return nil }; all += more }; return all }
                // 它要是被坏图片搞乱了，说个没完，也只收这么多
                var room = Album.most * 2
                while let head = take(PictureReply.size), let r = PictureReply(Array(head)) {
                    var image: CGImage?
                    room -= r.across * r.down * 4 + 1000
                    guard room > 0 else { break }
                    if r.across > 0 {
                        guard let pixels = take(r.across * r.down * 4), let provider = CGDataProvider(data: pixels as CFData) else { break }
                        image = CGImage(width: r.across, height: r.down, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: r.across * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue), provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
                    }
                    c.yield((r, image))
                }
                c.finish()
            }
        }
        do { try process.run() } catch { return nil }
    }

    /// data 是信里带着的那种图的内容。大照片写起来要一会儿，放到后面去做；写完才回来，免得那边读得慢，这边越攒越多
    func ask(_ order: PictureOrder, _ data: [UInt8]? = nil) async {
        await withCheckedContinuation { c in
            line.async { [into] in
                var o = order
                if let data { o.from = "data:" + String(decoding: data, as: UTF8.self) }
                if let d = try? JSONEncoder().encode(o) { try? into.write(contentsOf: d + [10]) }
                c.resume()
            }
        }
    }
    func done() { line.async { [into] in try? into.close() } }
    func stop() { process.halt() }
}

extension Process {
    /// 直接关掉。卡住的时候，好好说它也听不见
    nonisolated func halt() { if isRunning { kill(processIdentifier, SIGKILL) } }
}
