import AppKit
import MioCore
import SwiftUI

extension Color {
    init(hex: UInt32, _ alpha: Double = 1) { self.init(.sRGB, red: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255, blue: Double(hex & 255) / 255, opacity: alpha) }

    /// 浅色和深色各一个值，跟随界面自动切换
    init(_ light: Color, _ dark: Color) {
        let l = NSColor(light), d = NSColor(dark)
        self.init(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? d : l })
    }
}

/// 颜色只表示一件事：蓝色是主要操作，橙色底是该处理了，红字是快到的日期
enum Ink {
    static let text = Color(.black.opacity(0.88), .white.opacity(0.94)), second = Color(.black.opacity(0.6), .white.opacity(0.64)), third = Color(.black.opacity(0.3), .white.opacity(0.32))
    static let line = Color(.black.opacity(0.075), .white.opacity(0.09)), fill = Color(.black.opacity(0.05), .white.opacity(0.08)), fill2 = Color(.black.opacity(0.1), .white.opacity(0.16))
    static let red = Color(Color(hex: 0xC4210F), Color(hex: 0xFF8B7E)), kill = Color(Color(hex: 0xC4210F), Color(hex: 0xD63B30)), hot = Color(Color(hex: 0xA41C0D), Color(hex: 0xFFB2AA))
    static let accent = Color(Color(hex: 0x0A6CF0), Color(hex: 0x4A9CFF)), primary = Color(Color(hex: 0x0A6CF0), Color(hex: 0x1A72EA)), link = Color(Color(hex: 0x074AA5), Color(hex: 0x85BCFF)), ok = Color(Color(hex: 0x15803D), Color(hex: 0x5AD08C))
    static let raised = Color(.white, Color(hex: 0x5B666E)), window = Color(Color(hex: 0xF1F4F6), Color(hex: 0x1D2327)), group = Color(.white, Color(hex: 0x2A3136))
    static let card = Color(.white.opacity(0.72), .white.opacity(0.075)), button = Color(.white.opacity(0.8), .white.opacity(0.14)), due = Color(Color(hex: 0xFCE3D1, 0.77), Color(hex: 0xF5B37E, 0.25)), orange = Color(Color(hex: 0xF0812F), Color(hex: 0xF29A55))
}

