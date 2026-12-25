import AppKit
import MioCore
import SwiftUI

/// 标题栏：返回、标题、右边放一个动作
struct PageHead<Trailing: View>: View {
    @Environment(\.look) private var look
    let title: String
    let back: () -> Void
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(spacing: 6) {
            Button(action: back) { GlyphView(glyph: .back) }.buttonStyle(RoundButton()).accessibilityLabel(T("返回"))
            Text(title).font(.system(size: 15, weight: .semibold)).padding(.leading, 4).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            trailing
        }
        .foregroundStyle(Ink.text).padding(look.head).frame(minHeight: 48)
    }
}

/// 一页：固定的标题栏加能滚动的内容，并把自然高度报上去
struct Page<Head: View, Content: View>: View {
    @Environment(\.look) private var look
    var onHeight: (CGFloat) -> Void = { _ in }
    @ViewBuilder let head: Head
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) {
            head
            ScrollView {
                content.padding(.init(top: 5, leading: look.inset, bottom: look.inset, trailing: look.inset)).onGeometryChange(for: CGFloat.self) { $0.size.height } action: { onHeight($0 + 48) }
            }
            .scrollIndicators(.never).scrollBounceBehavior(.basedOnSize)
        }
    }
}

/// 随改随存的页面右上角：存了一下就闪一下“已保存”
struct AutoSaved: View {
    @Environment(Model.self) private var model
    @State private var saved = false
    @State private var timer: Timer?

    var body: some View {
        ZStack(alignment: .trailing) {
            if saved { HStack(spacing: 4) { GlyphView(glyph: .check, size: 14, weight: 2); Text(T("已保存")) }.font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.ok).transition(.offset(y: 7).combined(with: .opacity)) } else { Text(T("自动保存")).note12().transition(.offset(y: -7).combined(with: .opacity)) }
        }
        .padding(.trailing, 6)
        .onChange(of: model.written) { _, at in
            withAnimation(Motion.base.swiftUI) { saved = at != nil }
            timer?.invalidate()
            timer = Timer.scheduledTimer(withTimeInterval: 1.6, repeats: false) { _ in MainActor.assumeIsolated { withAnimation(Motion.base.swiftUI) { saved = false } } }
        }
    }
}

/// 添加：搜索、直接写一句话、或者点图标
struct AddPage: View {
    @Environment(\.look) private var look
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    var onHeight: (CGFloat) -> Void = { _ in }
    @FocusState private var focused: Bool
    private var query: String { nav.query }

