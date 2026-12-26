import Foundation
import ImageIO
import MioAsk

// 替 Mio 取信里的图：从标准输入一行读一张要哪张，取来缩到正好的大小，把像素写到标准输出。看完那封信就退出，常驻的 Mio 不会因此变重。
// 图是别人寄来的，拆它最容易出事。所以先把自己关起来，就算被坏图片搞乱了，也读不到用户的文件、剪贴板和钥匙串，写不了硬盘，开不了也指使不了别的程序。
let rules = """
(version 1)
(allow default)
(deny file-read-data file-write* process-exec* process-fork lsopen appleevent-send signal)
(allow file-read-data (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share") (subpath "/Library/Apple") (subpath "/dev"))
(deny mach-lookup (global-name "com.apple.pasteboard.1") (global-name "com.apple.SecurityServer") (global-name "com.apple.securityd.xpc"))
"""
@_silgen_name("sandbox_init") private func sandbox_init(_ profile: UnsafePointer<CChar>, _ flags: UInt64, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> Int32
var why: UnsafeMutablePointer<CChar>?
guard sandbox_init(rules, 0, &why) == 0, CGImageSourceSetAllowableTypes(["public.png", "public.jpeg", "com.compuserve.gif", "org.webmproject.webp", "public.heic"] as CFArray) == 0 else { exit(3) }
// 平时由 Mio 来关。万一它没了、这边又卡住了，到点也得走
alarm(120)

let desk = Desk()
while let line = readLine(strippingNewline: true) { if let order = try? JSONDecoder().decode(PictureOrder.self, from: Data(line.utf8)) { desk.take(order) } }
desk.close()

final class Desk: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    private struct Job { let order: PictureOrder; var data = Data(), told = false }
    /// 一张最多这么多字节，一封信加起来最多这么多；解开后最多这么多像素；交出去的加起来占这么多内存以后，改成低清的，再翻一倍就不要了
    private static let heaviest = 12_000_000, most = 60_000_000, largest = 50_000_000.0, plenty = 40_000_000
    /// 像素比这还多的，解开很占内存，一次只解一张
    private static let huge = 12_000_000.0, alone = NSLock()

    /// 正在取的，只在 line 上动
    private var jobs: [Int: Job] = [:]
    private let line = OperationQueue(), hands = DispatchQueue(label: "拆图", attributes: .concurrent), slots = DispatchSemaphore(value: 3), all = DispatchGroup(), mouth = NSLock()
    private var eaten = 0, spent = 0, session: URLSession!

    override init() {
        super.init()
        line.maxConcurrentOperationCount = 1
        // 不带也不收 Cookie，不存硬盘，不说自己是谁
        let c = URLSessionConfiguration.ephemeral
        c.httpShouldSetCookies = false; c.httpCookieAcceptPolicy = .never; c.urlCache = nil; c.urlCredentialStorage = nil; c.timeoutIntervalForRequest = 20; c.timeoutIntervalForResource = 60
        c.httpAdditionalHeaders = ["User-Agent": "Mozilla/5.0", "Accept": "image/webp,image/png,image/jpeg,image/gif,*/*;q=0.5", "Accept-Language": "*"]
        session = URLSession(configuration: c, delegate: self, delegateQueue: line)
    }

    func take(_ o: PictureOrder) {
        all.enter()
        if o.from.hasPrefix("data:") { develop(Data(base64Encoded: String(o.from.dropFirst(5)), options: .ignoreUnknownCharacters) ?? Data(), o); return }
        guard let url = PictureOrder.site(o.from) else { say(PictureReply(id: o.id)); all.leave(); return }
        let t = session.dataTask(with: Self.stage(url)); t.priority = max(0.1, 0.9 - Float(o.id) * 0.02)  // 上面的先取
        line.addOperation { self.jobs[t.taskIdentifier] = Job(order: o); t.resume() }
    }

    /// 等手上的都做完再走
    func close() -> Never { all.wait(); exit(0) }

    // MARK: 取

    /// 转去哪儿不用再查有没有编号：先要的那个地址谁来都一样，对方不知道来的是谁，也就写不进去
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(request.url.flatMap { PictureOrder.site($0.absoluteString) }.map { URLRequest(url: Self.stage($0)) })
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse, completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        completionHandler((response as? HTTPURLResponse)?.statusCode == 200 && response.expectedContentLength <= Self.heaviest ? .allow : .cancel)
    }

    func urlSession(_ session: URLSession, dataTask t: URLSessionDataTask, didReceive data: Data) {
        guard jobs[t.taskIdentifier] != nil else { return }
        jobs[t.taskIdentifier]!.data += data; eaten += data.count
        let job = jobs[t.taskIdentifier]!
        if job.data.count > Self.heaviest || eaten > Self.most { t.cancel(); return }
        // 图还在路上，开头那点已经写着多大了，先说一声
        if !job.told, job.data.count < 300_000 {
            let s = CGImageSourceCreateIncremental(nil); CGImageSourceUpdateData(s, job.data as CFData, false)
            if let (w, h) = Self.size(s) { jobs[t.taskIdentifier]!.told = true; let f = job.order.fit(w, h); say(PictureReply(id: job.order.id, width: f.width, height: f.height)) }
        }
    }

    func urlSession(_ session: URLSession, task t: URLSessionTask, didCompleteWithError error: Error?) {
        guard let job = jobs.removeValue(forKey: t.taskIdentifier) else { return }
        if error == nil { develop(job.data, job.order) } else { say(PictureReply(id: job.order.id)); all.leave() }
    }

    // MARK: 拆

    /// 转正以后多宽多高。手机拍的常常是横着存的
    private static func size(_ s: CGImageSource) -> (Double, Double)? {
        guard let p = CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? [CFString: Any], let w = p[kCGImagePropertyPixelWidth] as? Double, let h = p[kCGImagePropertyPixelHeight] as? Double, w > 0, h > 0, w * h <= largest else { return nil }
        return (p[kCGImagePropertyOrientation] as? Int ?? 1) > 4 ? (h, w) : (w, h)
    }

    private func develop(_ data: Data, _ o: PictureOrder) {
        hands.async { [self] in
            slots.wait(); defer { slots.signal(); all.leave() }
            let (reply, pixels) = Self.draw(data, o, spent: mouth.withLock { spent }) ?? (PictureReply(id: o.id), [])
            say(reply, pixels)
        }
    }

    private static func draw(_ data: Data, _ o: PictureOrder, spent: Int) -> (PictureReply, [UInt8])? {
        guard spent < plenty * 2, let source = CGImageSourceCreateWithData(data as CFData, nil), let (w, h) = size(source) else { return nil }
        // 小得看不见的，多半是来记“打开了”的
        let f = o.fit(w, h); guard f.width > 2, f.height > 2 else { return nil }
        if w * h > huge { alone.lock() }; defer { if w * h > huge { alone.unlock() } }
        // 比原图还大就不用了，交给屏幕去放大
        let scale = min(spent < plenty ? o.scale : 1, max(1, w / f.width, h / f.height), 8000 / max(f.width, f.height)), across = max(1, Int((f.width * scale).rounded())), down = max(1, Int((f.height * scale).rounded()))
        // 压扁、拉长的图，按大的那边缩会解出一张大得多的，缩到够用就行
        let enough = min(Double(max(across, down)), max(w, h) * min(1, (huge / (w * h)).squareRoot()))
        guard let small = CGImageSourceCreateThumbnailAtIndex(source, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: Int(enough.rounded(.up))] as CFDictionary) else { return nil }
        var pixels = [UInt8](repeating: 0, count: across * down * 4)
        let ok = pixels.withUnsafeMutableBytes { p in
            guard let g = CGContext(data: p.baseAddress, width: across, height: down, bitsPerComponent: 8, bytesPerRow: across * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return false }
            g.interpolationQuality = .high; g.draw(small, in: CGRect(x: 0, y: 0, width: across, height: down)); return true
        }
        return ok ? (PictureReply(id: o.id, width: f.width, height: f.height, across: across, down: down, tone: tone(pixels)), pixels) : nil
    }

    /// 透明的图，看得见的部分平均有多亮。几乎不透明的是 -1
    private static func tone(_ p: [UInt8]) -> Int {
        var clear = 0, light = 0, solid = 0
        for i in stride(from: 0, to: p.count, by: 4) { let a = Int(p[i + 3]); if a < 250 { clear += 1 }; solid += a; light += (Int(p[i]) * 7 + Int(p[i + 1]) * 72 + Int(p[i + 2]) * 21) / 100 }  // 蓝、绿、红，已经乘过透明度
        return clear * 200 < p.count / 4 || solid == 0 ? -1 : light * 255 / solid
    }

    // MARK: 交

    private func say(_ r: PictureReply, _ pixels: [UInt8] = []) {
        mouth.withLock {
            spent += pixels.count
            for part in [r.bytes, pixels] { part.withUnsafeBytes { p in var from = 0; while from < p.count { let n = write(1, p.baseAddress! + from, p.count - from); if n <= 0 { exit(0) }; from += n } } }
        }
    }

    /// 演练时去本机的假网站取，网址里写着本来要去哪
    private static func stage(_ url: URL) -> URL {
        #if DEBUG || REHEARSAL
        if let port = ProcessInfo.processInfo.environment["MIO_PICS"] { return URL(string: "http://127.0.0.1:\(port)/\(url.absoluteString.dropFirst(8))")! }
        #endif
        return url
    }
}
