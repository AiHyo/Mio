import AppKit
#if DEBUG || REHEARSAL
import ImageIO
import MioCore
import MioMail
import SwiftUI
import UserNotifications

/// 只在开发版里有：照着指令演一遍，给截图和测试用。MIO_REHEARSE=quiet 时从标准输入一行行读指令。
/// quiet 藏在别的窗口后面演，不抢键盘、不占菜单栏；loud 才到前面来。
enum Rehearsal {
    static let mode = ProcessInfo.processInfo.environment["MIO_REHEARSE"]
    static let quiet = mode == "quiet"
    static var locked = false, blind = false, calm = false

    static func start(_ stage: Stage) {
        guard mode != nil else { return }
        Thread.detachNewThread {
            while let line = readLine() {
                let done = DispatchSemaphore(value: 0)
                Task { @MainActor in stage.play(line); done.signal() }
                done.wait(); print("好 \(line)"); fflush(stdout)
            }
            // 更新完由系统打开的那份没人递指令，留着给人看
            if ProcessInfo.processInfo.environment["MIO_STAY"] != nil { return }
            // 和点菜单退出一样，由事件循环来调；放在 Task 里调的话，退出前要等的事都等不到
            RunLoop.main.perform { MainActor.assumeIsolated { NSApp.terminate(nil) } }; CFRunLoopWakeUp(CFRunLoopGetMain())
        }
    }

    final class Stage {
        let model: Model, panel: PanelController, status: StatusItem, cards: CardController, alarm: Alarm, window: WindowController, system: SystemNotes
        init(model: Model, panel: PanelController, status: StatusItem, cards: CardController, alarm: Alarm, window: WindowController, system: SystemNotes) { self.model = model; self.panel = panel; self.status = status; self.cards = cards; self.alarm = alarm; self.window = window; self.system = system }

        /// 给自动检查看的：卡片标题、几条该处理、下一次几点醒、面板开着没有
        private func state() -> String {
            let f = DateFormatter(); f.locale = Money.plain; f.dateFormat = "MM-dd HH:mm:ss"
            func cats(_ v: NSView) -> [CatNSView] { (v as? CatNSView).map { [$0] } ?? v.subviews.flatMap(cats) }
            // 有几个部位眼前的位置和最后该在的位置不一样，也就是正在动
            func moving(_ l: CALayer) -> Int {
                guard let now = l.presentation() else { return 0 }
                let a = l as? CAShapeLayer, b = now as? CAShapeLayer, still = CATransform3DEqualToTransform(l.transform, now.transform) && a?.path == b?.path && a?.strokeStart == b?.strokeStart && a?.strokeEnd == b?.strokeEnd
                return (still ? 0 : 1) + (l.sublayers ?? []).reduce(0) { $0 + moving($1) }
            }
            let shown = NSApp.windows.filter(\.isVisible), every = shown.compactMap(\.contentView).flatMap(cats), seen = shown.lazy.filter { $0.title == "Mio" }.compactMap { $0.contentView.flatMap { cats($0).first } }.first, cat = switch seen?.touch { case .lean(let s): s > 0 ? "往右蹭" : s < 0 ? "往左蹭" : "眯着眼"; case .laugh: "笑开了"; case nil: seen.map { "\($0.pose)" } ?? "" }
            let all: [String: Any] = ["现在": Now.date.timeIntervalSince1970, "准备好": alarm.started, "卡片": cards.showing?.title ?? "", "内容": cards.showing?.lines ?? [], "待处理": model.due.count, "图标": ["", "蓝", "红"][status.shown?.dot ?? 0], "小猫": cat, "姿势": seen.map { "\($0.posture)" } ?? "", "几只猫": every.count, "猫在动": every.reduce(0) { $0 + ($1.layer.map(moving) ?? 0) }, "下次": alarm.next.map(f.string) ?? "", "面板": panel.isOpen, "许可": model.notes?.rawValue ?? "", "停在": model.panel.pages.map { if case .letter(let m) = $0 { "信 \(m.subject)" } else { "\($0)" } }, "去了": Web.last?.absoluteString ?? "", "草稿": model.panel.draft.map { "\($0.sub.name) \($0.sub.amount) \(model.card($0.sub.card).map(Say.card) ?? "")" } ?? "", "新卡": model.panel.card.map(Say.spoken) ?? "", "卡": model.cards.map { c in "\(Say.spoken(c))：\(model.subs.filter { $0.card == c.id }.map(\.name).joined(separator: "、"))" }, "搜索": model.panel.query, "问": model.panel.ask?.title ?? "", "提示": model.panel.toast?.text ?? "", "在看": model.scanner.reading, "头一次": model.scanner.first, "认到": model.panel.found.map { "\($0.bill.name)\($0.added ? "，加了" : "")" }, "订阅": model.active.count,
                "邮箱": "\(model.mail.state)", "钥匙串": Secrets.fakes, "未读": model.mail.unread.count, "系统弹了": FakeCenter.main?.shown.map(\.title) ?? [], "系统排着": FakeCenter.main?.waiting.map { f.string(from: $0.date) } ?? [], "取好": model.mail.letters.filter { model.mail.ready($0) != nil }.map(\.subject), "信": model.mail.letters.map { [$0.from, $0.subject, $0.snippet, $0.unread ? "未读" : "已读"] }]
            return String(decoding: (try? JSONSerialization.data(withJSONObject: all, options: .sortedKeys)) ?? Data(), as: UTF8.self)
        }

