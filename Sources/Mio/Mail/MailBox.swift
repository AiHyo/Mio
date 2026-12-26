import AppKit
import MioCore
import MioMail
import Observation
import Security
import Synchronization

/// 邮箱：界面看这里的状态和列表，收发交给 Mailman
@Observable final class MailBox {
    /// locked 是密码还在，但要用户在系统弹窗里点头才读得到，通常是刚更新过
    enum State: Equatable { case off, connecting, live, offline, broken, locked }
    /// 停着，要人处理了才能接着收信：密码失效了，或者更新后还没让读
    var stuck: Bool { state == .broken || state == .locked }
    private(set) var state = State.off
    private(set) var letters: [Letter] = []
    @ObservationIgnored private var man: Mailman?
    @ObservationIgnored private var shelf = Mailman.Shelf()
    /// 提前取好的正文，不写进硬盘
    @ObservationIgnored private var bodies: [UInt32: MailBody] = [:] { didSet { albums.removeAll { bodies[$0.id] == nil } } }
    /// 这几封信里的图，最近看的在最后
    @ObservationIgnored private var albums: [(id: UInt32, album: Album)] = []
    @ObservationIgnored private let file: URL
    @ObservationIgnored private var saveTimer: Timer?
    @ObservationIgnored private var lastCheck = Date.distantPast
    @ObservationIgnored private var account: String?
    @ObservationIgnored private var primaryOnly = true
    /// 还没连上时标过的已读、未读，连上后补给 Gmail
    @ObservationIgnored private var owed: [Mailman.Mark] = []
    /// 刚到的新邮件，要不要弹由外面决定
    @ObservationIgnored var onFresh: ([Letter]) -> Void = { _ in }
    @ObservationIgnored var onChange: () -> Void = {}
    /// 要用户点头才读得到密码，先把话说清楚
    @ObservationIgnored var onLocked: () -> Void = {}

    init(folder: URL) { file = folder.appending(path: "mail.json") }

    var unread: [Letter] { state == .off ? [] : letters.filter(\.unread) }

    // MARK: 连接

    /// 启动时调用。以前连过的，从钥匙串里取密码接着连。ask 为假时不让系统弹窗，读不到就先停在 locked
    func start(_ account: String?, primaryOnly: Bool, ask: Bool = false) {
        self.primaryOnly = primaryOnly
        guard let account else { return }
        self.account = account
        // 已经读进来的不再读一遍，免得刚标的已读又变回去
        if shelf.account != account, let data = try? Data(contentsOf: file), let s = try? JSONDecoder().decode(Mailman.Shelf.self, from: data), s.account == account { shelf = s; letters = s.letters }
        state = .connecting
        Task { [weak self] in
            let found = await Secrets.shared.read(account, ask: ask)
            guard let self, self.account == account, man == nil else { return }
            switch found {
            case .password(let p): _ = hire(account, p, trusted: true) { [weak self] in self?.settle($0) }
            case .none: state = .broken; onChange()
            case .locked: state = .locked; onChange(); if !ask { onLocked() }
            }
        }
    }

    /// 用户看过说明、点了“继续”，这时才让系统弹窗问
    func unlock() { if state == .locked, let account { start(account, primaryOnly: primaryOnly, ask: true) } }

    /// 连接成功返回空，失败返回给用户看的原因。成功了才把密码存进钥匙串。
    /// 还没连完又点了一次的，前一次作废，任何时候都只有一条连接。
    func connect(_ address: String, password: String, primaryOnly: Bool) async -> String? {
        let (states, feed) = AsyncStream.makeStream(of: Mailman.State.self)
        self.primaryOnly = primaryOnly
        clear(except: address); abandon(for: address)
        let mine = hire(address, password, trusted: false) { feed.yield($0) }
        manual = (mine, address)
        var problem: String? = T("连不上 Google，检查一下网络再试")
        let limit = Task { try await Task.sleep(for: .seconds(30)); feed.finish() }
        wait: for await s in states {
            switch s {
            case .live: problem = nil; break wait
            case .refused(let why): problem = Self.explain(why); break wait
            case .offline: break wait
            case .connecting: continue
            }
        }
        limit.cancel()
        if mine == term, problem == nil, await !Secrets.shared.save(password, for: address) { problem = T("密码没能存进钥匙串") }
        guard mine == term else { return problem ?? "" }
        manual = nil
        if let problem {
            dismiss(); clear(except: account); forget(address)
            if state != .off, account != nil { state = .broken }
            onChange(); return problem
        }
        account = address; state = .live
        // 之后的状态变化直接反映到界面
        Task { [weak self] in for await s in states { self?.settle(s) } }
        onChange()
        return nil
    }

