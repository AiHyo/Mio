import MioCore
import SwiftUI

/// 猫从卡片后面跳上来，落下时两只爪子搭住上沿。头、身子、爪子是一整只，用同一条弹簧。
/// 猫放在卡片后面，爪子盖在卡片前面，分别用 climbing 和 paws 加上去。
struct Climb {
    static let size = CGSize(width: 88, height: 71)
    /// 站好以后头露出多高，藏着的时候整只再低多少
    static let rise: CGFloat = 68, down: CGFloat = 78
    /// 弹簧冲过头、跳到最高的时刻。这时爪子整个在沿上面，从卡片后面换到前面看不出来
    static let top = 0.25

    fileprivate var up = false, over = false
}

extension Binding<Climb> {
    @MainActor func start(after delay: Double) {
        guard !Motion.calm else { return wrappedValue = Climb(up: true, over: true) }
        withAnimation(Motion.pop.swiftUI.delay(delay)) { wrappedValue.up = true }
        withAnimation(.linear(duration: 0.001).delay(delay + Climb.top)) { wrappedValue.over = true }
    }
}

extension View {
    /// away 是卡片正从别处飞来，还不在这里
    func climbing(_ climb: Climb, _ coat: Coat?, pose: Pose = .awake, away: Bool = false) -> some View {
        background(alignment: .top) {
            if let coat { Cat(coat: coat, pose: pose, part: .peek).frame(width: Climb.size.width, height: Climb.size.height).offset(y: (climb.up ? 0 : Climb.down) - Climb.rise).opacity(away ? 0 : 1) }
        }
    }

    func paws(_ climb: Climb, _ coat: Coat?, away: Bool = false) -> some View {
        overlay(alignment: .top) {
            if let coat { Paws(coat: coat).offset(y: climb.up ? 0 : Climb.down).frame(height: 40).mask(alignment: .top) { Rectangle().frame(height: climb.over ? 40 : 20) }.offset(y: -20).opacity(away ? 0 : 1).allowsHitTesting(false).accessibilityHidden(true) }
        }
    }
}

/// 两只爪子，边从正中穿过
private struct Paws: View {
    let coat: Coat

    var body: some View {
        let fur = Fur(coat), k = Climb.size.width / 104
        Path { p in for x in [-19.8, 19.8] { p.addPath(Path(CatShape.paw), transform: .init(a: k, b: 0, c: 0, d: k, tx: 30 + x * k, ty: 8)) } }
            .fill(Color(cgColor: fur.fur)).stroke(Color(cgColor: fur.line), lineWidth: CatShape.line * k).frame(width: 60, height: 16)
    }
}
