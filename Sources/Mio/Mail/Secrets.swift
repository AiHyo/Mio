import Foundation
import Security
import Synchronization

/// 钥匙串。邮箱密码只放在这里。
/// 带着 MioKey 的 Mio 把密码交给它保管，以后更新不用再问用户；没带的自己直接存，每次更新 macOS 都会重新问。
nonisolated enum Secrets {
    /// Mio 自己存的，和 MioKey 存的
    private static let own = "Mio Gmail", kept = "Mio · Gmail"
    /// 演练时不碰真的钥匙串
    private static let fake = Mutex<[String: String]>([:])
    private static var rehearsing: Bool {
        #if DEBUG || REHEARSAL
        ProcessInfo.processInfo.environment["MIO_REHEARSE"] != nil
        #else
        false
        #endif
    }

    /// 允许一次就够，以后更新不再问
    static var lasting: Bool { rehearsing ? ProcessInfo.processInfo.environment["MIO_LOCKED"] == "last" : Keeper.here }

    enum Found: Sendable { case password(String), none, locked }

    /// 程序更新过之后，macOS 不认得新的这份，要用户点头才给读。ask 为假时不许它弹窗，读不到就回答 locked
    static func read(_ account: String, ask: Bool) -> Found {
        if rehearsing {
            let env = ProcessInfo.processInfo.environment
            if env["MIO_LOCKED"] != nil, !ask { return .locked }
            return (fake.withLock { $0[account] } ?? env["MIO_PASS"]).map(Found.password) ?? .none
        }
        guard Keeper.here else { return find(own, account, ask: ask) }
        let r = Keeper.call("read", kept, account)
        if let p = r?.password { return .password(p) }
        // 它没有，或者读不出来：自己去找，要弹窗也由 Mio 来弹。找到了就交给它，用户以后不会再被问
        for name in r?.said == Keeper.Said.none ? [own] : [kept, own] {
            switch find(name, account, ask: ask) {
            case .none: continue
            case .locked: return .locked
            case .password(let p): if keep(p, account), name == own { _ = drop(own, account, ask: false) }; return .password(p)
            }
        }
        return .none
    }

    static func save(_ password: String, for account: String) -> Bool {
        if rehearsing { fake.withLock { $0[account] = password }; return true }
        if Keeper.here, keep(password, account) { _ = drop(own, account, ask: false); return true }
        let value = [kSecValueData: Data(password.utf8)], status = SecItemUpdate(query(own, account) as CFDictionary, value as CFDictionary)
        guard status == errSecItemNotFound else { return status == errSecSuccess }
        var new = query(own, account).merging(value) { $1 }; new[kSecAttrLabel] = "Mio"; new[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlock
        #if TRYOUT
        new[kSecMatchSearchList] = nil; new[kSecUseKeychain] = chain
        #endif
        return SecItemAdd(new as CFDictionary, nil) == errSecSuccess
    }

    /// 删掉了，或者本来就没有，都算成功
    static func delete(_ account: String) -> Bool {
        if rehearsing { fake.withLock { $0[account] = nil }; return true }
        let gone = !Keeper.here || Keeper.call("delete", kept, account)?.said == .done
        return drop(own, account, ask: true) && gone
    }

    private static func keep(_ password: String, _ account: String) -> Bool { Keeper.call("save", kept, account, password: password)?.said == .done }

    #if TRYOUT
    nonisolated(unsafe) private static let chain: SecKeychain? = { var c: SecKeychain?; SecKeychainOpen(ProcessInfo.processInfo.environment["MIO_CHAIN"]!, &c); return c }()
    #endif

    private static func query(_ name: String, _ account: String) -> [CFString: Any] {
        var q: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: name, kSecAttrAccount: account]
        #if TRYOUT
        q[kSecMatchSearchList] = [chain!]
        #endif
        return q
    }

    private static func find(_ name: String, _ account: String, ask: Bool) -> Found {
        var q = query(name, account), out: CFTypeRef?
        q[kSecReturnData] = true
        popups(ask); defer { popups(true) }
        switch SecItemCopyMatching(q as CFDictionary, &out) {
        case errSecSuccess: return (out as? Data).map { .password(String(decoding: $0, as: UTF8.self)) } ?? .none
        case errSecItemNotFound: return .none
        default: return .locked
        }
    }

    private static func drop(_ name: String, _ account: String, ask: Bool) -> Bool {
        popups(ask); defer { popups(true) }
        let s = SecItemDelete(query(name, account) as CFDictionary)
        return s == errSecSuccess || s == errSecItemNotFound
    }

    /// 允不允许钥匙串弹窗。系统早就不推荐用它，但这种钥匙串只有它拦得住
    private static func popups(_ on: Bool) {
        #if TRYOUT
        SecKeychainSetUserInteractionAllowed(false)  // 试验时绝不弹到用户眼前
        #else
        SecKeychainSetUserInteractionAllowed(on)
        #endif
    }
}
