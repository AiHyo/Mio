import AppKit
import SwiftUI

/// 全应用共用的几条弹簧曲线，和预览里的一致
enum Motion {
    struct Spring {
        let response: Double, damping: Double

        var swiftUI: Animation { .spring(response: response, dampingFraction: damping) }

        func animation(_ key: String) -> CASpringAnimation {
            let a = CASpringAnimation(keyPath: key), w = 2 * Double.pi / response
            a.mass = 1; a.stiffness = w * w; a.damping = 2 * damping * w; a.duration = a.settlingDuration
            return a
        }
    }

    static let base = Spring(response: 0.36, damping: 0.84), pop = Spring(response: 0.42, damping: 0.56), soft = Spring(response: 0.6, damping: 0.9), quick = Spring(response: 0.22, damping: 1)

    /// 系统打开了“减弱动态效果”
    static var calm: Bool { Shelf.calm ?? NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    /// 执行一次带弹簧的改动；减弱动态效果时只淡入淡出
    static func run<T>(_ spring: Spring = base, _ change: () -> T) -> T { withAnimation(calm ? .easeOut(duration: 0.12) : spring.swiftUI, change) }
}
