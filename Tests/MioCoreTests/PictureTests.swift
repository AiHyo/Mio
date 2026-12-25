import Foundation
import Testing
@testable import MioAsk

@Suite struct 取图 {
    /// 图本来多大、信里怎么写、该画多大。卡片 356 宽，字 328 宽
    @Test(arguments: [
        (1200, 600, nil, nil, 1, 356, 178), (600, 200, 600, nil, 1, 356, 119), (340, 100, nil, nil, 1, 328, 96), (120, 40, nil, nil, 1, 120, 40),  // 大的占满，差一点的和字对齐，小的不放大
        (240, 80, 120, nil, 2, 120, 40), (100, 50, nil, 20, 1, 40, 20), (10, 10, 600, 4, 1, 356, 2), (1200, 777, 600, nil, 2, 356, 230.5),  // 写了多大按写的；凑成整数个像素
    ] as [(Double, Double, Double?, Double?, Double, Double, Double)]) func 画多大(w: Double, h: Double, width: Double?, height: Double?, scale: Double, across: Double, down: Double) {
        let f = PictureOrder(id: 0, from: "", width: width, height: height, room: 356, inner: 328, scale: scale).fit(w, h)
        #expect(f == (across, down), "\(f)")
    }

    @Test func 上限和自动高度() {
        #expect(PictureOrder(id: 0, from: "", width: 300, height: 999, free: true, room: 356, inner: 328, scale: 1).fit(600, 200) == (300, 100))
        #expect(PictureOrder(id: 0, from: "", most: 200, tallest: 50, room: 356, inner: 328, scale: 1).fit(600, 300) == (100, 50))
        // 故意写得离谱高的，不照着留位置
        #expect(PictureOrder(id: 0, from: "", width: 356, height: 5e9, room: 356, inner: 328, scale: 2).fit(3, 3e7) == (356, PictureReply.tallest))
        // 切成几条的，凑整以后还是一样宽、接得上
        let slices = [(600.0, 333.0), (600, 71), (600, 412)].map { PictureOrder(id: 0, from: "", width: 600, room: 356, inner: 328, scale: 2).fit($0.0, $0.1) }
        #expect(slices.allSatisfy { $0.width == 356 && ($0.height * 2).rounded() == $0.height * 2 })
    }

    @Test(arguments: [
        ("https://e.com/a.png", "https://e.com/a.png"), (" http://e.com/a.png ", "https://e.com/a.png"), ("//cdn.e.com/a", "https://cdn.e.com/a"), ("HTTP://E.com/a b", "https://E.com/a%20b"), ("https://e.com:443/a", "https://e.com:443/a"), ("https://xn--fsqu00a.xn--0zwm56d/a", "https://xn--fsqu00a.xn--0zwm56d/a"),
        ("https://192.168.1.1/a", nil), ("https://0x7f000001/a", nil), ("https://[::1]/a", nil), ("https://localhost/a", nil), ("https://nas.local/a", nil), ("https://router.lan/a", nil), ("https://10.0.0.1.home/a", nil), ("https://e.com:8443/a", nil), ("https://me:pw@e.com/a", nil), ("ftp://e.com/a", nil), ("file:///etc/passwd", nil), ("data:image/png;base64,AA", nil), ("a.png", nil), ("", nil),
    ] as [(String, String?)]) func 哪些网址去得(s: String, want: String?) { #expect(PictureOrder.site(s)?.absoluteString == want) }

    @Test func 交回来的每一张() throws {
        for r in [PictureReply(id: 7, width: 356, height: 178.5, across: 712, down: 357, tone: 200), PictureReply(id: 0), PictureReply(id: 79, width: 20, height: 20)] { #expect(PictureReply(r.bytes) == r) }
        // 尺寸离谱的不认，免得照它说的去要内存
        for r in [PictureReply(id: 1, width: 9, height: 9, across: 20_000, down: 1), PictureReply(id: 1, width: 9, height: 9, across: 16_000, down: 16_000), PictureReply(id: 1, width: 9, height: 9, across: -1, down: -1), PictureReply(id: 1, width: 9, height: 9, across: 4, down: 0), PictureReply(id: 1, width: -9, height: 9), PictureReply(id: 1, width: 9, height: 20_001), PictureReply(id: 1, width: 1001, height: 9)] { #expect(PictureReply(r.bytes) == nil) }
        #expect(PictureReply([1, 2, 3]) == nil)
        let o = PictureOrder(id: 3, from: "https://e.com/a", width: 10, most: 5, free: true, room: 356, inner: 328, scale: 2); #expect(try JSONDecoder().decode(PictureOrder.self, from: JSONEncoder().encode(o)) == o)
    }
}
