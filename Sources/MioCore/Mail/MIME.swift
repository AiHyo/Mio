import Foundation

/// 把邮件里的编码还原成文字：标题、发件人、正文开头的一行。看不懂就原样显示，绝不崩溃。
public enum MIME {
    // MARK: 字符集

    public static func text(_ bytes: [UInt8], charset: String?) -> String {
        let name = (charset ?? "utf-8").lowercased().split(separator: "*").first.map(String.init) ?? "utf-8"
        if ["utf-8", "utf8", "us-ascii", "ascii", ""].contains(name) {
            // 正文只取开头一段，最后一个字可能被切断
            if let s = whole(bytes, .utf8) { return s }
            return whole(bytes, encoding("gb18030")!) ?? String(decoding: bytes, as: UTF8.self)
        }
        // 写着 gb2312 的邮件常常混着更大的字符集
        let wide = ["gb2312": "gb18030", "gbk": "gb18030", "x-gbk": "gb18030", "ks_c_5601-1987": "cp949", "x-sjis": "shift_jis", "iso-8859-1": "windows-1252"][name] ?? name
        return encoding(wide).flatMap { whole(bytes, $0) } ?? String(decoding: bytes, as: UTF8.self)
    }

    /// 末尾缺几个字节也能解
    private static func whole(_ bytes: [UInt8], _ e: String.Encoding) -> String? {
        for cut in 0...min(3, bytes.count) { if let s = String(bytes: bytes[..<(bytes.count - cut)], encoding: e) { return s } }
        return nil
    }

    private static func encoding(_ name: String) -> String.Encoding? {
        let cf = CFStringConvertIANACharSetNameToEncoding(name as CFString)
        return cf == kCFStringEncodingInvalidId ? nil : String.Encoding(rawValue: CFStringConvertEncodingToNSStringEncoding(cf))
    }

    // MARK: 传输编码

    public static func base64(_ bytes: [UInt8]) -> [UInt8] {
        var out: [UInt8] = [], acc: UInt32 = 0, bits: UInt32 = 0
        out.reserveCapacity(bytes.count * 3 / 4)
        for b in bytes {
            let v: UInt32
            switch b { case 65...90: v = UInt32(b) - 65; case 97...122: v = UInt32(b) - 71; case 48...57: v = UInt32(b) + 4; case 43, 45: v = 62; case 47, 95: v = 63; default: continue }
            acc = acc << 6 | v; bits += 6
            if bits >= 8 { bits -= 8; out.append(UInt8(truncatingIfNeeded: acc >> bits)); acc &= (1 << bits) - 1 }
        }
        return out
    }

    /// 标题里用下划线代替空格，正文里没有这条
    public static func quoted(_ bytes: [UInt8], header: Bool = false) -> [UInt8] {
        func hex(_ b: UInt8) -> UInt8? { switch b { case 48...57: b - 48; case 65...70: b - 55; case 97...102: b - 87; default: nil } }
        var out: [UInt8] = [], i = 0
        while i < bytes.count {
            let b = bytes[i]
            if b == 61 {
                if i + 2 < bytes.count, let h = hex(bytes[i + 1]), let l = hex(bytes[i + 2]) { out.append(h << 4 | l); i += 3; continue }
                if i + 1 < bytes.count, bytes[i + 1] == 10 { i += 2; continue }
                if i + 2 < bytes.count, bytes[i + 1] == 13, bytes[i + 2] == 10 { i += 3; continue }
                if i + 2 >= bytes.count { break }
            }
            out.append(header && b == 95 ? 32 : b); i += 1
        }
        return out
    }

    static func decode(_ bytes: [UInt8], _ encoding: String) -> [UInt8] { switch encoding.lowercased() { case "base64": base64(bytes); case "quoted-printable": quoted(bytes); default: bytes } }
    static func percent(_ bytes: [UInt8]) -> [UInt8] { quoted(bytes.map { $0 == 37 ? 61 : $0 }) }

    // MARK: 标题和发件人

