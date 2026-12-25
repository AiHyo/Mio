import MioCore
import SwiftUI

/// 新建和编辑共用的一套表单
struct SubscriptionForm: View {
    @Environment(Model.self) private var model
    @Environment(\.look) private var look
    let sub: Subscription
    var dated = true
    /// 周期定下来了没有。截图里没写明的，一个都不选
    var cycled = true
    /// 货币定下来了没有。页面上只写了 $、¥，分不出是哪国的，要人选
    var priced = true
    /// 从截图里认出来的，有几个选项分不清时，列出来让人点
    var bill: Bill?
    /// 自己在菜单里选的货币。截图里的金额没写是哪种货币时，只认这个
    var chosen: String?
    var isNew = false
    /// 第二个参数为真时表示正在打字，稍等一下再存
    let edit: ((inout Subscription) -> Void, Bool) -> Void
    let setDate: (Day) -> Void
    var setCycled: (Bool) -> Void = { _ in }
    var setPriced: (Bool) -> Void = { _ in }
    var setChosen: (String) -> Void = { _ in }
    var submit: () -> Void = {}

    private enum Field { case name, amount, count }
    @FocusState private var focus: Field?
    @State private var name = ""
    @State private var amount = ""
    @State private var count = ""
    @State private var custom = false
    @State private var picking = false

    private var next: Charge { sub.coming(from: model.today) }

