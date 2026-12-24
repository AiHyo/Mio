import AppKit
import MioCore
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
    @ObservationIgnored private let file: URL
    @ObservationIgnored private var saveTimer: Timer?
    @ObservationIgnored private var lastCheck = Date.distantPast
    @ObservationIgnored private var account: String?
    @ObservationIgnored private var primaryOnly = true
    /// 还没连上时标过的已读、未读，连上后补给 Gmail
    @ObservationIgnored private var owed: [(ids: [UInt32], read: Bool)] = []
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
        // 钥匙串可能要等用户点头，放到后面去读，不卡住界面
        Task { [weak self] in
            let found = await Task.detached { Secrets.read(account, ask: ask) }.value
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
        let old = account, (states, feed) = AsyncStream.makeStream(of: Mailman.State.self)
        self.primaryOnly = primaryOnly
        if old != address { shelf = .init(); letters = [] }
        let mine = hire(address, password, trusted: false) { feed.yield($0) }
        manual = mine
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
        guard mine == term else { return problem ?? "" }
        manual = nil
        if problem == nil, !Secrets.save(password, for: address) { problem = T("密码没能存进钥匙串") }
        if let problem { dismiss(); if state != .off, old != nil { state = .broken }; onChange(); return problem }
        account = address; state = .live
        // 之后的状态变化直接反映到界面
        Task { [weak self] in for await s in states { self?.settle(s) } }
        onChange()
        return nil
    }

    /// 返回假表示密码没能从钥匙串里删掉
    func disconnect() -> Bool {
        dismiss()
        let clean = account.map(Secrets.delete) ?? true
        account = nil; state = .off; letters = []; shelf = .init(); owed = []
        saveTimer?.invalidate(); saveTimer = nil
        try? FileManager.default.removeItem(at: file)
        onChange()
        return clean
    }

    /// 第几任。已经换掉的那一任，晚到的消息不再理会。
    @ObservationIgnored private var term = 0
    /// 用户正在手动连接的那一任，自动重试不能打断它
    @ObservationIgnored private var manual: Int?
    /// 前面几任都挂断了没有
    @ObservationIgnored private var leaving: Task<Void, Never>?

    private func dismiss() {
        term += 1
        if let man { let before = leaving; leaving = Task { await before?.value; await man.stop() } }
        man = nil
    }

    /// 换一任新的，等旧的挂断了才开始，不会同时有两条连接。返回这是第几任
    private func hire(_ account: String, _ password: String, trusted: Bool, _ onState: @escaping @MainActor @Sendable (Mailman.State) -> Void) -> Int {
        dismiss()
        let mine = term
        let new = Mailman(server: Self.server, account: account, password: password, trusted: trusted, shelf: shelf, primaryOnly: primaryOnly,
            onState: { [weak self] s in DispatchQueue.main.async { MainActor.assumeIsolated { if self?.term == mine { onState(s) } } } },
            onUpdate: { [weak self] shelf, fresh in DispatchQueue.main.async { MainActor.assumeIsolated { if self?.term == mine { self?.update(shelf, fresh) } } } })
        Task { [leaving, owed] in await leaving?.value; for o in owed { await new.mark(o.ids, read: o.read) }; await new.start() }
        owed = []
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
        guard saveTimer != nil, account != nil else { return }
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
        guard manual == nil || manual != term else { return }
        let quiet = Date().timeIntervalSince(lastCheck)
        if state == .broken { if quiet > 600, let account { lastCheck = Date(); dismiss(); start(account, primaryOnly: primaryOnly) }; return }
        guard let man, force || quiet > 45 else { return }
        lastCheck = Date(); Task { await man.check() }
    }

    func mark(_ ids: [UInt32], unread: Bool) {
        for i in letters.indices where ids.contains(letters[i].id) { letters[i].unread = unread }
        if let man { Task { await man.mark(ids, read: !unread) } } else { owed.append((ids, !unread)); onChange() }
    }

    func show(primaryOnly on: Bool) { primaryOnly = on; if let man { Task { await man.show(primaryOnly: on) } } }

    /// 在浏览器里打开。网页打开后 Gmail 自己会标成已读。
    func open(_ letter: Letter) {
        for i in letters.indices where letters[i].id == letter.id { letters[i].unread = false }
        if let account, let url = letter.url(account: account), !Shelf.staged { NSWorkspace.shared.open(url) }
        onChange()
    }

    func openInbox() { if let account, let url = Letter.inbox(account: account), !Shelf.staged { NSWorkspace.shared.open(url) } }

    /// 只给界面演示和测试用
    func preview(_ list: [Letter], state: State) { letters = list; self.state = state }
    func age() { lastCheck = .distantPast }
}

/// 钥匙串。邮箱密码只放在这里。
nonisolated enum Secrets {
    private static let service = "Mio Gmail"
    /// 演练时不碰真的钥匙串
    private static let fake = Mutex<[String: String]>([:])
    private static var rehearsing: Bool {
        #if DEBUG || REHEARSAL
        ProcessInfo.processInfo.environment["MIO_REHEARSE"] != nil
        #else
        false
        #endif
    }

    private static func query(_ account: String) -> [CFString: Any] { [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: account] }

    enum Found: Sendable { case password(String), none, locked }

    /// 程序更新过之后，macOS 不认得新的这份，要用户点头才给读。ask 为假时不许它弹窗，读不到就回答 locked
    static func read(_ account: String, ask: Bool) -> Found {
        if rehearsing {
            let env = ProcessInfo.processInfo.environment
            if env["MIO_LOCKED"] != nil, !ask { return .locked }
            return (fake.withLock { $0[account] } ?? env["MIO_PASS"]).map(Found.password) ?? .none
        }
        var q = query(account), out: CFTypeRef?
        q[kSecReturnData] = true
        if !ask { popups(false) }
        defer { if !ask { popups(true) } }
        switch SecItemCopyMatching(q as CFDictionary, &out) {
        case errSecSuccess: return (out as? Data).map { .password(String(decoding: $0, as: UTF8.self)) } ?? .none
        case errSecItemNotFound: return .none
        default: return .locked
        }
    }

    /// 允不允许钥匙串弹窗。系统早就不推荐用它，但这种钥匙串只有它拦得住
    private static func popups(_ on: Bool) { SecKeychainSetUserInteractionAllowed(on) }

    static func save(_ password: String, for account: String) -> Bool {
        if rehearsing { fake.withLock { $0[account] = password }; return true }
        let value = [kSecValueData: Data(password.utf8)], status = SecItemUpdate(query(account) as CFDictionary, value as CFDictionary)
        if status == errSecItemNotFound { return SecItemAdd(query(account).merging(value) { $1 }.merging([kSecAttrLabel: "Mio" as Any, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlock]) { $1 } as CFDictionary, nil) == errSecSuccess }
        return status == errSecSuccess
    }

    /// 删掉了，或者本来就没有，都算成功
    static func delete(_ account: String) -> Bool {
        if rehearsing { fake.withLock { $0[account] = nil }; return true }
        let status = SecItemDelete(query(account) as CFDictionary)
        return status == errSecSuccess || status == errSecItemNotFound
    }
}