/// 16×16 的线条图标，和预览里同一套
enum Glyph: String {
    case plus = "M8 3v10M3 8h10"
    case tune = "M2 5h7M13 5h1M2 11h1M7 11h7M9 5a2 2 0 1 0 4 0a2 2 0 1 0-4 0M3 11a2 2 0 1 0 4 0a2 2 0 1 0-4 0"
    case back = "M10 3 5 8l5 5"
    case next = "m6 3.5 4.5 4.5L6 12.5"
    case down = "m4 6 4 4 4-4"
    case check = "m3 8.5 3.3 3.3L13 4.8"
    case close = "m4 4 8 8M12 4l-8 8"
    case find = "M2.8 7a4.2 4.2 0 1 0 8.4 0a4.2 4.2 0 1 0-8.4 0m7.4 3.2 3.3 3.3"
    case more = "M3.5 8h.01M8 8h.01M12.5 8h.01"
    case again = "M3 7.200V6a2.500 2.500 0 0 1 2.500-2.500H12.500M10.500 1.500l2 2-2 2M13 8.800V10a2.500 2.500 0 0 1-2.500 2.500H3.500M5.500 14.500l-2-2 2-2"
    case card = "M3.7 3.2h8.6a2.2 2.2 0 0 1 2.2 2.2v5.2a2.2 2.2 0 0 1-2.2 2.2H3.7a2.2 2.2 0 0 1-2.2-2.2V5.4a2.2 2.2 0 0 1 2.2-2.2ZM1.5 6.5h13"
    case mail = "M3.7 3h8.6a2.2 2.2 0 0 1 2.2 2.2v5.6a2.2 2.2 0 0 1-2.2 2.2H3.7a2.2 2.2 0 0 1-2.2-2.2V5.2A2.2 2.2 0 0 1 3.7 3ZM2 5l6 4 6-4"
    case bell = "M4 7a4 4 0 0 1 8 0c0 3.500 1.500 4.500 1.500 4.500h-11S4 10.500 4 7ZM6.800 14h2.400"
    case toggle = "M5.5 4h5a4 4 0 0 1 0 8h-5a4 4 0 0 1 0-8ZM8.7 8a1.800 1.800 0 1 0 3.600 0a1.800 1.800 0 1 0-3.600 0"
    case load = "M8 2.500v8M4.700 7.300 8 10.600l3.300-3.300M3.200 13.500h9.600"
    case out = "M6 3.500h6.500V10M12.500 3.500 4 12"
    case clip = "M12.700 7.300 7.600 12.400a3.100 3.100 0 0 1-4.400-4.400l5.400-5.400a2.100 2.100 0 0 1 3 3L6.300 10.900a1.050 1.050 0 0 1-1.500-1.500L9.500 4.700"
    case image = "M3.9 2.8h8.2a2.1 2.1 0 0 1 2.1 2.1v6.200a2.1 2.1 0 0 1-2.1 2.1H3.9a2.1 2.1 0 0 1-2.1-2.1V4.900a2.1 2.1 0 0 1 2.1-2.1ZM2 11.500l3.300-3.300 2.700 2.700 2-2 4 3.900M9.700 6h.01"
    case shield = "M8 1.900c1.500 1.100 3.200 1.700 5 1.800v4.100c0 3-1.900 5.300-5 6.400-3.100-1.100-5-3.400-5-6.400V3.700c1.800-.1 3.500-.7 5-1.800Z"
    case frame = "M2.200 5.600V4.300a2.1 2.1 0 0 1 2.1-2.1h1.300M10.400 2.200h1.300a2.1 2.1 0 0 1 2.1 2.1v1.300M13.800 10.400v1.300a2.1 2.1 0 0 1-2.1 2.1h-1.300M5.600 13.800H4.300a2.1 2.1 0 0 1-2.1-2.1v-1.300M5.400 6.400h5.200M5.400 9.600h3.200"
    case paw = "M8 7.600c2.200 0 4 2.300 4 4.100 0 1.400-1 2.100-2.200 2.100-.7 0-1.100-.4-1.800-.4s-1.100.4-1.800.4C5 13.800 4 13.100 4 11.700c0-1.800 1.800-4.100 4-4.100ZM1.960 8.040a1.450 1.950-22 1 1 2.680-1.080a1.450 1.950-22 1 1-2.680 1.080ZM4.710 4.460a1.500 2.100-6 1 1 2.980-.32a1.500 2.100-6 1 1-2.980.32ZM8.310 4.140a1.500 2.100 6 1 1 2.980.32a1.500 2.100 6 1 1-2.980-.32ZM11.360 6.960a1.450 1.950 22 1 1 2.680 1.080a1.450 1.950 22 1 1-2.680-1.080Z"

    private static var cache: [Glyph: CGPath] = [:]
    var path: CGPath { if let p = Self.cache[self] { return p }; let p = SVG.path(rawValue); Self.cache[self] = p; return p }
}

struct GlyphView: View {
    let glyph: Glyph
    var size: CGFloat = 16
    var weight: CGFloat = 1.7

    var body: some View {
        let k = size / 16, path = Path(glyph.path).applying(CGAffineTransform(scaleX: k, y: k))
        Group {
            if glyph == .paw { path.fill() } else { path.stroke(style: StrokeStyle(lineWidth: (glyph == .more ? 2.4 : weight) * k, lineCap: .round, lineJoin: .round)) }
        }
        .frame(width: size, height: size).accessibilityHidden(true)
    }
}

/// 服务图标：圆角方块，没有图标的显示首字母
struct BrandIcon: View {
    let brand: Brand?
    let name: String
    var size: CGFloat = 34
    var round = false
    private static var cache: [String: CGPath] = [:]

    init(_ brand: Brand?, name: String, size: CGFloat = 34, round: Bool = false) { self.brand = brand; self.name = name; self.size = size; self.round = round }

