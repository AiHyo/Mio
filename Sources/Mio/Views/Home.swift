import AppKit
import MioCore
import SwiftUI

/// 面板首页：订阅和邮件两页
struct HomePage: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(Flights.self) private var flights: Flights?
    @Environment(\.openPane) private var openPane
    let onHeight: (CGFloat) -> Void
    @Namespace private var space
    @State private var slide: CGFloat = 1

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                Segments(options: [(Tab.subs, T("订阅")), (.mail, T("邮件"))], value: model.tab, badge: [.mail: model.mail.stuck ? "!" : Segments<Tab>.count(model.mail.unread.count)]) { tab in slide = tab == .mail ? 1 : -1; model.tab = tab }
                Spacer(minLength: 0)
                if model.tab == .subs {
                    Button { nav.add() } label: { GlyphView(glyph: .plus) }.buttonStyle(RoundButton(primary: true)).shortcut("n").accessibilityLabel(T("添加订阅")).help(T("添加订阅"))
                }
                Button { openPane(model.tab == .subs ? nil : .mail) } label: { GlyphView(glyph: .tune) }.buttonStyle(RoundButton()).keyboardShortcut(",").accessibilityLabel(T("设置")).help(T("设置"))
            }
            .padding(.init(top: 12, leading: 12, bottom: 6, trailing: 12)).frame(minHeight: 48)

            ScrollViewReader { reader in
                ScrollView {
                    VStack(spacing: 0) {
                        Hero().zIndex(2)
                        ZStack(alignment: .top) {
                            if model.tab == .subs { SubsList(space: space).transition(shift(-1)) } else { MailList().transition(shift(1)) }
                        }
                    }
                    .padding(.init(top: 0, leading: 12, bottom: 12, trailing: 12))
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { onHeight($0 + 48) }
                }
                .scrollIndicators(.never).scrollBounceBehavior(.basedOnSize)
                .onChange(of: model.revealed) { _, id in if let id { withAnimation(Motion.base.swiftUI) { reader.scrollTo(id, anchor: .center) } } }
            }
        }
    }

    private func shift(_ side: CGFloat) -> AnyTransition { .offset(x: 46 * side).combined(with: .opacity) }
}

/// 最上面的大数字和猫
struct Hero: View {
    @Environment(Model.self) private var model
    @State private var cat = CatLink()
    @GestureState private var touch: CGFloat?

    var body: some View {
        let t = text
        ZStack(alignment: .topLeading) {
            VStack(alignment: .leading, spacing: 0) {
                Text(t.0).body13().foregroundStyle(Ink.second)
                Rolling(text: t.1, size: 30, weight: .semibold, room: PanelMetrics.width - 24 - 10 - (model.settings.showCat ? 112 : 10)).frame(height: 36)
                t.2.font(.system(size: 12)).foregroundStyle(Ink.second).monospacedDigit().padding(.top, 2).lineLimit(1)
            }
            .padding(.init(top: 9, leading: 10, bottom: 0, trailing: model.settings.showCat ? 112 : 10)).frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
        }
        .frame(height: 98, alignment: .top)
        .overlay(alignment: .bottomTrailing) {
            if model.settings.showCat {
                Cat(coat: model.settings.coat, pose: pose, link: cat).frame(width: 104, height: CatNSView.height(width: 104)).contentShape(.rect)
                    .gesture(DragGesture(minimumDistance: 0).updating($touch) { drag, x, _ in x = drag.startLocation.x }).onChange(of: touch) { _, x in if let x { cat.view?.pet(from: x < 48 ? -1 : 1) } }
                    .onHover { if $0 { cat.view?.peek() } }.offset(y: 4)
                    .accessibilityElement().accessibilityLabel(T("摸摸猫")).accessibilityAddTraits(.isButton).accessibilityAction { cat.view?.pet() }
            }
        }
        .onContinuousHover(coordinateSpace: .named("stage")) { phase in if case .active(let p) = phase { cat.look(p) } }
        .onChange(of: model.gaze) { _, p in if let p { cat.look(p) } }
    }

    private var pose: Pose {
        if model.joyful { return .joy }
        if model.tab == .subs { return !model.subs.isEmpty && model.due.isEmpty ? .sleep : .awake }
        switch model.mail.state { case .off, .locked: return .awake; case .broken: return .sad; default: return model.mail.unread.isEmpty ? .sleep : .mail }
    }

