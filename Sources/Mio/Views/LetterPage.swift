import MioCore
import MioMail
import SwiftUI

/// 在面板里看一封信。正文只在内存里，多半已经提前取好
struct LetterPage: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(PanelStage.self) private var stage
    let letter: Letter
    @State var mail: MailBody?
    let onHeight: (CGFloat) -> Void
    @State private var failed = false
    /// 点过几次“再试一次”
    @State private var round = 0
    /// 说的是付款的事
    @State private var pays = false
    /// 这一页、下面那条订阅，各有多高
    @State private var tall: CGFloat = 0
    @State private var strip: CGFloat = 0

    private var live: Bool { model.mail.state == .live }
    private var ready: Bool { mail != nil || failed || !live }
    private var about: [Subscription] { ready && pays ? model.subs(about: letter) : [] }

    /// 还在取的时候高度先不动，取到了一次长到位。body 里不能读 tall：长信是边排边变高的，读了整页就跟着反复重算
    private func tell() { if ready, tall > 0 { onHeight(tall + (about.isEmpty ? 0 : strip)) } }

    var body: some View {
        let about = about
        VStack(spacing: 0) {
            Page(onHeight: { tall = $0; tell() }) {
                PageHead(title: "", back: nav.pop) {
                    menu
                    Button { model.mail.openInGmail(letter) } label: { HStack(spacing: 5) { Text(T("在 Gmail 里打开")); GlyphView(glyph: .out, size: 13) } }.buttonStyle(Pill())
                }
            } content: {
                VStack(alignment: .leading, spacing: 0) {
                    head
                    Ink.line.frame(height: 1).padding(.vertical, 13)
                    if let mail { MailText(mail: mail, more: { model.mail.openInGmail(letter) }).transition(.offset(y: Motion.calm ? 0 : 8).combined(with: .opacity)) } else if live, !failed { Waiting().transition(.identity) } else { trouble(live).transition(.opacity) }
                }
                .textSelection(.enabled).padding(.init(top: 13, leading: 14, bottom: 15, trailing: 14)).frame(maxWidth: .infinity, alignment: .leading).panelCard()
            }
            if !about.isEmpty {
                VStack(spacing: 6) { ForEach(about) { PaidRow(sub: $0) } }
                    .padding(.init(top: 0, leading: 12, bottom: 12, trailing: 12)).onGeometryChange(for: CGFloat.self) { $0.size.height } action: { strip = $0; tell() }
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .foregroundStyle(Ink.text).environment(\.openURL, OpenURLAction { Web.open($0); return .handled })
        .onAppear { pays = letter.isAboutPaying(mail); if !live { model.mail.check(force: true) } }
        .onChange(of: [ready, about.isEmpty]) { DispatchQueue.main.async(execute: tell) }  // 正文和占位的灰条正好一样高，或者下面那条没了，上面都不会再报
        .task(id: [live ? 1 : 0, round]) { await load() }
        .task(id: mail == nil) { await seen() }
    }

    /// 离开这一页就不取了；断线的连上再取
    private func load() async {
        guard mail == nil, live else { return }
        if failed { Motion.run { failed = false } }
        let got = await model.mail.read(letter)
        guard !Task.isCancelled, got != nil || live else { return }
        Motion.run { mail = got; failed = got == nil; if got != nil { pays = letter.isAboutPaying(got) } }
    }

    /// 正文露出来半秒才算读过。整封都是图片的，还没看到内容，不算
    private func seen() async {
        guard mail?.blocks.isEmpty == false, (try? await Task.sleep(for: .milliseconds(450))) != nil else { return }
        // 退回去、收起面板的动画没走完时，这里也还在跑
        if stage.shown, nav.pages.last == .letter(letter) { model.read(letter) }
    }

    private var head: some View {
        let brand = model.brands.sender(letter.from, letter.address), day = Day(letter.date, in: .current)
        return VStack(alignment: .leading, spacing: 11) {
            HStack(spacing: 11) {
                BrandIcon(brand, name: letter.from, round: brand == nil)
                VStack(alignment: .leading, spacing: 1) { Text(letter.from).body13(.semibold); if letter.from != letter.address { Text(letter.address).note12() } }.lineLimit(1).truncationMode(.middle).help(letter.address)
                Spacer(minLength: 4)
                Text(day == model.today ? Say.clock(letter.date) : "\(Say.date(day, from: model.today)) \(Say.clock(letter.date))").note12().monospacedDigit().fixedSize()
            }
            Text(letter.subject.isEmpty ? T("（没有标题）") : letter.subject).font(.system(size: 17, weight: .semibold)).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
        }
    }

    private var menu: some View {
        let muted = model.settings.muted.contains(letter.address)
        return Menu {
            Button(T("标为未读")) { model.setAside(letter, in: nav) }
            Button(muted ? T("恢复提醒 %@", letter.from) : T("不再提醒 %@", letter.from)) { model.mute(letter, !muted, in: nav) }
            if let mail, !mail.blocks.isEmpty { Button(T("拷贝全文")) { Clip.copy(mail.text); nav.say(T("已拷贝")) } }
        } label: { GlyphView(glyph: .more).foregroundStyle(Ink.second).frame(width: 30, height: 30).contentShape(.circle) }
            .menuStyle(.button).buttonStyle(RoundButton()).menuIndicator(.hidden).fixedSize().accessibilityLabel(T("更多操作"))
    }

    @ViewBuilder private func trouble(_ live: Bool) -> some View {
        VStack(alignment: .leading, spacing: 11) {
            if !letter.snippet.isEmpty { Text(letter.snippet).body13().fixedSize(horizontal: false, vertical: true) }
            switch model.mail.state {
            case .locked: Unlock()
            case .live: Text(T("没取到正文，可能已经归档或删掉了")).note12(); Button(T("再试一次")) { round += 1 }.buttonStyle(Pill())
            case .off, .broken: Text(T("邮箱停着，重新连接后才能看正文")).note12()
            case .connecting, .offline: Text(T("没连上 Gmail，连上后自动显示正文")).note12()
            }
        }
    }

    /// 等正文的时候先占个位置。很快就到的，不闪这一下
    private struct Waiting: View {
        @State private var on = false
        @State private var dim = false
        var body: some View {
            VStack(alignment: .leading, spacing: 10) { ForEach([1.0, 0.92, 0.97, 0.55], id: \.self) { w in Capsule().fill(Ink.fill2).frame(height: 9).scaleEffect(x: w, anchor: .leading) } }
                .padding(.vertical, 4).opacity(on ? dim ? 0.45 : 1 : 0).accessibilityElement().accessibilityLabel(T("正在取正文"))
                .task {
                    guard (try? await Task.sleep(for: .milliseconds(400))) != nil else { return }
                    withAnimation(.easeOut(duration: 0.2)) { on = true }
                    if !Motion.calm { withAnimation(.easeInOut(duration: 0.75).repeatForever()) { dim = true } }
                }
        }
    }
}

/// 正文：一段一段排好，网址能点，字能选
private struct MailText: View {
    @Environment(\.openURL) private var openURL
    let mail: MailBody
    let more: () -> Void
    private let pieces: [ArraySlice<MailBody.Block>]

    init(mail: MailBody, more: @escaping () -> Void) { self.mail = mail; self.more = more; pieces = Self.pieces(mail.blocks) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if mail.blocks.isEmpty { Text(T("这封信里没有文字，多半是图片")).note12() }
            // 长信只排看得见的那几块
            if pieces.count > 40 { LazyVStack(alignment: .leading, spacing: 0) { blocks } } else { blocks }
            if mail.cut { door(.out, T("后面还有，去 Gmail 里看")).padding(.top, 12) }
            ForEach(Array(mail.files.prefix(5).enumerated()), id: \.offset) { i, name in door(.clip, name).padding(.top, i == 0 ? 14 : 5) }
            if mail.files.count > 5 { door(.clip, T("还有 %d 个附件", mail.files.count - 5)).padding(.top, 5) }
        }
    }

    /// 连着的几段并成一块，能一起选中，排起来也快。链接去的网站不同就分开：鼠标停在上面，要说得准去哪
    private static func pieces(_ blocks: [MailBody.Block]) -> [ArraySlice<MailBody.Block>] {
        func plain(_ b: MailBody.Block) -> Bool { b.kind == .text || b.kind == .title }
        var out: [ArraySlice<MailBody.Block>] = [], hosts: [String] = [], room = 0
        for i in blocks.indices {
            let b = blocks[i], mine = b.hosts, whole = hosts.isEmpty ? mine : hosts
            if let last = out.last?.last, plain(b), plain(last), b.quoted == last.quoted, b.indent == last.indent, mine.allSatisfy(whole.contains), room > 0 { out[out.count - 1] = blocks[out[out.count - 1].startIndex...i]; hosts = whole } else { out.append(blocks[i...i]); hosts = mine; room = 1500 }
            room -= b.text.count
        }
        return out
    }

    private var blocks: some View {
        ForEach(Array(pieces.enumerated()), id: \.offset) { i, piece in
            // 连着的几块引用，左边的竖线不断开
            let b = piece.first!, gap: CGFloat = i == 0 ? 0 : !b.apart ? b.kind == .row ? 5 : 3 : b.kind == .title ? 15 : 10, joined = b.quoted && i > 0 && pieces[i - 1].last!.quoted
            view(piece).padding(.leading, CGFloat(max(0, min(b.indent, 5))) * 17)
                .padding(.leading, b.quoted ? 12 : 0).padding(.top, joined ? gap : 0).overlay(alignment: .leading) { if b.quoted { Ink.fill2.frame(width: 2.5) } }
                .frame(maxWidth: .infinity, alignment: .leading).padding(.top, joined ? 0 : gap)
                .modifier(Whither(hosts: piece.flatMap(\.hosts)))
        }
    }

    @ViewBuilder private func view(_ piece: ArraySlice<MailBody.Block>) -> some View {
        let b = piece.first!, size = Self.size(b)
        switch b.kind {
        case .text, .title: text(piece)
        case .item(let mark): text(piece).overlay(alignment: .topLeading) { Text(mark).font(.system(size: size)).monospacedDigit().foregroundStyle(Ink.second).fixedSize().frame(width: 14, alignment: mark.count > 1 ? .trailing : .center).offset(x: -17) }
        case .code: text(piece).padding(.horizontal, 9).padding(.vertical, 7).frame(maxWidth: .infinity, alignment: .leading).background(Ink.fill, in: .rect(cornerRadius: 9, style: .continuous))
        case .button: if let url = b.cells[0].lazy.compactMap(\.link).first { Button { openURL(url) } label: { HStack(spacing: 5) { Text(b.text).lineLimit(1); GlyphView(glyph: .out, size: 12) } }.buttonStyle(Pill()) }
        case .row:
            HStack(alignment: .firstTextBaseline, spacing: 14) {
                Self.set(Self.write(b.cells[0], size, b.small ? Ink.second : Ink.text.opacity(0.75))).frame(maxWidth: .infinity, alignment: .leading)
                ForEach(Array(b.cells.dropFirst().enumerated()), id: \.offset) { _, cell in Self.set(Self.write(cell, size, Self.tone(b))).monospacedDigit().multilineTextAlignment(.trailing).layoutPriority(1) }
            }
        }
    }

    private static func size(_ b: MailBody.Block) -> CGFloat { b.kind == .title ? 16 : b.kind == .code ? 12 : b.small ? 11.5 : 13 }
    private static func tone(_ b: MailBody.Block) -> Color { b.small || b.quoted ? Ink.second : Ink.text }

    private func text(_ piece: ArraySlice<MailBody.Block>) -> some View {
        var all = AttributedString()
        for b in piece {
            if !all.characters.isEmpty {
                all += "\n"
                // 段落之间垫一行很矮的空行。复制出去，正好是空一行
                if b.apart { var thin = AttributedString("\n"); thin.font = .system(size: b.kind == .title ? 8.5 : 4.3); all += thin }
            }
            all += Self.write(b.cells[0], Self.size(b), Self.tone(b), title: b.kind == .title)
        }
        return Self.set(all)
    }

    private static func set(_ s: AttributedString) -> some View { Text(s).font(.system(size: 13)).lineSpacing(2.5).tint(Ink.link).fixedSize(horizontal: false, vertical: true) }

    private static func write(_ runs: [MailBody.Run], _ size: CGFloat, _ tone: Color, title: Bool = false) -> AttributedString {
        runs.reduce(into: AttributedString()) { all, r in
            var a = AttributedString(r.text)
            a.font = r.code ? .system(size: size - 0.5, design: .monospaced) : .system(size: size, weight: title || r.bold ? .semibold : .regular); a.foregroundColor = r.link == nil ? tone : Ink.link; a.link = r.link
            all += a
        }
    }

    /// 面板里看不了的，点了去 Gmail
    private func door(_ glyph: Glyph, _ title: String) -> some View {
        Button(action: more) {
            HStack(spacing: 7) { GlyphView(glyph: glyph, size: 14).foregroundStyle(Ink.second); Text(title).font(.system(size: 12, weight: .medium)).lineLimit(1).truncationMode(.middle); Spacer(minLength: 0); if glyph != .out { GlyphView(glyph: .out, size: 11).foregroundStyle(Ink.third) } }
                .padding(.horizontal, 10).frame(height: 30).background(Ink.fill, in: .rect(cornerRadius: 10, style: .continuous))
        }
        .buttonStyle(Press()).help(T("在 Gmail 里打开"))
    }
}

