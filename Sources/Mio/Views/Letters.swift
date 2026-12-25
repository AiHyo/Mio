import MioCore
import MioMail
import SwiftUI

/// 面板的邮件页
struct MailList: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    @Environment(\.openPane) private var openPane

    var body: some View {
        let box = model.mail, unread = box.unread, read = box.state == .off ? [] : box.letters.filter { !$0.unread }
        VStack(spacing: 8) {
            if box.state == .off { start(T("不用装别的软件，也不经过任何第三方服务器。"), T("连接 Gmail")) }
            if box.state == .locked { Unlock().padding(12).panelCard() }
            if box.state == .broken { start(T("密码失效了，通常是改过 Google 密码。重新填一次应用专用密码就能恢复。"), T("重新连接")) }
            if !unread.isEmpty { Pile(title: T("未读"), letters: unread, all: true, most: 30) }
            if !read.isEmpty { Pile(title: T("较早"), letters: read, most: 12) }
            if box.state != .off, box.state != .broken, box.state != .locked, unread.isEmpty, read.isEmpty { Text(T("新邮件会出现在这里")).note12().frame(maxWidth: .infinity).padding(.vertical, 26).panelCard() }
        }
        .foregroundStyle(Ink.text)
    }

    private func start(_ text: String, _ title: String) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(text).body13().foregroundStyle(Ink.second).fixedSize(horizontal: false, vertical: true).padding(.horizontal, 4)
            Button(title) { openPane(.mail) }.buttonStyle(Pill(kind: .primary, wide: true))
        }
        .padding(12).panelCard()
    }

    private struct Pile: View {
        @Environment(Model.self) private var model
        @Environment(Nav.self) private var nav
        let title: String
        let letters: [Letter]
        var all = false
        /// 面板只是看一眼，太多的去 Gmail 看
        let most: Int
        @State private var hover: UInt32?
        @Namespace private var glide

        var body: some View {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    Text(title).font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.second).accessibilityAddTraits(.isHeader)
                    Spacer()
                    if all { Button { model.readAll(in: nav) } label: { Text(T("全部已读")).font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.link) }.buttonStyle(Press(scale: 0.95)) }
                }
                .padding(.init(top: 6, leading: 9, bottom: 4, trailing: 9))
                ForEach(letters.prefix(most)) { m in
                    LetterRow(letter: m, hover: hover == m.id)
                        .background { if hover == m.id { RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Ink.fill).matchedGeometryEffect(id: "glide", in: glide) } }
                        .onHover { on in withAnimation(.spring(response: 0.26, dampingFraction: 0.9)) { if on { hover = m.id } else if hover == m.id { hover = nil } } }
                        .transition(.offset(y: -10).combined(with: .opacity))
                }
                if letters.count > most {
                    Button { model.mail.openInbox() } label: { HStack(spacing: 4) { Text(T("还有 %d 封，去 Gmail 看", letters.count - most)); GlyphView(glyph: .out, size: 12) }.font(.system(size: 12, weight: .medium)).foregroundStyle(Ink.second).frame(maxWidth: .infinity).frame(height: 32) }.buttonStyle(Press())
                }
            }
            .padding(5).frame(maxWidth: .infinity, alignment: .leading).panelCard()
            // 停稳了才算，一路划过去的不取
            .task(id: hover) { if let m = letters.first(where: { $0.id == hover }), (try? await Task.sleep(for: .milliseconds(90))) != nil { model.mail.eye(m) } }
        }
    }
}

/// 更新之后要重新允许读取密码：先说清楚，点了“继续”系统才弹窗
struct Unlock: View {
    @Environment(Model.self) private var model
    static var text: String {
        Secrets.lasting ? T("新版要读取存着的 Gmail 密码，macOS 会请你输入这台 Mac 的密码，可能会连着问两次。允许之后，以后更新不再问。")
            : T("新版要读取存着的 Gmail 密码，macOS 会请你输入这台 Mac 的密码。请选“始终允许”，可能会连着问两次。")
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(Self.text).body13().foregroundStyle(Ink.second).fixedSize(horizontal: false, vertical: true).padding(.horizontal, 4)
            Button(T("继续")) { model.mail.unlock() }.buttonStyle(Pill(kind: .primary, wide: true))
        }
    }
}

struct LetterRow: View {
    @Environment(Model.self) private var model
    @Environment(Nav.self) private var nav
    let letter: Letter
    let hover: Bool

    var body: some View {
        let brand = model.brands.sender(letter.from, letter.address), muted = model.settings.muted.contains(letter.address)
        Button { nav.show(letter) } label: {
            HStack(alignment: .top, spacing: 11) {
                BrandIcon(brand, name: letter.from, round: brand == nil)
                    .overlay(alignment: .topTrailing) { Circle().fill(Ink.accent).frame(width: 10, height: 10).background(Circle().fill(Ink.window).padding(-2)).offset(x: 2, y: -2).scaleEffect(letter.unread ? 1 : 0.01).opacity(letter.unread ? 1 : 0) }
                VStack(alignment: .leading, spacing: 1) {
                    Text(letter.from).body13(letter.unread ? .semibold : .medium)
                    Text(letter.subject.isEmpty ? T("（没有标题）") : letter.subject).body13(letter.unread ? .semibold : .regular)
                    if !letter.snippet.isEmpty { Text(letter.snippet).note12() }
                }
                .lineLimit(1).foregroundStyle(letter.unread ? Ink.text : Ink.second)
                Spacer(minLength: 0)
                Text(Say.when(letter.date, today: model.today)).note12().monospacedDigit().opacity(hover ? 0 : 1).fixedSize()
            }
            .padding(.init(top: 8, leading: 9, bottom: 8, trailing: 9))
        }
        .buttonStyle(Press())
        .overlay(alignment: .topTrailing) {
            Menu {
                Button(letter.unread ? T("标为已读") : T("标为未读")) { model.mark(letter, unread: !letter.unread) }
                Button(T("在 Gmail 里打开")) { model.mail.openInGmail(letter) }
                Button(muted ? T("恢复提醒 %@", letter.from) : T("不再提醒 %@", letter.from)) { model.mute(letter, !muted, in: nav) }
            } label: { GlyphView(glyph: .more, size: 14).foregroundStyle(Ink.text).frame(width: 24, height: 24).background(Ink.button, in: .circle).contentShape(.circle) }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize().opacity(hover ? 1 : 0).padding(.init(top: 5, leading: 0, bottom: 0, trailing: 6)).accessibilityLabel(T("更多操作"))
        }
    }
}