    private var text: (String, String, Text) {
        if model.tab == .subs {
            guard !model.active.isEmpty else { return (T("订阅"), T("还没有"), Text(T("记下第一个，扣款前会提醒你"))) }
            let totals = Ledger.upcoming(model.active, today: model.today), first = totals.first.map { Money.text($0.amount, $0.currency) } ?? Money.text(0, model.usualCurrency)
            guard totals.count > 1 else { return (T("未来 30 天"), first, Text(T("共 %d 个订阅", model.active.count))) }
            let rest = totals.dropFirst().map { Money.text($0.amount, $0.currency) }.joined(separator: T("、"))
            return (T("未来 30 天"), first, Text("\(T("另有")) \(Text(rest).font(.system(size: 13, weight: .semibold)).foregroundStyle(Ink.text))"))
        }
        let n = model.mail.unread.count
        switch model.mail.state {
        case .off: return ("Gmail", T("还没连接"), Text(T("连上后，新邮件一到就提醒你")))
        case .broken: return ("Gmail", T("没连上"), Text(T("密码失效了，重新填一次就好")))
        case .locked: return ("Gmail", T("要你允许一下"), Text(T("更新后，密码要重新允许读取")))
        case .connecting: return ("Gmail", n > 0 ? T("%d 封未读", n) : T("都看完了"), Text(T("正在连接…")))
        case .offline: return ("Gmail", n > 0 ? T("%d 封未读", n) : T("都看完了"), Text(T("网络断开了，恢复后自动补上")))
        case .live: return ("Gmail", n > 0 ? T("%d 封未读", n) : T("都看完了"), Text(T("实时接收中")))
        }
    }
}

extension CatLink {
    /// 指针在面板里的位置，换算成猫自己的坐标
    func look(_ p: CGPoint) { if let v = view { let f = v.stageFrame; v.follow(CGPoint(x: p.x - f.minX, y: p.y - f.minY)) } }
}

extension CatNSView {
    /// 在面板里的位置（左上角为原点）
    var stageFrame: CGRect {
        guard let content = window?.contentView else { return .zero }
        let f = convert(bounds, to: content), top = content.isFlipped ? f.minY : content.bounds.height - f.maxY
        return CGRect(x: f.minX - PanelMetrics.side, y: top, width: f.width, height: f.height)
    }
}

// MARK: 订阅

struct SubsList: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(\.openPane) private var openPane
    let space: Namespace.ID

    var body: some View {
        let all = model.active, due = all.filter { $0.status(on: model.today).isDue }, rest = all.filter { !$0.status(on: model.today).isDue }
        let near = rest.filter { $0.coming(from: model.today).day - model.today < 30 }, far = rest.filter { $0.coming(from: model.today).day - model.today >= 30 }
        VStack(spacing: 8) {
            if model.subs.isEmpty {
                Button { nav.add() } label: { HStack(spacing: 5) { GlyphView(glyph: .plus, size: 13, weight: 2); Text(T("添加订阅")) } }.buttonStyle(Pill(kind: .primary, wide: true)).padding(12).panelCard()
            } else {
                ForEach(due) { DueCard(sub: $0, space: space).id($0.id).transition(.asymmetric(insertion: .offset(y: -10).combined(with: .scale(scale: 0.97)).combined(with: .opacity), removal: .scale(scale: 0.95).combined(with: .opacity))) }
                if UpdateCard.needed(model) { UpdateCard().transition(.offset(y: -10).combined(with: .opacity)) }
                if SetupCard.needed(model) { SetupCard().transition(.offset(y: -10).combined(with: .opacity)) }
                if !near.isEmpty { Listing(title: T("接下来"), items: near, space: space) }
                if !far.isEmpty { Listing(title: T("30 天以后"), items: far, space: space) }
                Button { openPane(.subs) } label: {
                    HStack(spacing: 3) { Text(model.ended.isEmpty ? T("管理全部订阅") : T("管理全部，含已退订 %d 个", model.ended.count)); GlyphView(glyph: .next, size: 13) }
                        .body13(.medium).monospacedDigit().foregroundStyle(Ink.second).frame(maxWidth: .infinity).frame(height: 38)
                }
                .buttonStyle(HoverBar())
            }
        }
        .foregroundStyle(Ink.text)
    }

    private struct Listing: View {
        @Environment(Model.self) private var model
        let title: String
        let items: [Subscription]
        let space: Namespace.ID
        @State private var hover: UUID?
        @Namespace private var glide

        var body: some View {
            VStack(alignment: .leading, spacing: 0) {
                Text(title).font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.second).padding(.init(top: 6, leading: 9, bottom: 4, trailing: 9)).accessibilityAddTraits(.isHeader)
                ForEach(items) { s in
                    SubRow(sub: s, space: space).id(s.id)
                        .background { if lit == s.id { RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Ink.fill).matchedGeometryEffect(id: "glide", in: glide) } }
                        .onHover { on in withAnimation(Self.slide) { if on { hover = s.id; model.cursor = nil } else if hover == s.id { hover = nil } } }
                        .transition(.offset(y: -10).combined(with: .opacity))
                }
            }
            .padding(5).frame(maxWidth: .infinity, alignment: .leading).panelCard()
            .animation(Self.slide, value: model.cursor)
        }

        private static let slide = Animation.spring(response: 0.26, dampingFraction: 0.9)
        /// 键盘选中的优先，动了鼠标就听鼠标的
        private var lit: UUID? { model.cursor ?? hover }
    }
}

