import MioCore
import SwiftUI

enum CardMetrics { static let width: CGFloat = 384, room: CGFloat = 260, corner: CGFloat = 26, bead: CGFloat = 38, top: CGFloat = 12 }

/// 卡片的几个阶段：藏着、掉下来成一颗珠子、展开、缩回珠子、不见了
@Observable final class CardStage {
    enum Phase { case hidden, bead, open, shrink, gone }
    var phase = Phase.hidden
    var note: Note
    /// 菜单栏图标在卡片里的横坐标
    let icon: CGFloat
    @ObservationIgnored var hover = false { didSet { if oldValue, !hover { onLeave() } } }
    @ObservationIgnored var onLeave: () -> Void = {}
    /// 字都滑进来了，看得见了
    @ObservationIgnored var onSeen: () -> Void = {}

    init(note: Note, icon: CGFloat) { self.note = note; self.icon = icon }

    func drop() {
        // 还没掉下来就被收走了
        guard phase == .hidden else { return }
        if Motion.calm { withAnimation(.easeOut(duration: 0.15)) { phase = .open }; settle(); return }
        withAnimation(.timingCurve(0.3, 0.7, 0.4, 1, duration: 0.13)) { phase = .bead }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.11) { [weak self] in
            guard let self, phase == .bead else { return }
            withAnimation(Motion.base.swiftUI) { self.phase = .open }
            settle()
        }
    }

    /// 换了内容要重新等。中途被收走、又换掉的都不算看见
    func settle() { let id = note.id; DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in if let self, phase == .open, note.id == id { onSeen() } } }

    func leave() {
        if Motion.calm { withAnimation(.easeOut(duration: 0.15)) { phase = .gone }; return }
        withAnimation(.timingCurve(0.4, 0, 0.2, 1, duration: 0.21)) { phase = .shrink }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.19) { [weak self] in withAnimation(.easeIn(duration: 0.14)) { self?.phase = .gone } }
    }
}

struct CardView: View {
    let model: Model
    let stage: CardStage
    let act: (CardController.Act) -> Void
    @State private var height: CGFloat = 104

    var body: some View {
        let phase = stage.phase, open = phase == .open || (Motion.calm && phase != .hidden), away = phase == .hidden || phase == .gone, note = stage.note
        let bubble = Bubble(open: open, icon: stage.icon, height: height)
        ZStack(alignment: .topLeading) {
            // 玻璃底从珠子长成卡片
            Color.clear.glassEffect(.regular, in: .rect(cornerRadius: open ? CardMetrics.corner : CardMetrics.bead / 2, style: .continuous)).modifier(bubble)
            HStack(alignment: .bottom, spacing: 0) {
                Cat(coat: model.settings.coat, pose: note.isMail ? .mail : .awake).frame(width: 86, height: CatNSView.height(width: 86))
                    .overlay(alignment: .bottomTrailing) {
                        if let name = note.name { BrandIcon(note.brand, name: name, size: 28).background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Ink.window).padding(-2.5)).offset(x: -1, y: 1) }
                    }
                    .scaleEffect(open ? 1 : 0.2, anchor: .bottom).opacity(open ? 1 : 0)
                    .padding(.init(top: 0, leading: 7, bottom: 7, trailing: 5))
                VStack(alignment: .leading, spacing: 1) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) { Text(note.title).font(.system(size: 14, weight: .semibold)).lineLimit(1); Spacer(minLength: 0); Text(T("现在")).note12() }.modifier(Come(open: open, order: 0))
                    ForEach(Array(note.lines.enumerated()), id: \.offset) { i, text in
                        Text(text).font(.system(size: note.isMail && i > 0 ? 12 : 13)).foregroundStyle(note.isMail && i == 0 ? Ink.text : Ink.second).monospacedDigit().lineLimit(1).modifier(Come(open: open, order: i + 1))
                    }
                    buttons(note).padding(.top, 9).modifier(Come(open: open, order: note.lines.count + 1))
                }
                .padding(.init(top: 13, leading: 0, bottom: 12, trailing: 15)).frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(width: CardMetrics.width, alignment: .bottomLeading).fixedSize(horizontal: false, vertical: true)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            .contentShape(.rect(cornerRadius: CardMetrics.corner)).onTapGesture { act(.open) }.onHover { stage.hover = $0 }
            .opacity(open ? 1 : 0)
            .mask(alignment: .topLeading) { RoundedRectangle(cornerRadius: open ? CardMetrics.corner : CardMetrics.bead / 2, style: .continuous).modifier(bubble) }
        }
        .foregroundStyle(Ink.text)
        .scaleEffect(away && !Motion.calm ? 0.35 : 1, anchor: UnitPoint(x: stage.icon / CardMetrics.width, y: 0)).offset(y: away && !Motion.calm ? -30 : 0).opacity(away ? 0 : 1)
        .padding(.top, CardMetrics.top).padding(.horizontal, PanelMetrics.side).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .environment(model).spoken()
    }

    @ViewBuilder private func buttons(_ note: Note) -> some View {
        HStack(spacing: 7) {
            if note.isMail {
                Button(T("标为已读")) { act(.read) }.buttonStyle(Pill(kind: .card))
                Button(note.letters.count == 1 ? T("打开") : T("查看")) { act(.view) }.buttonStyle(Pill(kind: .card))
            } else {
                Button { act(.ok) } label: { HStack(spacing: 5) { GlyphView(glyph: .check, size: 13, weight: 2); Text(note.charges.count > 1 ? T("全部知道了") : T("知道了")) } }.buttonStyle(Pill(kind: .card))
                if note.charges.count == 1, !note.charges[0].charge.trialEnd { Button(T("已付")) { act(.paid) }.buttonStyle(Pill(kind: .card)).help(T("自己付过了，这期不再提醒")) }
                // 几个一起时，用扣款最早的那个决定能推迟到什么时候
                if let first = note.charges.min(by: { $0.charge.day < $1.charge.day }) { LaterMenu(options: model.plan.laterOptions(first.charge, now: Now.date)) { act(.later($0)) } }
            }
        }
    }

    /// 珠子或卡片的大小和位置，玻璃底和内容的裁切用同一份
    private struct Bubble: ViewModifier {
        let open: Bool, icon: CGFloat, height: CGFloat
        func body(content: Content) -> some View {
            content.frame(width: open ? CardMetrics.width : CardMetrics.bead, height: open ? height : CardMetrics.bead).offset(x: open ? 0 : icon - CardMetrics.bead / 2, y: open ? 0 : -CardMetrics.top + 4)
        }
    }

    /// 文字一行接一行滑进来
    private struct Come: ViewModifier {
        let open: Bool, order: Int
        func body(content: Content) -> some View { content.offset(x: open || Motion.calm ? 0 : 18).opacity(open ? 1 : 0).animation(open ? Motion.base.swiftUI.delay(0.05 + Double(order) * 0.03) : .easeOut(duration: 0.1), value: open) }
    }
}