        func play(_ line: String) {
            let p = line.split(separator: " ", maxSplits: 1).map(String.init), arg = p.count > 1 ? p[1] : ""
            func pick() -> UUID? { model.subs.first { $0.name.hasPrefix(arg) }?.id }
            switch p.first {
            case "open": if arg.isEmpty { panel.open() } else { panel.open { [model] in if arg == "mail" { model.tab = .mail } else if arg == "add" { model.panel.add() } } }
            case "close": panel.close()
            case "tab": Motion.run { model.tab = arg == "mail" ? .mail : .subs }
            case "new": model.panel.draft = model.draft(name: arg, icon: model.brands.match(arg)?.key); model.panel.push(.new)
            case "edit": if let id = pick() { model.panel.push(.edit(id)) }
            case "card": if arg.isEmpty { model.panel.addCard() } else if let c = model.cards.first(where: { Say.spoken($0).contains(arg) }) { model.panel.push(.card(c.id)) }
            case "calm": Rehearsal.calm = arg == "on"
            case "update": Task { if arg == "check" || model.updater.found == nil { _ = await model.updater.check() }; if arg != "check" { _ = await model.updater.install() } }
            case "coat": model.set { $0.coat = Coat(rawValue: arg) ?? .patch }
            case "theme": model.set { $0.theme = MioTheme(rawValue: arg) ?? .auto }
            case "mail": Demo.mail(model, arg)
            case "note": _ = cards.show(Note(charges: model.active.prefix(Int(arg) ?? 1).map { Reminder(subscription: $0.id, charge: $0.next(from: model.today), date: Now.date) }, model: model, on: model.today))
            case "letter": Demo.mail(model, "live"); _ = cards.show(Note(letters: Array(model.mail.letters.prefix(Int(arg) ?? 1)), details: model.settings.mailDetails))
            case "fold": cards.close()
            case "window": window.open(Pane(rawValue: arg) ?? .subs)
            case "shut": window.close()
            case "type": (NSApp.windows.lazy.compactMap { $0.firstResponder as? NSTextView }.first)?.insertText(arg, replacementRange: NSRange(location: NSNotFound, length: 0))
            case "retype": if let t = NSApp.windows.lazy.compactMap({ $0.firstResponder as? NSTextView }).first { t.selectAll(nil); t.insertText(arg, replacementRange: t.selectedRange()) }
            // 按一个键：esc 先问面板要不要，不要的再给输入框；return、n 是 ⌘↩、⌘N。窗口没在最前面，系统不会转发，这里直接递过去
            case "tap":
                let (code, text): (UInt16, String) = switch arg { case "esc": (53, "\u{1B}"); case "return": (36, "\r"); default: (45, arg) }
                if let w = NSApp.windows.first(where: { $0.title == "Mio" && $0.isVisible && $0.firstResponder is NSTextView }) ?? NSApp.windows.first(where: { $0.title == "Mio" && $0.isVisible }), let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: arg == "esc" ? [] : .command, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code) { if arg != "esc" { _ = w.performKeyEquivalent(with: e) } else if !panel.key(e) { w.sendEvent(e) } }
            case "icon": if let b = status.item.button, let rep = b.bitmapImageRepForCachingDisplay(in: b.bounds) { b.cacheDisplay(in: b.bounds, to: rep); try? rep.representation(using: .png, properties: [:])?.write(to: URL(filePath: arg)) }
            case "lang": model.set { $0.language = arg }
            case "appicon": IconArt.save(to: arg)
            case "icons":
                let all = model.brands.all, grid = LazyVGrid(columns: Array(repeating: GridItem(.fixed(74)), count: 18), spacing: 10) { ForEach(all, id: \.key) { b in VStack(spacing: 4) { BrandIcon(b, name: b.title, size: 46); Text(b.title).font(.system(size: 10)).lineLimit(1) } } }.padding(16).background(.white)
                let r = ImageRenderer(content: grid); r.scale = 1.4
                if let image = r.cgImage, let out = CGImageDestinationCreateWithURL(URL(filePath: arg) as CFURL, "public.png" as CFString, 1, nil) { CGImageDestinationAddImage(out, image, nil); CGImageDestinationFinalize(out) }
            // 菜单栏换成深色或浅色；什么都不写，就说出图标现在的样子：两眼之间填了色是实心的脸，后面的数是一共涂了多少，花纹不同数就不同
            case "bar":
                guard let b = status.item.button else { break }
                if !arg.isEmpty { b.appearance = NSAppearance(named: arg == "dark" ? .vibrantDark : .vibrantLight) }
                else if let rep = b.bitmapImageRepForCachingDisplay(in: b.bounds) { b.cacheDisplay(in: b.bounds, to: rep); func ink(_ x: Int, _ y: Int) -> CGFloat { rep.colorAt(x: x, y: y)?.alphaComponent ?? 0 }; print("脸", ink(rep.pixelsWide / 2, rep.pixelsHigh * 10 / 22) > 0.5 ? "实心" : "描边", Int((0..<rep.pixelsHigh).reduce(0) { sum, y in (0..<rep.pixelsWide).reduce(sum) { $0 + ink($1, y) } } * 10)) }
            // 图标该在哪、实际画在哪，两个应当一样
            case "aligned": if let b = status.item.button, let l = b.layer { print("图标 \(NSStringFromRect(b.frame)) 画在 \(NSStringFromRect(l.frame))") } else { print("图标 没有图层") }
            case "where": print("图标在 \(status.frame.map { "\(Int($0.midX)) \(Int(NSScreen.screens[0].frame.maxY - $0.midY)) \(Int($0.width)) \(Int($0.height))" } ?? "没露出来")")
            case "policy": print("程序坞 \(NSApp.activationPolicy() == .regular ? "在" : "不在")")
            case "backdrop": Backdrop.dark = arg == "dark"
            case "shot": Camera.shoot(arg)
            // 完全被别的窗口盖住时，系统不真的画，量出来的占用会小很多
            case "cover": print(NSApp.windows.contains { $0.title == "Mio" && $0.isVisible && $0.occlusionState.contains(.visible) } ? "窗口露着" : "窗口被盖住")
            case "group": let p = arg.split(separator: " ").map(String.init); if p.count > 1 { model.rename(group: p[0], to: p[1]) } else { model.dissolve(group: arg, in: model.window) }
            case "cardgroup": let p = arg.split(separator: " ").map(String.init); if p.count > 1 { model.rename(cardGroup: p[0], to: p[1]) } else { model.dissolve(cardGroup: arg, in: model.window) }
            case "export": try? model.exportData().write(to: URL(filePath: arg))
            case "import": do { try model.importData(Data(contentsOf: URL(filePath: arg))) } catch { print("导入失败 \(error)") }
            case "handle": if let id = pick() { model.handle(id, in: nil) }
            case "pay": if let id = pick() { model.pay(id, in: model.panel) }
            case "leads": if let s = model.active.first { model.change(s.id) { $0.leads = arg.split(separator: ",").compactMap { Int($0) } } }
            case "at": model.set { $0.remindAt = Int(arg) ?? 540 }
            case "end": if let id = pick() { model.unsubscribe(id, in: model.panel) }
            case "state": print("状态 " + state())
            // 系统通知允许、关掉、还没问过；登录时开不开
            case "access": if let a = Access(rawValue: arg) { if let c = FakeCenter.main { c.access = a } else { model.notes = a } }
            case "login": model.login = arg == "on"
            // 在演练自己的剪贴板里放一张图、一个图片文件、表格里复制的几格，然后按 ⌘V；按下“选账单窗口”的快捷键
            case "copy":
                let k = arg.split(separator: " ", maxSplits: 1).map(String.init), b = Clip.board, data = FileManager.default.contents(atPath: k.last ?? "") ?? Data("图".utf8)
                b.clearContents()
                switch k[0] {
                case "file": b.writeObjects([URL(filePath: k[1]) as NSURL]); b.addTypes([.string], owner: nil); b.setString("文件名.png", forType: .string)
                case "cells": b.declareTypes([.string, .tiff], owner: nil); b.setString("300", forType: .string); b.setData(data, forType: .tiff)
                case "text": b.setString("文字", forType: .string)
                default: b.setData(data, forType: .png)
                }
            case "paste": if !model.pasteImage(into: arg == "window" ? model.window : model.panel) { print("没当成图") }
            case "currency": model.panel.draft?.chosen = arg; model.panel.draft?.priced = true; model.panel.draft?.sub.currency = arg  // 和在菜单里选一样
            // 这封信的图：露出来的写多大；还有没答应取的、没取到的、还在等的
            case "pics":
                if case .letter(let m) = model.panel.pages.last, let b = model.mail.ready(m) {
                    let a = model.mail.album(m, b)
                    print("图 " + b.pictures.map { p in let s = a[p]; return s.image != nil ? "\(Int(s.size!.width))×\(Int(s.size!.height))" : a.shut(p, a.reach) ? "没取" : s.missing ? "没有" : "等" }.joined(separator: " "))
                }
            case "read": if let i = Int(arg), model.mail.letters.indices.contains(i) { model.panel.show(model.mail.letters[i]) }
            case "eye": if let i = Int(arg), model.mail.letters.indices.contains(i) { model.mail.eye(model.mail.letters[i]) }
            // 最上面那一页往下滚几个点
            case "scroll":
                func all(_ v: NSView) -> [NSScrollView] { (v as? NSScrollView).map { [$0] } ?? v.subviews.flatMap(all) }
                if let v = NSApp.windows.first(where: { $0.title == "Mio" && $0.isVisible })?.contentView.map(all)?.last, let d = v.documentView {
                    let top = v.contentInsets.top, y = min(Double(arg) ?? 0, max(0, d.frame.height + top - v.contentSize.height)); v.contentView.scroll(to: NSPoint(x: 0, y: y - top)); v.reflectScrolledClipView(v.contentView); print("滚到 \(Int(y))，一共 \(Int(d.frame.height))，露出 \(Int(v.contentSize.height))")
                }
            case "back": model.panel.pop()
            // 真的弹菜单会闪在用户屏幕上，所以直接做菜单里那一项的事
            case "aside": if case .letter(let m) = model.panel.pages.last { model.setAside(m, in: model.panel) }
            case "scan": if let item = status.menu().items.first(where: { $0.title == T("选账单窗口，自动填") }) { _ = item.target?.perform(item.action) }
            case "cursor": model.cursor = pick()
            case "lock": Rehearsal.locked = true
            case "unlock": Rehearsal.locked = false; NotificationCenter.default.post(name: .NSSystemClockDidChange, object: nil)
            case "blind": Rehearsal.blind = true
            case "see": Rehearsal.blind = false; NotificationCenter.default.post(name: NSApplication.didChangeScreenParametersNotification, object: nil)
            case "wake": NotificationCenter.default.post(name: .NSSystemClockDidChange, object: nil)
            // 时间一下子过去这么多秒，像是睡了一觉
            case "jump": Now.shift += Double(arg) ?? 0
            // 系统不收通知了；回话要等这么多秒；一声不吭，事情都攒着。后面写 no 是恢复
            case "refuse": FakeCenter.main?.refuse = arg != "no"
            // 在最不该退出的地方退出
            case "quit": NSApp.terminate(nil)
            case "key": Secrets.mood.withLock { $0 = (Double(arg) ?? 0, arg == "full") }
            case "slow": FakeCenter.main?.delay = Double(arg) ?? 0.02
            case "hang": FakeCenter.main?.hung = arg != "no"
            // 点系统通知上的按钮
            case "click": if let b = FakeCenter.main?.shown.last { system.act(arg, b.items, b.letters, mail: b.thread == "mail") }
            // 当作很久没核对过邮箱了
            case "stale": model.mail.age()
            case "hit":
                let n = arg.split(separator: " ").compactMap { Double($0) }
                if let w = NSApp.windows.first(where: { $0.title == "Mio" && $0.isVisible }), let root = w.contentView?.superview { print("点到", root.hitTest(NSPoint(x: n[0], y: w.frame.height - n[1])).map { String(describing: type(of: $0)) } ?? "空") }
            // 在窗口的这个位置按下、松开鼠标。窗口没在最前面，系统不会转发，直接递过去
            case "down", "up":
                let n = arg.split(separator: " ").compactMap { Double($0) }
                if let w = NSApp.windows.first(where: { $0.title == "Mio" && $0.isVisible }), let e = NSEvent.mouseEvent(with: p[0] == "down" ? .leftMouseDown : .leftMouseUp, location: NSPoint(x: n[0], y: w.frame.height - n[1]), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) { w.sendEvent(e) }
            case "clock":
                // 从点下去到第一帧画完用了多少毫秒
                let t = ContinuousClock.now
                if arg == "window" { window.open(.subs) } else if let i = arg.split(separator: " ").last.flatMap({ Int($0) }) { model.panel.show(model.mail.letters[i]) } else { panel.open() }
                NSApp.windows.filter { $0.isVisible && $0.title != Backdrop.title }.forEach { $0.layoutIfNeeded(); $0.displayIfNeeded() }; CATransaction.flush()
                print("耗时", (ContinuousClock.now - t) / Duration.milliseconds(1))
            case "size": print(String(format: "内存 %.1f MB", Memory.footprint))
            default: print("不认识：\(line)")
            }
        }
    }
}

