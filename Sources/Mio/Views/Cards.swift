import MioCore
import SwiftUI

// 银行卡。猫送来的通知也叫卡片，那在 CardView.swift 里

/// 卡面的颜色和标志
enum CardArt {
    /// 常见的几种，添加时直接列出来
    static let known = ["visa", "mastercard", "unionpay", "amex", "jcb", "discover"]
    private static let jcb = "M13.05 9.8643c.9723.0736 1.7257.3671 2.3545.6843v-1.31s-1.2577-.3162-2.4408-.368c-4.1256-.1849-5.295 1.4344-5.295 3.1292 0 1.6947 1.1694 3.3145 5.295 3.1296 1.1831-.0536 2.4408-.3694 2.4408-.3694v-1.3086c-.6193.3081-1.3826.6107-2.3545.683-1.6793.1272-2.6898-.6907-2.6898-2.1342 0-1.4448 1.0105-2.2613 2.6898-2.1354m7.685 4.1223c-.0513.0105-.1581.02-.215.02h-1.8005V12.376H20.52c.0568 0 .1636.01.2149.02a.8056.8056 0 01.6325.7951c0 .4162-.2872.721-.6325.796zm-2.0155-4.0374h1.6325c.059 0 .1454.0077.1772.0137.3376.0572.6256.3307.6256.7392 0 .409-.288.6815-.626.7392a1.571 1.571 0 01-.1773.0137h-1.6311V9.9506zm3.4994 1.9856v-.0364c.9133-.1331 1.4149-.726 1.4149-1.4199 0-.8828-.7343-1.3916-1.7293-1.4416-.0772-.0032-.203-.011-.3044-.011h-5.3323v5.9467h5.7548c1.13 0 1.9774-.6043 1.9774-1.5466 0-.8701-.7724-1.4222-1.781-1.4917zm-17.8644.6788c0 .8787-.5906 1.5311-1.6656 1.5311-.917 0-1.8174-.2726-2.6889-.6938V14.76s1.4021.383 3.191.383c2.9714 0 3.8374-1.125 3.8374-2.529V9.0266H4.3541v3.5876Z"

    static func tone(_ key: String, _ brands: Brands) -> [Color] {
        let hex: [UInt32]? = switch key { case "visa": [0x3B6BE8, 0x15247A]; case "mastercard": [0x4C4C55, 0x18181C]; case "unionpay": [0x14979B, 0x0B3C63]; case "amex": [0x62AEE6, 0x1A5BA3]; case "jcb": [0x3E8FD6, 0x123B78]; case "discover": [0xF7A04F, 0xC4490D]; case "": [0x9BA5AD, 0x5D6770]; default: nil }
        if let hex { return hex.map { Color(hex: $0) } }
        let base = BrandIcon.tone(brands.match(key), key)
        return [base.mix(with: .white, by: 0.22), base.mix(with: .black, by: 0.22)]
    }

    static func logo(_ key: String, _ brands: Brands) -> CGPath? {
        if key == "jcb" { return BrandIcon.outline("jcb-card", jcb) }
        return (brands[key] ?? brands.match(key)).flatMap { b in b.path.map { BrandIcon.outline(b.key, $0) } }
    }
}

/// 卡上的标志。画不出来的写名字
private struct CardLogo: View {
    @Environment(Model.self) private var model
    let key: String, height: CGFloat

    var body: some View {
        if key == "mastercard" {
            let a = CGRect(x: 0, y: 0, width: height, height: height), b = a.offsetBy(dx: height * 0.6, dy: 0), left = Path(ellipseIn: a), right = Path(ellipseIn: b)
            ZStack { left.fill(Color(hex: 0xEB001B)); right.fill(Color(hex: 0xF79E1B)); left.intersection(right).fill(Color(hex: 0xFF5F00)) }.frame(width: b.maxX, height: height)
        } else if key == "unionpay" { UnionPay().frame(width: height * 1.55, height: height).clipShape(.rect(cornerRadius: height * 0.16, style: .continuous)) } else if let path = CardArt.logo(key, model.brands) {
            // 字形扁的矮一点，看着才一样大
            let box = path.boundingBoxOfPath, k = min(height / box.height, height * 1.9 / box.width)
            Path(path).applying(CGAffineTransform(translationX: -box.minX, y: -box.minY).concatenating(CGAffineTransform(scaleX: k, y: k))).fill(.white).frame(width: box.width * k, height: box.height * k)
        } else { Text(key).font(.system(size: height * 0.68, weight: .semibold)).foregroundStyle(.white).lineLimit(1) }
    }