    var body: some View {
        let base = tone, ink = pale ? Color.black.opacity(0.82) : .white, shape = RoundedRectangle(cornerRadius: round ? size / 2 : size * 0.27, style: .continuous)
        ZStack {
            shape.fill(LinearGradient(colors: [base.mix(with: .white, by: 0.16), base], startPoint: .top, endPoint: .bottom))
            if let brand, let d = brand.path {
                Path(Self.outline(brand.key, d)).applying(CGAffineTransform(scaleX: size * 0.6 / 24, y: size * 0.6 / 24)).fill(ink).frame(width: size * 0.6, height: size * 0.6)
            } else {
                Text(String(name.trimmingCharacters(in: .whitespaces).first ?? "?").uppercased()).font(.system(size: size * 0.48, weight: .semibold)).foregroundStyle(ink)
            }
        }
        .frame(width: size, height: size)
        .overlay(shape.strokeBorder(.white.opacity(0.28), lineWidth: 0.5))
        .shadow(color: .black.opacity(0.16), radius: 1, y: 1)
        .accessibilityHidden(true)
    }

    static func outline(_ key: String, _ d: String) -> CGPath { if let p = cache[key] { return p }; let p = SVG.path(d); cache[key] = p; return p }
    static func forget() { cache = [:] }

    /// 黄色、白色这样很亮的底，配深色图案才看得清
    private var pale: Bool {
        guard let brand, let v = UInt32(brand.color.dropFirst(), radix: 16) else { return false }
        func lin(_ c: UInt32) -> Double { let x = Double(c & 255) / 255; return x <= 0.04045 ? x / 12.92 : pow((x + 0.055) / 1.055, 2.4) }
        return 0.2126 * lin(v >> 16) + 0.7152 * lin(v >> 8) + 0.0722 * lin(v) > 0.488
    }

    private var tone: Color { Self.tone(brand, name) }
    static func tone(_ brand: Brand?, _ name: String) -> Color {
        if let brand, let v = UInt32(brand.color.dropFirst(), radix: 16) { return Color(hex: v) }
        let hue = name.unicodeScalars.reduce(0) { $0 + Int($1.value) * 37 } % 360
        // 与预览一致的 HSL(hue, 44%, 47%)，换算成 HSB
        return Color(hue: Double(hue) / 360, saturation: 0.611, brightness: 0.677)
    }
}

/// 面板和管理窗口共用同一套页面，只有底色和边距不同
struct Look {
    var card = Ink.card, inset: CGFloat = 12, head = EdgeInsets(top: 12, leading: 12, bottom: 6, trailing: 12)
    /// 底色。面板是玻璃的，没有
    var base: Color?
    static let panel = Look(), window = Look(card: Ink.group, inset: 20, head: EdgeInsets(top: 15, leading: 14, bottom: 6, trailing: 16), base: Ink.window)
}
private struct LookKey: EnvironmentKey { nonisolated static let defaultValue = MainActor.assumeIsolated { Look.panel } }
extension EnvironmentValues { var look: Look { get { self[LookKey.self] } set { self[LookKey.self] = newValue } } }

/// 标题下面能滚动的那一块。滚上去的内容碰到标题之前就淡掉
struct Rolls: ViewModifier {
    @Environment(\.look) private var look
    func body(content: Content) -> some View {
        let up: CGFloat = look.base == nil ? 0 : 6
        content.scrollIndicators(.never).scrollBounceBehavior(.basedOnSize).contentMargins(.top, up, for: .scrollContent)
            .overlay(alignment: .top) { if let base = look.base { LinearGradient(colors: [base, base.opacity(0)], startPoint: .top, endPoint: .bottom).frame(height: up + 2).allowsHitTesting(false) } }
            .padding(.top, -up)
    }
}

// MARK: 控件

struct Pill: ButtonStyle {
    enum Kind { case plain, primary, danger, kill, card }
    var kind = Kind.plain
    var wide = false
    @Environment(\.isEnabled) private var enabled
    @State private var hover = false

    func makeBody(configuration c: Configuration) -> some View {
        c.label
            .font(.system(size: 13, weight: kind == .primary || kind == .kill ? .semibold : .medium)).lineLimit(1)
            .foregroundStyle(kind == .primary || kind == .kill ? .white : kind == .danger ? Ink.red : Ink.text)
            .padding(.horizontal, 13).frame(maxWidth: wide ? .infinity : nil).frame(height: wide ? 34 : 29)
            .background(back, in: .capsule).overlay(Capsule().fill(.black.opacity(hover && (kind == .primary || kind == .kill) ? 0.1 : 0)))
            .contentShape(.capsule).opacity(enabled ? 1 : 0.4)
            .scaleEffect(c.isPressed ? 0.94 : 1).animation(Motion.pop.swiftUI, value: c.isPressed).animation(.easeOut(duration: 0.15), value: hover)
            .onHover { hover = $0 }
    }