/// 只拍自己的窗口：不用录屏权限，也拍不到屏幕上别的东西
enum Camera {
    private typealias Shoot = @convention(c) (CGRect, CFArray, UInt32) -> Unmanaged<CGImage>?

    /// 弹出的日历在最上面，背景板在最下面
    private static func depth(_ w: NSWindow) -> Int { w.title == Backdrop.title ? 2 : w.parent == nil ? 1 : 0 }
    private static var mine: [NSWindow] { NSApp.windows.filter { $0.isVisible && $0.windowNumber > 0 && $0.frame.width > 60 }.sorted { depth($0) < depth($1) } }

    static func shoot(_ path: String) {
        guard let main = mine.first else { print("没有窗口可拍"); return }
        let box = mine.reduce(main.frame) { $0.union($1.frame) }
        Backdrop.behind(box) { save(box, path) }
    }

    private static func save(_ box: CGRect, _ path: String) {
        guard let symbol = dlsym(dlopen(nil, RTLD_LAZY), "CGWindowListCreateImageFromArray") else { print("没拍成"); return }
        var ids = mine.map { UnsafeRawPointer(bitPattern: UInt($0.windowNumber)) }
        let top = NSScreen.screens[0].frame.maxY
        let image = unsafeBitCast(symbol, to: Shoot.self)(CGRect(x: box.minX, y: top - box.maxY, width: box.width, height: box.height), CFArrayCreate(nil, &ids, ids.count, nil), 1 << 0)?.takeRetainedValue()
        guard let image, let out = CGImageDestinationCreateWithURL(URL(filePath: path) as CFURL, "public.png" as CFString, 1, nil) else { print("没拍成"); return }
        CGImageDestinationAddImage(out, image, nil); CGImageDestinationFinalize(out)
    }
}