    /// 别的邮箱的信不留着
    private func clear(except address: String?) { if shelf.account != address { shelf = .init(); letters = [] } }

    /// 没连成的，存下的密码不留。正在用的除外
    private func forget(_ address: String) { if address != account { Secrets.shared.forget(address) } }

    /// 连到一半的那个不要了。当场就排队删，不等它自己发现：退出的时候等不到
    private func abandon(for next: String? = nil) { if let a = manual?.address, a != next { manual = nil; forget(a) } }

    /// 要退出了：攒着的写掉，连到一半的不留密码
    func close() { save(); abandon() }

    func disconnect() {
        dismiss(); abandon()
        account = nil; state = .off; letters = []; shelf = .init(); owed = []
        saveTimer?.invalidate(); saveTimer = nil
        try? FileManager.default.removeItem(at: file)
        onChange()
    }

    /// 第几任。已经换掉的那一任，晚到的消息不再理会。
    @ObservationIgnored private var term = 0
    /// 用户正在手动连接的那一任，自动重试不能打断它
    @ObservationIgnored private var manual: (term: Int, address: String)?
    /// 前面几任都挂断了没有
    @ObservationIgnored private var leaving: Task<Void, Never>?

    private func dismiss() {
        term += 1
        if let man { let before = leaving; leaving = Task { await before?.value; owed = await man.stop() + owed } }
        man = nil; bodies = [:]
    }

    /// 换一任新的，等旧的挂断了才开始，不会同时有两条连接。返回这是第几任
    private func hire(_ account: String, _ password: String, trusted: Bool, _ onState: @escaping @MainActor @Sendable (Mailman.State) -> Void) -> Int {
        dismiss()
        let mine = term
        let new = Mailman(server: Self.server, account: account, password: password, trusted: trusted, shelf: shelf, primaryOnly: primaryOnly,
            onState: { [weak self] s in DispatchQueue.main.async { MainActor.assumeIsolated { if self?.term == mine { onState(s) } } } },
            onUpdate: { [weak self] shelf, fresh in DispatchQueue.main.async { MainActor.assumeIsolated { if self?.term == mine { self?.update(shelf, fresh) } } } },
            onBodies: { [weak self] all in DispatchQueue.main.async { MainActor.assumeIsolated { if self?.term == mine { self?.bodies = all } } } })
        Task { [leaving] in
            await leaving?.value
            guard term == mine else { return }
            let list = owed; owed = []
            for o in list { await new.mark(o.ids, read: o.read, in: o.validity) }
            await new.start()
        }
        man = new
        return mine
    }

    private static var server: Mailman.Server {
        #if DEBUG || REHEARSAL
        // 演练时连本机的假服务器；正式版没有这个入口，密码只会发给 Google
        if let p = ProcessInfo.processInfo.environment["MIO_MAIL"].flatMap(UInt16.init) { return .init(host: "127.0.0.1", port: p, secure: false) }
        #endif
        return .gmail
    }

    private func settle(_ s: Mailman.State) {
        guard state != .off else { return }
        state = switch s { case .connecting: .connecting; case .live: .live; case .offline: .offline; case .refused: .broken }
        if state == .broken { lastCheck = Date() }
        onChange()
    }