    private var back: Color {
        switch kind { case .primary: Ink.primary; case .kill: Ink.kill; case .card: hover ? Ink.raised : Ink.button; case .danger: hover ? Ink.fill : .clear; case .plain: hover ? Ink.fill2 : Ink.fill }
    }
}

struct RoundButton: ButtonStyle {
    var primary = false
    var size: CGFloat = 30
    @State private var hover = false

    func makeBody(configuration c: Configuration) -> some View {
        c.label.foregroundStyle(primary ? .white : hover ? Ink.text : Ink.second)
            .frame(width: size, height: size).background(primary ? Ink.primary : hover ? Ink.fill2 : .clear, in: .circle).overlay(Circle().fill(.black.opacity(primary && hover ? 0.1 : 0)))
            .contentShape(.circle).scaleEffect(c.isPressed ? 0.92 : 1).animation(Motion.pop.swiftUI, value: c.isPressed).animation(.easeOut(duration: 0.15), value: hover).onHover { hover = $0 }
    }
}

/// 整行都能点，按下去轻轻缩一点
struct Press: ButtonStyle {
    var scale = 0.98
    func makeBody(configuration c: Configuration) -> some View { c.label.contentShape(.rect).scaleEffect(c.isPressed ? scale : 1).animation(Motion.pop.swiftUI, value: c.isPressed) }
}

/// 分段选择，白色滑块跟着滑
struct Segments<Value: Hashable>: View {
    let options: [(Value, String)]
    let value: Value
    var badge: [Value: String] = [:]
    /// 两边留白少一点，给字长的语言用
    var tight = false
    let pick: (Value) -> Void
    @Namespace private var space

    /// 几个。一个都没有就不写
    static func count(_ n: Int) -> String { n > 0 ? "\(n)" : "" }

    var body: some View {
        HStack(spacing: 0) {
            ForEach(options, id: \.0) { option, title in
                let on = option == value
                Button { Motion.run { pick(option) } } label: {
                    HStack(spacing: 4) {
                        Text(title)
                        if let mark = badge[option], !mark.isEmpty { Rolling(text: mark, size: 13, weight: .medium).opacity(0.6) }
                    }
                    .font(.system(size: 13, weight: .medium)).monospacedDigit().lineLimit(1).fixedSize().foregroundStyle(on ? Ink.text : Ink.second)
                    .padding(.horizontal, tight ? 8 : 11).frame(height: 25)
                    .background { if on { Capsule().fill(Ink.raised).shadow(color: .black.opacity(0.15), radius: 1.5, y: 1).matchedGeometryEffect(id: "thumb", in: space) } }
                    .contentShape(.capsule)
                }
                .buttonStyle(.plain).accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(2).background(Ink.fill, in: .capsule)
    }
}

/// 数字变化时一位一位滚过去。不用系统自带的 numericText：实测它每播一次漏掉 3～5 MB 内存，常驻的工具受不了。
struct Rolling: View {
    let text: String
    let size: CGFloat
    let weight: NSFont.Weight
    /// 最多这么宽，放不下就缩小
    var room = CGFloat.infinity

    var body: some View {
        let font = NSFont.monospacedDigitSystemFont(ofSize: size, weight: weight), tight = size > 20 ? size * -0.022 : 0
        let width = (text as NSString).size(withAttributes: [.font: font]).width + tight * CGFloat(text.count), scale = width > room ? max(0.6, room / width) : 1
        // 从右往左数第几位，这样变长变短时没变的数字不动
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            ForEach(text.enumerated().map { (place: text.count - $0.offset, letter: $0.element) }, id: \.place) { place, letter in
                Text(String(letter)).font(Font(font.withSize(size * scale))).tracking(tight * scale).fixedSize().id(letter)
                    .transition(.asymmetric(insertion: .offset(y: Motion.calm ? 0 : size * 0.55).combined(with: .opacity), removal: .offset(y: Motion.calm ? 0 : size * -0.55).combined(with: .opacity)))
            }
        }
        .accessibilityElement(children: .ignore).accessibilityLabel(text)
    }
}

struct Chip: View {
    let title: String
    var on = false
    var glyph: Glyph?
    var tight = false
    let act: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: act) {
            HStack(spacing: 4) { if !title.isEmpty { Text(title) }; if let glyph { GlyphView(glyph: glyph, size: 11, weight: 2.2) } }
                .font(.system(size: 13, weight: .medium)).lineLimit(1).foregroundStyle(on ? Ink.link : Ink.second)
                .padding(.horizontal, tight ? 8 : 10).frame(height: 26).background(on ? Ink.accent.opacity(0.17) : hover ? Ink.fill2 : Ink.fill, in: .capsule).contentShape(.capsule)
        }
        .buttonStyle(Press(scale: 0.92)).onHover { hover = $0 }.animation(.easeOut(duration: 0.18), value: on).accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// 快捷键。这一页被别的页盖住时不管用
private struct Shortcut: ViewModifier {
    @Environment(\.covered) private var covered
    let key: KeyEquivalent
    func body(content: Content) -> some View { content.keyboardShortcut(covered ? nil : KeyboardShortcut(key)) }
}
private struct CoveredKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues { var covered: Bool { get { self[CoveredKey.self] } set { self[CoveredKey.self] = newValue } } }

extension View {
    func shortcut(_ key: KeyEquivalent) -> some View { modifier(Shortcut(key: key)) }

