import MioCore
import Observation
import SwiftUI

/// 图标从列表飞到编辑页，再飞回来。真图标在飞的时候先藏起来。
@Observable final class Flights {
    struct One: Identifiable { let id = UUID(); let sub: UUID; let brand: Brand?; let name: String; let from: CGRect; let to: CGRect }
    private(set) var list: [One] = []
    /// 列表里每个图标在首页上的位置（首页被盖住时会左移，这里不算），编辑页大图标的位置
    @ObservationIgnored var rows: [UUID: CGRect] = [:]
    @ObservationIgnored var big = CGRect(x: 16, y: 55, width: 58, height: 58)
    /// 列表能看见的范围，飞的终点在外面就不飞
    @ObservationIgnored var visible = CGRect(x: 0, y: 48, width: 380, height: 900)

    func hides(_ id: UUID) -> Bool { list.contains { $0.sub == id } }

    func out(_ s: Subscription, _ brand: Brand?) { if let from = rows[s.id] { fly(s, brand, from, big) } }
    func home(_ s: Subscription, _ brand: Brand?) { if let to = rows[s.id], visible.contains(CGPoint(x: to.midX, y: to.midY)) { fly(s, brand, big, to) } }
    private func fly(_ s: Subscription, _ brand: Brand?, _ from: CGRect, _ to: CGRect) {
        guard !Motion.calm else { return }
        list.removeAll { $0.sub == s.id }; list.append(One(sub: s.id, brand: brand, name: s.name, from: from, to: to))
    }
    fileprivate func land(_ one: One) { list.removeAll { $0.id == one.id } }
}

struct FlightLayer: View {
    let flights: Flights
    var body: some View {
        ZStack(alignment: .topLeading) { Color.clear; ForEach(flights.list) { Flying(one: $0, flights: flights) } }.allowsHitTesting(false)
    }

    private struct Flying: View {
        let one: Flights.One
        let flights: Flights
        @State private var there = false
        var body: some View {
            let r = there ? one.to : one.from, size = max(one.from.width, one.to.width)
            BrandIcon(one.brand, name: one.name, size: size).scaleEffect(r.width / size, anchor: .topLeading).offset(x: r.minX, y: r.minY)
                .onAppear { withAnimation(Motion.base.swiftUI, completionCriteria: .logicallyComplete) { there = true } completion: { flights.land(one) } }
        }
    }
}

/// 列表里的图标：记下自己的位置，飞的时候藏起来
struct TakeOff: ViewModifier {
    @Environment(Flights.self) private var flights: Flights?
    let id: UUID
    func body(content: Content) -> some View {
        content.opacity(flights?.hides(id) == true ? 0 : 1).onGeometryChange(for: CGRect.self) { $0.frame(in: .named("home")) } action: { flights?.rows[id] = $0 }
    }
}

/// 编辑页的大图标：飞到之前先藏起来
struct Landing: ViewModifier {
    @Environment(Flights.self) private var flights: Flights?
    let id: UUID
    func body(content: Content) -> some View { content.opacity(flights?.hides(id) == true ? 0 : 1) }
}