/// 假的通知中心：照样排队、到点弹出、隔着重启也记得，只是什么都不会真的亮出来。MIO_NOTES 是回话要等几秒，不写就是没有通知中心
final class FakeCenter: NoteCenter {
    struct Item: Codable { var id, title, thread: String, items, letters: [String], date: Date }
    static let main = ProcessInfo.processInfo.environment["MIO_NOTES"].map { FakeCenter(Double($0) ?? 0.02) }

    private let file = App.folder.appending(path: "假的通知中心.json")
    private var all: [Item] = [] { didSet { try? JSONEncoder().encode(all).write(to: file) } }
    private var backlog: [() -> Void] = []
    var refuse = false, delay: Double, access = Access.allowed
    var hung = false { didSet { if !hung { let list = backlog; backlog = []; list.forEach { $0() } } } }
    init(_ delay: Double) { self.delay = delay }
    private func run(_ job: @escaping () -> Void) { if hung { backlog.append(job) } else { job() } }
    private func say(_ word: @escaping @Sendable () -> Void) { DispatchQueue.global().asyncAfter(deadline: .now() + delay, execute: word) }
    var shown: [Item] { all.filter { $0.date <= Now.date } }
    var waiting: [Item] { all.filter { $0.date > Now.date }.sorted { $0.date < $1.date } }

