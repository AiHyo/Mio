import MioCore
import SwiftUI

extension Pane {
    var title: String { switch self { case .subs: T("订阅"); case .cards: T("银行卡"); case .mail: T("邮箱"); case .remind: T("提醒"); case .look: T("外观"); case .general: T("通用") } }
    var glyph: Glyph { switch self { case .subs: .again; case .cards: .card; case .mail: .mail; case .remind: .bell; case .look: .paw; case .general: .toggle } }
    var tone: Color { switch self { case .subs: Color(hex: 0x0A6CF0); case .cards: Color(hex: 0x7A5BDB); case .mail: Color(hex: 0x1A9BD7); case .remind: Color(hex: 0xE5484D); case .look: Color(hex: 0xEE8A2C); case .general: Color(hex: 0x7A838C) } }
}

@Observable final class ManageStage { var pane = Pane.subs; var ended = false; var search = "" }

/// 管理窗口：左边是目录，右边是内容。编辑、新建和面板里是同一套页面。
struct ManageView: View {
    let model: Model
    let stage: ManageStage
    let service: Service
    @State private var flights = Flights()

    var body: some View {
        let nav = model.window
        HStack(spacing: 0) {
            Sidebar(stage: stage, nav: nav)
            ZStack(alignment: .top) {
                PaneView(stage: stage, service: service).coordinateSpace(.named("home")).modifier(Under(covered: !nav.pages.isEmpty))
                ForEach(Array(nav.pages.enumerated()), id: \.element) { i, page in
                    content(page).frame(maxWidth: .infinity, maxHeight: .infinity).modifier(Under(covered: i < nav.pages.count - 1)).zIndex(Double(i + 1)).transition(.page)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).clipped()
            .overlay(alignment: .topLeading) { FlightLayer(flights: flights) }.coordinateSpace(.named("stage"))
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { flights.room = $0 }
        }
        .overlay(alignment: .bottom) { if let t = nav.toast { ToastView(toast: t, nav: nav).id(t.id) } }
        .overlay { if let a = nav.ask { AskView(ask: a, nav: nav, centered: true).id(a.id).transition(.opacity) } }
        .id(model.settings.language)
        .background(Ink.window).ignoresSafeArea()
        .environment(model).environment(nav).environment(flights).environment(\.look, .window).spoken()
        .onAppear { flights.big = CGRect(x: 24, y: 58, width: 58, height: 58); flights.visible = CGRect(x: 0, y: 84, width: 900, height: 2000) }
    }

    @ViewBuilder private func content(_ page: Nav.Page) -> some View {
        switch page {
        case .add: AddPage()
        case .new: NewPage()
        case .found: FoundPage()
        case .card(let id): CardPage(id: id)
        case .letter: EmptyView()
        case .edit(let id): EditPage(id: id, leave: { if let s = model.sub(id) { flights.home(s, model.brand(s)) }; model.window.pop() })
        }
    }

    private struct Sidebar: View {
        let stage: ManageStage, nav: Nav
        @Namespace private var space
        var body: some View {
            VStack(spacing: 2) {
                ForEach(Pane.allCases, id: \.self) { p in
                    Button { Motion.run { stage.pane = p; nav.clear() } } label: {
                        HStack(spacing: 10) {
                            GlyphView(glyph: p.glyph, size: 14).foregroundStyle(.white).frame(width: 22, height: 22).background(LinearGradient(colors: [p.tone.mix(with: .white, by: 0.2), p.tone], startPoint: .top, endPoint: .bottom), in: .rect(cornerRadius: 7, style: .continuous))
                            Text(p.title).body13(.medium)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 8).frame(height: 34)
                        .background { if stage.pane == p { RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Ink.fill2).matchedGeometryEffect(id: "nav", in: space) } }
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain).accessibilityAddTraits(stage.pane == p ? .isSelected : [])
                }
                Spacer(minLength: 0)
            }
            .foregroundStyle(Ink.text).padding(.init(top: 46, leading: 8, bottom: 14, trailing: 8)).frame(width: 170)
            .background(Ink.group.opacity(0.72), in: .rect(cornerRadius: 19, style: .continuous)).overlay(RoundedRectangle(cornerRadius: 19, style: .continuous).strokeBorder(Ink.line, lineWidth: 0.5)).shadow(color: .black.opacity(0.05), radius: 6, y: 2)
            .padding(.init(top: 8, leading: 8, bottom: 8, trailing: 0))
        }
    }
}