/// 有新版了。点了叉，这一版就不再提，设置里还能更新
private struct UpdateCard: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav

    static func needed(_ m: Model) -> Bool { m.updater.found != nil && m.updater.found != m.updater.hushed }

    var body: some View {
        HStack(spacing: 11) {
            GlyphView(glyph: .load, size: 18).foregroundStyle(Ink.second).frame(width: 34, height: 34).background(Ink.fill, in: .rect(cornerRadius: 10, style: .continuous))
            VStack(alignment: .leading, spacing: 1) { Text(T("Mio 有新版 %@", model.updater.found ?? "")).body13(.semibold); Text(T("装好后自己重新打开")).note12().fixedSize(horizontal: false, vertical: true) }
            Spacer(minLength: 0)
            UpdateButton(kind: .card)
            if model.updater.state == .idle { Button { Motion.run { model.updater.hush() } } label: { GlyphView(glyph: .close, size: 12) }.buttonStyle(RoundButton(size: 22)).accessibilityLabel(T("这一版不再提示")) }
        }
        .padding(.init(top: 11, leading: 14, bottom: 11, trailing: 10)).frame(maxWidth: .infinity, alignment: .leading).panelCard()
    }
}

/// 没新版时是“检查更新”，有新版时是“更新”，装的时候写着百分之几
struct UpdateButton: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    var kind = Pill.Kind.plain

    var body: some View {
        let u = model.updater
        Button { Task { if let word = await u.found == nil ? u.check() : u.install() { nav.say(word) } } } label: {
            switch u.state {
            case .idle: Text(u.found == nil ? T("检查更新") : T("更新"))
            case .checking: Text(T("正在检查…"))
            case .working(let part): Text(T("正在更新 %d%%", Int(part * 100))).monospacedDigit()
            }
        }
        .buttonStyle(Pill(kind: kind)).disabled(u.state != .idle)
    }
}

/// 让提醒靠得住的两件事，都弄好了、或者点了叉，就不再出现
private struct SetupCard: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav

    static func needed(_ m: Model) -> Bool { !m.settings.setupSeen && (m.notes == .denied || m.notes == .unasked || m.login == false) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(T("让提醒更可靠")).font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.second).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                Button { Motion.run { model.set { $0.setupSeen = true } } } label: { GlyphView(glyph: .close, size: 12) }.buttonStyle(RoundButton(size: 22)).accessibilityLabel(T("不再提示"))
            }
            .padding(.init(top: 3, leading: 9, bottom: 1, trailing: 3))
            if model.notes == .denied || model.notes == .unasked {
                row(.bell, T("允许系统通知"), model.settings.noteStyle == .system ? T("没打开，现在由猫来送") : T("Mio 没开着时，由它提醒你")) { model.openNotes() }
            }
            if model.login == false { row(.toggle, T("登录时打开 Mio"), T("重启电脑后不用自己开")) { if let problem = model.openLogin() { nav.say(problem) } } }
        }
        .padding(5).frame(maxWidth: .infinity, alignment: .leading).panelCard()
    }

    private func row(_ glyph: Glyph, _ title: String, _ note: String, _ act: @escaping () -> Void) -> some View {
        HStack(spacing: 11) {
            GlyphView(glyph: glyph, size: 18).foregroundStyle(Ink.second).frame(width: 34, height: 34).background(Ink.fill, in: .rect(cornerRadius: 10, style: .continuous))
            VStack(alignment: .leading, spacing: 1) { Text(title).body13(.semibold); Text(note).note12().fixedSize(horizontal: false, vertical: true) }
            Spacer(minLength: 0)
            Button(T("去打开"), action: act).buttonStyle(Pill(kind: .card)).accessibilityLabel("\(T("去打开")) \(title)")
        }
        .padding(.init(top: 6, leading: 9, bottom: 6, trailing: 8)).transition(.opacity.combined(with: .scale(scale: 0.97)))
    }
}