    override func setUp(_ delegate: UNUserNotificationCenterDelegate) { all = (try? JSONDecoder().decode([Item].self, from: Data(contentsOf: file))) ?? [] }
    override func set(_ list: Set<UNNotificationCategory>) {}
    override func permission(_ done: @escaping @Sendable (Bool, Bool) -> Void) { run { let a = self.access; self.say { done(a == .allowed, a == .denied) } } }
    /// 演练里的人总会点“允许”
    override func ask(_ done: @escaping @Sendable () -> Void) { if access == .unasked { access = .allowed }; done() }
    override func add(_ id: String, _ c: UNNotificationContent, at date: Date?, _ done: @escaping @Sendable (Bool) -> Void) {
        let item = Item(id: id, title: c.title, thread: c.threadIdentifier, items: c.userInfo["items"] as? [String] ?? [], letters: c.userInfo["letters"] as? [String] ?? [], date: date ?? Now.date), ok = !refuse
        run { if ok { self.all.removeAll { $0.id == id }; self.all.append(item) }; self.say { done(ok) } }
    }
    override func drop(_ ids: [String]) { run { let old = Set(self.shown.map(\.id)); self.all.removeAll { ids.contains($0.id) && !old.contains($0.id) } } }
    override func dropAll() { run { self.all = self.shown } }
    override func withdraw(_ id: String) { run { self.all.removeAll { $0.id == id } } }
    override func delivered(_ done: @escaping @Sendable ([Banner]) -> Void) { run { let list = self.shown.map { Banner(id: $0.id, thread: $0.thread, items: $0.items, date: $0.date) }; self.say { done(list) } } }
    override func clear(_ threads: Set<String>) { run { let now = Now.date; self.all.removeAll { threads.contains($0.thread) && $0.date <= now } } }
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

/// 按快门那一下垫在窗口后面的渐变背景，看玻璃质感用。和拍的窗口一样大，正好藏在它后面，有人在用电脑也不打扰
enum Backdrop {
    static let title = "背景板"
    static var dark: Bool?

