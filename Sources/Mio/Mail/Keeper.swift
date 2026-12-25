import Foundation
import Security
import Synchronization
@preconcurrency import XPC

/// 找 MioKey 代管密码。它不随 Mio 更新，所以 macOS 问过一次就不再问，见 Sources/MioKey。
/// 用自己的证书签过名的 Mio 才带着它。
nonisolated enum Keeper {
    static let here = FileManager.default.fileExists(atPath: Bundle.main.bundlePath + "/Contents/XPCServices/Mio.xpc")

    enum Said: Int64 { case done, none, locked, failed }

    /// 密码只交给自己人：标识对得上，并且和 Mio 是同一张证书签的
    private static let rule: String? = {
        var me: SecCode?, still: SecStaticCode?, own: SecRequirement?, text: CFString?
        guard SecCodeCopySelf([], &me) == errSecSuccess, let me, SecCodeCopyStaticCode(me, [], &still) == errSecSuccess, let still,
              SecCodeCopyDesignatedRequirement(still, [], &own) == errSecSuccess, let own, SecRequirementCopyString(own, [], &text) == errSecSuccess,
              let text = text as String?, let leaf = text.range(of: "certificate leaf = H\"") else { return nil }
        return "identifier \"io.github.aihyo.Mio.key\" and " + text[leaf.lowerBound...]
    }()

    /// 没有它，或者叫不动它时，返回空
    static func call(_ what: String, _ name: String, _ account: String, password: String = "") -> (said: Said, password: String?)? {
        guard here, let rule else { return nil }
        let line = xpc_connection_create("io.github.aihyo.Mio.key", nil), m = xpc_dictionary_create(nil, nil, 0)
        guard xpc_connection_set_peer_code_signing_requirement(line, rule) == 0 else { return nil }
        xpc_connection_set_event_handler(line) { _ in }; xpc_connection_resume(line)
        defer { xpc_connection_cancel(line) }
        for (key, value) in ["do": what, "name": name, "account": account, "password": password] { xpc_dictionary_set_string(m, key, value) }
        #if TRYOUT
        xpc_dictionary_set_string(m, "chain", ProcessInfo.processInfo.environment["MIO_CHAIN"]!)
        #endif
        // 它可能正好在退出，所以断了就再叫一次。平时几十毫秒就有回音
        for _ in 0..<2 {
            let box = Mutex<xpc_object_t?>(nil), heard = DispatchSemaphore(value: 0)
            xpc_connection_send_message_with_reply(line, m, .global()) { back in box.withLock { $0 = back }; heard.signal() }
            guard heard.wait(timeout: .now() + 6) == .success, let back = box.withLock({ $0 }) else { return nil }
            if xpc_get_type(back) == XPC_TYPE_DICTIONARY, let said = Said(rawValue: xpc_dictionary_get_int64(back, "said")) { return (said, xpc_dictionary_get_string(back, "password").map { String(cString: $0) }) }
        }
        return nil
    }
}