/// 鼠标停在链接上，说清楚去哪个网站
private struct Whither: ViewModifier {
    let hosts: [String]
    func body(content: Content) -> some View { if hosts.isEmpty { content } else { content.help(Set(hosts).sorted().joined(separator: "\n")) } }
}

/// 这封信是哪个订阅的商家寄来的。自己付过了，看着信就能标
private struct PaidRow: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    let sub: Subscription
    @State private var stamped = false

    var body: some View {
        let due = sub.payable(on: model.today), done = due == nil ? sub.settled(on: model.today) : nil
        HStack(spacing: 11) {
            BrandIcon(model.brand(sub), name: sub.name, size: 30)
            VStack(alignment: .leading, spacing: 1) {
                Text(sub.name).body13(.semibold)
                HStack(spacing: 4) { if done != nil { GlyphView(glyph: .check, size: 11, weight: 2.4).foregroundStyle(Ink.ok) }; Text(done.map { Say.paid($0, then: sub.coming(from: model.today), today: model.today) } ?? Say.line(sub, today: model.today)).note12().monospacedDigit().minimumScaleFactor(0.85) }
            }
            .lineLimit(1)
            Spacer(minLength: 0)
            Text(Money.text(sub.amount, sub.currency)).body13(.medium).monospacedDigit().fixedSize()
            ZStack {
                if stamped { GlyphView(glyph: .paw, size: 30).foregroundStyle(Ink.ok).rotationEffect(.degrees(-14)).transition(.scale(scale: 2.1).combined(with: .opacity)) } else if let due { Button(T("已付")) { pay(due) }.buttonStyle(Pill(kind: .card)).help(T("自己付过了，这期不再提醒")) } else { Button(T("撤销")) { model.unpay(sub.id) }.buttonStyle(Pill()) }
            }
            .frame(minWidth: 52)
        }
        .padding(.init(top: 7, leading: 9, bottom: 7, trailing: 9)).panelCard()
    }

    private func pay(_ due: Charge) {
        guard !stamped else { return }
        Motion.run(Motion.pop) { stamped = true }
        DispatchQueue.main.asyncAfter(deadline: .now() + (Motion.calm ? 0.1 : 0.42)) { model.pay(sub.id, due: due.day, in: nil); Motion.run { stamped = false } }
    }
}