    /// 斜着的三块：红、蓝、绿
    private struct UnionPay: View {
        var body: some View {
            GeometryReader { g in
                let w = g.size.width, h = g.size.height, lean = h * 0.22
                ZStack {
                    Color(hex: 0x0A8A8F)
                    ForEach(Array(zip([0.7, 0.37], [0x0B5BA6, 0xE0252D] as [UInt32]).enumerated()), id: \.offset) { _, x in
                        Path { p in p.move(to: .zero); p.addLine(to: CGPoint(x: w * x.0 + lean / 2, y: 0)); p.addLine(to: CGPoint(x: w * x.0 - lean / 2, y: h)); p.addLine(to: CGPoint(x: 0, y: h)); p.closeSubpath() }.fill(Color(hex: x.1))
                    }
                    Text(verbatim: "银联").font(.system(size: h * 0.5, weight: .heavy)).foregroundStyle(.white).fixedSize()
                }
            }
        }
    }
}

/// 画出来的一张卡，大小按宽度缩放
struct CardFace: View {
    static let ratio = 1.586
    @Environment(Model.self) private var model
    let card: Card
    let width: CGFloat

    var body: some View {
        let k = width / 236, shape = RoundedRectangle(cornerRadius: 15 * k, style: .continuous), small = Font.system(size: max(12, 13 * k), weight: .medium)
        VStack(spacing: 0) {
            HStack(spacing: 8) { Text(card.group).lineLimit(1); Spacer(minLength: 0); if let kind = card.kind { Text(Say.kind(kind)).fixedSize().opacity(0.75) } }.font(small)
            Spacer(minLength: 0)
            HStack(alignment: .bottom, spacing: 8) {
                if !card.last4.isEmpty || CardArt.known.contains(card.brand) || card.brand.isEmpty { Rolling(text: "•••• " + card.last4.padding(toLength: 4, withPad: "•", startingAt: 0), size: 17 * k, weight: .medium) }
                Spacer(minLength: 0)
                if !card.brand.isEmpty { CardLogo(key: card.brand, height: 24 * k).id(card.brand).transition(.scale(scale: 0.7, anchor: .bottomTrailing).combined(with: .opacity)) }
            }
        }
        .foregroundStyle(.white).padding(16 * k).frame(width: width, height: width / Self.ratio)
        .background {
            LinearGradient(colors: CardArt.tone(card.brand, model.brands), startPoint: .topLeading, endPoint: .bottomTrailing)
                .overlay { ForEach([0, 1], id: \.self) { i in Circle().fill(.white.opacity(0.07)).frame(width: (260 - 70 * CGFloat(i)) * k).offset(x: (92 + 12 * CGFloat(i)) * k, y: (-86 - 6 * CGFloat(i)) * k) } }
        }
        .clipShape(shape)
        .overlay(shape.strokeBorder(LinearGradient(colors: [.white.opacity(0.5), .white.opacity(0.08)], startPoint: .top, endPoint: .bottom), lineWidth: 0.8))
        .shadow(color: .black.opacity(0.2), radius: 7 * k, y: 4 * k)
        .accessibilityElement(children: .ignore).accessibilityLabel(Say.spoken(card))
    }
}

/// 小小的一张卡，按钮和列表里用
struct CardMark: View {
    @Environment(Model.self) private var model
    let key: String
    var height: CGFloat = 16

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: height * 0.22, style: .continuous)
        ZStack {
            LinearGradient(colors: CardArt.tone(key, model.brands), startPoint: .topLeading, endPoint: .bottomTrailing)
            if key.isEmpty { Color.black.opacity(0.35).frame(height: height * 0.2).offset(y: -height * 0.16) } else if key == "unionpay" { CardLogo(key: key, height: height) } else if CardArt.known.contains(key) || CardArt.logo(key, model.brands) != nil { CardLogo(key: key, height: height * 0.56) } else { Text(key.prefix(1)).font(.system(size: height * 0.62, weight: .semibold)).foregroundStyle(.white) }
        }
        .frame(width: height * 1.5, height: height).clipShape(shape).overlay(shape.strokeBorder(.white.opacity(0.3), lineWidth: 0.5)).accessibilityHidden(true)
    }
}