struct HoverBar: ButtonStyle {
    @State private var hover = false
    func makeBody(configuration c: Configuration) -> some View {
        c.label.background(hover ? Ink.fill2 : Ink.fill, in: .capsule).contentShape(.capsule).scaleEffect(c.isPressed ? 0.98 : 1).animation(Motion.pop.swiftUI, value: c.isPressed).animation(.easeOut(duration: 0.15), value: hover).onHover { hover = $0 }
    }
}

/// 快扣款的卡片
struct DueCard: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(Flights.self) private var flights: Flights?
    let sub: Subscription
    let space: Namespace.ID
    /// 猫盖的章：橙色是知道了，绿色是已付
    @State private var stamp: Color?
    @State private var hover = false

    var body: some View {
        let charge = sub.next(from: model.today)
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                BrandIcon(model.brand(sub), name: sub.name, size: 42).modifier(TakeOff(id: sub.id)).matchedGeometryEffect(id: sub.id, in: space)
                VStack(alignment: .leading, spacing: 1) {
                    Text(sub.name).body13(.semibold).lineLimit(1)
                    Text(charge.trialEnd ? T("%@试用到期", Say.relative(charge.day - model.today)) : T("%@扣款", Say.relative(charge.day - model.today))).body13(.semibold).foregroundStyle(Ink.hot)
                }
                Spacer(minLength: 0)
                VStack(alignment: .trailing, spacing: 1) {
                    Text(Money.text(sub.amount, sub.currency)).body13(.semibold).monospacedDigit()
                    HStack(spacing: 5) {
                        Text(charge.trialEnd ? T("到期后%@", Say.every(sub.cycle)) : Say.every(sub.cycle))
                        if let c = model.card(sub.card) { CardMark(key: c.brand, height: 11).help(Say.spoken(c)); if !c.last4.isEmpty { Text(c.last4).monospacedDigit() } }
                    }
                    .note12()
                }
                .padding(.trailing, 21).opacity(stamp != nil ? 0 : 1).animation(.easeOut(duration: 0.1), value: stamp)
            }
            HStack(spacing: 7) {
                Button { press(Ink.orange) { model.handle(sub.id, in: nav) } } label: { HStack(spacing: 5) { GlyphView(glyph: .check, size: 13, weight: 2); Text(T("知道了")) } }.buttonStyle(Pill(kind: .card))
                if !charge.trialEnd { Button(T("已付")) { press(Ink.ok) { model.pay(sub.id, due: charge.day, in: nav) } }.buttonStyle(Pill(kind: .card)).help(T("自己付过了，这期不再提醒")) }
                if let snooze = sub.snooze, snooze.due == charge.day, snooze.until > Now.date {
                    Text(T("%@ %@ 再提醒", Say.relative(Day(snooze.until, in: .current) - model.today), Say.clock(snooze.until))).note12().monospacedDigit().padding(.leading, 4)
                } else {
                    LaterMenu(options: model.plan.laterOptions(charge, now: Now.date)) { model.snooze(sub.id, until: $0, in: nav) }
                }
                Spacer(minLength: 0)
                HStack(spacing: 2) { Text(T("编辑")); GlyphView(glyph: .next, size: 13).offset(x: hover ? 3 : 0) }.body13().foregroundStyle(hover ? Ink.text : Ink.second).padding(.trailing, 2)
            }
        }
        .padding(.init(top: 11, leading: 12, bottom: 11, trailing: 12))
        .panelCard(Ink.due)
        .overlay(alignment: .trailing) {
            if let stamp { GlyphView(glyph: .paw, size: 74).foregroundStyle(stamp).rotationEffect(.degrees(-14)).padding(.trailing, 20).transition(.scale(scale: 2.1).combined(with: .opacity)) }
        }
        .overlay { if model.cursor == sub.id { RoundedRectangle(cornerRadius: 19, style: .continuous).strokeBorder(Ink.accent.opacity(0.55), lineWidth: 2.5) } }
        .contentShape(.rect(cornerRadius: 19)).onTapGesture(perform: open)
        .onHover { h in withAnimation(Motion.base.swiftUI) { hover = h } }
        .accessibilityElement(children: .contain).accessibilityAction(named: T("编辑 %@", sub.name), open)
    }

    private func open() { flights?.out(sub, model.brand(sub)); nav.push(.edit(sub.id)) }

    private func press(_ color: Color, then act: @escaping () -> Void) {
        guard stamp == nil else { return }
        Motion.run(Motion.pop) { stamp = color }
        DispatchQueue.main.asyncAfter(deadline: .now() + (Motion.calm ? 0.1 : 0.33), execute: act)
    }
}