struct PaneView: View {
    let stage: ManageStage, service: Service
    var body: some View {
        ZStack(alignment: .top) {
            Group {
                switch stage.pane {
                case .subs: SubsPane(stage: stage)
                case .cards: CardsPane()
                case .mail: MailPane(service: service)
                case .remind: RemindPane(service: service)
                case .look: LookPane()
                case .general: GeneralPane(service: service)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .id(stage.pane).transition(.asymmetric(insertion: .offset(y: Motion.calm ? 0 : 16).combined(with: .opacity), removal: .opacity.animation(.easeOut(duration: 0.11))))
        }
    }
}

// MARK: 订阅

private struct SubsPane: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Bindable var stage: ManageStage
    @FocusState private var searching: Bool

    var body: some View {
        let all = stage.ended ? model.ended : model.active, q = stage.search.trimmingCharacters(in: .whitespaces)
        let found = q.isEmpty ? all : all.filter { s in ([s.name, s.group] + (model.card(s.card).map { [$0.brand, Say.card($0), Say.spoken($0)] } ?? [])).contains { $0.localizedCaseInsensitiveContains(q) } }
        let groups = model.groups.filter { g in found.contains { $0.group == g } } + (found.contains { $0.group.isEmpty } ? [""] : [])
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Text(T("订阅")).font(.system(size: 15, weight: .semibold)).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                HStack(spacing: 7) {
                    GlyphView(glyph: .find, size: 14).foregroundStyle(Ink.second)
                    TextField(T("搜索"), text: $stage.search).textFieldStyle(.plain).body13().focused($searching).onExitCommand { stage.search = ""; searching = false }.accessibilityLabel(T("搜索订阅"))
                }
                .padding(.horizontal, 10).frame(width: 178, height: 30).inputBox(focused: searching, radius: 15)
                Button { nav.push(.add) } label: { HStack(spacing: 5) { GlyphView(glyph: .plus, size: 13, weight: 2); Text(T("添加")) } }.buttonStyle(Pill(kind: .primary)).shortcut("n")
            }
            .padding(.init(top: 15, leading: 20, bottom: 6, trailing: 16)).frame(minHeight: 48)
            HStack(spacing: 10) {
                Segments(options: [(false, T("使用中")), (true, T("已退订"))], value: stage.ended, badge: [false: Segments<Bool>.count(model.active.count), true: Segments<Bool>.count(model.ended.count)]) { stage.ended = $0 }
                Spacer(minLength: 0)
                if !all.isEmpty { Text(stage.ended ? T("一年少花 %@", Say.total(Ledger.yearly(all))) : T("一年约 %@", Say.total(Ledger.yearly(all)))).note12().monospacedDigit() }
            }
            .padding(.init(top: 2, leading: 20, bottom: 6, trailing: 20))
            ScrollViewReader { reader in
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(groups, id: \.self) { g in GroupList(name: g, items: found.filter { $0.group == g }, ended: stage.ended).transition(.opacity) }
                        if found.isEmpty {
                            VStack(spacing: 12) {
                                if model.settings.showCat { Cat(coat: model.settings.coat, pose: q.isEmpty ? .sleep : .sad).frame(width: 116, height: CatNSView.height(width: 116)) }
                                Text(!q.isEmpty ? T("没有找到") : stage.ended ? T("退订的会放在这里，随时能恢复") : T("还没有订阅")).body13().foregroundStyle(Ink.second)
                            }
                            .frame(maxWidth: .infinity).padding(.vertical, 46)
                        }
                    }
                    .padding(.init(top: 6, leading: 20, bottom: 20, trailing: 20))
                }
                .scrollIndicators(.never).scrollBounceBehavior(.basedOnSize)
                .onChange(of: model.revealed) { _, id in if let id { withAnimation(Motion.base.swiftUI) { reader.scrollTo(id, anchor: .center) } } }
            }
        }
        .foregroundStyle(Ink.text)
    }

    private struct GroupList: View {
        @Environment(Model.self) private var model
        @Environment(Nav.self) private var nav
        let name: String, items: [Subscription], ended: Bool
        @State private var hover: UUID?
        @Namespace private var glide

        var body: some View {
            GroupHead(name: name, note: T("一年 %@", Say.total(Ledger.yearly(items))), menu: !ended, dissolving: T("解散分组，订阅保留"), rename: { model.rename(group: name, to: $0) }, dissolve: { model.dissolve(group: name, in: nav) })
            VStack(spacing: 0) {
                ForEach(items) { s in
                    WideRow(sub: s).id(s.id)
                        .background { if hover == s.id { RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Ink.fill).matchedGeometryEffect(id: "glide", in: glide) } }
                        .onHover { on in withAnimation(.spring(response: 0.26, dampingFraction: 0.9)) { if on { hover = s.id } else if hover == s.id { hover = nil } } }
                }
            }
            .padding(5).panelCard(Ink.group)
        }
    }

    private struct WideRow: View {
        @Environment(Model.self) private var model
        @Environment(Nav.self) private var nav
        @Environment(Flights.self) private var flights: Flights?
        let sub: Subscription
        @State private var hover = false

        var body: some View {
            Button { if sub.ended == nil { flights?.out(sub, model.brand(sub)) }; nav.push(.edit(sub.id)) } label: {
                HStack(spacing: 11) {
                    BrandIcon(model.brand(sub), name: sub.name).grayscale(sub.ended == nil ? 0 : 1).opacity(sub.ended == nil ? 1 : 0.62).modifier(TakeOff(id: sub.id))
                    VStack(alignment: .leading, spacing: 1) { Text(sub.name).body13(.semibold).lineLimit(1); note.monospacedDigit().lineLimit(1) }
                    Spacer(minLength: 0)
                    Group { if let c = model.card(sub.card) { CardTag(card: c) } }.body13().foregroundStyle(Ink.second).frame(width: 112, alignment: .leading)
                    Text(Money.text(sub.amount, sub.currency)).body13(.medium).monospacedDigit().frame(minWidth: 72, alignment: .trailing)
                    GlyphView(glyph: .next, size: 13).foregroundStyle(hover ? Ink.second : Ink.third).offset(x: hover ? 3 : 0).padding(.leading, -4)
                }
                .padding(.init(top: 6, leading: 9, bottom: 6, trailing: 8))
            }
            .buttonStyle(Press()).onHover { h in withAnimation(Motion.base.swiftUI) { hover = h } }
        }

        private var note: Text {
            if let day = sub.ended { return Text(T("%@退订", Say.date(day, from: model.today))).font(.system(size: 12)).foregroundStyle(Ink.second) }
            let due = sub.status(on: model.today).isDue
            return Text(Say.line(sub, today: model.today)).font(.system(size: 12, weight: due ? .semibold : .regular)).foregroundStyle(due ? Ink.hot : Ink.second)
        }
    }
}

