// 邮件题目的答案，写法和 core/examples/compare/mail.rs 一样
import Foundation

private func unjson(_ s: String) -> String { try! JSONDecoder().decode(String.self, from: Data(s.utf8)) }
private func unhex(_ s: String) -> [UInt8] { let u = Array(s.utf8), v = { (c: UInt8) in c < 58 ? c - 48 : c - 87 }; return stride(from: 0, to: u.count, by: 2).map { v(u[$0]) << 4 | v(u[$0 + 1]) } }
private func line(_ s: String) -> String { var out = ""; for u in s.unicodeScalars { if u.value < 32 || (0x7F..<0xA1).contains(u.value) || u.value == 0x2028 || u.value == 0x2029 { out += "<" + String(u.value, radix: 16) + ">" } else { out.unicodeScalars.append(u) } }; return out }
private func side(_ v: Double?) -> String { v.map { String(format: "%.3f", $0) } ?? "nil" }
private func link(_ u: URL?) -> String { u.map { "[\($0.absoluteString)]" } ?? "" }
private func text(_ v: (some CustomStringConvertible)?) -> String { v?.description ?? "nil" }

private func show(_ p: MailBody.Picture) -> String {
    let from = switch p.source { case .web(let u): u.absoluteString; case .cid(let id): "cid:" + id; case .part(let p): "part:" + p.number }
    return "{\(p.id) \(from) \(p.alt)\(link(p.link)) \(side(p.width)) \(side(p.height)) \(side(p.most)) \(side(p.tallest)) \(p.free) \(text(p.backdrop)) \(p.small) \(text(p.common?.absoluteString))}"
}
private func show(_ b: MailBody) -> String {
    func block(_ b: MailBody.Block) -> String {
        let kind = switch b.kind { case .text: "text"; case .title: "title"; case .item(let m): "item " + m; case .row: "row"; case .button: "button"; case .code: "code"; case .image: "image" }
        let cells = b.cells.map { $0.map { "\($0.bold ? 1 : 0)\($0.code ? 1 : 0)<\($0.text)>\(link($0.link))" }.joined() }.joined(separator: " / ")
        let rooms = b.rooms(356, 328).map { String(format: "%.3f,%.3f", $0.room, $0.inner) }.joined(separator: ";")
        return "\(kind) \(b.apart) \(b.indent) \(b.quoted) \(b.small) \(String(format: "%.2f", b.air)) \(b.rank) \(cells) \(b.pictures.map(show).joined()) \(rooms) \(b.hosts.joined(separator: ","))"
    }
    let out = line("\(b.cut) \(b.trackers.joined(separator: ",")) \(b.files.joined(separator: ",")) \(b.telling.count) \(b.pictorial)|\(b.blocks.map(block).joined(separator: "|"))")
    // Mac 版把中文网站名写成了一串百分号，Windows 版写 xn-- 开头的，不算不一样
    let far = (b.blocks.flatMap { $0.cells.joined().compactMap(\.link) } + b.pictures.compactMap(\.link)).filter { $0.host()?.contains("%") == true }
    return far.reduce(out) { $0.replacingOccurrences(of: $1.host()!, with: URLComponents(url: $1, resolvingAgainstBaseURL: false)?.encodedHost ?? "") }
}
private func show(_ p: TextPart) -> String { "\(p.number)\(p.html ? "h" : "p")\(p.charset ?? "-")\(p.encoding)\(p.flowed)" }
private func show(_ p: PicturePart) -> String { "\(p.number)<\(p.id)>\(p.encoding)\(p.size)\(p.name)\(p.attached)" }

func mail(_ f: [String]) -> String {
    switch f[0] {
    case "H": return show(MailBody.html(unjson(f[1])))
    case "T": return show(MailBody.plain(unjson(f[2]), flowed: f[1] == "1"))
    case "K":
        guard let u = PictureOrder.site(unjson(f[1])) else { return "nil" }
        func common(_ mute: Bool) -> String { text(Tracking.common(u, mute: mute)?.absoluteString) }
        return "\(u.absoluteString) \(common(false)) \(common(true)) \(Tracking.spies(u, tiny: true)) \(Tracking.spies(u, tiny: false)) \(Tracking.spies(u, tiny: true, told: true)) \(Tracking.spies(u, tiny: false, told: true))"
    case "R":
        var r = ReplyReader(), out: [String] = []; r.feed(unhex(f[1]))
        while true {
            let x: Reply
            do { guard let next = try r.next() else { break }; x = next } catch { out.append("garbled"); break }
            out.append("\(text(x.event)) \(text(x.found)) \(text(x.code("UIDNEXT")))")
            guard let got = x.fetched, let m = Letter(got, uid: 1) else { continue }
            out.append("\(m.thread) \(m.from) \(m.address) \(m.subject) \(abs(m.date.timeIntervalSinceNow) < 9 ? 0 : secs(m.date)) \(m.unread) \(text(m.url(account: "me+a@example.com")?.absoluteString))")
            guard let t = got["BODYSTRUCTURE"] else { continue }
            var s = Shape(t); let list = { (p: [TextPart]) in p.map(show).joined(separator: ",") }
            out.append(s.pieces.map { "\(list($0.html))/\(list($0.plain))/\($0.picture.map(show) ?? "")" }.joined(separator: " "))
            out.append("\(s.files.joined(separator: ",")) \(s.pictures.map(show).joined(separator: ","))")
            let web = Array(unjson(f[2]).utf8), words = Array(unjson(f[3]).utf8), raw = { (p: TextPart) in TextPart(number: p.number, html: p.html, charset: nil, encoding: "8bit", flowed: p.flowed) }
            for i in s.pieces.indices { s.pieces[i].html = s.pieces[i].html.map(raw); s.pieces[i].plain = s.pieces[i].plain.map(raw) }
            out.append(show(MailBody(s) { $0.number.hasSuffix("3") ? nil : $0.html ? web : words }))
        }
        return line(out.joined(separator: "|"))
    case "N": let s = unjson(f[1]), who = MIME.sender(s); return line("\(MIME.header(s))|\(who.name)|\(who.address)")
    case "E": return line(MIME.snippet(unhex(f[1]), encoding: f[2], charset: f[3].isEmpty ? nil : f[3], html: f[4] == "1"))
    case "F":
        let m = Letter(id: 1, thread: 0, from: f[2], address: f[3], subject: unjson(f[4]), snippet: "", date: .now, unread: true), s = Subscription(name: f[1], amount: 10, currency: "USD", cycle: .monthly, anchor: Day(2026, 12, 29)), b = MailBody.html(unjson(f[5]))
        return "\(m.comes(from: s, brands)) \(m.personal) \(m.isAboutPaying(nil)) \(m.isAboutPaying(b)) \(b.blocks.map { "\($0.names(m.from))" }.joined(separator: ","))"
    case "G":
        let o = PictureOrder(id: 0, from: "", width: Double(f[3]), height: Double(f[4]), most: Double(f[5]), tallest: Double(f[6]), free: f[7] == "1", room: 356, inner: 328, scale: Double(f[8])!), r = o.fit(Double(f[1])!, Double(f[2])!)
        return String(format: "%.4f %.4f", r.width, r.height)
    default: fatalError(f[0])
    }
}
