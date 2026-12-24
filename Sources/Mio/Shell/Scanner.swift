import AppKit
import MioCore
import UniformTypeIdentifiers

/// 让旁边的小进程去看账单：递一张图过去，收回看出来的订阅；要选窗口时，也由它请系统打开选窗口界面。
/// 认字那一套全在小进程里，用完就退出，常驻的这份不变重。图不存盘，也不上传。
@Observable final class Scanner {
    /// 正在看
    private(set) var reading = false
    /// 这台 Mac 第一次用，或者系统刚升过级：macOS 要先准备半分钟左右
    private(set) var first = false
    /// 结果要交给谁
    @ObservationIgnored private(set) weak var target: Nav?
    /// 管用的快捷键，写给人看的那种。没设、被别的应用占了都是空的
    var shortcut = ""
    /// 每次开始、取消都加一，旧的那次回来晚了就不算数
    @ObservationIgnored private var turn = 0
    @ObservationIgnored private var job: Process?
    /// 用户选好了窗口
    @ObservationIgnored var onShot: (Nav) -> Void = { _ in }
    /// 空着表示没看成
    @ObservationIgnored var onDone: ([Bill]?, Nav) -> Void = { _, _ in }

    /// 在现在这版系统上认成过，就是准备好了
    @ObservationIgnored private var ready = !Shelf.staged && UserDefaults.standard.string(forKey: mark) == system { didSet { if !Shelf.staged, ready != oldValue { UserDefaults.standard.set(ready ? Self.system : nil, forKey: Self.mark) } } }
    private static let system = ProcessInfo.processInfo.operatingSystemVersionString, mark = "scanReadyOn"

    func read(_ image: Data, today: Day, for nav: Nav) {
        cancel(); let mine = turn, known = ready, start = ContinuousClock.now
        first = false; target = nav; Motion.run { reading = true }
        // 没准备过的，过一会儿还没好才说要等
        if !known { DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak self] in if let self, turn == mine { Motion.run { self.first = true } } } }
        Task {
            var bills: [Bill]?
            // 平常不到一秒。系统的识别服务偶尔不回话，等八秒就换一个进程再来。
            // 最后一次等久一点：准备好的东西可能被系统清掉了，要重新准备
            for limit in known ? [8, 8, 150] : [150.0] {
                let r = await run([today.iso], image, limit: limit)
                guard turn == mine else { return }
                bills = try? JSONDecoder().decode([Bill].self, from: r.output)
                if bills != nil || !r.late { break }
            }
            // 太快了会一闪而过，至少露半秒
            try? await Task.sleep(until: start + .milliseconds(500), clock: .continuous)
            guard turn == mine else { return }
            ready = bills != nil
            cancel(); onDone(bills, nav)
        }
    }

    func pick(today: Day, for nav: Nav) {
        cancel(); let mine = turn
        Task {
            let r = await run(["pick"], nil, limit: 90)
            guard turn == mine else { return }
            // 5 是自己点了取消，或者一直没选
            guard !r.output.isEmpty else { if r.code != 5, !r.late { onDone(nil, nav) }; return }
            onShot(nav); read(r.output, today: today, for: nav)
        }
    }

    func cancel() { turn += 1; job?.terminate(); job = nil; target = nil; if reading { Motion.run { reading = false } } }

    /// 开一个小进程，等它做完。late 是到点还没做完，被叫停的
    private func run(_ arguments: [String], _ input: Data?, limit: Double) async -> (code: Int32, output: Data, late: Bool) {
        guard let tool = Shelf.reader ?? Bundle.main.url(forAuxiliaryExecutable: "MioRead") else { return (-1, Data(), false) }
        let p = Process(), out = Pipe(), into = Pipe()
        p.executableURL = tool; p.arguments = arguments; p.standardOutput = out; p.standardInput = into; p.standardError = FileHandle.nullDevice; p.qualityOfService = .userInitiated
        do { try p.run() } catch { return (-1, Data(), false) }
        job = p
        var late = false
        let limit = Timer.scheduledTimer(withTimeInterval: limit * Shelf.patience, repeats: false) { _ in MainActor.assumeIsolated { late = true; p.terminate() } }
        let write = into.fileHandleForWriting, read = out.fileHandleForReading
        // 小进程万一先退出了，写不进去也不能连累这边
        _ = fcntl(write.fileDescriptor, F_SETNOSIGPIPE, 1)
        let (code, output) = await withCheckedContinuation { done in
            DispatchQueue.global(qos: .userInitiated).async {
                if let input { try? write.write(contentsOf: input) }
                try? write.close()
                let data = (try? read.readToEnd()) ?? Data()
                p.waitUntilExit(); done.resume(returning: (p.terminationStatus, data))
            }
        }
        limit.invalidate(); if job === p { job = nil }
        return (code, output, late)
    }
}

/// 剪贴板里的图：截图，或者在访达里复制的图片文件
enum Clip {
    static var board = NSPasteboard.general
    static var hasImage: Bool { hasFile || board.availableType(from: [.png, .tiff]) != nil }
    private static var hasFile: Bool { board.canReadObject(forClasses: [NSURL.self], options: files) }
    /// 主要是图。从表格里复制的会顺带一张图，排在文字后面，那还算文字
    static var isImage: Bool {
        let types = board.types ?? []
        guard !hasFile, let text = types.firstIndex(of: .string) else { return hasImage }
        return types.firstIndex { $0 == .png || $0 == .tiff }.map { $0 < text } ?? false
    }
    private static let files: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true, .urlReadingContentsConformToTypes: [UTType.image.identifier]]

    static func image() -> Data? {
        // 在访达里复制文件时，剪贴板上还带着文件图标的图，先看文件
        (board.readObjects(forClasses: [NSURL.self], options: files) as? [URL])?.first.flatMap { try? Data(contentsOf: $0) } ?? board.data(forType: .png) ?? board.data(forType: .tiff)
    }
}
