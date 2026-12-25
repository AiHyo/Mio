import MioCore
import SwiftUI

enum PanelMetrics {
    static let width: CGFloat = 380, side: CGFloat = 44, below: CGFloat = 60, corner: CGFloat = 28
}

enum Pane: String, CaseIterable { case subs, cards, mail, remind, look, general }

private struct OpenPaneKey: EnvironmentKey { nonisolated static let defaultValue: @MainActor (Pane?) -> Void = { _ in } }
extension EnvironmentValues { var openPane: @MainActor (Pane?) -> Void { get { self[OpenPaneKey.self] } set { self[OpenPaneKey.self] = newValue } } }

/// 面板出现和消失的开关，由外面的窗口控制
@Observable final class PanelStage { var shown = false; var anchor = UnitPoint.top; var limit: CGFloat = 700 }

/// 菜单栏下面的玻璃面板。高度跟着当前这一页走。
struct PanelView: View {
    let model: Model
    let stage: PanelStage
    let openPane: @MainActor (Pane?) -> Void
    @State private var flights = Flights()
    @State private var heights: [Nav.Page?: CGFloat] = [:]
    @State private var ready = false

    var body: some View {
        let nav = model.panel, top = nav.pages.last, height = min(stage.limit, heights[top] ?? heights[nil] ?? 420)
        ZStack(alignment: .top) {
            HomePage { report(nil, $0) }.coordinateSpace(.named("home")).modifier(Under(covered: !nav.pages.isEmpty))
            ForEach(Array(nav.pages.enumerated()), id: \.element) { i, page in
                content(page).modifier(Under(covered: i < nav.pages.count - 1)).zIndex(Double(i + 1)).transition(.page)
            }
        }
        .frame(width: PanelMetrics.width, height: height, alignment: .top)
        .overlay(alignment: .topLeading) { FlightLayer(flights: flights) }
        .overlay(alignment: .bottom) { if let t = nav.toast { ToastView(toast: t, nav: nav).id(t.id) } }
        .overlay { if let a = nav.ask { AskView(ask: a, nav: nav).id(a.id).transition(.opacity) } }
        .clipShape(.rect(cornerRadius: PanelMetrics.corner, style: .continuous))
        .coordinateSpace(.named("stage"))
        .glassEffect(.regular, in: .rect(cornerRadius: PanelMetrics.corner, style: .continuous))
        .scaleEffect(stage.shown || Motion.calm ? 1 : 0.9, anchor: stage.anchor).offset(y: stage.shown || Motion.calm ? 0 : -10).opacity(stage.shown ? 1 : 0)
        .padding(.horizontal, PanelMetrics.side).frame(maxHeight: .infinity, alignment: .top)
        .environment(model).environment(nav).environment(stage).environment(flights).environment(\.openPane, openPane).spoken()
    }

    @ViewBuilder private func content(_ page: Nav.Page) -> some View {
        switch page {
        case .add: AddPage { report(page, $0) }
        case .new: NewPage { report(page, $0) }
        case .found: FoundPage { report(page, $0) }
        case .card(let id): CardPage(id: id) { report(page, $0) }
        case .letter(let m):
            let mail = model.mail.ready(m)
            LetterPage(letter: m, mail: mail, album: mail.map { model.mail.album(m, $0) }) { report(page, $0) }
        case .edit(let id): EditPage(id: id, onHeight: { report(page, $0) }, leave: { if let s = model.sub(id) { flights.home(s, model.brand(s)) }; model.panel.pop() })
        }
    }

    private func report(_ page: Nav.Page?, _ h: CGFloat) {
        // 比屏幕还长的都一样高，不用跟着变
        let h = min(h, stage.limit)
        guard heights[page] != h else { return }
        if ready { Motion.run { heights[page] = h } } else { heights[page] = h; DispatchQueue.main.async { ready = true } }
    }
}

/// 被盖住的页面往左让一点并淡出
struct Under: ViewModifier {
    let covered: Bool
    func body(content: Content) -> some View { content.offset(x: covered && !Motion.calm ? -44 : 0).opacity(covered ? 0 : 1).allowsHitTesting(!covered).accessibilityHidden(covered).environment(\.covered, covered) }
}

extension AnyTransition {
    /// 新页面从右边滑进来，返回时滑回去
    static var page: AnyTransition { .asymmetric(insertion: .modifier(active: Slide(x: 76, alpha: 0), identity: Slide(x: 0, alpha: 1)), removal: .modifier(active: Slide(x: 52, alpha: 0), identity: Slide(x: 0, alpha: 1))) }
}

private struct Slide: ViewModifier {
    let x: CGFloat, alpha: Double
    func body(content: Content) -> some View { content.offset(x: Motion.calm ? 0 : x).opacity(alpha) }
}