    var body: some View {
        VStack(spacing: 9) {
            HStack(spacing: 14) {
                BrandIcon(model.brand(sub), name: name.isEmpty ? sub.name : name, size: 58).modifier(Landing(id: sub.id))
                VStack(alignment: .leading, spacing: 3) {
                    TextField(T("名称"), text: $name).textFieldStyle(.plain).font(.system(size: 20, weight: .semibold)).focused($focus, equals: .name)
                        .padding(.horizontal, 7).frame(height: 31).inputBox(focused: focus == .name).padding(.leading, -7).accessibilityLabel(T("名称")).onSubmit(done)
                    Text(summary).note12().monospacedDigit().lineLimit(1)
                }
            }
            .padding(.init(top: 2, leading: 4, bottom: 5, trailing: 4))

            if !isNew { PaidStrip(sub: sub) }

            group {
                row(T("金额")) {
                    CurrencyMenu(code: sub.currency, known: priced) { code in setChosen(code); setPriced(true); edit({ $0.currency = code }, false); amount = Money.plainText(sub.amount, code) }
                    TextField("0.00", text: $amount).textFieldStyle(.plain).multilineTextAlignment(.trailing).monospacedDigit().focused($focus, equals: .amount)
                        .padding(.horizontal, 10).frame(width: 92, height: 29).inputBox(focused: focus == .amount, wrong: amountWrong).accessibilityLabel(T("金额")).onSubmit(done)
                }
                if let b = bill, !b.amounts.isEmpty {
                    choose(b.amounts.count > 1 ? T("页面上有几个金额，是哪个？") : T("是这个吗？")) { ForEach(b.amounts, id: \.self) { o in Chip(title: Model.price(o.amount, o.currency) + (o.cycle.map { " " + Say.every($0) } ?? ""), on: sub.amount == o.amount && sub.currency == o.currency ?? sub.currency) { take(o, of: b.amounts) } } }
                }
                line
                row(T("多久扣一次")) {
                    Segments(options: [(0, T("月")), (1, T("季")), (2, T("半年")), (3, T("年")), (4, T("其他"))], value: custom ? 4 : !cycled ? -1 : Cycle.presets.firstIndex(of: sub.cycle) ?? 4, tight: Say.english) { i in
                        custom = i == 4; setCycled(true)
                        if i < 4 { setCycle(Cycle.presets[i]) } else { count = "\(sub.cycle.count)" }
                    }
                }
                if custom {
                    line
                    row(T("每隔")) {
                        TextField("1", text: $count).textFieldStyle(.plain).multilineTextAlignment(.trailing).monospacedDigit().focused($focus, equals: .count)
                            .padding(.horizontal, 10).frame(width: 48, height: 29).inputBox(focused: focus == .count, wrong: Int(count).map { !(1...99).contains($0) } ?? true).accessibilityLabel(T("间隔"))
                        Segments(options: [(.week, T("周")), (.month, T("个月")), (.year, T("年"))], value: sub.cycle.unit) { setCycle(Cycle(sub.cycle.count, $0)) }
                    }
                }
                line
                row(sub.trial ? T("试用到期日") : T("下次扣款日")) {
                    Button { picking = true } label: { Text(dated ? Say.dateWithWeekday(next.day, from: model.today) : T("选择日期")).monospacedDigit().padding(.horizontal, 10).frame(height: 29).background(Ink.fill, in: .rect(cornerRadius: 9, style: .continuous)) }
                        .buttonStyle(Press(scale: 0.96))
                        .popover(isPresented: $picking, arrowEdge: .bottom) { MonthGrid(today: model.today, value: dated ? next.day : nil) { day in picking = false; setDate(day) } }
                }
                if let b = bill, !b.days.isEmpty {
                    choose(b.days.count > 1 ? T("页面上分不清是哪天，点一个") : T("是这天吗？")) { ForEach(b.days, id: \.self) { d in Chip(title: Say.date(d, from: model.today), on: dated && next.day == d) { setDate(d) } } }
                }
                line
                row(T("正在试用")) { Toggle("", isOn: Binding(get: { sub.trial }, set: { on in Motion.run { edit({ $0.setTrial(on, today: model.today, now: Now.date); $0.leads = model.settings.defaultLeads(for: $0.cycle, trial: on) }, false) } })).labelsHidden().toggleStyle(.switch).controlSize(.small).accessibilityLabel(T("正在试用")) }
            }

            group {
                row(T("提前提醒")) {
                    Flow { ForEach([14, 7, 3, 1].filter(sub.allows), id: \.self) { d in Chip(title: T("%d 天", d), on: sub.leads.contains(d), tight: Say.english) { toggle(d) } } }
                }
                Text(hint).note12().monospacedDigit().frame(maxWidth: .infinity, alignment: .leading).padding(.init(top: 0, leading: 14, bottom: 12, trailing: 14)).fixedSize(horizontal: false, vertical: true)
            }

            group {
                row(T("付款卡")) { CardPicker(value: sub.card) { id in edit({ $0.card = id }, false) } }
                if !paper.isEmpty {
                    choose(paper.count > 1 ? T("页面上有几张卡，是哪张？") : T("页面上写着这张，点一下存起来")) {
                        ForEach(paper) { c in let old = model.db.card(like: c); CardChip(card: old ?? c, on: old != nil && sub.card == old?.id, fresh: old == nil) { let id = old?.id ?? model.keep(c); edit({ $0.card = id }, false) } }
                    }
                }
                line
                row(T("分组")) { GroupPicker(names: model.groups, value: sub.group) { g, soon in edit({ $0.group = g }, soon) } }
            }
        }
        .body13().foregroundStyle(Ink.text)
        .onAppear {
            name = sub.name; amount = typed(sub.amount); count = "\(sub.cycle.count)"; custom = !Cycle.presets.contains(sub.cycle)
            if isNew { DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { focus = name.isEmpty ? .name : sub.amount == 0 ? .amount : nil } }
        }
        .onChange(of: name) { _, new in
            guard isNew || !new.trimmingCharacters(in: .whitespaces).isEmpty, new != sub.name else { return }
            edit({ $0.name = new; $0.icon = model.brands.match(new)?.key }, true)
        }
        .onChange(of: amount) { _, new in
            if let v = Money.parse(new) { if v != sub.amount { edit({ $0.amount = v }, true) } } else if isNew { edit({ $0.amount = 0 }, true) }
        }
        .onChange(of: count) { _, new in if custom, let n = Int(new), (1...99).contains(n), n != sub.cycle.count { setCycle(Cycle(n, sub.cycle.unit)) } }
        .onChange(of: focus) { old, _ in
            // 离开输入框时把没填对的恢复成原来的值
            if old == .amount, sub.amount > 0 { amount = typed(sub.amount) }
            if old == .name, !isNew, name.trimmingCharacters(in: .whitespaces).isEmpty { name = sub.name }
            if old == .count { count = "\(sub.cycle.count)" }
        }
    }