    private func update(_ new: Mailman.Shelf, _ fresh: [Letter]) {
        shelf = new
        if letters != new.letters { Motion.run { letters = new.letters } }
        onChange()
        if !fresh.isEmpty { onFresh(fresh) }
        // 攒一秒再写，来一批邮件只写一次
        saveTimer?.invalidate()
        saveTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.save() } }
    }

    func save() {
        guard saveTimer != nil, account != nil, shelf.account == account else { return }
        saveTimer?.invalidate(); saveTimer = nil
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        if let data = try? JSONEncoder().encode(shelf) { try? data.write(to: file, options: .atomic); try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path) }
    }

    /// 拒绝的原因变成能照着做的提示
    private static func explain(_ why: Refusal) -> String {
        switch why {
        case .needsAppPassword: T("这里要填 16 位的应用专用密码，不是 Google 登录密码")
        case .needsBrowser: T("Google 要你先在浏览器里登录一次这个账号，再回来连接")
        case .wrongPassword: T("地址或密码不对。密码是 Google 生成的那 16 位，不是登录密码")
        case .other(let text): T("Google 没有接受：%@", text)
        }
    }

    // MARK: 操作

    /// 唤醒、解锁、打开面板时核对一遍；太频繁就跳过。
    /// 停下来说过密码失效的，也趁这时用存着的密码再试一次，最多十分钟一次
    func check(force: Bool = false) {
        guard manual?.term != term else { return }
        let quiet = Date().timeIntervalSince(lastCheck)
        if state == .broken { if quiet > 600, let account { lastCheck = Date(); dismiss(); start(account, primaryOnly: primaryOnly) }; return }
        guard let man, force || quiet > 45 else { return }
        lastCheck = Date(); Task { await man.check() }
    }

    func mark(_ ids: [UInt32], unread: Bool) {
        for i in letters.indices where ids.contains(letters[i].id) { letters[i].unread = unread }
        let validity = shelf.validity
        if let man { Task { await man.mark(ids, read: !unread, in: validity) } } else { owed.append((ids, !unread, validity)); onChange() }
    }

    func show(primaryOnly on: Bool) { primaryOnly = on; if let man { Task { await man.show(primaryOnly: on) } } }

    /// 这封信现在的样子
    func now(_ letter: Letter) -> Letter? { letters.first { $0.same(as: letter) } }

    /// 已经取好的正文，点开当场就有。不看 letters：看了的话，列表一变正文就要跟着重排
    func ready(_ letter: Letter) -> MailBody? { shelf.letters.contains { $0.same(as: letter) } ? bodies[letter.id] : nil }
    /// 鼠标停在这封上了，还没取的先取起来
    func eye(_ letter: Letter) { if let man, ready(letter) == nil, now(letter) != nil { Task { await man.eye(letter.id) } } }

    /// 取正文。没连上，或者这封已经不在列表里，就是空
    func read(_ letter: Letter) async -> MailBody? { if let man, now(letter) != nil { await man.read(letter.id, in: shelf.validity) } else { nil } }
    /// 取信里带着的一张图
    func read(_ p: PicturePart, of letter: Letter) async -> [UInt8]? { if let man, now(letter) != nil { await man.read(p, of: letter.id, in: shelf.validity) } else { nil } }

    /// 一封信里的图。退回去再点开还在
    func album(_ letter: Letter, _ body: MailBody) -> Album {
        if let i = albums.firstIndex(where: { $0.id == letter.id }) { let old = albums.remove(at: i); if old.album.shots.count == body.pictures.count { albums.append(old); return old.album } }
        let new = Album(body, personal: letter.personal); albums.append((letter.id, new)); return new
    }
    /// 要去取图了。以前看的攒多了，先放掉最早的
    func makeRoom(for album: Album) { var room = 12_000_000; for old in albums.reversed() where old.album !== album { room -= old.album.weight; if room < 0 { old.album.rest() } } }
    /// 面板收起了，图都放掉，只记得每张多大
    func rest() { albums.forEach { $0.album.rest() } }

    /// 网页打开后 Gmail 自己会标成已读
    func openInGmail(_ letter: Letter) {
        for i in letters.indices where letters[i].same(as: letter) { letters[i].unread = false }
        if let account, let url = letter.url(account: account) { Web.open(url) }
        onChange()
    }

    func openInbox() { if let account, let url = Letter.inbox(account: account) { Web.open(url) } }

    /// 只给界面演示和测试用
    func preview(_ list: [Letter], state: State) { letters = list; self.state = state }
    func age() { lastCheck = .distantPast }
}