// MARK: 设置页共用

/// 一组的标题，“···”里改名、解散
struct GroupHead: View {
    let name: String, note: String
    var menu = true
    let dissolving: String, rename: (String) -> Void, dissolve: () -> Void
    @State private var title: String?
    @FocusState private var naming: Bool

    var body: some View {
        HStack(spacing: 6) {
            if let text = title {
                TextField(T("分组名称"), text: Binding(get: { text }, set: { title = $0 })).short(text) { title = $0 }.textFieldStyle(.plain).body13(.medium).focused($naming).onSubmit(save).onExitCommand { title = nil }
                    .padding(.horizontal, 10).frame(width: 120, height: 26).inputBox(focused: true, radius: 13).onChange(of: naming) { _, on in if !on { save() } }
            } else {
                Text(name.isEmpty ? T("没分组") : name).body13(.semibold).accessibilityAddTraits(.isHeader)
                if !note.isEmpty { Text(note).note12().monospacedDigit() }
                if !name.isEmpty, menu {
                    Menu { Button(T("改名")) { title = name; DispatchQueue.main.async { naming = true } }; Button(dissolving, action: dissolve) } label: { GlyphView(glyph: .more, size: 14).foregroundStyle(Ink.second).frame(width: 24, height: 24).contentShape(.circle) }
                        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize().accessibilityLabel(T("分组“%@”的操作", name))
                }
            }
        }
        .frame(minHeight: 24).padding(.init(top: 12, leading: 12, bottom: 7, trailing: 4))
    }

