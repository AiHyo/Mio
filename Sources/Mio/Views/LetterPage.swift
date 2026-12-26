import MioCore
import MioMail
import SwiftUI

/// 在面板里看一封信。正文和图只在内存里。正文多半已经提前取好；网上的图点了才取，点开信时只连 Gmail
struct LetterPage: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(PanelStage.self) private var stage
    @Environment(\.displayScale) private var density
    let letter: Letter
    @State var mail: MailBody?
    @State var album: Album?
    let onHeight: (CGFloat) -> Void
    @State private var failed = false
    /// 点过几次“再试一次”，图的另算
    @State private var round = 0
    @State private var tries: [Album.Reach: Int] = [:]
    /// 断过线。连上以后，这几步没取到的图自己再取一次
    @State private var fell: Set<Album.Reach> = []
    /// 这一封点过了，网上的图取到哪一步；每一步取完了，各有几张没取到
    @State private var asked = Album.Reach.none
    @State private var lost: [Album.Reach: Int] = [:]
    /// 说的是付款的事
    @State private var pays = false
    /// 这一页、下面那条订阅，各有多高
    @State private var tall: CGFloat = 0
    @State private var strip: CGFloat = 0

    /// 整张卡片多宽，里面的字多宽
    fileprivate static let card = PanelMetrics.width - Look.panel.inset * 2, side: CGFloat = 14, inner = card - side * 2

    private var live: Bool { model.mail.state == .live }
    private var reach: Album.Reach { max(asked, model.settings.autoPictures ? .common : .none) }
    /// 正文露出来了。话都在图里、图正在取的，出来了才算
    private var visible: Bool {
        guard let mail, let album, !mail.blocks.isEmpty else { return false }
        return !mail.pictorial || album.started || !album.due(reach)
    }
    /// 信里带着的图走邮箱那条连接，断了线要等连上
    private var wired: Bool { live && mail?.pictures.contains { if case .part = $0.source { true } else { false } } == true }
    private var missed: Int { lost.values.reduce(0, +) }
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
                    if let mail, let album { notice(mail, album); MailText(mail: mail, from: letter.from, album: album, reach: reach, more: { model.mail.openInGmail(letter) }).transition(.offset(y: Motion.calm ? 0 : 8).combined(with: .opacity)) } else if live, !failed { Waiting().transition(.identity) } else { trouble(live).transition(.opacity) }
                }
                .textSelection(.enabled).padding(.init(top: 13, leading: Self.side, bottom: 15, trailing: Self.side)).frame(maxWidth: .infinity, alignment: .leading).panelCard()
            }
            if !about.isEmpty {
                VStack(spacing: 6) { ForEach(about) { PaidRow(sub: $0) } }
                    .padding(.init(top: 0, leading: 12, bottom: 12, trailing: 12)).onGeometryChange(for: CGFloat.self) { $0.size.height } action: { strip = $0; tell() }
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .foregroundStyle(Ink.text).environment(\.openURL, OpenURLAction { Web.open($0); return .handled })
        .onAppear { pays = letter.isAboutPaying(mail); if !live { fell = Set(Album.Reach.allCases); model.mail.check(force: true) } }
        .onChange(of: [ready, about.isEmpty]) { DispatchQueue.main.async(execute: tell) }  // 正文和占位的灰条正好一样高，或者下面那条没了，上面都不会再报
        .task(id: [live ? 1 : 0, round]) { await load() }
        .task(id: [album == nil, tries[.none], wired] as [AnyHashable?]) { await pull(.none) }
        .task(id: [album == nil, tries[.common], reach >= .common] as [AnyHashable?]) { await pull(.common) }
        .task(id: [album == nil, tries[.all], reach >= .all] as [AnyHashable?]) { await pull(.all) }
        .onChange(of: [live, lost] as [AnyHashable]) { if live { again(fell.intersection(lost.keys)) } else { fell = Set(Album.Reach.allCases) } }
        .task(id: visible) { await seen() }
    }

    /// 离开这一页就不取了；断线的连上再取
    private func load() async {
        guard mail == nil, live else { return }
        if failed { Motion.run { failed = false } }
        let got = await model.mail.read(letter)
        guard !Task.isCancelled, got != nil || live else { return }
        Motion.run { album = got.map { model.mail.album(letter, $0) }; mail = got; failed = got == nil; if got != nil { pays = letter.isAboutPaying(got) } }
    }

    private func pull(_ step: Album.Reach) async {
        guard let mail, let album else { return }
        model.mail.makeRoom(for: album); album.reach = reach
        if lost[step] != nil { Motion.run { lost[step] = nil } }
        if let n = await album.load(mail, step, card: Self.card, inner: Self.inner, scale: density, attached: { [model, letter] in await model.mail.read($0, of: letter) }), n > 0 { Motion.run { lost[step] = n } }
    }

    private func again(_ steps: Set<Album.Reach>) { fell.subtract(steps); for s in steps { tries[s, default: 0] += 1 } }

    /// 图没取的，在最上面说一声，点了才取。可能认得出你的另外问；没取到的能单独再试，不用先答应别的
    @ViewBuilder private func notice(_ mail: MailBody, _ album: Album) -> some View {
        switch album.next(reach) {
        case .common: bar(.shield, mail.trackers.isEmpty ? T("为保护隐私，没有加载图片") : T("拦下 %d 个追踪，图片没有加载", mail.trackers.count), T("显示图片")) { Motion.run { asked = .common } }
        case .all: bar(.shield, T("%d 张图可能让发信人知道你看过", album.risky), T("照样显示")) { Motion.run { asked = .all } }
        default: EmptyView()
        }
        if missed > 0 { bar(.image, T("%d 张图片没取到", missed), T("再试一次")) { again(Set(lost.keys)) } }
    }

    private func bar(_ glyph: Glyph, _ say: String, _ verb: String, _ act: @escaping () -> Void) -> some View {
        HStack(spacing: 7) {
            GlyphView(glyph: glyph, size: 14).foregroundStyle(Ink.second)
            Text(say).font(.system(size: 12, weight: .medium)).lineLimit(1)
            Spacer(minLength: 0)
            Button(verb, action: act).buttonStyle(Press()).font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.link)
        }
        .padding(.horizontal, 10).frame(height: 32).background(Ink.fill, in: .rect(cornerRadius: 10, style: .continuous)).padding(.bottom, 12).transition(.opacity)
    }

    /// 正文露出来半秒才算读过
    private func seen() async {
        guard visible, (try? await Task.sleep(for: .milliseconds(450))) != nil else { return }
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
                VStack(alignment: .trailing, spacing: 1) {
                    Text(day == model.today ? Say.clock(letter.date) : "\(Say.date(day, from: model.today)) \(Say.clock(letter.date))").note12()
                    if let sites = mail?.trackers, !sites.isEmpty { let say = T("拦下 %d 个追踪：发信人想靠它们知道你看没看", sites.count); HStack(spacing: 3) { GlyphView(glyph: .shield, size: 11); Text("\(sites.count)").note12() }.foregroundStyle(Ink.second).accessibilityElement().accessibilityLabel(say).help(([say] + Set(sites).sorted().prefix(8)).joined(separator: "\n")) }
                }
                .monospacedDigit().fixedSize()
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
    let album: Album
    let reach: Album.Reach
    let more: () -> Void
    private let pieces: [ArraySlice<MailBody.Block>]

    init(mail: MailBody, from: String, album: Album, reach: Album.Reach, more: @escaping () -> Void) {
        self.mail = mail; self.album = album; self.reach = reach; self.more = more
        // 商标的说明不用再念一遍，上面已经写着发件人了。信里没有别的字，就都留着
        let lone = !mail.blocks.contains { $0.kind != .image && !$0.text.isEmpty }
        pieces = Self.pieces(mail.blocks) { b in b.kind == .image && b.pictures.allSatisfy { album.shut($0, reach) } && (b.text.isEmpty || !lone && b.names(from)) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if mail.blocks.isEmpty { Text(T("这封信里没有能显示的内容")).note12() }
            // 长信只排看得见的那几块
            if pieces.count > 40 { LazyVStack(alignment: .leading, spacing: 0) { blocks } } else { blocks }
            if mail.cut { door(.out, T("后面还有，去 Gmail 里看")).padding(.top, 12) }
            ForEach(Array(mail.files.prefix(5).enumerated()), id: \.offset) { i, name in door(.clip, name).padding(.top, i == 0 ? 14 : 5) }
            if mail.files.count > 5 { door(.clip, T("还有 %d 个附件", mail.files.count - 5)).padding(.top, 5) }
        }
    }

    /// 连着的几段并成一块，能一起选中，排起来也快。链接去的网站不同就分开：鼠标停在上面，要说得准去哪。空着的跳过，也不并过去，图出来时别的不用重排
    private static func pieces(_ blocks: [MailBody.Block], empty: (MailBody.Block) -> Bool) -> [ArraySlice<MailBody.Block>] {
        func plain(_ b: MailBody.Block) -> Bool { (b.kind == .text || b.kind == .title) && b.pictures.isEmpty }
        var out: [ArraySlice<MailBody.Block>] = [], hosts: [String] = [], room = 0
        for i in blocks.indices where !empty(blocks[i]) {
            let b = blocks[i], mine = b.hosts, whole = hosts.isEmpty ? mine : hosts
            if let last = out.last?.last, out.last?.endIndex == i, plain(b), plain(last), b.quoted == last.quoted, b.indent == last.indent, mine.allSatisfy(whole.contains), room > 0 { out[out.count - 1] = blocks[out[out.count - 1].startIndex...i]; hosts = whole } else { out.append(blocks[i...i]); hosts = mine; room = 1500 }
            room -= b.text.count
        }
        return out
    }

    private var blocks: some View {
        ForEach(Array(pieces.enumerated()), id: \.element.startIndex) { i, piece in
            // 连着的几块引用，左边的竖线不断开
            let b = piece.first!, gap: CGFloat = i == 0 ? 0 : !b.apart ? b.kind == .row ? 5 : 3 : b.kind == .title ? 15 : 10, joined = b.quoted && i > 0 && pieces[i - 1].last!.quoted
            Group {
                if b.kind == .image {
                    // 图和图之间照原来隔多高，切成几条的正好接上；没取到的不留空
                    Rack(block: b, album: album, reach: reach, gap: i == 0 ? 0 : pieces[i - 1].last!.kind == .image ? b.air < 4 ? 0 : min(b.air, 12) : 12)
                } else if let icon = b.pictures.first {
                    HStack(alignment: b.text.count > 60 ? .top : .center, spacing: 9) { if !album.gone(icon, reach) { Shot(picture: icon, album: album, room: b.rooms(0, 0)[0]) }; view(piece) }.padding(.top, joined ? 0 : gap)
                } else { view(piece).padding(.top, joined ? 0 : gap) }
            }
            .padding(.leading, CGFloat(max(0, min(b.indent, 5))) * 17)
            .padding(.leading, b.quoted ? 12 : 0).padding(.top, joined ? gap : 0).overlay(alignment: .leading) { if b.quoted { Ink.fill2.frame(width: 2.5) } }
            .frame(maxWidth: .infinity, alignment: .leading)
            .modifier(Whither(hosts: b.kind == .image ? [] : piece.flatMap(\.hosts)))
        }
    }

    @ViewBuilder private func view(_ piece: ArraySlice<MailBody.Block>) -> some View {
        let b = piece.first!, size = Self.size(b)
        switch b.kind {
        case .image: EmptyView()
        case .text, .title: text(piece)
        case .item(let mark): text(piece).overlay(alignment: .topLeading) { Text(mark).font(.system(size: size)).monospacedDigit().foregroundStyle(Ink.second).fixedSize().frame(width: 14, alignment: mark.count > 1 ? .trailing : .center).offset(x: -17) }
        case .code: text(piece).padding(.horizontal, 9).padding(.vertical, 7).frame(maxWidth: .infinity, alignment: .leading).background(Ink.fill, in: .rect(cornerRadius: 9, style: .continuous))
        case .button:
            Flow(gap: 7, leading: true) {
                ForEach(Array(b.cells.enumerated()), id: \.offset) { _, cell in
                    if let url = cell.lazy.compactMap(\.link).first { Button { openURL(url) } label: { HStack(spacing: 5) { Text(cell.map(\.text).joined()).lineLimit(1); GlyphView(glyph: .out, size: 12) } }.buttonStyle(Pill()) }
                }
            }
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

/// 一行图。大图占满整张卡片，别的和字对齐
private struct Rack: View {
    @Environment(\.displayScale) private var density
    let block: MailBody.Block
    let album: Album
    let reach: Album.Reach
    let gap: CGFloat

    var body: some View {
        if block.pictures.contains(where: { !album.gone($0, reach) }) {
            // 同一行里别的还在，没取到的就留着位置写上说明。没说明的不占了，除非是一张图切开的，少一块就对不齐
            let joined = block.rank == .joined, shown = zip(block.pictures, block.rooms(LetterPage.card, LetterPage.inner)).filter { p, _ in joined || !p.alt.isEmpty || !album.gone(p, reach) }
            let sizes = shown.map { album.size($0, $1, density) }, wide = (joined || shown.count == 1) && sizes.reduce(0) { $0 + $1.width } > LetterPage.inner
            // 一张图切开的几格，缩小后高低会差一点点，拉成一样高
            let tall = joined ? sizes.map(\.height).max() : nil
            row(joined ? 0 : MailBody.Block.gap) { ForEach(shown, id: \.0.id) { p, r in Shot(picture: p, album: album, room: r, wide: wide, tall: tall, gone: album.gone(p, reach)) } }
                .frame(maxWidth: wide ? .infinity : nil).padding(.horizontal, wide ? -LetterPage.side : 0).padding(.top, gap)
        } else if !block.text.isEmpty {
            // 图没有，和浏览器一样看它自带的说明
            VStack(alignment: .leading, spacing: 3) { ForEach(block.pictures.filter { !$0.alt.isEmpty }, id: \.id) { p in Label(picture: p) } }.padding(.top, max(gap, 8)).padding(.bottom, 6)
        }
    }

    @ViewBuilder private func row(_ space: CGFloat, @ViewBuilder _ shots: () -> some View) -> some View {
        if block.rank == .flow { Flow(gap: space, leading: true) { shots() } } else { HStack(spacing: space, content: shots) }
    }

    private struct Label: View {
        @Environment(\.openURL) private var openURL
        let picture: MailBody.Picture
        var body: some View {
            if let url = picture.link { Button { openURL(url) } label: { Text(picture.alt).body13().foregroundStyle(Ink.link) }.buttonStyle(.plain).pointerStyle(.link).help(url.host() ?? "") } else { Text(picture.alt).body13().foregroundStyle(Ink.second) }
        }
    }
}

/// 一张图。没取来之前先占着位置，来了淡入
private struct Shot: View {
    @Environment(\.openURL) private var openURL
    @Environment(\.displayScale) private var density
    @Environment(\.colorScheme) private var scheme
    let picture: MailBody.Picture
    let album: Album
    let room: (room: Double, inner: Double)
    var wide = false
    /// 同一行最高的有多高，差得不多就跟它一样
    var tall: CGFloat?
    /// 不会来了：没答应取，或者没取到
    var gone = false

    var body: some View {
        let shot = album[picture]
        if let url = picture.link { Button { openURL(url) } label: { art(shot) }.buttonStyle(Press(scale: 0.985)).pointerStyle(.link).help(url.host() ?? "").accessibilityLabel(picture.alt.isEmpty ? T("图片") : picture.alt) } else { art(shot).accessibilityElement().accessibilityLabel(picture.alt).accessibilityAddTraits(.isImage).accessibilityHidden(picture.alt.isEmpty) }
    }

    private func art(_ shot: Album.Shot) -> some View {
        var size = album.size(picture, room, density)
        if let tall, tall - size.height <= 3 { size.height = tall }
        let big = size.width > 90 && size.height > 26
        return ZStack {
            if let image = shot.image {
                let back = plate(shot.tone)
                Image(decorative: image, scale: 1).resizable().interpolation(.high).padding(back == nil || wide ? 0 : min(5, size.height / 8))
                    .background(back.map { Color(hex: $0) } ?? .clear, in: .rect(cornerRadius: wide ? 0 : min(8, size.height / 5), style: .continuous)).transition(.opacity)
            } else {
                Ink.fill.overlay { if gone && min(size.width, size.height) >= 20 || big { HStack(spacing: 6) { if gone { GlyphView(glyph: .image, size: 13) }; if big, !picture.alt.isEmpty { Text(picture.alt).font(.system(size: 11)).lineLimit(2).multilineTextAlignment(.center) } }.foregroundStyle(Ink.third).padding(.horizontal, 12) } }.clipShape(.rect(cornerRadius: wide ? 0 : 6, style: .continuous)).transition(.opacity)
            }
        }
        .frame(width: size.width, height: size.height).contentShape(.rect).animation(.easeOut(duration: 0.22), value: shot.image == nil)
    }

    /// 透明的图，放在这张卡片上看不清的，垫上它原本的底色。深色时整幅的都垫，免得同一封信里几条不一样
    private func plate(_ tone: Int) -> UInt32? {
        guard tone >= 0 else { return nil }
        let dark = scheme == .dark, light = { (c: UInt32) in Int((c >> 16 & 255) * 21 + (c >> 8 & 255) * 72 + (c & 255) * 7) / 100 }
        guard abs(tone - (dark ? 40 : 245)) < 70 || dark && wide else { return nil }
        if let own = picture.backdrop ?? (dark ? 0xFFFFFF : nil), abs(light(own) - tone) >= 50 { return own }
        return tone < 128 ? 0xFFFFFF : 0x22282C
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