    /// 还不知道是哪种货币时，小数照原样留着
    private func typed(_ a: Decimal) -> String { priced ? Money.plainText(a, sub.currency) : a > 0 ? "\(a)" : "" }
    /// 截图里的卡，要人点一下的：有好几张的，和还没存过的。只看得出尾号、又没存过的，不提
    private var paper: [Card] {
        let all = bill?.cards ?? [], known = all.map { model.db.card(like: $0) }
        return all.count == 1 && known[0] != nil ? [] : zip(all, known).filter { !$0.brand.isEmpty || $0.kind != nil || $1 != nil }.map(\.0)
    }
    private var amountWrong: Bool { Money.parse(amount) == nil && !(isNew && amount.isEmpty) }
    private var what: String { next.trialEnd ? T("%@试用到期", Say.relative(next.day - model.today)) : T("%@扣款", Say.relative(next.day - model.today)) }
    private var summary: String {
        guard sub.amount > 0, cycled, priced else { return isNew && (bill == nil || !dated) ? T("填好金额和日期就能添加") : what }
        let year = Money.text(sub.perYear, sub.currency)
        return dated ? T("%@，一年约 %@", what, year) : T("一年约 %@", year)
    }

    private var hint: String {
        guard dated else { return T("选好日期后，这里会显示哪天提醒你") }
        if sub.handled == next.day { return T("这一期不再提醒，下一期照常") }
        guard !sub.leads.isEmpty else { return T("不会提醒，只在列表里显示") }
        let days = sub.leads.sorted(by: >).map { next.day - $0 }.filter { $0 > model.today || ($0 == model.today && Clock.minute(of: Now.date, in: .current) < model.settings.remindAt) }
        guard !days.isEmpty else { return T("提醒日已经到了，会直接出现在面板最上面") }
        return T("会在 %@ %@ 提醒你", days.map { Say.date($0, from: model.today) }.joined(separator: T("、")), Say.clock(minute: model.settings.remindAt))
    }

    /// 点了页面上的一个金额。货币和周期都跟着它走；它没写的，不能沿用上一个金额带来的，还得自己选
    private func take(_ o: Bill.Offer, of all: [Bill.Offer]) {
        let code = o.currency ?? chosen
        Motion.run { edit({ $0.amount = o.amount; $0.currency = code ?? $0.currency }, false); setPriced(code != nil) }
        if let c = o.cycle { custom = !Cycle.presets.contains(c); count = "\(c.count)"; setCycle(c); setCycled(true) } else if all.contains(where: { $0.cycle != nil }) { custom = false; setCycled(false) }
        amount = code.map { Money.plainText(o.amount, $0) } ?? "\(o.amount)"
    }
    private func toggle(_ d: Int) { edit({ $0.leads = ($0.leads.contains(d) ? $0.leads.filter { $0 != d } : $0.leads + [d]).sorted(by: >) }, false) }
    private func setCycle(_ c: Cycle) { Motion.run { edit({ $0.setCycle(c, today: model.today, now: Now.date); $0.leads = model.settings.defaultLeads(for: c, trial: $0.trial) }, false) } }
    private func done() { if isNew { submit() } else { focus = nil } }