/// “稍后”按钮和它的选项。没有来得及的选项就不显示。
struct LaterMenu: View {
    let options: [(Later, Date)]
    let pick: (Date) -> Void

    var body: some View {
        if !options.isEmpty {
            Menu {
                ForEach(options, id: \.0) { kind, date in Button(kind == .twoHours ? T("2 小时后（%@）", Say.clock(date)) : T("明天 %@", Say.clock(date))) { pick(date) } }
            } label: { HStack(spacing: 5) { Text(T("稍后")); GlyphView(glyph: .down, size: 13, weight: 2) } }
            .menuStyle(.button).buttonStyle(Pill(kind: .card)).menuIndicator(.hidden).fixedSize()
        }
    }
}

struct SubRow: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(Flights.self) private var flights: Flights?
    let sub: Subscription
    let space: Namespace.ID
    @State private var hover = false
    @State private var stamped = false
    /// 金额和箭头有多宽、“已付”有多宽：按钮盖在这一行上面，要知道摆在哪、给名字留多少
    @State private var tail: CGFloat = 60
    @State private var pill: CGFloat = 52

    var body: some View {
        let due = sub.payable(on: model.today), shown = due != nil && (hover || stamped || model.cursor == sub.id)
        Button { flights?.out(sub, model.brand(sub)); nav.push(.edit(sub.id)) } label: {
            HStack(spacing: 11) {
                BrandIcon(model.brand(sub), name: sub.name).modifier(TakeOff(id: sub.id)).matchedGeometryEffect(id: sub.id, in: space)
                VStack(alignment: .leading, spacing: 1) {
                    Text(sub.name).body13(.semibold).lineLimit(1)
                    HStack(spacing: 4) {
                        if case .paid = sub.status(on: model.today) { GlyphView(glyph: .check, size: 11, weight: 2.4).foregroundStyle(Ink.ok) }
                        Text(Say.line(sub, today: model.today)).note12().monospacedDigit().lineLimit(1).minimumScaleFactor(0.85)
                    }
                }
                .padding(.trailing, shown ? pill + 4 : 0)
                Spacer(minLength: 0)
                HStack(spacing: 7) {
                    Text(Money.text(sub.amount, sub.currency)).body13(.medium).monospacedDigit()
                    GlyphView(glyph: .next, size: 13).foregroundStyle(hover ? Ink.second : Ink.third).offset(x: hover ? 3 : 0)
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { tail = $0 }
            }
            .padding(.init(top: 6, leading: 9, bottom: 6, trailing: 8))
        }
        .buttonStyle(Press())
        .overlay(alignment: .trailing) {
            ZStack {
                if stamped { GlyphView(glyph: .paw, size: 34).foregroundStyle(Ink.ok).rotationEffect(.degrees(-14)).transition(.scale(scale: 2.1).combined(with: .opacity)) } else if shown, let due {
                    Button(T("已付")) { pay(due) }.buttonStyle(Pill(kind: .card)).help(T("自己付过了，这期不再提醒"))
                        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { pill = $0 }
                        .transition(.scale(scale: 0.8, anchor: .trailing).combined(with: .opacity))
                }
            }
            .padding(.trailing, tail + 8 + 11)
        }
        .onHover { h in withAnimation(Motion.base.swiftUI) { hover = h } }
    }

    /// 猫先盖个章再挪走。这半秒里再点也不算，免得连点两下标到补上来的下一行
    private func pay(_ due: Charge) {
        guard !stamped else { return }
        Motion.run(Motion.pop) { stamped = true }
        DispatchQueue.main.asyncAfter(deadline: .now() + (Motion.calm ? 0.1 : 0.42)) { model.pay(sub.id, due: due.day, in: nav); stamped = false }
    }
}