    private func save() { if let t = title?.trimmingCharacters(in: .whitespaces), !t.isEmpty, t != name { rename(t) }; title = nil }
}

/// 标题加能滚动的内容
private struct Sheet<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content
    var body: some View {
        VStack(spacing: 0) {
            HStack { Text(title).font(.system(size: 15, weight: .semibold)).accessibilityAddTraits(.isHeader); Spacer() }.frame(minHeight: 30).padding(.init(top: 15, leading: 20, bottom: 6, trailing: 16)).frame(minHeight: 48)
            ScrollView { VStack(alignment: .leading, spacing: 0) { content }.padding(.init(top: 6, leading: 20, bottom: 20, trailing: 20)) }.scrollIndicators(.never).scrollBounceBehavior(.basedOnSize)
        }
        .body13().foregroundStyle(Ink.text)
    }
}

struct Title: View {
    let text: String
    var note = ""
    init(_ text: String, note: String = "") { self.text = text; self.note = note }
    var body: some View { HStack(spacing: 6) { Text(text).body13(.semibold); Text(note).note12() }.accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader).frame(minHeight: 24).padding(.init(top: 10, leading: 12, bottom: 7, trailing: 4)) }
}

/// 一组设置，行与行之间有细线
struct Rows<Content: View>: View {
    @Environment(\.look) private var look
    @ViewBuilder let content: Content
    var body: some View {
        VStack(spacing: 0) { Group(subviews: content) { rows in ForEach(rows.indices, id: \.self) { i in if i > 0 { Ink.line.frame(height: 1).padding(.leading, 14) }; rows[i] } } }.panelCard(look.card, radius: 17).padding(.bottom, 9)
    }
}

struct Line<Control: View>: View {
    let title: String
    var note = ""
    @ViewBuilder let control: Control
    init(_ title: String, note: String = "", @ViewBuilder _ control: () -> Control) { self.title = title; self.note = note; self.control = control() }
    var body: some View {
        HStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 0) { Text(title); if !note.isEmpty { Text(note).note12() } }.fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            HStack(spacing: 6) { control }
        }
        .padding(.init(top: 7, leading: 14, bottom: 7, trailing: 12)).frame(minHeight: 43)
    }
}

private struct Switch: View {
    let title: String, on: Bool, set: (Bool) -> Void
    init(_ title: String, _ on: Bool, _ set: @escaping (Bool) -> Void) { self.title = title; self.on = on; self.set = set }
    var body: some View { Toggle(title, isOn: Binding(get: { on }, set: { v in Motion.run { set(v) } })).labelsHidden().toggleStyle(.switch).controlSize(.small) }
}

/// 点开是菜单的小按钮
private struct Picker<Value: Hashable>: View {
    let title: String, options: [(Value, String)], value: Value, pick: (Value) -> Void
    var body: some View {
        Menu { ForEach(options, id: \.0) { v, t in Button { pick(v) } label: { if v == value { Label(t, systemImage: "checkmark") } else { Text(t) } } } } label: {
            HStack(spacing: 6) { Text(options.first { $0.0 == value }?.1 ?? ""); GlyphView(glyph: .down, size: 11, weight: 2) }.monospacedDigit().padding(.horizontal, 10).frame(height: 29).background(Ink.fill, in: .rect(cornerRadius: 9, style: .continuous)).contentShape(.rect)
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize().accessibilityLabel(title)
    }
}

// MARK: 提醒

private struct RemindPane: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    let service: Service

    /// 点过几次“去打开”
    @State private var asked = 0

    var body: some View {
        let s = model.settings
        Sheet(title: T("提醒")) {
            Title(T("提前多久提醒"), note: T("新建订阅时的默认值"))
            Rows {
                days("month", T("月付")); days("quarter", T("季付")); days("half", T("半年付")); days("year", T("年付")); days("trial", T("试用到期"))
            }
            Title(T("时间"))
            Rows {
                Line(T("每天提醒时间"), note: T("同一天的扣款合并成一条")) { Picker(title: T("每天提醒时间"), options: times(s.quiet).map { ($0, Say.clock(minute: $0)) }, value: s.remindAt) { v in model.set { $0.remindAt = v } } }
                Line(T("夜间不打扰"), note: T("23:00 到次日 8:30")) { Switch(T("夜间不打扰"), s.quiet) { v in model.set { $0.quiet = v; if v, $0.remindAt < Quiet.end { $0.remindAt = 540 } } } }
            }
            Title(T("通知样式"))
            Rows {
                Line(T("谁来通知")) { Segments(options: [(NoteStyle.cat, T("猫咪送来")), (.system, T("系统通知"))], value: s.noteStyle) { v in model.set { $0.noteStyle = v }; if v == .system { service.askNotes() } } }
                if let access = model.notes { permit(access, s.noteStyle) }
                Line(T("看看效果")) { Button(T("来一条试试")) { if !service.tryCharge() { nav.say(T("没有要提醒的订阅")) } }.buttonStyle(Pill()) }
            }
        }
    }