    var body: some View {
        let line = QuickLine(query, today: model.today, brands: model.brands), found = matches(line)
        Page(onHeight: onHeight) { PageHead(title: T("添加订阅"), back: nav.pop) { EmptyView() } } content: {
            VStack(spacing: 9) {
                HStack(spacing: 8) {
                    GlyphView(glyph: .find).foregroundStyle(Ink.second)
                    TextField(T("搜索，或直接写“健身房 300元 每季 1月19日”"), text: Bindable(nav).query).textFieldStyle(.plain).body13().focused($focused).onSubmit { submit(line, found) }.accessibilityLabel(T("搜索服务，或直接写一句话"))
                }
                .padding(.horizontal, 12).frame(height: 34).inputBox(focused: focused, radius: 17)
                if let line, line.brand == nil || line.amount != nil { quick(line) } else if query.isEmpty { FromBill() }
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 66), spacing: 2)], spacing: 2) {
                    ForEach(found, id: \.key) { b in IconCell(brand: b) { start(model.draft(name: b.title, icon: b.key)) } }
                }
                if query.isEmpty { Text(T("没有你要的？直接输入名字，还有 %d 个现成图标", model.brands.all.count - Self.shown)).note12().padding(.vertical, 2) }
            }
        }
        .foregroundStyle(Ink.text).onAppear { DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { focused = true } }
    }

    private func matches(_ line: QuickLine?) -> [Brand] {
        guard let line else { return Array(model.brands.all.prefix(Self.shown)) }
        if let key = line.brand, let b = model.brands[key] { return [b] }
        let q = query.trimmingCharacters(in: .whitespaces)
        return Array(model.brands.all.lazy.filter { $0.title.localizedCaseInsensitiveContains(q) || $0.names.contains { $0.localizedCaseInsensitiveContains(q) } }.prefix(Self.shown))
    }

    /// 没搜索时只摆最常用的 25 个，其余的一搜就有
    private static let shown = 25

    private func quick(_ line: QuickLine) -> some View {
        Button { start(model.draft(name: line.name.isEmpty ? query : line.name, from: line)) } label: {
            HStack(spacing: 11) {
                BrandIcon(model.brands[line.brand], name: line.name.isEmpty ? query : line.name, size: 38)
                VStack(alignment: .leading, spacing: 1) { Text(T("添加“%@”", line.name.isEmpty ? query : line.name)).body13(.semibold).lineLimit(1); Text(detail(line)).note12().monospacedDigit().lineLimit(1) }
                Spacer(minLength: 0)
                GlyphView(glyph: .next, size: 13).foregroundStyle(Ink.third)
            }
            .padding(.init(top: 9, leading: 9, bottom: 9, trailing: 12))
        }
        .buttonStyle(Press()).panelCard(look.card, radius: 17)
    }

    private func detail(_ line: QuickLine) -> String {
        var parts: [String] = []
        if let a = line.amount { parts.append(Money.text(a, line.currency ?? model.usualCurrency)) }
        if line.amount != nil || line.day != nil { parts.append(Say.every(line.cycle)) }
        if let d = line.day { parts.append(Say.date(d, from: model.today)) }
        return parts.isEmpty ? T("自己填写金额和日期") : parts.joined(separator: T("，"))
    }

    private func submit(_ line: QuickLine?, _ found: [Brand]) {
        guard let line else { return }
        if line.brand != nil || line.amount != nil || found.isEmpty { start(model.draft(name: line.name.isEmpty ? query : line.name, from: line)) } else { start(model.draft(name: found[0].title, icon: found[0].key)) }
    }

    private func start(_ d: Nav.Draft) { nav.draft = d; nav.push(.new) }

    private struct IconCell: View {
        let brand: Brand
        let act: () -> Void
        @State private var hover = false
        var body: some View {
            Button(action: act) {
                VStack(spacing: 6) {
                    BrandIcon(brand, name: brand.title, size: 46).scaleEffect(hover ? 1.06 : 1).offset(y: hover ? -2 : 0)
                    Text(brand.title).font(.system(size: 12)).tracking(brand.title.count > 10 ? -0.3 : 0).lineLimit(1).minimumScaleFactor(0.85)
                }
                .padding(.init(top: 9, leading: 1, bottom: 7, trailing: 1)).frame(maxWidth: .infinity).background(hover ? Ink.fill2 : .clear, in: .rect(cornerRadius: 16, style: .continuous))
            }
            .buttonStyle(Press(scale: 0.95)).onHover { h in Motion.run(Motion.pop) { hover = h } }
        }
    }
}

/// 不想手填的：给 Mio 看一眼账单页。粘贴截图，或者直接点账单所在的窗口
private struct FromBill: View {
    @Environment(\.look) private var look
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav

    var body: some View {
        if model.scanner.reading, model.scanner.target === nav { ReadingCard(first: model.scanner.first, stop: model.scanner.cancel).transition(.scale(scale: 0.97).combined(with: .opacity)) } else {
            HStack(spacing: 9) {
                tile(.image, T("粘贴账单截图"), "⌘V") { model.paste(into: nav) }
                tile(.frame, T("选账单窗口"), model.scanner.shortcut) { model.pickWindow(nav) }
            }
            .transition(.opacity)
        }
    }