    static func behind(_ box: CGRect, _ act: () -> Void) {
        guard let dark, let area = NSScreen.main?.frame else { return act() }
        let w = NSWindow(contentRect: box, styleMask: .borderless, backing: .buffered, defer: false), v = NSView(), g = CAGradientLayer()
        g.colors = (dark ? [0x1B3A45, 0x12262E, 0x0A161B] : [0xA9CBDA, 0xD3E3E5, 0x5F949E, 0x2B5B67]).map { NSColor(srgbRed: CGFloat($0 >> 16 & 255) / 255, green: CGFloat($0 >> 8 & 255) / 255, blue: CGFloat($0 & 255) / 255, alpha: 1).cgColor }
        g.startPoint = CGPoint(x: 0.4, y: 1); g.endPoint = CGPoint(x: 0.6, y: 0); g.frame = area.offsetBy(dx: -box.minX, dy: -box.minY)
        v.layer = CALayer(); v.wantsLayer = true; v.layer?.masksToBounds = true; v.layer?.addSublayer(g); w.contentView = v
        w.title = title; w.level = Shelf.behind; w.ignoresMouseEvents = true; w.isReleasedWhenClosed = false; w.collectionBehavior = [.canJoinAllSpaces, .ignoresCycle]
        if let front = NSApp.windows.first(where: { $0.isVisible && $0.frame.intersects(box) && $0.level == Shelf.behind }) { w.order(.below, relativeTo: front.windowNumber) } else { w.orderFrontRegardless() }
        RunLoop.current.run(until: Date() + 0.35); act(); w.orderOut(nil)
    }
}
#endif

/// 去浏览器。演练时只记下要去哪
enum Web {
    private(set) static var last: URL?
    static func open(_ url: URL) { if Shelf.staged { last = url } else { NSWorkspace.shared.open(url) } }
}

/// 演练时窗口放在所有窗口后面
enum Shelf {
    static let behind = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopIconWindow)) + 1)

    static var quiet: Bool {
        #if DEBUG || REHEARSAL
        Rehearsal.quiet
        #else
        false
        #endif
    }

    /// 正在演练：不碰真的通知中心、钥匙串、快捷键和浏览器
    static var staged: Bool {
        #if DEBUG || REHEARSAL
        Rehearsal.mode != nil
        #else
        false
        #endif
    }

    /// 用真的通知中心，还是演练用的假的。单独运行、不在应用包里时没有
    static var center: NoteCenter? {
        #if DEBUG || REHEARSAL
        if staged { return FakeCenter.main }
        #endif
        return Bundle.main.bundleIdentifier == nil ? nil : NoteCenter()
    }

    /// 演练时可以换成照剧本回答的小进程，等它的时间也按比例缩短
    static var reader: URL? {
        #if DEBUG || REHEARSAL
        ProcessInfo.processInfo.environment["MIO_READER"].map { URL(filePath: $0) }
        #else
        nil
        #endif
    }
    /// 演练时照剧本回答的更新小进程
    static var updater: URL? {
        #if DEBUG || REHEARSAL
        ProcessInfo.processInfo.environment["MIO_UPDATER"].map { URL(filePath: $0) }
        #else
        nil
        #endif
    }
    static var patience: Double {
        #if DEBUG || REHEARSAL
        reader == nil ? 1 : 0.1
        #else
        1
        #endif
    }

    /// 演练时锁没锁屏听剧本的，不看真的
    static var locked: Bool? {
        #if DEBUG || REHEARSAL
        Rehearsal.quiet ? Rehearsal.locked : nil
        #else
        nil
        #endif
    }

    /// 演练时动画减不减弱听剧本的，不看这台电脑的设置
    static var calm: Bool? {
        #if DEBUG || REHEARSAL
        staged ? Rehearsal.calm : nil
        #else
        nil
        #endif
    }

    /// 演练“一块屏幕都没接”
    static var blind: Bool {
        #if DEBUG || REHEARSAL
        Rehearsal.blind
        #else
        false
        #endif
    }

    /// 亮出窗口；演练时只放到后面，不抢键盘
    static func present(_ w: NSWindow) {
        if quiet { w.level = behind; w.orderFrontRegardless() } else { w.makeKeyAndOrderFront(nil) }
    }
}