    /// 系统通知开没开。刚打开这一页、刚点过“去打开”的三分钟里每秒看一眼，在系统设置里一打开，这里马上变。之后等切回这个窗口再看
    private func permit(_ access: Access, _ style: NoteStyle) -> some View {
        Line(T("允许系统通知"), note: access != .denied ? T("Mio 没开着时，由它提醒你") : style == .system ? T("被关掉了，现在还是由猫来送") : T("被关掉了，Mio 没开着时就没有东西能提醒你")) {
            if access == .allowed { HStack(spacing: 4) { GlyphView(glyph: .check, size: 14, weight: 2); Text(T("已打开")) }.foregroundStyle(Ink.ok) } else { Button(T("去打开")) { asked += 1; service.openNotes() }.buttonStyle(Pill()) }
        }
        .task(id: [access.rawValue, "\(asked)"]) { for _ in 0..<180 where access != .allowed && !Task.isCancelled { try? await Task.sleep(for: .seconds(1)); service.look() } }
    }

    private func times(_ quiet: Bool) -> [Int] { let all = [420, 450, 480, 510, 540, 600, 660, 720, 840, 960, 1080, 1200, 1260, 1320].filter { !quiet || $0 >= Quiet.end }; return all.contains(model.settings.remindAt) ? all : (all + [model.settings.remindAt]).sorted() }

    private func days(_ key: String, _ title: String) -> some View {
        let on = model.settings.leads[key] ?? [], most = key == "month" ? 28 : 99
        return Line(title) {
            ForEach([14, 7, 3, 1].filter { $0 < most }, id: \.self) { d in
                Chip(title: T("%d 天", d), on: on.contains(d)) { model.set { $0.leads[key] = (on.contains(d) ? on.filter { $0 != d } : on + [d]).sorted(by: >) } }
            }
        }
    }
}

// MARK: 外观

private struct LookPane: View {
    @Environment(Model.self) private var model