    /// 还原 =?utf-8?B?…?= 这种写法。相邻的几段先拼字节再解码，因为有的软件会把一个字切成两段。
    public static func header(_ raw: String) -> String {
        let s = raw.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: #"\n[ \t]*"#, with: " ", options: .regularExpression)
        guard s.contains("=?"), let regex = try? NSRegularExpression(pattern: #"=\?([^?\s]+)\?([bBqQ])\?([^?]*)\?="#) else { return s.trimmingCharacters(in: .whitespaces) }
        var out = "", run: [UInt8] = [], set = "", end = s.startIndex
        func flush() { if !run.isEmpty { out += text(run, charset: set); run = [] } }
        for m in regex.matches(in: s, range: NSRange(s.startIndex..., in: s)) {
            guard let whole = Range(m.range, in: s), let c = Range(m.range(at: 1), in: s), let k = Range(m.range(at: 2), in: s), let d = Range(m.range(at: 3), in: s) else { continue }
            let gap = s[end..<whole.lowerBound], name = s[c].lowercased(), data = Array(s[d].utf8)
            if run.isEmpty || name != set || !gap.allSatisfy(\.isWhitespace) { flush(); if out.isEmpty || !gap.allSatisfy(\.isWhitespace) || set.isEmpty { out += gap } }
            set = name; run += s[k].lowercased() == "b" ? base64(data) : quoted(data, header: true); end = whole.upperBound
        }
        flush(); out += s[end...]
        return out.trimmingCharacters(in: .whitespaces)
    }

    /// 收到的头部字节：正常是 ASCII，也有直接写 UTF-8 或国标的
    public static func header(_ bytes: [UInt8]) -> String { header(text(bytes, charset: nil)) }

    /// “"名字" <a@b.com>” 拆成名字和地址。没有名字的用地址。
    public static func sender(_ raw: String) -> (name: String, address: String) {
        let s = Array(raw.replacingOccurrences(of: #"\r?\n[ \t]*"#, with: " ", options: .regularExpression))
        var name = "", address = "", note = "", quote = false, angle = false, depth = 0, i = 0
        scan: while i < s.count {
            let c = s[i]
            if c == "\\", i + 1 < s.count, quote || depth > 0 { i += 1; if depth > 0 { note.append(s[i]) } else { name.append(s[i]) } }
            else if quote { if c == "\"" { quote = false } else { name.append(c) } }
            else if depth > 0 { if c == ")" { depth -= 1 } else if c == "(" { depth += 1 } else { note.append(c) } }
            else if angle { if c == ">" { break scan } else { address.append(c) } }
            else {
                switch c { case "\"": quote = true; case "(": depth = 1; case "<": angle = true; case ",": if !name.trimmingCharacters(in: .whitespaces).isEmpty { break scan }; default: name.append(c) }
            }
            i += 1
        }
        address = address.trimmingCharacters(in: .whitespaces); name = name.trimmingCharacters(in: .whitespaces)
        // 引号没关上之类的坏格式，直接找尖括号里的地址
        if address.isEmpty, let m = name.range(of: #"<[^<>\s]+@[^<>\s]+>"#, options: .regularExpression) { address = String(name[m].dropFirst().dropLast()); name = String(name[..<m.lowerBound]) }
        if address.isEmpty, name.contains("@") { address = name; name = note }
        name = header(name).trimmingCharacters(in: CharacterSet(charactersIn: "\"' ").union(.whitespaces))
        return (name.isEmpty ? address : name, address.lowercased())
    }

    /// 从一组头部字段里取一个
    public static func field(_ name: String, in head: [UInt8]) -> [UInt8]? {
        var out: [UInt8]?, i = 0
        while i < head.count {
            var j = i; while j < head.count, head[j] != 10 { j += 1 }
            let line = head[i..<min(j + 1, head.count)]
            if let first = line.first, first == 32 || first == 9 { if out != nil { out! += line } } else {
                if out != nil { break }
                if let colon = line.firstIndex(of: 58), String(decoding: line[..<colon], as: UTF8.self).lowercased() == name.lowercased() { out = Array(line[(colon + 1)...]) }
            }
            i = j + 1
        }
        return out
    }

    // MARK: 一行摘要

    public static func snippet(_ bytes: [UInt8], encoding: String, charset: String?, html: Bool) -> String {
        var s = text(decode(bytes, encoding), charset: charset)
        if html { s = strip(s) }
        s = s.replacingOccurrences(of: #"\[?(https?://|www\.)\S+"#, with: " ", options: .regularExpression)
        var out = "", space = false
        for u in s.unicodeScalars {
            // 广告邮件用一串看不见的字符占位
            if u.properties.isDefaultIgnorableCodePoint || u == "\u{FFFD}" || (u.value >= 0x2800 && u.value <= 0x2800) { continue }
            if u.properties.isWhitespace || u.properties.generalCategory == .control { space = !out.isEmpty; continue }
            if space { out += " "; space = false }
            out.unicodeScalars.append(u)
            if out.count >= 160 { break }
        }
        return out.replacingOccurrences(of: #"^[-=_*>|•·\s]+"#, with: "", options: .regularExpression)
    }

    private static func strip(_ html: String) -> String {
        var s = html
        for p in [#"(?is)<(head|style|script|title)\b.*?</\1\s*>"#, #"(?s)<!--.*?-->"#, #"(?is)<(style|script|head)\b.*$"#, #"(?s)<[^>]*>"#, #"(?s)<[^>]*$"#] { s = s.replacingOccurrences(of: p, with: " ", options: .regularExpression) }
        return entities(s)
    }

    private static let named: [String: String] = {
        var all = ["amp": "&", "lt": "<", "gt": ">", "quot": "\"", "apos": "'", "trade": "™", "hellip": "…", "mdash": "—", "ndash": "–", "lsquo": "‘", "rsquo": "’", "sbquo": "‚", "ldquo": "“", "rdquo": "”", "bdquo": "„", "bull": "•", "euro": "€", "zwnj": "\u{200C}", "zwj": "\u{200D}", "ensp": " ", "emsp": " ", "thinsp": " ", "larr": "←", "rarr": "→", "uarr": "↑", "darr": "↓", "lsaquo": "‹", "rsaquo": "›", "check": "✓", "minus": "−", "ne": "≠", "le": "≤", "ge": "≥", "infin": "∞", "hearts": "♥", "oelig": "œ", "OElig": "Œ", "scaron": "š", "Scaron": "Š"]
        // 从 160 号字符开始，一个挨一个
        let latin = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml"
        for (i, name) in latin.split(separator: " ").enumerated() { all[String(name)] = String(Unicode.Scalar(UInt8(160 + i))) }
        return all
    }()

    /// 128 到 159 号，标准里没有字，浏览器都按 Windows 的老编码显示，邮件里的引号常这样写
    private static func letter(_ n: UInt32?) -> String? { n.flatMap { (128...159).contains($0) ? text([UInt8($0)], charset: "windows-1252") : Unicode.Scalar($0).map(String.init) } }

    static func entities(_ s: String) -> String {
        guard s.contains("&") else { return s }
        var out = "", rest = s[...]
        while let amp = rest.firstIndex(of: "&") {
            out += rest[..<amp]; rest = rest[amp...]
            guard let end = rest.prefix(12).firstIndex(of: ";") else { out += "&"; rest = rest.dropFirst(); continue }
            let key = rest[rest.index(after: amp)..<end]
            let value: String? = if key.hasPrefix("#x") || key.hasPrefix("#X") { letter(UInt32(key.dropFirst(2), radix: 16)) } else if key.hasPrefix("#") { letter(UInt32(key.dropFirst())) } else { named[String(key)] ?? named[key.lowercased()] }
            if let value { out += value; rest = rest[rest.index(after: end)...] } else { out += "&"; rest = rest.dropFirst() }
        }
        return out + rest
    }
}