/// 小卡片加末四位。标志画得出来的，名字就不写了
struct CardTag: View {
    @Environment(Model.self) private var model
    let card: Card

    var body: some View {
        HStack(spacing: 5) {
            CardMark(key: card.brand)
            Text(card.last4.isEmpty || !CardArt.known.contains(card.brand) ? Say.card(card) : card.last4).monospacedDigit().lineLimit(1)
            // 名字和尾号都一样的，靠分组区分
            if !card.group.isEmpty, model.cards.contains(where: { $0.id != card.id && Say.card($0) == Say.card(card) }) { Text(card.group).lineLimit(1).opacity(0.7) }
        }
        .accessibilityElement(children: .ignore).accessibilityLabel(Say.spoken(card))
    }
}

/// 表单里选卡：点一下选上，再点取消
struct CardPicker: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    let value: Card.ID?, pick: (Card.ID?) -> Void

    var body: some View {
        if model.cards.isEmpty { Button { nav.addCard() } label: { HStack(spacing: 5) { GlyphView(glyph: .plus, size: 12, weight: 2); Text(T("添加银行卡")) } }.buttonStyle(Pill()) } else {
            Flow {
                ForEach(model.cards) { c in CardChip(card: c, on: c.id == value) { pick(c.id == value ? nil : c.id) } }
                Chip(title: "", glyph: .plus) { nav.addCard() }.accessibilityLabel(T("添加银行卡")).help(T("添加银行卡"))
            }
        }
    }
}

struct CardChip: View {
    @Environment(Nav.self) private var nav
    let card: Card
    var on = false
    /// 还没存过，点一下存起来
    var fresh = false
    let act: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: act) {
            HStack(spacing: 5) { CardTag(card: card); if fresh { GlyphView(glyph: .plus, size: 11, weight: 2.2) } }.font(.system(size: 13, weight: .medium)).foregroundStyle(on ? Ink.link : Ink.second)
                .padding(.init(top: 0, leading: 4, bottom: 0, trailing: 8)).frame(height: 26).background(on ? Ink.accent.opacity(0.17) : hover ? Ink.fill2 : Ink.fill, in: .capsule).contentShape(.capsule)
        }
        .buttonStyle(Press(scale: 0.92)).onHover { hover = $0 }.animation(.easeOut(duration: 0.18), value: on)
        .help(Say.spoken(card)).accessibilityAddTraits(on ? .isSelected : [])
        .contextMenu { if !fresh { Button(T("修改这张卡")) { nav.push(.card(card.id)) } } }
    }
}

/// 一张卡：新建时点“添加”才算，修改是随改随存
struct CardPage: View {
    @Environment(\.look) private var look
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(Flights.self) private var flights: Flights?
    /// 空着是新建
    let id: Card.ID?
    var onHeight: (CGFloat) -> Void = { _ in }
    private enum Field { case name, tail }
    @FocusState private var focus: Field?
    @State private var name = ""
    @State private var tail = ""
    /// 种类是自己写的
    @State private var custom = false

    var body: some View {
        if let c = id == nil ? nav.card : model.card(id) {
            Page(onHeight: onHeight) {
                PageHead(title: id == nil ? T("添加银行卡") : T("编辑"), back: leave) {
                    if id == nil { Button(T("添加"), action: save).buttonStyle(Pill(kind: .primary)).disabled(!c.isComplete).shortcut(.return) } else { AutoSaved() }
                }
            } content: {
                VStack(alignment: .leading, spacing: 0) {
                    Stand(card: c)
                    fields(c)
                    if id == nil { Text(T("只存这几样，不存完整卡号")).note12().padding(.horizontal, 14) } else { uses(c); delete(c) }
                }
            }
            .body13().foregroundStyle(Ink.text)
            .onAppear {
                tail = c.last4; fill(c)
                if id == nil { DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { focus = custom ? .name : .tail } }
            }
        }
    }