    private func tile(_ glyph: Glyph, _ title: String, _ keys: String, _ act: @escaping () -> Void) -> some View {
        Button(action: act) {
            HStack(spacing: 8) {
                GlyphView(glyph: glyph, size: 17, weight: 1.6).foregroundStyle(Ink.link)
                Text(title).body13(.medium).lineLimit(1).minimumScaleFactor(0.8)
                Spacer(minLength: 0)
                Text(keys).note12().lineLimit(1)
            }
            .padding(.horizontal, 12).frame(height: 44).frame(maxWidth: .infinity).contentShape(.rect)
        }
        .buttonStyle(Press()).panelCard(look.card, radius: 17)
    }
}

/// 正在看账单：猫盯着看，一道光从左扫到右
struct ReadingCard: View {
    @Environment(\.look) private var look
    @Environment(Model.self) private var model
    let first: Bool
    let stop: () -> Void
    @State private var sweep = false

    var body: some View {
        HStack(spacing: 12) {
            if model.settings.showCat { Cat(coat: model.settings.coat, pose: .awake, part: .head).frame(width: 62, height: 50).padding(.leading, -2) }
            VStack(alignment: .leading, spacing: 2) {
                Text(T("正在看账单…")).body13(.semibold)
                Text(first ? T("第一次用要准备半分钟左右，以后很快。可以先去忙，回来点猫接着填") : T("只在这台 Mac 上看，不上传")).note12().fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
            Button(action: stop) { GlyphView(glyph: .close, size: 12) }.buttonStyle(RoundButton(size: 24)).accessibilityLabel(T("取消"))
        }
        .padding(.init(top: 10, leading: 12, bottom: 10, trailing: 10)).frame(maxWidth: .infinity, alignment: .leading)
        .background { if !Motion.calm { GeometryReader { g in LinearGradient(colors: [.clear, Ink.accent.opacity(0.16), .clear], startPoint: .leading, endPoint: .trailing).frame(width: 130).offset(x: sweep ? g.size.width : -130) }.allowsHitTesting(false) } }
        .clipShape(.rect(cornerRadius: 17, style: .continuous)).panelCard(look.card, radius: 17)
        .onAppear { withAnimation(.easeInOut(duration: 1.25).repeatForever(autoreverses: false)) { sweep = true } }
    }
}

/// 一张截图里有好几个订阅：点哪个加哪个
struct FoundPage: View {
    @Environment(\.look) private var look
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    var onHeight: (CGFloat) -> Void = { _ in }

    var body: some View {
        Page(onHeight: onHeight) { PageHead(title: T("找到 %d 个订阅", nav.found.count), back: nav.pop) { EmptyView() } } content: {
            VStack(alignment: .leading, spacing: 9) {
                VStack(spacing: 0) {
                    ForEach(nav.found) { f in
                        Button { nav.draft = model.draft(from: f.bill); nav.push(.new) } label: { row(f) }.buttonStyle(Press(scale: 0.98)).disabled(f.added)
                    }
                }
                .padding(5).panelCard(look.card, radius: 17)
                Text(T("点一个，看一眼再添加")).note12().padding(.horizontal, 14)
            }
        }
        .foregroundStyle(Ink.text)
    }

    private func row(_ f: Nav.Found) -> some View {
        let b = f.bill
        return HStack(spacing: 11) {
            BrandIcon(model.brands[b.brand], name: b.name, size: 34)
            VStack(alignment: .leading, spacing: 1) { Text(b.name.isEmpty ? T("没认出名称") : b.name).body13(.semibold).lineLimit(1); Text(detail(b)).note12().monospacedDigit().lineLimit(1) }
            Spacer(minLength: 0)
            if f.added { HStack(spacing: 4) { GlyphView(glyph: .check, size: 14, weight: 2); Text(T("已添加")) }.note12().foregroundStyle(Ink.ok) } else {
                if let a = b.amount { Text(Model.price(a, b.currency)).body13(.semibold).monospacedDigit() }
                GlyphView(glyph: .next, size: 13).foregroundStyle(Ink.third)
            }
        }
        .padding(.init(top: 6, leading: 9, bottom: 6, trailing: 9)).contentShape(.rect).opacity(f.added ? 0.6 : 1)
    }

