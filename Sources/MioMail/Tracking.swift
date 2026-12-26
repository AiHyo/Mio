import Foundation

/// 取图的时候，对方的网站看得到要的是哪张图、什么时候、从哪个网络来的。图的地址里没有只属于你的编号，它就对不上是谁
enum Tracking {
    /// 去掉编号以后，谁来取都一样的地址。不敢说一样的，返回空，用户点了才取。mute 是没写大小、没有说明、点了也没用的图
    static func common(_ url: URL, mute: Bool = false) -> URL? {
        let host = url.host()?.lowercased() ?? "", shelf = Self.shelves[host] ?? Self.shelves[String(host.drop { $0 != "." }.dropFirst())]
        // Google 本来就知道你看了哪封信。替别人中转的不算，那边看得到
        if shelf == .google, !url.absoluteString.contains("proxy") { return url }
        let parts = parts(url), last = parts.last ?? "", all = url.query()?.split(separator: "&") ?? []
        var kept: [Substring] = [], picture = shelf != nil || file(last)
        for q in all {
            let pair = q.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false).map { ($0.removingPercentEncoding ?? "?").lowercased() }
            switch pair.count == 1 ? bare(pair[0]) : judge(pair[0], pair[1]) {
            case .keep: kept.append(q); picture = picture || pair.count > 1 && Self.formats.contains(pair[0]) && ["auto", "format", "png", "jpg", "jpeg", "gif", "webp"].contains(where: pair[1].contains)
            case .drop: break
            // 说不准是编号，还是二维码的内容。去掉再取，取回来的可能是另一张图。图床上的 s 是头像多大；只有是和否的，带不出编号
            case .unsure: guard shelf == .coded && pair[0] == "s" && mild(pair.last!) || ["true", "false"].contains(pair.last!) && pair[0].count <= 16 && pair[0].allSatisfy(\.isLetter) else { return nil }; kept.append(q)
            }
        }
        guard picture, !parts.contains(where: address), shelf == .coded || !parts.contains(where: long) else { return nil }
        if shelf == nil {
            let watching = Self.watchers.contains(String(host.prefix { $0 != "." })) && parts.contains { $0.count >= 16 && $0.contains(where: \.isNumber) }
            guard !watching, !host.split(separator: ".").contains(where: { weight($0) >= 32 && !$0.hasPrefix("pub-") }),
                  !parts.contains(where: { $0.contains("=") && !settings($0) }), !says(parts) || !mute && !parts.contains(where: { $0.contains(where: \.isNumber) }),
                  !mute || !blank(parts) || !last.lowercased().hasSuffix(".gif") else { return nil }
        }
        if kept.count == all.count, url.fragment() == nil { return url }
        return URL(string: url.absoluteString.prefix { $0 != "?" && $0 != "#" } + (kept.isEmpty ? "" : "?" + kept.joined(separator: "&")))
    }

    /// 是来记“打开了”的，不是给人看的。tiny 是小得看不见的；大小说不准的，要网址自己这么说，又不像一张有名字的图。told 是写了说明的，只要是图片文件就不算
    static func spies(_ url: URL, tiny: Bool, told: Bool = false) -> Bool {
        let parts = parts(url), last = parts.last ?? ""
        return says(parts) && (tiny || !(told ? file(last) : named(last))) || tiny && (parts.contains { ["o", "oo", "mo", "t"].contains($0.lowercased()) } || common(url) == nil || blank(parts))
    }

    private static func set(_ s: String) -> Set<String> { Set(s.split(separator: " ").map(String.init)) }

    // MARK: 参数

    private enum Verdict { case keep, drop, unsure }

    /// 管大小和格式的，值也得像大小和格式才留着；版本、时间、活动编号，去掉也还是同一张图
    private static func judge(_ name: String, _ value: String) -> Verdict {
        if Self.looks.contains(name) || Self.formats.contains(name) && value.contains(where: \.isLetter) { return mild(value) ? .keep : .unsure }
        if Self.stamps.contains(name) { return value.isEmpty || stamp(value) ? .drop : .unsure }
        if name.hasPrefix("utm_") || ["ixid", "ixlib"].contains(name) { return .drop }
        // Drupal 给每种尺寸算的校验码，人人一样，少了它有的网站不给图
        if name == "itok" { return value.count <= 8 ? .keep : .unsure }
        return name != "name" ? .unsure : file(value) ? .drop : mild(value) ? .keep : .unsure
    }
    private static func bare(_ s: String) -> Verdict { stamp(s) ? .drop : mild(s) ? .keep : .unsure }

    /// 路径里也有这么写的：/width=600,format=auto/
    private static func settings(_ part: String) -> Bool { part.lowercased().split(separator: ",").allSatisfy { let p = $0.split(separator: "=", maxSplits: 1).map(String.init); return p.count == 2 && judge(p[0], p[1]) == .keep } }

    private static let looks = set("w h width height wid hei imwidth maxwidth max-w max-h q quality qlt dpr scale size sz fit fill crop fp-x fp-y gravity mode rect ar upscale resize strip sharp zoom thumb ssl alt raw dl fl cs codec frame im_w onerror x-oss-process"), formats = set("auto fm format fmt f tp wx_fmt ext type content-type"), stamps = set("v ver version rev t ts timestamp _ cb cache cachebuster nocache r rand random updated modified mtime hash")
    private static let terms = set("auto small medium large orig original thumb thumbnail full big normal square fit lfit mfit fill crop cover contain clip scale max min pad fixed bounds inside outside limit down resize width height quality smart center middle top bottom left right face faces entropy edges focus focalpoint png jpg jpeg pjpg gif webp avif heic svg format compress mozjpeg progressive interlace lossless srgb tinysrgb true false all none media image imageview imagemogr imageslim strip orient sharp redirect px")

    /// 每一截都是不超过四位的数，或者说大小、格式的词。这样编不出一个人来
    private static func mild(_ value: String) -> Bool {
        let bits = value.split { !$0.isLetter && !$0.isNumber }
        return bits.count <= 16 && value.allSatisfy { $0.isLetter || $0.isNumber || ",.:-_*/|~+()!> ".contains($0) } && bits.allSatisfy { bit in
            let numbers = bit.split { !$0.isNumber }
            return numbers.count < 3 && numbers.allSatisfy { $0.count <= 4 } && bit.split(whereSeparator: \.isNumber).allSatisfy { $0.count == 1 || Self.terms.contains(String($0)) }
        }
    }

    /// 时间、版本号，或者文件内容的校验码
    private static func stamp(_ s: String) -> Bool { s.contains(where: \.isNumber) && s.allSatisfy { $0.isHexDigit || ".-_:tz".contains($0) } }

    // MARK: 网站和路径

    /// 专门放图的网站，网址里不写格式。coded 的那一长串由网站自己编，是图的编号，不是人的
    private enum Shelf { case google, coded, plain }
    private static let shelves: [String: Shelf] = ["googleusercontent.com": .google, "ggpht.com": .google, "ytimg.com": .google, "githubusercontent.com": .coded, "qpic.cn": .coded, "qlogo.cn": .coded, "alicdn.com": .coded, "images.unsplash.com": .coded, "files.stripe.com": .coded, "filekitcdn.com": .plain, "static.licdn.com": .plain, "scdn.co": .plain, "slack-edge.com": .plain]
    /// 网站名第一截就是这些的，是专门来记谁点了、谁看了的。那里的图带着编号，就当是给每个人单独编的
    private static let watchers = set("track tracking trk click clicks open opens pixel beacon stats analytics metrics collect log logs")
    private static let kinds = set("png jpg jpeg gif webp heic avif svg")

    /// 有人把网址转写两遍，邮箱地址里的 @ 就成了 %2540
    private static func parts(_ url: URL) -> [String] { url.path().split(separator: "/").map { let once = $0.removingPercentEncoding ?? String($0); return once.removingPercentEncoding ?? once } }

    /// 名字写着是一张图片，后面最多再跟一点尺寸：photo.jpg!small
    private static func file(_ name: String) -> Bool {
        let name = name.lowercased(), marks = "!@:_-~,."
        return kinds.contains { k in
            guard let r = name.range(of: "." + k, options: .backwards) else { return false }
            let rest = name[r.upperBound...]
            return rest.isEmpty || rest.count <= 24 && marks.contains(rest.first!) && rest.allSatisfy { $0.isLetter || $0.isNumber || marks.contains($0) } && rest.split { !$0.isNumber }.allSatisfy { $0.count <= 4 }
        }
    }

    /// 名字里的词，编号不算：open-9f8e7d6c-abcd.gif 只有 open 一个
    private static func words(_ part: String) -> [String] {
        let bits = part.lowercased().prefix { $0 != "." }.split { !$0.isLetter && !$0.isNumber }, numbered = bits.contains { $0.contains(where: \.isNumber) }
        return bits.compactMap { bit in let runs = bit.split(whereSeparator: \.isNumber); return runs.count != 1 || numbered && bit.allSatisfy(\.isHexDigit) ? nil : String(runs[0]) }
    }

    /// 有一截只写着“打开”“像素”这一类的话：/open/、track-open、email_open_log.php，eo 是 email open。open-source 不算
    private static func says(_ parts: [String]) -> Bool {
        parts.contains { let w = words($0); return w.contains(where: Self.telltales.contains) && w.allSatisfy { Self.telltales.contains($0) || Self.fillers.contains($0) } }
    }
    private static let telltales = set("open opens opened eo track tracker tracking trk pixel pixels beacon beacons seen imp impression"), fillers = set("email mail log pic img image count web aws e t o x")

    /// 是一张有名字的图：hero.png。open/4711.gif、pixel.gif 没有名字
    private static func named(_ last: String) -> Bool {
        file(last) && !coded(last.prefix { $0 != "." }, 16) && words(last).contains { $0.count > 3 && !Self.telltales.contains($0) }
    }

    /// 名字整个就是一串编号，没有一个人写的词；或者名字只有一两个字母，编号在上一层
    private static func blank(_ parts: [String]) -> Bool {
        let stem = (parts.last ?? "").prefix { $0 != "." }
        return stem.count < 3 ? parts.contains { coded($0, 16) } : coded(stem, 16) && !stem.split { "-_".contains($0) }.contains { $0.count > 1 && $0.allSatisfy(\.isLowercase) }
    }

    /// 给每个人单独编的，要装下很多东西，都特别长。二三十个、四十个字母的，多半只是图自己的编号
    private static func long(_ part: String) -> Bool { part.count >= 50 && (weight(part) >= 64 || part.split { !$0.isLetter && !$0.isNumber }.contains { coded($0, 21) }) }

    /// 像编号的字有多少个：十六进制的几截加起来，或者连成一长串的
    private static func weight(_ s: some StringProtocol) -> Int { s.split { !$0.isLetter && !$0.isNumber }.reduce(0) { $0 + ($1.count > 32 || $1.allSatisfy(\.isHexDigit) ? $1.count : 0) } }

    /// 大小写和数字混在一起，不像人写的
    private static func coded(_ part: some StringProtocol, _ least: Int) -> Bool {
        let s = part.filter { $0.isASCII && ($0.isLetter || $0.isNumber) }, upper = s.count(where: \.isUppercase), lower = s.count(where: \.isLowercase)
        return s.count >= least && s.count - upper - lower > 1 && min(upper, lower) > 2 && upper * 4 >= lower && lower * 4 >= upper
    }

    /// 直接写着一个邮箱地址。icon@2x.png、pkg@1.2.3 不是
    private static func address(_ part: String) -> Bool {
        guard let at = part.firstIndex(of: "@"), at > part.startIndex else { return false }
        return part[part.index(after: at)...].lowercased().split(separator: ".").dropFirst().contains { let end = $0.prefix(while: \.isLetter); return end.count > 1 && !Self.kinds.contains(String(end)) }
    }
}