    private func fields(_ c: Card) -> some View {
        Rows {
            Line(T("种类")) {
                VStack(alignment: .trailing, spacing: 8) {
                    HStack(spacing: 3) {
                        ForEach(CardArt.known, id: \.self) { key in tile(Say.mark(key), on: c.brand == key && !custom) { CardMark(key: key, height: 20) } act: { custom = false; set { $0.brand = key; if id == nil, $0.kind == nil { $0.kind = .credit } } } }
                        tile(T("其他"), on: custom) { GlyphView(glyph: .more).foregroundStyle(custom ? Ink.link : Ink.second).frame(width: 30, height: 20) } act: { custom = true; name = ""; if id == nil { set { $0.kind = nil; $0.brand = "" } }; focus = .name }
                    }
                    if custom {
                        TextField(T("自己写，例如 PayPal"), text: $name).textFieldStyle(.plain).focused($focus, equals: .name).short(name) { name = $0 }
                            .padding(.horizontal, 10).frame(width: 178, height: 29).inputBox(focused: focus == .name).accessibilityLabel(T("种类")).onSubmit(done)
                    }
                    Segments(options: Card.Kind.allCases.map { ($0, Say.kind($0)) }, value: c.kind, tight: Say.english) { k in set { $0.kind = $0.kind == k ? nil : k } }
                }
            }
            Line(T("末四位")) {
                TextField("1234", text: $tail).textFieldStyle(.plain).multilineTextAlignment(.trailing).monospacedDigit().focused($focus, equals: .tail)
                    .padding(.horizontal, 10).frame(width: 70, height: 29).inputBox(focused: focus == .tail).accessibilityLabel(T("末四位")).onSubmit(done)
            }
            Line(T("分组")) { GroupPicker(names: model.cardGroups, value: c.group) { g, soon in set(soon: soon) { $0.group = g } } }
        }
        .onChange(of: name) { _, new in
            guard Card.safe(new) == new else { name = Card.safe(new); return }
            let brand = new.trimmingCharacters(in: .whitespaces)
            if custom, id == nil || !brand.isEmpty, brand != c.brand { set(soon: true) { $0.brand = brand } }
        }
        .onChange(of: tail) { old, new in
            // 打进来的一个数字都没有，就当没打过，别把原来的也清掉
            let digits = Card.tail(new); guard digits == new else { tail = digits.isEmpty ? old : digits; return }
            guard new != c.last4 else { return }
            // 正在改的，凑够四位再存
            if id == nil || new.count == 4 || (new.isEmpty && !c.brand.isEmpty) { set(soon: true) { $0.last4 = new } }
        }
        .onChange(of: focus) { old, _ in
            // 写完整的已经存了，没写完整的不算：离开时都照存着的显示
            guard let now = model.card(id) else { return }
            if old == .tail { tail = now.last4 }; if old == .name { fill(now) }
        }
        // 另一个窗口里改了这张卡，没在写的那几格跟着变
        .onChange(of: c) { _, new in if id != nil { if focus != .tail { tail = new.last4 }; if focus != .name { fill(new) } } }
    }

    private func fill(_ c: Card) { custom = !c.brand.isEmpty && !CardArt.known.contains(c.brand); name = custom ? c.brand : "" }