    var body: some View {
        let s = model.settings
        Sheet(title: T("外观")) {
            Title(T("选一只猫"))
            HStack(spacing: 8) {
                ForEach([(Coat.patch, T("小灰耳")), (.cream, T("奶油")), (.apricot, T("杏色虎斑")), (.grey, T("蓝灰"))], id: \.0) { coat, name in
                    let on = s.coat == coat
                    Button { Motion.run { model.set { $0.coat = coat } } } label: {
                        VStack(spacing: 9) { Cat(coat: coat, pose: on ? .awake : .sleep).frame(width: 100, height: CatNSView.height(width: 100)); Text(name).body13(.medium) }
                            .padding(.init(top: 14, leading: 0, bottom: 9, trailing: 0)).frame(maxWidth: .infinity)
                            .background(on ? Ink.accent.opacity(0.09) : Ink.fill, in: .rect(cornerRadius: 16, style: .continuous)).overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(Ink.accent, lineWidth: on ? 3 : 0)).contentShape(.rect)
                    }
                    .buttonStyle(Press(scale: 0.96)).accessibilityLabel(name).accessibilityAddTraits(on ? .isSelected : [])
                }
            }
            .padding(12).panelCard(Ink.group, radius: 17).padding(.bottom, 9)
            Rows { Line(T("在面板里显示猫")) { Switch(T("在面板里显示猫"), s.showCat) { v in model.set { $0.showCat = v } } } }
            Title(T("明暗"))
            HStack(spacing: 14) {
                ForEach([(MioTheme.light, T("浅色")), (.dark, T("深色")), (.auto, T("跟随系统"))], id: \.0) { theme, name in
                    Button { model.set { $0.theme = theme } } label: {
                        VStack(spacing: 7) { Thumb(theme: theme).frame(height: 62).overlay(RoundedRectangle(cornerRadius: 13, style: .continuous).strokeBorder(s.theme == theme ? Ink.accent : Ink.line, lineWidth: s.theme == theme ? 3 : 1)); Text(name).body13() }.contentShape(.rect)
                    }
                    .buttonStyle(Press(scale: 0.97)).accessibilityLabel(name).accessibilityAddTraits(s.theme == theme ? .isSelected : [])
                }
            }
            .padding(14).panelCard(Ink.group, radius: 17)
        }
    }

    /// 小小的示意图：背景上一块面板
    private struct Thumb: View {
        let theme: MioTheme
        var body: some View {
            GeometryReader { g in
                ZStack { half(dark: theme == .dark, g.size); if theme == .auto { half(dark: true, g.size).mask(alignment: .trailing) { Path { p in p.move(to: CGPoint(x: g.size.width * 0.56, y: 0)); p.addLine(to: CGPoint(x: g.size.width, y: 0)); p.addLine(to: CGPoint(x: g.size.width, y: g.size.height)); p.addLine(to: CGPoint(x: g.size.width * 0.44, y: g.size.height)) } } } }
            }
            .clipShape(.rect(cornerRadius: 13, style: .continuous))
        }
        private func half(dark: Bool, _ size: CGSize) -> some View {
            ZStack(alignment: .topTrailing) {
                LinearGradient(colors: dark ? [Color(hex: 0x152833), Color(hex: 0x0A151B)] : [Color(hex: 0xCFE0E6), Color(hex: 0x7FA6AC)], startPoint: .top, endPoint: .bottom)
                RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Color(hex: dark ? 0x37434A : 0xF8FAFB)).frame(width: size.width * 0.4, height: size.height - 23).padding(.init(top: 9, leading: 0, bottom: 0, trailing: 10))
            }
        }
    }
}

// MARK: 通用

private struct GeneralPane: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    let service: Service
    @State private var memory = 0.0

    var body: some View {
        let s = model.settings
        Sheet(title: T("通用")) {
            Rows {
                Line(T("登录时打开")) { Switch(T("登录时打开"), model.login ?? false) { v in if let problem = service.setLogin(v) { nav.say(problem) } } }
                Line(T("语言")) { Picker(title: T("语言"), options: Words.ready.map { ($0.rawValue, $0.title) } + [("system", T("跟随系统"))], value: s.language) { v in model.set { $0.language = v } } }
                Line(T("菜单栏显示")) { Segments(options: [(false, T("只有猫")), (true, T("猫和数量"))], value: s.showCount) { v in model.set { $0.showCount = v } } }
            }
            Title(T("快捷键"))
            Rows {
                Line(T("打开面板")) { KeyRecorder(text: s.hotkey) { v in if service.setHotkey(v) { model.set { $0.hotkey = v } } else { taken() } } }
                Line(T("选账单窗口，自动填"), note: T("按一下，再点账单所在的窗口")) { KeyRecorder(text: s.scanKey.isEmpty ? nil : s.scanKey) { v in if service.setScanKey(v) { model.set { $0.scanKey = v ?? "" } } else { taken() } } }
            }
            Title(T("数据"))
            Rows { Line(T("备份订阅"), note: T("不包含邮箱密码")) { Button(T("导出")) { service.export(nav) }.buttonStyle(Pill()); Button(T("导入")) { service.restore(nav) }.buttonStyle(Pill()) } }
            Title(T("更新"))
            Rows {
                Line(T("自动检查更新"), note: T("每天最多一次，只连 GitHub")) { Switch(T("自动检查更新"), s.autoUpdate) { v in model.set { $0.autoUpdate = v } } }
                Line(model.updater.found.map { T("有新版 %@", $0) } ?? T("现在是 %@", service.version)) {
                    if model.updater.found != nil { Button(T("看看改了什么")) { Web.open(Updater.page) }.buttonStyle(Pill()) }
                    UpdateButton()
                }
            }
            Text(T("现在占用内存 %d MB", Int(memory.rounded()))).note12().monospacedDigit().padding(.horizontal, 14).padding(.top, 4)
        }
        .onAppear { memory = Memory.footprint }
    }

    private func taken() { nav.say(T("这个快捷键被别的应用占用了")) }
}

