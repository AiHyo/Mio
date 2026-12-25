import Foundation

/// 请取图小进程办的一件事：信里的一张图，在哪、画多大
public struct PictureOrder: Codable, Equatable, Sendable {
    public var id: Int
    /// https 网址；信里自己带着的，是“data:”后面跟 base64
    public var from: String
    /// 信里写的宽高和上限，没写就是空。free 是高度不照写的，按图本来的比例
    public var width: Double?, height: Double?, most: Double?, tallest: Double?, free = false
    /// 最宽能放几个点；到不了这么宽、又放不进正文的，缩到 inner，和字对齐
    public var room: Double, inner: Double
    /// 一个点有几个像素
    public var scale: Double

    public init(id: Int, from: String, width: Double? = nil, height: Double? = nil, most: Double? = nil, tallest: Double? = nil, free: Bool = false, room: Double, inner: Double, scale: Double) {
        self.id = id; self.from = from; self.width = width; self.height = height; self.most = most; self.tallest = tallest; self.free = free; self.room = room; self.inner = inner; self.scale = scale
    }

    /// 图本来是 w × h 像素，该画成多大。写明了宽高的照写的，只写了一样的按图的比例，都没写就是图本来的大小
    public func fit(_ w: Double, _ h: Double) -> (width: Double, height: Double) {
        var across = width ?? (free ? nil : height.map { $0 * w / h }) ?? w, down = across * h / w
        if width != nil, !free, let height { down = height }
        if let tallest, tallest > 0, down > tallest { across *= tallest / down; down = tallest }
        if let most, most > 0, across > most { down *= most / across; across = most }
        let k = across >= room ? room / across : across > inner ? inner / across : 1
        // 凑成整数个像素：切成几条的图要接得上，也不会发虚。故意写得离谱高的，到这么高为止
        func whole(_ v: Double) -> Double { max(1, (min(v * k, PictureReply.tallest) * scale).rounded()) / scale }
        return (whole(across), whole(down))
    }

    /// 只认网上的图，一律走 https。写着 IP 地址、本机、局域网名字的不去：那不是给外人看的地方，去了 macOS 还会弹窗问
    public static func site(_ s: String) -> URL? {
        var s = s.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.hasPrefix("//") { s = "https:" + s } else if s.prefix(7).lowercased() == "http://" { s = "https" + s.dropFirst(4) }
        guard s.prefix(8).lowercased() == "https://", let u = URL(string: s) ?? s.addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed).flatMap({ URL(string: $0) }), u.user() == nil, u.port == nil || u.port == 443 else { return nil }
        let parts = (u.host() ?? "").lowercased().split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count > 1, let end = parts.last, end.count > 1, end.allSatisfy(\.isLetter) || end.hasPrefix("xn--"), !["local", "localhost", "internal", "lan", "home", "arpa"].contains(String(end)) else { return nil }
        return u
    }
}

/// 交回来的一张。先报多大，好把位置留出来；取到了再报一次，后面跟着像素
public struct PictureReply: Equatable, Sendable {
    public var id = 0
    /// 画几个点宽、几个点高。都是零，就是没取到
    public var width = 0.0, height = 0.0
    /// 后面跟着几个像素宽、几个像素高，每个像素四字节。零是只报大小
    public var across = 0, down = 0
    /// 透明的图，看得见的部分平均有多亮，0 到 255；不透明的是 -1
    public var tone = -1

    public static let size = 24, tallest = 20_000.0
    public init(id: Int, width: Double = 0, height: Double = 0, across: Int = 0, down: Int = 0, tone: Int = -1) { self.id = id; self.width = width; self.height = height; self.across = across; self.down = down; self.tone = tone }

    public var bytes: [UInt8] { [id, Int(width * 64), Int(height * 64), across, down, tone].flatMap { n in withUnsafeBytes(of: Int32(clamping: n).littleEndian, Array.init) } }

    /// 尺寸离谱的不认：小进程要是被坏图片搞乱了，不能照它说的去要内存
    public init?(_ b: [UInt8]) {
        guard b.count == Self.size else { return nil }
        let n = stride(from: 0, to: Self.size, by: 4).map { i in Int(Int32(truncatingIfNeeded: UInt32(b[i]) | UInt32(b[i + 1]) << 8 | UInt32(b[i + 2]) << 16 | UInt32(b[i + 3]) << 24)) }
        guard (0...64_000).contains(n[1]), (0...Int(Self.tallest) * 64).contains(n[2]), (0...16_384).contains(n[3]), (0...16_384).contains(n[4]), n[3] * n[4] <= 16_000_000, (n[3] == 0) == (n[4] == 0) else { return nil }
        self.init(id: n[0], width: Double(n[1]) / 64, height: Double(n[2]) / 64, across: n[3], down: n[4], tone: n[5])
    }
}
