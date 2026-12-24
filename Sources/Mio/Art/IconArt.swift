#if DEBUG || REHEARSAL
import AppKit
import MioCore
import SwiftUI

/// 应用图标：猫从卡片后面探出头，和退订弹窗里的是同一只。只在开发版里，scripts/icon.sh 用它生成 AppIcon.icns。
struct IconArt: View {
    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 185, style: .continuous)
        ZStack(alignment: .top) {
            LinearGradient(colors: [Color(hex: 0xBDE9F2), Color(hex: 0x62B9CE), Color(hex: 0x2B7F9C)], startPoint: .top, endPoint: .bottom)
            RadialGradient(colors: [.white.opacity(0.55), .clear], center: UnitPoint(x: 0.5, y: 0.36), startRadius: 40, endRadius: 430)
            Cat(coat: .orange, pose: .awake, part: .head).frame(width: 770, height: 770 * 84 / 104).shadow(color: Color(hex: 0x0B3A4B, 0.28), radius: 22, y: 12).offset(y: 52)
            RoundedRectangle(cornerRadius: 96, style: .continuous)
                .fill(LinearGradient(colors: [.white, Color(hex: 0xEAF3F6)], startPoint: .top, endPoint: .bottom))
                .frame(width: 704, height: 420).shadow(color: Color(hex: 0x0B3A4B, 0.32), radius: 26, y: 2).offset(y: 584)
            HStack(spacing: 40) {
                Circle().fill(Color(hex: 0xF0566A)).frame(width: 74, height: 74)
                Capsule().fill(Color(hex: 0xC9DCE3)).frame(width: 330, height: 46)
            }
            .offset(y: 706)
            Paws(coat: .orange).scaleEffect(6.8).frame(width: 82 * 6.8, height: 20 * 6.8).offset(y: 524)
        }
        .frame(width: 824, height: 824).clipShape(shape)
        .overlay(shape.strokeBorder(LinearGradient(colors: [.white.opacity(0.75), .white.opacity(0.08)], startPoint: .top, endPoint: .bottom), lineWidth: 5))
        .background(shape.fill(.black.opacity(0.35)).blur(radius: 14).offset(y: 12))
        .frame(width: 1024, height: 1024).environment(\.colorScheme, .light)
    }

    /// 铺一个看不见的窗口，拍下来就是图标
    static func stage() {
        let w = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1024, height: 1024), styleMask: .borderless, backing: .buffered, defer: false)
        w.isOpaque = false; w.backgroundColor = .clear; w.hasShadow = false; w.title = "图标"; w.isReleasedWhenClosed = false; w.ignoresMouseEvents = true
        w.contentView = NSHostingView(rootView: IconArt()); w.level = Shelf.behind; w.orderFrontRegardless()
    }
}
#endif