/// 按一下，再按想要的组合键。Esc 取消，删除键清掉。
private struct KeyRecorder: View {
    let text: String?
    let set: (String?) -> Void
    @State private var listening = false
    @State private var monitor: Any?

    var body: some View {
        Button { listening ? stop() : start() } label: {
            Text(listening ? T("按下组合键…") : text.map(Hotkey.title) ?? T("点一下设置")).foregroundStyle(listening ? Ink.link : text == nil ? Ink.second : Ink.text).padding(.horizontal, 11).frame(height: 27).background(listening ? Ink.accent.opacity(0.14) : Ink.fill, in: .rect(cornerRadius: 8, style: .continuous)).contentShape(.rect)
        }
        .buttonStyle(Press(scale: 0.96)).onDisappear(perform: stop)
        if text != nil, !listening { Button { set(nil) } label: { GlyphView(glyph: .close, size: 11) }.buttonStyle(RoundButton(size: 22)).accessibilityLabel(T("清除快捷键")) }
    }

    private func start() {
        listening = true
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { e in
            let code = e.keyCode, flags = e.modifierFlags
            MainActor.assumeIsolated {
                if code == 53 { stop() } else if code == 51 { stop(); set(nil) } else if let key = Hotkey.encode(code, flags) { stop(); set(key) }
            }
            return nil
        }
    }

    private func stop() { listening = false; if let m = monitor { NSEvent.removeMonitor(m) }; monitor = nil }
}

// MARK: 邮箱

