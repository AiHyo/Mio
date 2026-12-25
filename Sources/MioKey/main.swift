import Foundation
import Security
import Synchronization
@preconcurrency import XPC

// 替 Mio 读、存、删钥匙串里的密码。Mio 要用时系统才打开它，用完十来秒就退出。
//
// 为什么单独做：钥匙串认的是程序的指纹。Mio 每更新一次指纹就变，macOS 每次都要重新问用户。
// 这个小程序编好、签好就不再动，原样抄进每个新版本，所以它存的，它一直读得到。
// 改了这个文件，指纹就变，读不到以前存的。真要改，Secrets.swift 里的 kept 得换个新名字，旧的那条像 own 那样接过来，用户会再被问一次。
//
// 只理真正的 Mio：标识对得上，签名用的证书和自己的是同一张。没用证书签名的，谁都不理。它自己从不弹窗。
enum Desk {
    #if TRYOUT
    static let mio = "io.github.aihyo.Mio.tryout"
    nonisolated(unsafe) static var chain: SecKeychain?
    #else
    static let mio = "io.github.aihyo.Mio"
    #endif

    static let rule: String? = {
        var me: SecCode?, still: SecStaticCode?, own: SecRequirement?, text: CFString?
        guard SecCodeCopySelf([], &me) == errSecSuccess, let me, SecCodeCopyStaticCode(me, [], &still) == errSecSuccess, let still,
              SecCodeCopyDesignatedRequirement(still, [], &own) == errSecSuccess, let own, SecRequirementCopyString(own, [], &text) == errSecSuccess,
              let text = text as String?, let leaf = text.range(of: "certificate leaf = H\"") else { return nil }
        return "identifier \"\(mio)\" and " + text[leaf.lowerBound...]
    }()

    /// 几条线还通着；办到第几件；什么时候开始的
    static let lines = Mutex(0), turn = Mutex(0), born = DispatchTime.now()

    /// 不管从哪条线来，都在主队列上一件一件办：Mio 等不及挂断了的那件，不会插到后来的中间，把新密码又换成旧的
    static func meet(_ peer: xpc_connection_t) {
        _ = born
        guard let rule, xpc_connection_set_peer_code_signing_requirement(peer, rule) == 0 else { _exit(1) }
        xpc_connection_set_target_queue(peer, .main)
        lines.withLock { $0 += 1 }
        xpc_connection_set_event_handler(peer) { m in
            if xpc_get_type(m) == XPC_TYPE_DICTIONARY {
                guard let back = xpc_dictionary_create_reply(m) else { return }
                // 钥匙串半分钟都不回话，就整个退出，不卡在后台。办完了没有要锁着看，免得到点时正好办完，误伤下一件
                let mine = turn.withLock { $0 }
                DispatchQueue.global().asyncAfter(deadline: .now() + limit(m)) { turn.withLock { if $0 == mine { _exit(1) } } }
                defer { turn.withLock { $0 += 1 } }
                let (said, password) = answer(m)
                xpc_dictionary_set_int64(back, "said", said.rawValue); if let password { xpc_dictionary_set_string(back, "password", password) }
                xpc_connection_send_message(peer, back)
            } else if m === XPC_ERROR_CONNECTION_INVALID {
                // 挂断了。没有新的就走，但要待满十一秒：系统不让十秒内连着启动两回，走早了，紧接着的下一件要干等。
                // 用 _exit：exit 要先收拾，正好又来一件时会互相等着卡死
                lines.withLock { $0 -= 1 }
                DispatchQueue.main.asyncAfter(deadline: max(.now() + 1, born + 11)) { if lines.withLock({ $0 }) == 0 { _exit(0) } }
            }
        }
        xpc_connection_resume(peer)
    }

    /// 从 1 数起：没写清楚的读出来是 0，不会当成办好了
    enum Said: Int64 { case done = 1, none, locked, failed }

    private static func text(_ m: xpc_object_t, _ key: String) -> String? { xpc_dictionary_get_string(m, key).map { String(cString: $0) } }

    private static func limit(_ m: xpc_object_t) -> Double {
        #if TRYOUT
        if let n = text(m, "limit").flatMap(Double.init) { return n }
        #endif
        return 30
    }

    private static func answer(_ m: xpc_object_t) -> (Said, String?) {
        let what = text(m, "do"); if what == "hello" { return (.done, nil) }
        guard let name = text(m, "name"), let account = text(m, "account"), !name.isEmpty, !account.isEmpty else { return (.failed, nil) }
        SecKeychainSetUserInteractionAllowed(false)
        #if TRYOUT
        SecKeychainOpen(text(m, "chain")!, &chain); Thread.sleep(forTimeInterval: text(m, "slow").flatMap(Double.init) ?? 0)
        #endif
        let item = Item(name: name, account: account)
        switch what {
        case "read":
            let (status, password) = item.read()
            return password.map { (.done, $0) } ?? (status == errSecItemNotFound ? .none : .locked, nil)
        case "save":
            guard let new = text(m, "password"), !new.isEmpty, let mark = text(m, "mark") else { return (.failed, nil) }
            return (item.save(new, mark) && item.read().password == new ? .done : .failed, nil)
        case "delete": return (item.delete() ? .done : .failed, nil)
        default: return (.failed, nil)
        }
    }

    struct Item {
        let name, account: String

        private var query: [CFString: Any] {
            var q: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: name, kSecAttrAccount: account]
            #if TRYOUT
            q[kSecMatchSearchList] = [chain!]
            #endif
            return q
        }

        func read() -> (status: OSStatus, password: String?) {
            var q = query, out: CFTypeRef?; q[kSecReturnData] = true
            let s = SecItemCopyMatching(q as CFDictionary, &out)
            return (s, s == errSecSuccess ? (out as? Data).map { String(decoding: $0, as: UTF8.self) } : nil)
        }

        /// mark 是写在旁边的一个记号，不用允许就看得到，内容由 Mio 定。
        /// 只改自己存的。别的程序存的改了也读不回来，得先删；删不掉就算没成
        func save(_ password: String, _ mark: String) -> Bool {
            let value: [CFString: Any] = [kSecValueData: Data(password.utf8), kSecAttrGeneric: Data(mark.utf8)], old = read().status
            if old == errSecSuccess { return SecItemUpdate(query as CFDictionary, value as CFDictionary) == errSecSuccess }
            guard old == errSecItemNotFound || delete() else { return false }
            var new = query.merging(value) { $1 }; new[kSecAttrLabel] = "Mio"
            #if TRYOUT
            new[kSecMatchSearchList] = nil; new[kSecUseKeychain] = chain
            #endif
            return SecItemAdd(new as CFDictionary, nil) == errSecSuccess
        }

        func delete() -> Bool { let s = SecItemDelete(query as CFDictionary); return s == errSecSuccess || s == errSecItemNotFound }
    }
}

func meet(_ peer: xpc_connection_t) { Desk.meet(peer) }
xpc_main(meet)
