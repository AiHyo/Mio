import Foundation
import Security
import Synchronization

/// 钥匙串。邮箱密码只放在这里。
/// 带着 MioKey 的 Mio 把密码交给它保管，以后更新不用再问用户；没带的自己直接存，每次更新 macOS 都会重新问。
/// 一件一件来：弹不弹窗是整个程序共用的开关，删旧的也不能跑到存新的后面。
actor Secrets {
    static let shared = Secrets()
    /// 可能要等用户点弹窗，所以自己排一队，不占大家共用的线程
    private let line = DispatchSerialQueue(label: "Secrets")
    nonisolated var unownedExecutor: UnownedSerialExecutor { line.asUnownedSerialExecutor() }

    /// Mio 自己存的，和 MioKey 存的，平时只有一份。每条旁边写着一个号，一次比一次大：两份都在的，号大的才对。
    /// 不看日期：小程序卡住时没办完的那次，可能过后才写进去，日期反而更晚
    private let own = "Mio Gmail", kept = "Mio · Gmail"
    /// 发出去过的最大的号。没存成的也算，它可能过后才写进去
    private var last = 0

    /// 允许一次就够，以后更新不再问
    static var lasting: Bool { rehearsing ? ProcessInfo.processInfo.environment["MIO_LOCKED"] == "last" : Keeper.here }

    enum Found: Sendable { case password(String), none, locked }

    /// 程序更新过之后，macOS 不认得新的这份，要用户点头才给读。ask 为假时不许它弹窗，读不到就回答 locked
    func read(_ account: String, ask: Bool) -> Found {
        if Self.rehearsing {
            let env = ProcessInfo.processInfo.environment
            if env["MIO_LOCKED"] != nil, !ask { return .locked }
            return (Self.fake.withLock { $0[account] } ?? env["MIO_PASS"]).map(Found.password) ?? .none
        }
        guard let list = stored(account) else { return .locked }
        for (name, number) in list {
            if name == kept, let p = Keeper.call("read", kept, account)?.password { return .password(p) }
            // 不在 MioKey 那里，或者它读不出来：自己去读，要弹窗也由 Mio 来弹。读到了就交给它，用户以后不会再被问
            switch find(name, account, ask: ask) {
            case .none: continue
            case .locked: return .locked
            case .password(let p): if keep(p, account, number), name == own { _ = drop(own, account, ask: false) }; return .password(p)
            }
        }
        return .none
    }

    func save(_ password: String, for account: String) -> Bool {
        if Self.rehearsing { return Self.pretend { $0[account] = password } }
        guard let list = stored(account) else { return false }
        last = max(last, list.first?.number ?? 0) + 1; let number = last
        if keep(password, account, number) { _ = drop(own, account, ask: false); return true }
        // 没有 MioKey，或者叫不动它：自己存着，下次再交。用户刚点过“连接”，这时 macOS 要问就让它问
        let value = [kSecValueData: Data(password.utf8), kSecAttrGeneric: Data(String(number).utf8)], status = SecItemUpdate(query(own, account) as CFDictionary, value as CFDictionary)
        guard status == errSecItemNotFound else { return status == errSecSuccess }
        var new = query(own, account).merging(value) { $1 }; new[kSecAttrLabel] = "Mio"; new[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlock
        #if TRYOUT
        new[kSecMatchSearchList] = nil; new[kSecUseKeychain] = chain
        #endif
        return SecItemAdd(new as CFDictionary, nil) == errSecSuccess
    }

    /// 删掉了，或者本来就没有，都算成功
    func delete(_ account: String, ask: Bool) -> Bool {
        if Self.rehearsing { return Self.pretend { $0[account] = nil } }
        let gone = Keeper.call("delete", kept, account)?.said == .done || drop(kept, account, ask: ask)
        return drop(own, account, ask: ask) && gone
    }

    /// 没人要的密码，悄悄删掉。排在手上的事后面，不等结果
    nonisolated func forget(_ account: String) { line.async { self.assumeIsolated { _ = $0.delete(account, ask: false) } } }

    /// 只留正在用的这个邮箱的，多出来的悄悄删掉：上次没连成、换掉了，还没删完就退出的。启动时对一遍
    nonisolated func tidy(keeping account: String?) { line.async { self.assumeIsolated { s in for a in s.accounts() where a != account { _ = s.delete(a, ask: false) } } } }

    /// 存着哪些邮箱的。只看名字，不用问用户
    func accounts() -> Set<String> {
        #if DEBUG || REHEARSAL
        if Self.rehearsing { return Set(Self.fakes) }
        #endif
        popups(false); defer { popups(true) }
        return Set([kept, own].flatMap { name -> [String] in
            var q = query(name, ""), out: CFTypeRef?; q[kSecAttrAccount] = nil; q[kSecReturnAttributes] = true; q[kSecMatchLimit] = kSecMatchLimitAll
            SecItemCopyMatching(q as CFDictionary, &out)
            return (out as? [[CFString: Any]])?.compactMap { $0[kSecAttrAccount] as? String } ?? []
        })
    }

    /// 退出前等手上的事办完，最多三秒
    nonisolated func finish() { let done = DispatchSemaphore(value: 0); line.async { done.signal() }; _ = done.wait(timeout: .now() + 3) }

    /// 存着哪几份，该用的在前。号一样大的用 MioKey 那份；以前的 Mio 存的没有号，算最早。
    /// 看号不用问用户，钥匙串锁着也看得到。查的时候出了错，返回空：分不清新旧，就不要猜
    private func stored(_ account: String) -> [(name: String, number: Int)]? {
        var list: [(name: String, number: Int)] = []
        popups(false); defer { popups(true) }
        for name in [kept, own] {
            var q = query(name, account), out: CFTypeRef?; q[kSecReturnAttributes] = true
            switch SecItemCopyMatching(q as CFDictionary, &out) {
            case errSecSuccess: list.append((name, ((out as? [CFString: Any])?[kSecAttrGeneric] as? Data).flatMap { Int(String(decoding: $0, as: UTF8.self)) } ?? 0))
            case errSecItemNotFound: continue
            default: return nil
            }
        }
        return list.count == 2 && list[1].number > list[0].number ? list.reversed() : list
    }

    private func keep(_ password: String, _ account: String, _ number: Int) -> Bool { Keeper.call("save", kept, account, ["password": password, "mark": String(number)])?.said == .done }

    private func query(_ name: String, _ account: String) -> [CFString: Any] {
        var q: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: name, kSecAttrAccount: account]
        #if TRYOUT
        q[kSecMatchSearchList] = [chain!]
        #endif
        return q
    }

    private func find(_ name: String, _ account: String, ask: Bool) -> Found {
        var q = query(name, account), out: CFTypeRef?
        q[kSecReturnData] = true
        popups(ask); defer { popups(true) }
        switch SecItemCopyMatching(q as CFDictionary, &out) {
        case errSecSuccess: return (out as? Data).map { .password(String(decoding: $0, as: UTF8.self)) } ?? .none
        case errSecItemNotFound: return .none
        default: return .locked
        }
    }

    /// 别的版本存的，macOS 不让删。也不能改成空的：不许弹窗的时候它照样弹
    private func drop(_ name: String, _ account: String, ask: Bool) -> Bool {
        popups(ask); defer { popups(true) }
        let s = SecItemDelete(query(name, account) as CFDictionary)
        return s == errSecSuccess || s == errSecItemNotFound
    }

    /// 允不允许钥匙串弹窗。系统早就不推荐用它，但这种钥匙串只有它拦得住
    private func popups(_ on: Bool) {
        #if TRYOUT
        SecKeychainSetUserInteractionAllowed(false)  // 试验时绝不弹到用户眼前
        #else
        SecKeychainSetUserInteractionAllowed(on)
        #endif
    }

    #if TRYOUT
    private let chain: SecKeychain? = { var c: SecKeychain?; SecKeychainOpen(ProcessInfo.processInfo.environment["MIO_CHAIN"]!, &c); return c }()
    #endif

    // 演练时不碰真的钥匙串
    #if DEBUG || REHEARSAL
    private static let rehearsing = ProcessInfo.processInfo.environment["MIO_REHEARSE"] != nil
    static var fakes: [String] { fake.withLock { $0.keys.sorted() } }
    /// 假的钥匙串写在这里，退出以后还看得到，下次启动接着用
    private static let file = URL(filePath: (ProcessInfo.processInfo.environment["MIO_HOME"] ?? "/dev/null") + "/钥匙串.json")
    private static let fake = Mutex((try? JSONDecoder().decode([String: String].self, from: Data(contentsOf: file))) ?? [:])
    #else
    private static let rehearsing = false
    private static let fake = Mutex<[String: String]>([:])
    #endif
    /// 每件事要等多久，存不存得进
    static let mood = Mutex((wait: 0.0, full: false))
    private static func pretend(_ edit: (inout [String: String]) -> Void) -> Bool {
        let m = mood.withLock { $0 }
        Thread.sleep(forTimeInterval: m.wait); guard !m.full else { return false }
        fake.withLock {
            edit(&$0)
            #if DEBUG || REHEARSAL
            try? JSONEncoder().encode($0).write(to: file)
            #endif
        }
        return true
    }
}