    private func tile(_ title: String, on: Bool, @ViewBuilder _ mark: () -> some View, act: @escaping () -> Void) -> some View {
        Button { Motion.run { act() } } label: { mark().padding(3).background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Ink.accent.opacity(on ? 0.17 : 0))).overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(Ink.accent, lineWidth: on ? 2 : 0)).contentShape(.rect) }
            .buttonStyle(Press(scale: 0.9)).help(title).accessibilityLabel(title).accessibilityAddTraits(on ? .isSelected : [])
    }

    /// 换了新卡，上面这份就是要去商家那边改的清单
    @ViewBuilder private func uses(_ c: Card) -> some View {
        let subs = model.subs(on: c.id), free = model.active.filter { $0.card == nil }
        Title(T("用它付的"), note: subs.isEmpty ? T("还没有") : Say.ahead(subs, today: model.today))
        if !subs.isEmpty {
            VStack(spacing: 0) { ForEach(subs) { s in Button { nav.push(.edit(s.id)) } label: { row(s) }.buttonStyle(Press()).transition(.opacity.combined(with: .offset(y: -8))) } }.padding(5).panelCard(look.card, radius: 17).padding(.bottom, 9)
        }
        if !free.isEmpty {
            Title(T("还没选卡的"), note: T("点一下，记成用这张付"))
            Flow(gap: 6, leading: true) { ForEach(free) { s in Button { model.pay(s.id, with: c.id, in: nav) } label: { HStack(spacing: 6) { BrandIcon(model.brand(s), name: s.name, size: 18); Text(s.name).lineLimit(1); GlyphView(glyph: .plus, size: 11, weight: 2) } }.buttonStyle(Pill()).transition(.scale(scale: 0.8).combined(with: .opacity)) } }
                .padding(.init(top: 0, leading: 10, bottom: 9, trailing: 10))
        }
    }

    private func row(_ s: Subscription) -> some View {
        HStack(spacing: 11) {
            BrandIcon(model.brand(s), name: s.name, size: 30)
            VStack(alignment: .leading, spacing: 1) { Text(s.name).body13(.semibold).lineLimit(1); Text(Say.line(s, today: model.today)).note12().monospacedDigit().lineLimit(1) }
            Spacer(minLength: 0)
            Text(Money.text(s.amount, s.currency)).body13(.medium).monospacedDigit()
            GlyphView(glyph: .next, size: 13).foregroundStyle(Ink.third)
        }
        .padding(.init(top: 5, leading: 8, bottom: 5, trailing: 8))
    }

    private func delete(_ c: Card) -> some View {
        HStack { Spacer(); Button(T("删除")) { ask(c) }.buttonStyle(Pill(kind: .danger)) }.padding(.top, 3)
    }

    private func ask(_ c: Card) {
        let n = model.subs.count { $0.card == c.id }
        Motion.run { nav.ask = .init(title: T("删除 %@？", Say.card(c)), text: n == 0 ? T("没有订阅在用") : T("%d 个订阅记着这张卡，删除后会空着。订阅和提醒都不受影响。", n), cat: false,
            choices: [.init(title: T("取消")) {}, .init(title: T("删除"), kind: .kill) { model.delete(card: c.id, in: nav) }]) }
    }

    private func set(soon: Bool = false, _ change: (inout Card) -> Void) {
        if let id { model.change(card: id, soon: soon, change) } else if var c = nav.card { change(&c); Motion.run { nav.card = c } }
    }
    private func done() { if id == nil { save() } else { focus = nil } }
    private func save() { model.addCard(in: nav) }
    private func leave() { if let c = model.card(id) { flights?.home(c) }; nav.pop() }
}

/// 放大的一张卡，猫趴在上沿看着。指针在哪边，就往哪边轻轻歪一点
struct Stand: View {
    static let width: CGFloat = 236
    /// 在管理窗口右半边里的位置，卡从列表飞过来时要先知道
    static func place(in room: CGFloat, cat: Bool) -> CGRect { CGRect(x: (room - width) / 2, y: 53 + top(cat), width: width, height: width / CardFace.ratio) }
    private static func top(_ cat: Bool) -> CGFloat { cat ? 70 : 8 }
    @Environment(Model.self) private var model
    @Environment(Flights.self) private var flights: Flights?
    let card: Card
    @State private var lean = CGPoint.zero
    @State private var up = false