private struct MailPane: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    let service: Service
    @State private var address = ""
    @State private var password = ""
    @State private var problem = ""
    @State private var busy = false
    @FocusState private var focus: Int?

    var body: some View {
        let state = model.mail.state
        Sheet(title: T("邮箱")) {
            if state == .off || state == .broken { connect(state) } else { if state == .locked { Unlock().padding(14).panelCard(Ink.group, radius: 17).padding(.bottom, 9) }; connected(state) }
        }
        .onAppear { address = model.settings.mailAccount ?? "" }
    }

    @ViewBuilder private func connect(_ state: MailBox.State) -> some View {
        VStack(spacing: 0) {
            step(1, T("打开两步验证"), T("没开的账号，Google 不给应用专用密码。已经开了就跳过。")) { visit(T("去 Google 打开"), "signinoptions/two-step-verification") }
            Ink.line.frame(height: 1).padding(.leading, 14)
            step(2, T("生成应用专用密码"), T("这不是你的登录密码，随时能作废。如果页面说账号不支持，多半是上一步没开，或者登录的是公司、学校的账号。")) { visit(T("去 Google 生成"), "apppasswords") }
            Ink.line.frame(height: 1).padding(.leading, 14)
            step(3, T("填写 Gmail 邮箱和这个密码"), T("Mio 只用它读新邮件、改已读状态。密码存在这台 Mac 的钥匙串里，直接连 Google，不经过别的服务器。")) {
                VStack(alignment: .leading, spacing: 7) {
                    TextField(T("Gmail 邮箱，例如 name@gmail.com"), text: $address).textFieldStyle(.plain).focused($focus, equals: 0).textContentType(.username).padding(.horizontal, 10).frame(height: 33).inputBox(focused: focus == 0).onSubmit { focus = 1 }.accessibilityLabel(T("Gmail 邮箱"))
                    SecureField(T("16 位密码"), text: $password).textFieldStyle(.plain).focused($focus, equals: 1).padding(.horizontal, 10).frame(height: 33).inputBox(focused: focus == 1, wrong: !problem.isEmpty).onSubmit(link).accessibilityLabel(T("应用专用密码"))
                    if !problem.isEmpty { Text(problem).font(.system(size: 12)).foregroundStyle(Ink.red).fixedSize(horizontal: false, vertical: true) }
                    Button(busy ? T("正在连接…") : T("连接"), action: link).buttonStyle(Pill(kind: .primary)).disabled(busy || !ready).padding(.top, 2)
                }
            }
        }
        .panelCard(Ink.group, radius: 17)
    }

    private func visit(_ title: String, _ page: String) -> some View {
        Button { NSWorkspace.shared.open(URL(string: "https://myaccount.google.com/" + page)!) } label: { HStack(spacing: 5) { Text(title); GlyphView(glyph: .out, size: 13, weight: 2) } }.buttonStyle(Pill())
    }

    private var ready: Bool { address.contains("@") && password.filter { !$0.isWhitespace }.count == 16 }

    private func link() {
        guard ready, !busy else { return }
        busy = true; problem = ""
        Task {
            let error = await model.link(address.trimmingCharacters(in: .whitespaces), password.filter { !$0.isWhitespace }, in: nav)
            busy = false
            if let error { problem = error } else { password = ""; nav.say(T("连上了，新邮件一到就提醒你")) }
        }
    }

    private func step(_ n: Int, _ title: String, _ text: String, @ViewBuilder _ control: () -> some View) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text("\(n)").body13(.semibold).frame(width: 26, height: 26).background(Ink.fill2, in: .circle)
            VStack(alignment: .leading, spacing: 0) { Text(title).body13(.semibold); Text(text).body13().foregroundStyle(Ink.second).fixedSize(horizontal: false, vertical: true).padding(.init(top: 2, leading: 0, bottom: 10, trailing: 0)); control() }.frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(14)
    }

    @ViewBuilder private func connected(_ state: MailBox.State) -> some View {
        let s = model.settings
        HStack(spacing: 13) {
            if s.showCat { Cat(coat: s.coat, pose: state == .live ? .mail : .awake).frame(width: 76, height: CatNSView.height(width: 76)) }
            VStack(alignment: .leading, spacing: 1) {
                Text(s.mailAccount ?? "").body13(.semibold).textSelection(.enabled)
                HStack(spacing: 6) { Circle().fill(state == .live ? Ink.ok : Ink.third).frame(width: 8, height: 8); Text(state == .live ? T("已连接，实时接收新邮件") : state == .connecting ? T("正在连接…") : state == .locked ? T("等你允许读取密码") : T("网络断开了，恢复后自动补上")).note12() }
            }
            Spacer(minLength: 0)
            Button(T("断开"), action: askUnlink).buttonStyle(Pill())
        }
        .padding(.init(top: 13, leading: 14, bottom: 13, trailing: 14)).panelCard(Ink.group, radius: 17).padding(.bottom, 9)
        Title(T("提醒哪些邮件"))
        Rows {
            Line(T("只提醒“主要”分类"), note: T("推广、社交和论坛邮件不打扰你")) { Switch(T("只提醒主要分类"), s.primaryOnly) { v in model.set { $0.primaryOnly = v } } }
            Line(T("不提醒的发件人"), note: T("鼠标移到邮件上，点右边的“···”添加")) {
                if s.muted.isEmpty { Text(T("还没有")).note12() } else { Flow { ForEach(s.muted, id: \.self) { m in Chip(title: m, glyph: .close) { model.set { $0.muted.removeAll { $0 == m } } }.accessibilityLabel(T("恢复提醒 %@", m)) } }.frame(maxWidth: 280) }
            }
        }
        Title(T("看信"))
        Rows { Line(T("自动显示图片"), note: s.autoPictures ? T("点开信就去取图。用来追踪的不取，可能认得出你的先问你") : T("点开信只连 Gmail，发信人没法知道你看过。想看图，在信里点一下")) { Switch(T("自动显示图片"), s.autoPictures) { v in model.set { $0.autoPictures = v } } } }
        Title(T("通知"))
        Rows {
            Line(T("显示内容"), note: T("发件人、标题和一行摘要")) { Segments(options: [(true, T("完整显示")), (false, T("只说有新邮件"))], value: s.mailDetails) { v in model.set { $0.mailDetails = v } } }
            Line(T("看看效果")) { Button(T("来一封试试")) { service.tryLetter() }.buttonStyle(Pill()) }
        }
        Text(T("这台 Mac 上只留发件人、标题和一行摘要，30 天后自动清掉。")).note12().padding(.horizontal, 14)
    }

    private func askUnlink() {
        Motion.run { nav.ask = .init(title: T("断开 Gmail？"), text: T("不再收到邮件提醒，这台 Mac 上保存的密码和邮件摘要会一起删掉。"), cat: false, choices: [.init(title: T("取消")) {}, .init(title: T("断开"), kind: .kill) { model.unlink(in: nav) }]) }
    }
}