    private func detail(_ b: Bill) -> String {
        let parts = [b.day.map { Say.date($0, from: model.today) }, b.cycle.map(Say.every)].compactMap(\.self)
        return parts.isEmpty ? T("自己填写金额和日期") : parts.joined(separator: T("，"))
    }
}

/// 新建：点“添加”之前什么都不保存
struct NewPage: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    var onHeight: (CGFloat) -> Void = { _ in }

    var body: some View {
        if let d = nav.draft {
            Page(onHeight: onHeight) {
                PageHead(title: T("新建订阅"), back: nav.pop) { Button(T("添加"), action: save).buttonStyle(Pill(kind: .primary)).disabled(!ready(d)).shortcut(.return) }
            } content: {
                VStack(spacing: 9) {
                    if d.bill != nil { read(d) }
                    SubscriptionForm(sub: d.sub, dated: d.dated, cycled: d.cycled, priced: d.priced, bill: d.bill, chosen: d.chosen, isNew: true, edit: { change, _ in
                        guard nav.draft != nil else { return }
                        let was = nav.draft!.sub.cycle
                        change(&nav.draft!.sub); if nav.draft!.sub.cycle != was { nav.draft!.cycled = true }
                    }, setDate: { day in Motion.run { nav.draft?.sub.setDate(day, now: Now.date); nav.draft?.dated = true } }, setCycled: { nav.draft?.cycled = $0 }, setPriced: { nav.draft?.priced = $0 }, setChosen: { nav.draft?.chosen = $0 }, submit: save)
                }
            }
        }
    }

    private func ready(_ d: Nav.Draft) -> Bool { d.dated && d.cycled && d.priced && d.sub.isComplete }

    /// 从截图里认出来的，写明还差什么
    private func read(_ d: Nav.Draft) -> some View {
        let missing = [(d.sub.name.trimmingCharacters(in: .whitespaces).isEmpty, T("名称")), (d.sub.amount == 0, T("金额")), (!d.priced && d.sub.amount > 0, T("货币")), (!d.cycled, T("扣款周期")), (!d.dated, T("扣款日"))].filter(\.0).map(\.1)
        return HStack(spacing: 9) {
            GlyphView(glyph: missing.isEmpty ? .check : .frame, size: 16, weight: 1.8)
            Text(missing.isEmpty ? T("按截图填好了，看一眼没错就添加") : T("按截图填的，还差%@", missing.joined(separator: T("、")))).body13(.medium).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .foregroundStyle(Ink.link).padding(.horizontal, 14).padding(.vertical, 9).background(Ink.accent.opacity(0.12), in: .rect(cornerRadius: 15, style: .continuous))
    }

    private func save() {
        guard let d = nav.draft, ready(d) else { return }
        // 一张截图里有好几个的，加完一个回到那张单子上接着加
        if let i = nav.found.firstIndex(where: { $0.bill == d.bill && !$0.added }) { nav.found[i].added = true }
        let more = nav.found.contains { !$0.added }
        Motion.run { model.add(d.sub); if more { nav.draft = nil; nav.pages.removeLast() } else { model.tab = .subs; nav.clear() } }
        if !more { model.reveal(d.sub.id) }
        nav.say(T("已添加 %@", d.sub.name.trimmingCharacters(in: .whitespaces)), undo: { [weak model, weak nav] in
            Motion.run { model?.remove(d.sub.id); if let nav, let i = nav.found.firstIndex(where: { $0.bill == d.bill }) { nav.found[i].added = false } }
        })
    }
}

/// 编辑：改完自动保存。退订保留记录，删除才是真的没了。
struct EditPage: View {
    @Environment(\.look) private var look
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    let id: UUID
    var onHeight: (CGFloat) -> Void = { _ in }
    var leave: () -> Void = {}