    /// 同一个汉字，中文和日文的写法不一样，按界面语言选字形
    func spoken() -> some View { typesettingLanguage(Locale.Language(identifier: Words.lang.rawValue)) }

    /// 输入框底色和选中时的蓝圈
    func inputBox(focused: Bool, wrong: Bool = false, radius: CGFloat = 9) -> some View {
        background(Ink.fill, in: .rect(cornerRadius: radius, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).inset(by: -1).stroke(wrong ? Ink.red : Ink.accent.opacity(0.45), lineWidth: wrong ? 2 : 3).opacity(wrong || focused ? 1 : 0))
            .animation(.easeOut(duration: 0.15), value: focused)
    }

    /// 名字太长的，多打的当场退掉。只在绑定里截的话，截完和原来一样，输入框不会重画，多打的字还留在上面
    func short(_ text: String, _ put: @escaping (String) -> Void) -> some View { onChange(of: text) { _, new in let s = Model.short(Card.safe(new)); if s != new { put(s) } } }

    func panelCard(_ color: Color = Ink.card, radius: CGFloat = 19) -> some View {
        background(color, in: .rect(cornerRadius: radius, style: .continuous)).overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(Ink.line, lineWidth: 0.5))
    }

    func body13(_ weight: Font.Weight = .regular) -> some View { font(.system(size: 13, weight: weight)) }
    func note12() -> some View { font(.system(size: 12)).foregroundStyle(Ink.second) }
}

/// 自动换行的一排小按钮，平常靠右对齐
struct Flow: Layout {
    var gap: CGFloat = 5
    var leading = false

    private func rows(_ width: CGFloat, _ subviews: Subviews) -> [[(Int, CGSize)]] {
        var rows: [[(Int, CGSize)]] = [[]], x: CGFloat = 0
        for (i, v) in subviews.enumerated() {
            let s = v.sizeThatFits(.unspecified)
            if x > 0, x + s.width > width { rows.append([]); x = 0 }
            rows[rows.count - 1].append((i, s)); x += s.width + gap
        }
        return rows
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let r = rows(proposal.width ?? .infinity, subviews), widths = r.map { $0.reduce(-gap) { $0 + $1.1.width + gap } }
        return CGSize(width: max(0, widths.max() ?? 0), height: r.reduce(-gap) { $0 + ($1.map(\.1.height).max() ?? 0) + gap })
    }

    func placeSubviews(in box: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = box.minY
        for row in rows(box.width, subviews) {
            let h = row.map(\.1.height).max() ?? 0
            var x = leading ? box.minX : box.maxX - row.reduce(-gap) { $0 + $1.1.width + gap }
            for (i, s) in row { subviews[i].place(at: CGPoint(x: x, y: y + (h - s.height) / 2), proposal: ProposedViewSize(s)); x += s.width + gap }
            y += h + gap
        }
    }
}
