#if DEBUG
import AppKit
import ImageIO
import MioCore

/// 只在开发版里有：按脚本演一遍，给截图和测试用。例如 MIO_REHEARSE="open;wait 1;shot a.png"
/// 平时藏在别的窗口后面演，不抢键盘、不占菜单栏；写了 loud 才到前面来。
enum Rehearsal {
    static let script = ProcessInfo.processInfo.environment["MIO_REHEARSE"]
    private(set) static var quiet = script != nil && !script!.hasPrefix("loud")

    static func start(model: Model, panel: PanelController, status: StatusItem) {
        guard let script else { return }
        let steps = script.split(separator: ";").map { $0.trimmingCharacters(in: .whitespaces) }
        Task { @MainActor in
            for step in steps {
                let p = step.split(separator: " ", maxSplits: 1).map(String.init), arg = p.count > 1 ? p[1] : ""
                @MainActor func pick() -> UUID? { model.subs.first { $0.name.hasPrefix(arg) }?.id }
                switch p[0] {
                case "loud": break
                case "wait": try? await Task.sleep(for: .seconds(Double(arg) ?? 1))
                case "open": panel.open()
                case "close": panel.close()
                case "tab": Motion.run { model.tab = arg == "mail" ? .mail : .subs }
                case "add": model.panel.push(.add)
                case "new": model.panel.draft = model.draft(name: arg, icon: model.brands.match(arg)?.key); model.panel.push(.new)
                case "edit": if let id = pick() { model.panel.push(.edit(id)) }
                case "back": model.panel.pop()
                case "ok": if let id = pick() { model.handle(id, in: model.panel) }
                case "coat": model.set { $0.coat = Coat(rawValue: arg) ?? .orange }
                case "theme": model.set { $0.theme = MioTheme(rawValue: arg) ?? .auto }
                case "smile": model.smile(3)
                case "mail": Demo.mail(model, arg)
                case "backdrop": Backdrop.show(dark: arg == "dark")
                case "shot": Camera.shoot(arg)
                case "size": print(String(format: "内存 %.1f MB", Memory.footprint)); fflush(stdout)
                case "say": print(arg); fflush(stdout)
                case "quit": NSApp.terminate(nil)
                default: print("不认识的步骤：\(step)"); fflush(stdout)
                }
            }
        }
    }
}

/// 只拍自己的窗口：不用录屏权限，也拍不到屏幕上别的东西
enum Camera {
    private typealias Shoot = @convention(c) (CGRect, CFArray, UInt32) -> Unmanaged<CGImage>?

    static func shoot(_ path: String) {
        let mine = NSApp.windows.filter { $0.isVisible && $0.windowNumber > 0 && $0.frame.width > 60 }.sorted { ($0.title == Backdrop.title ? 1 : 0, $0.orderedIndex) < ($1.title == Backdrop.title ? 1 : 0, $1.orderedIndex) }
        guard let main = mine.first(where: { $0.title != Backdrop.title }), let symbol = dlsym(dlopen(nil, RTLD_LAZY), "CGWindowListCreateImageFromArray") else { print("没有窗口可拍"); return }
        var ids = mine.map { UnsafeRawPointer(bitPattern: UInt($0.windowNumber)) }
        let top = NSScreen.screens[0].frame.maxY, box = mine.filter { $0.title != Backdrop.title }.reduce(main.frame) { $0.union($1.frame) }
        let image = unsafeBitCast(symbol, to: Shoot.self)(CGRect(x: box.minX, y: top - box.maxY, width: box.width, height: box.height), CFArrayCreate(nil, &ids, ids.count, nil), 1 << 0)?.takeRetainedValue()
        guard let image, let out = CGImageDestinationCreateWithURL(URL(filePath: path) as CFURL, "public.png" as CFString, 1, nil) else { print("没拍成"); return }
        CGImageDestinationAddImage(out, image, nil); CGImageDestinationFinalize(out)
    }
}

enum Demo {
    static func mail(_ model: Model, _ state: String) {
        let now = Now.date, list = [
            Letter(id: 4, thread: 4, from: "GitHub", address: "noreply@example.com", subject: "你的账号新增了一个 SSH 密钥", snippet: "如果这不是你本人的操作，请立即撤销这个密钥。", date: now.addingTimeInterval(-400), unread: true),
            Letter(id: 3, thread: 3, from: "Chase", address: "bank@example.com", subject: "你的 12 月账单已经出来了", snippet: "还款截止日是 1 月 18 日，可以登录查看明细。", date: now.addingTimeInterval(-9000), unread: true),
            Letter(id: 2, thread: 2, from: "Cloudflare", address: "cf@example.com", subject: "发票已生成", snippet: "感谢你的付款，发票可以在账单页下载。", date: now.addingTimeInterval(-86_400), unread: false),
            Letter(id: 1, thread: 1, from: "USPS", address: "usps@example.com", subject: "包裹预计明天送达", snippet: "你的包裹已到达本地分拣中心。", date: now.addingTimeInterval(-90_000), unread: false),
        ]
        model.mail.preview(state == "off" ? [] : list, state: state == "off" ? .off : state == "broken" ? .broken : .live)
        model.onChange()
    }
}

/// 垫在窗口后面的渐变背景，截图时看玻璃质感
enum Backdrop {
    static let title = "背景板"
    private static var window: NSWindow?

    static func show(dark: Bool) {
        guard let area = NSScreen.main?.frame else { return }
        let w = NSWindow(contentRect: area, styleMask: .borderless, backing: .buffered, defer: false), v = NSView(), g = CAGradientLayer()
        g.colors = (dark ? [0x1B3A45, 0x12262E, 0x0A161B] : [0xA9CBDA, 0xD3E3E5, 0x5F949E, 0x2B5B67]).map { NSColor(srgbRed: CGFloat($0 >> 16 & 255) / 255, green: CGFloat($0 >> 8 & 255) / 255, blue: CGFloat($0 & 255) / 255, alpha: 1).cgColor }
        g.startPoint = CGPoint(x: 0.4, y: 1); g.endPoint = CGPoint(x: 0.6, y: 0)
        v.layer = g; v.wantsLayer = true; w.contentView = v; w.title = title; w.level = Shelf.behind; w.ignoresMouseEvents = true; w.isReleasedWhenClosed = false
        w.collectionBehavior = [.canJoinAllSpaces, .ignoresCycle]; w.orderFrontRegardless(); window = w
    }
}
#endif

/// 演练时窗口放在所有窗口后面
enum Shelf {
    static let behind = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopIconWindow)) + 1)

    static var quiet: Bool {
        #if DEBUG
        Rehearsal.quiet
        #else
        false
        #endif
    }

    /// 亮出窗口；演练时只放到后面，不抢键盘
    static func present(_ w: NSWindow) {
        if quiet { w.level = behind; w.orderFrontRegardless() } else { w.makeKeyAndOrderFront(nil) }
    }
}