    var body: some View {
        if let s = model.sub(id) { if s.ended == nil { editing(s) } else { finished(s) } }
    }

    private func editing(_ s: Subscription) -> some View {
        Page(onHeight: onHeight) {
            PageHead(title: T("编辑"), back: leave) { AutoSaved() }
        } content: {
            VStack(spacing: 9) {
                SubscriptionForm(sub: s, edit: { change, soon in model.change(id, soon: soon, change) }, setDate: { day in Motion.run { model.change(id) { $0.setDate(day, now: Now.date) } } })
                HStack {
                    Button(T("标记为已退订")) { askUnsubscribe(s) }.buttonStyle(Pill())
                    Spacer()
                    Button(T("删除")) { askDelete(s) }.buttonStyle(Pill(kind: .danger))
                }
                .padding(.top, 3)
            }
        }
    }

    private func finished(_ s: Subscription) -> some View {
        Page(onHeight: onHeight) { PageHead(title: T("已退订"), back: leave) { EmptyView() } } content: {
            VStack(spacing: 9) {
                HStack(spacing: 14) {
                    BrandIcon(model.brand(s), name: s.name, size: 58).grayscale(1).opacity(0.62).modifier(Landing(id: s.id))
                    VStack(alignment: .leading, spacing: 3) { Text(s.name).font(.system(size: 20, weight: .semibold)).lineLimit(1); Text(T("%@退订", Say.date(s.ended ?? model.today, from: model.today))).note12().monospacedDigit() }
                    Spacer(minLength: 0)
                }
                .padding(.init(top: 2, leading: 4, bottom: 5, trailing: 4))
                VStack(spacing: 0) {
                    fact(T("原来的价格"), T("%@，%@", Money.text(s.amount, s.currency), Say.every(s.cycle)))
                    Ink.line.frame(height: 1).padding(.leading, 14)
                    fact(T("一年少花"), Money.text(s.perYear, s.currency), bold: true)
                    if let c = model.card(s.card) { Ink.line.frame(height: 1).padding(.leading, 14); fact(T("付款卡"), Say.card(c)) }
                }
                .panelCard(look.card, radius: 17)
                HStack { Button(T("重新启用")) { model.revive(id, in: nav) }.buttonStyle(Pill()); Spacer(); Button(T("删除记录")) { askDelete(s) }.buttonStyle(Pill(kind: .danger)) }.padding(.top, 3)
            }
        }
        .foregroundStyle(Ink.text)
    }

    private func fact(_ title: String, _ value: String, bold: Bool = false) -> some View {
        HStack { Text(title); Spacer(); Text(value).fontWeight(bold ? .semibold : .regular).monospacedDigit() }.body13().padding(.init(top: 7, leading: 14, bottom: 7, trailing: 14)).frame(minHeight: 43)
    }

    private func askUnsubscribe(_ s: Subscription) {
        var choices = [Nav.Ask.Choice(title: T("是，已经退订了"), kind: .primary) { model.unsubscribe(id, in: nav) }]
        if let b = model.brand(s), let link = b.manage, let url = URL(string: link) { choices.append(.init(title: T("去 %@ 官网退订", b.title), out: true) { NSWorkspace.shared.open(url) }) }
        choices.append(.init(title: T("还没退订")) {})
        Motion.run { nav.ask = .init(title: T("已经退订 %@ 了吗？", s.name), text: T("Mio 不能替你退订，要先在官网完成。标记后不再提醒，记录会留在“已退订”里，随时能恢复。"), choices: choices) }
    }

    private func askDelete(_ s: Subscription) {
        Motion.run { nav.ask = .init(title: T("删除 %@？", s.name), text: s.ended != nil ? T("这条记录会被永久删除，不能恢复。") : T("删除后不能恢复，适合删掉加错的。如果只是不续了，用“标记为已退订”更好。"), cat: false,
            choices: [.init(title: T("取消")) {}, .init(title: T("永久删除"), kind: .kill) { model.delete(id, in: nav) }]) }
    }
}