    private func group(@ViewBuilder _ content: () -> some View) -> some View { VStack(spacing: 0, content: content).panelCard(look.card, radius: 17) }
    private func row(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
        HStack(spacing: 14) { Text(title).fixedSize(); HStack(spacing: 6, content: content).frame(maxWidth: .infinity, alignment: .trailing) }.padding(.init(top: 7, leading: 14, bottom: 7, trailing: 12)).frame(minHeight: 43)
    }
    /// 拿不准的，把页面上写的几个摆出来点。一行放不下就另起一行，不能把“每月”“每年”省略掉
    private func choose(_ title: String, @ViewBuilder _ chips: () -> some View) -> some View {
        let chips = chips()
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 8) { Text(title).note12().fixedSize(); Spacer(minLength: 0); HStack(spacing: 6) { chips }.fixedSize() }
            VStack(alignment: .leading, spacing: 7) { Text(title).note12(); Flow { chips }.frame(maxWidth: .infinity, alignment: .trailing) }
        }
        .monospacedDigit().padding(.init(top: 0, leading: 14, bottom: 9, trailing: 12))
    }
    private var line: some View { Ink.line.frame(height: 1).padding(.leading, 14) }
}

/// 点一个分组，再点取消，或者当场写个新的。新的边写边算数，写完直接点“添加”、收起面板都不会丢
struct GroupPicker: View {
    /// 第二个参数是还在打字，不用急着存盘
    let names: [String], value: String, pick: (String, Bool) -> Void
    @Environment(Nav.self) private var nav
    /// 开始写新的那一刻：选着哪个，有哪几个
    @State private var before: (value: String, names: [String])?
    @State private var text = ""
    @FocusState private var typing: Bool

    var body: some View {
        let all = names + (value.isEmpty || names.contains(value) ? [] : [value])
        Flow {
            ForEach(before?.names ?? all, id: \.self) { g in Chip(title: g, on: g == value) { before = nil; pick(g == value ? "" : g, false) } }
            if let old = before?.value {
                TextField(T("新分组"), text: $text).textFieldStyle(.plain).focused($typing).short(text) { text = $0 }.accessibilityLabel(T("新分组"))
                    .padding(.horizontal, 10).frame(width: 92, height: 26).inputBox(focused: true, radius: 13).onSubmit { before = nil }.onExitCommand { pick(old, false); before = nil }
                    .onChange(of: text) { _, new in let g = new.trimmingCharacters(in: .whitespaces); pick(g.isEmpty ? old : g, true) }
            } else {
                Chip(title: "", glyph: .plus) { before = (value, all); text = ""; typing = true }.accessibilityLabel(T("新分组")).help(T("新分组"))
            }
        }
        .onChange(of: typing) { _, on in nav.naming = on; if !on { before = nil } }.onDisappear { nav.naming = false }
    }
}

/// 编辑页最上面：这一期是不是已经自己付过了
struct PaidStrip: View {
    @Environment(Model.self) private var model
    @Environment(\.look) private var look
    let sub: Subscription

    var body: some View {
        if let c = sub.settled(on: model.today) {
            strip { GlyphView(glyph: .check, size: 14, weight: 2.2).foregroundStyle(Ink.ok); Text(T("%@这期已付", Say.date(c.day, from: model.today))) } act: { Button(T("撤销")) { model.unpay(sub.id) }.buttonStyle(Pill()) }
        }
        if let c = sub.payable(on: model.today) {
            strip { Text(T("%@这期付过了？", Say.date(c.day, from: model.today))) } act: { Button { model.pay(sub.id, due: c.day, in: nil) } label: { HStack(spacing: 5) { GlyphView(glyph: .check, size: 13, weight: 2); Text(T("已付")) } }.buttonStyle(Pill()) }
        }
    }

    private func strip(@ViewBuilder _ text: () -> some View, @ViewBuilder act: () -> some View) -> some View {
        HStack(spacing: 7) { text(); Spacer(minLength: 0); act() }.monospacedDigit().lineLimit(1).padding(.init(top: 7, leading: 14, bottom: 7, trailing: 8)).frame(minHeight: 43).panelCard(look.card, radius: 17).transition(.opacity)
    }
}

