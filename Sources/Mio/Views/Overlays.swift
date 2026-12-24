import MioCore
import SwiftUI

/// 底部的提示条，能撤销的给一个“撤销”
struct ToastView: View {
    let toast: Nav.Toast
    let nav: Nav

    var body: some View {
        let back = Color(Color(hex: 0x1C2024), Color(hex: 0xE9EEF1)), text = Color(.white, Color(hex: 0x14191C))
        HStack(spacing: 10) {
            Text(toast.text).body13().monospacedDigit().lineLimit(1).truncationMode(.middle)
            if let undo = toast.undo {
                Button { nav.closeToast(); undo() } label: { Text(T("撤销")).body13(.semibold).padding(.horizontal, 13).frame(height: 28).background(text.opacity(0.16), in: .capsule).contentShape(.capsule) }
                    .buttonStyle(Press(scale: 0.94)).keyboardShortcut("z").padding(.trailing, -10)
            }
        }
        .foregroundStyle(text).padding(.horizontal, 17).frame(height: 42).background(back, in: .capsule).shadow(color: .black.opacity(0.26), radius: 12, y: 8)
        .padding(.horizontal, 12).padding(.bottom, 14)
        .accessibilityElement(children: .contain)
        .transition(.asymmetric(insertion: .offset(y: 24).combined(with: .scale(scale: 0.94)).combined(with: .opacity), removal: .offset(y: 8).combined(with: .opacity)))
    }
}

/// 确认框。退订时猫会探头问一句；删除、断开这类不可逆的不放猫。
struct AskView: View {
    @Environment(Model.self) private var model
    let ask: Nav.Ask
    let nav: Nav
    var centered = false
    @State private var up = false

    var body: some View {
        let cat = ask.cat && model.settings.showCat
        ZStack(alignment: centered ? .center : .bottom) {
            Color(hex: 0x08161C, 0.26).contentShape(.rect).onTapGesture(perform: close)
            VStack(spacing: 0) {
                Text(ask.title).font(.system(size: 15, weight: .semibold)).multilineTextAlignment(.center)
                Text(ask.text).body13().foregroundStyle(Ink.second).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true).padding(.init(top: 6, leading: 4, bottom: 15, trailing: 4))
                if ask.choices.count == 2 { HStack(spacing: 8) { ForEach(ask.choices) { button($0) } } } else { VStack(spacing: 7) { ForEach(ask.choices) { button($0) } } }
            }
            .padding(.init(top: 22, leading: 18, bottom: 16, trailing: 18)).frame(maxWidth: 340)
            .background(Ink.window, in: .rect(cornerRadius: 24, style: .continuous)).overlay(RoundedRectangle(cornerRadius: 24, style: .continuous).strokeBorder(Ink.line, lineWidth: 0.5))
            .shadow(color: .black.opacity(0.3), radius: 20, y: 14)
            .overlay(alignment: .top) { if cat { Paws(coat: model.settings.coat).offset(y: -9) } }
            .background(alignment: .top) { if cat { Cat(coat: model.settings.coat, pose: .awake, part: .head).frame(width: 104, height: 84).offset(y: up ? -67 : 8).onAppear { withAnimation(Motion.pop.swiftUI.delay(0.12)) { up = true } } } }
            .padding(12)
            .transition(.offset(y: 60).combined(with: .scale(scale: 0.96)).combined(with: .opacity))
        }
        .foregroundStyle(Ink.text).accessibilityAddTraits(.isModal)
    }

    private func button(_ c: Nav.Ask.Choice) -> some View {
        Button { close(); c.act() } label: { HStack(spacing: 5) { Text(c.title); if c.out { GlyphView(glyph: .out, size: 13, weight: 2) } } }.buttonStyle(Pill(kind: c.kind, wide: true))
    }

    private func close() { Motion.run { nav.ask = nil } }

    /// 搭在卡片边上的两只爪子
    private struct Paws: View {
        @Environment(\.colorScheme) private var scheme
        let coat: Coat
        var body: some View {
            let c: (UInt32, UInt32) = switch coat { case .orange: (0xFFF1DE, 0x7A3D17); case .black: scheme == .dark ? (0x5B6072, 0x12141A) : (0x4A4F5E, 0x1B1D25); case .white: (0xFFFFFF, 0x81787F); case .calico: (0xFFFFFF, 0x6D5A52) }
            let shape = Path(SVG.path("M4 9C4 1.5 22 1.5 22 9v3c0 7-18 7-18 0ZM60 9c0-7.5 18-7.5 18 0v3c0 7-18 7-18 0Z")), toes = Path(SVG.path("M10.2 12v4M15.8 12v4M66.2 12v4M71.8 12v4"))
            ZStack { shape.fill(Color(hex: c.0)); shape.stroke(Color(hex: c.1), lineWidth: 2); toes.stroke(Color(hex: c.1), style: StrokeStyle(lineWidth: 1.5, lineCap: .round)) }.frame(width: 82, height: 20).accessibilityHidden(true)
        }
    }
}