    var body: some View {
        let cat = model.settings.showCat, height = Self.width / CardFace.ratio
        CardFace(card: card, width: Self.width).modifier(Landing(id: card.id)).onGeometryChange(for: CGRect.self) { $0.frame(in: .named("stage")) } action: { flights?.stand = $0 }
            .overlay { RadialGradient(colors: [.white.opacity(0.28), .clear], center: UnitPoint(x: 0.5 + lean.x / 2, y: 0.5 + lean.y / 2), startRadius: 0, endRadius: 120).opacity(lean == .zero ? 0 : 1).clipShape(.rect(cornerRadius: 15, style: .continuous)).allowsHitTesting(false) }
            .overlay(alignment: .top) { if cat { Paws(coat: model.settings.coat).offset(y: up ? 0 : 14).opacity(up ? 1 : 0) } }
            .rotation3DEffect(.degrees(lean.y * -8), axis: (x: 1, y: 0, z: 0), perspective: 0.5).rotation3DEffect(.degrees(lean.x * 9), axis: (x: 0, y: 1, z: 0), perspective: 0.5)
            .background(alignment: .top) { if cat { Cat(coat: model.settings.coat, pose: card.isComplete ? .joy : .awake, part: .head).frame(width: Paws.head.width, height: Paws.head.height).offset(y: up ? -Paws.rise : 10).opacity(up ? 1 : 0) } }
            .onContinuousHover { phase in
                guard !Motion.calm else { return }
                withAnimation(.spring(response: 0.3, dampingFraction: 0.8)) { if case .active(let p) = phase { lean = CGPoint(x: p.x / Self.width * 2 - 1, y: p.y / height * 2 - 1) } else { lean = .zero } }
            }
            .padding(.init(top: Self.top(cat), leading: 0, bottom: 18, trailing: 0)).frame(maxWidth: .infinity)
            .onAppear { withAnimation(Motion.pop.swiftUI.delay(0.3)) { up = true } }
    }
}

/// 管理窗口里的“银行卡”：一组一组摆开，下面写着谁在用、要扣多少
struct CardsPane: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav

    var body: some View {
        let cards = model.cards, groups = model.cardGroups
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Text(T("银行卡")).font(.system(size: 15, weight: .semibold)).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                if !cards.isEmpty { add }
            }
            .padding(.init(top: 15, leading: 20, bottom: 6, trailing: 16)).frame(minHeight: 48)
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if cards.isEmpty {
                        VStack(spacing: 14) { Stand(card: Card()); Text(T("常用的卡记在这里，加订阅时点一下就选好")).body13().foregroundStyle(Ink.second); add }.frame(maxWidth: .infinity).padding(.top, 26).transition(.opacity)
                    }
                    ForEach(groups + [""], id: \.self) { g in
                        let list = cards.filter { $0.group == g }
                        if !list.isEmpty {
                            if !groups.isEmpty { GroupHead(name: g, note: "", dissolving: T("解散分组，卡保留"), rename: { model.rename(cardGroup: g, to: $0) }, dissolve: { model.dissolve(cardGroup: g, in: nav) }).padding(.leading, -8) }
                            LazyVGrid(columns: [GridItem(.adaptive(minimum: Spot.width, maximum: Spot.width), spacing: 12)], alignment: .leading, spacing: 18) { ForEach(list) { Spot(card: $0).transition(.scale(scale: 0.9).combined(with: .opacity)) } }.padding(.bottom, 10)
                        }
                    }
                }
                .padding(.init(top: 6, leading: 20, bottom: 20, trailing: 20))
            }
            .scrollIndicators(.never).scrollBounceBehavior(.basedOnSize)
        }
        .foregroundStyle(Ink.text)
    }

    private var add: some View { Button { nav.addCard() } label: { HStack(spacing: 5) { GlyphView(glyph: .plus, size: 13, weight: 2); Text(T("添加")) } }.buttonStyle(Pill(kind: .primary)).shortcut("n") }

    private struct Spot: View {
        static let width: CGFloat = 174
        @Environment(Model.self) private var model
        @Environment(Nav.self) private var nav
        @Environment(Flights.self) private var flights: Flights?
        let card: Card
        @State private var hover = false

        var body: some View {
            let subs = model.subs(on: card.id)
            Button { flights?.out(card, cat: model.settings.showCat); nav.push(.card(card.id)) } label: {
                VStack(alignment: .leading, spacing: 9) {
                    CardFace(card: card, width: Self.width).modifier(TakeOff(id: card.id)).offset(y: hover && !Motion.calm ? -4 : 0)
                    VStack(alignment: .leading, spacing: 1) {
                        if subs.isEmpty { Text(T("没有订阅在用")).note12() } else { Text(T("%d 个订阅", subs.count)).body13(.medium); Text(Say.ahead(subs, today: model.today)).note12() }
                    }
                    .monospacedDigit().lineLimit(1).padding(.horizontal, 4)
                }
            }
            .buttonStyle(Press()).onHover { h in Motion.run(Motion.pop) { hover = h } }
        }
    }
}
