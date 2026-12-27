import Foundation
import MioCore

/// 检查和安装新版。Sparkle 在小进程 MioUpdate 里，用完就退出，常驻的这份不变重。
/// 不另设定时器：换了一天、唤醒、打开面板时顺便看，一天最多一次。
@Observable final class Updater {
    enum State: Equatable { case idle, checking, working(Double) }
    private(set) var state = State.idle
    /// 找到的新版，没有就是空
    private(set) var found: String?
    /// 首页那张卡片点了叉的是哪一版
    private(set) var hushed = Updater.kept?.string(forKey: "updateHushed")
    @ObservationIgnored private var next = Updater.kept?.object(forKey: "updateNext") as? Date ?? .distantPast
    @ObservationIgnored private let note: URL
    @ObservationIgnored private var loading: Process?
    static let page = URL(string: "https://github.com/AiHyo/Mio/releases/latest")!
    private static var kept: UserDefaults? { Shelf.staged ? nil : .standard }

    init(folder: URL) { note = folder.appending(path: "updating.txt") }

    func hush() { hushed = found; Self.kept?.set(found, forKey: "updateHushed") }

    /// 顺便看一眼，没查成也不打扰人
    func look() {
        // 差得比一天还远，是时钟往回拨过，不照它等
        let left = next.timeIntervalSince(Now.date)
        guard state == .idle, left <= 0 || left > 86_400, !Shelf.staged || Shelf.updater != nil else { return }
        Task { _ = await check() }
    }

    /// 返回给用户看的结果。找到了就不用说，页面上已经写着
    func check() async -> String? {
        guard state == .idle else { return nil }
        Motion.run { state = .checking }
        var word = "fail 0"; await run("check") { word = $0 }
        let p = word.split(separator: " ", maxSplits: 1).map(String.init), failed = p.first == "fail"
        next = Now.date + (failed ? 3600 : 86_400); Self.kept?.set(next, forKey: "updateNext")
        Motion.run { state = .idle; if !failed { found = p.first == "found" ? p.last : nil } }
        return failed ? Self.explain(p.last) : found == nil ? T("已经是最新版") : nil
    }

    /// 装好以后，小进程会让这一份退出，再打开新的。能走到返回，就是没装成
    func install() async -> String? {
        guard state == .idle, let found else { return nil }
        Motion.run { state = .working(0) }
        try? found.write(to: note, atomically: true, encoding: .utf8)
        var last = "fail 0"
        await run("install") { last = $0; if $0 == "installing" { self.loading = nil }; if $0.hasPrefix("progress "), let part = Double($0.dropFirst(9)) { self.state = .working(part) } }
        try? FileManager.default.removeItem(at: note)
        Motion.run { state = .idle }
        if last == "none" { self.found = nil; return T("已经是最新版") }
        return Self.explain(last.split(separator: " ").last.map(String.init))
    }

    /// 还在下载时用户退出 Mio，就不更新了，免得装完又自己打开。已经在换的不能停
    func leave() { loading?.halt() }

    /// 刚更新完第一次打开，说一声更新到了哪一版
    func landed(_ version: String) -> String? {
        guard let want = try? String(contentsOf: note, encoding: .utf8) else { return nil }
        try? FileManager.default.removeItem(at: note)
        return want == version ? T("已更新到 %@", version) : nil
    }

    private static func explain(_ code: String?) -> String {
        switch Int(code ?? "") {
        case 2001: T("连不上 GitHub，过一会儿再试")
        case 1003, 1005: T("先把 Mio 拖进“应用程序”，再更新")
        default: T("没有更新成，现在这版照常用。也可以自己下载新版")
        }
    }

    private func run(_ what: String, _ hear: (String) -> Void) async {
        guard let tool = Shelf.updater ?? Bundle.main.url(forAuxiliaryExecutable: "MioUpdate") else { return }
        let p = Process(), out = Pipe()
        p.executableURL = tool; p.arguments = [what]; p.standardOutput = out; p.standardInput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice; p.qualityOfService = .utility
        do { try p.run() } catch { return }
        loading = p; defer { loading = nil }
        let over = Self.guardian(p); if what == "check" { DispatchQueue.global().asyncAfter(deadline: .now() + 60, execute: over) }
        do { for try await line in out.fileHandleForReading.bytes.lines { hear(line) } } catch {}
        over.cancel()
    }
    nonisolated private static func guardian(_ p: Process) -> DispatchWorkItem { DispatchWorkItem { p.halt() } }
}