struct CurrencyMenu: View {
    let code: String
    var known = true
    let pick: (String) -> Void

    static func name(_ code: String) -> String { Locale(identifier: Words.lang.rawValue).localizedString(forCurrencyCode: code) ?? code }

    var body: some View {
        Menu {
            ForEach(Money.common, id: \.self, content: item)
            Menu(T("更多货币")) { ForEach(Money.others, id: \.self, content: item) }
        } label: {
            HStack(spacing: 6) { Text(known ? Self.name(code) : T("选择货币")); GlyphView(glyph: .down, size: 11, weight: 2) }.padding(.horizontal, 10).frame(height: 29).background(Ink.fill, in: .rect(cornerRadius: 9, style: .continuous)).contentShape(.rect)
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize().accessibilityLabel(T("货币")).accessibilityValue(known ? Self.name(code) : T("选择货币"))
    }

    private func item(_ c: String) -> some View { Button("\(Self.name(c))  \(Money.symbol(c).trimmingCharacters(in: .whitespaces))") { pick(c) } }
}

/// 选日期的小日历，过去的日子不能选
struct MonthGrid: View {
    let today: Day
    let value: Day?
    let pick: (Day) -> Void
    @State private var first: Day
    @State private var step = 1

    init(today: Day, value: Day?, pick: @escaping (Day) -> Void) {
        self.today = today; self.value = value; self.pick = pick
        let p = (value ?? today).parts
        _first = State(initialValue: Day(p.year, p.month, 1))
    }

    var body: some View {
        let p = first.parts, length = Day.length(ofMonth: p.month, in: p.year)
        VStack(spacing: 4) {
            HStack(spacing: 0) {
                Text(Say.month(p.year, p.month)).body13(.semibold).padding(.leading, 6)
                Spacer()
                Button { move(-1) } label: { GlyphView(glyph: .back, size: 14) }.buttonStyle(RoundButton(size: 24)).disabled(first <= today).opacity(first <= today ? 0.3 : 1).accessibilityLabel(T("上个月"))
                Button { move(1) } label: { GlyphView(glyph: .next, size: 14) }.buttonStyle(RoundButton(size: 24)).accessibilityLabel(T("下个月"))
            }
            let cells: [Day?] = Array(repeating: nil, count: first.weekday) + (0..<length).map { first + $0 }
            Grid(horizontalSpacing: 1, verticalSpacing: 1) {
                GridRow { ForEach(Say.weekdays.indices, id: \.self) { Text(Say.weekdays[$0]).note12().frame(width: 33, height: 24) } }
                ForEach(Array(stride(from: 0, to: cells.count, by: 7)), id: \.self) { week in
                    GridRow { ForEach(week..<week + 7, id: \.self) { i in if i < cells.count, let day = cells[i] { cell(day) } else { Color.clear.frame(width: 33, height: 32) } } }
                }
            }
            .id(first).transition(.asymmetric(insertion: .offset(x: CGFloat(step) * 34).combined(with: .opacity), removal: .opacity))
            Spacer(minLength: 0)
        }
        .padding(12).frame(width: 262, height: 276).clipped().foregroundStyle(Ink.text)
    }

    private func cell(_ day: Day) -> some View {
        Button { pick(day) } label: {
            Text("\(day.parts.day)").body13(day == value ? .semibold : day == today ? .bold : .regular).monospacedDigit()
                .foregroundStyle(day == value ? .white : day < today ? Ink.third : day == today ? Ink.red : Ink.text)
                .frame(width: 32, height: 32).background(day == value ? Ink.primary : .clear, in: .circle).contentShape(.circle)
        }
        .buttonStyle(Press(scale: 0.88)).disabled(day < today).accessibilityLabel(Say.dateWithWeekday(day, from: today)).frame(width: 33)
    }

    private func move(_ n: Int) { step = n; Motion.run { first = first.adding(months: n) } }
}
