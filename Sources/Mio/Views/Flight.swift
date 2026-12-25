import MioCore
import Observation
import SwiftUI

/// 图标、银行卡从列表飞到自己那一页，再飞回来。真的那个在飞的时候先藏起来。
@Observable final class Flights {
    enum Cargo { case icon(Brand?, String), card(Card) }
    struct One: Identifiable { let id = UUID(); let of: UUID; let cargo: Cargo; let from: CGRect; let to: CGRect }
    private(set) var list: [One] = []
    /// 列表里每个图标在首页上的位置（首页被盖住时会左移，这里不算），编辑页大图标的位置
    @ObservationIgnored var rows: [UUID: CGRect] = [:]
    @ObservationIgnored var big = CGRect(x: 16, y: 55, width: 58, height: 58)
    /// 列表能看见的范围，飞的终点在外面就不飞
    @ObservationIgnored var visible = CGRect(x: 0, y: 48, width: 380, height: 900)

    /// 右半边有多宽，卡那一页上大卡片现在在哪
    @ObservationIgnored var room: CGFloat = 0
    @ObservationIgnored var stand = CGRect.zero

    func hides(_ id: UUID) -> Bool { list.contains { $0.of == id } }

    func out(_ s: Subscription, _ brand: Brand?) { if let from = rows[s.id] { fly(s.id, .icon(brand, s.name), from, big) } }
    func home(_ s: Subscription, _ brand: Brand?) { if let to = seat(s.id) { fly(s.id, .icon(brand, s.name), big, to) } }
    func out(_ c: Card, cat: Bool) { if let from = rows[c.id] { fly(c.id, .card(c), from, Stand.place(in: room, cat: cat)) } }
    func home(_ c: Card) { if let to = seat(c.id) { fly(c.id, .card(c), stand, to) } }
    private func seat(_ id: UUID) -> CGRect? { rows[id].flatMap { visible.contains(CGPoint(x: $0.midX, y: $0.midY)) ? $0 : nil } }
    private func fly(_ id: UUID, _ cargo: Cargo, _ from: CGRect, _ to: CGRect) {
        guard !Motion.calm else { return }
        list.removeAll { $0.of == id }; list.append(One(of: id, cargo: cargo, from: from, to: to))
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
            Group { switch one.cargo { case .icon(let brand, let name): BrandIcon(brand, name: name, size: size); case .card(let c): CardFace(card: c, width: size) } }
                .scaleEffect(r.width / size, anchor: .topLeading).offset(x: r.minX, y: r.minY)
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
