import Foundation
import Security
import Synchronization
@preconcurrency import XPC

/// 找 MioKey 代管密码。它不随 Mio 更新，所以 macOS 问过一次就不再问，见 Sources/MioKey。
/// 用自己的证书签过名的 Mio 才带着它。
nonisolated enum Keeper {
    static let here = FileManager.default.fileExists(atPath: Bundle.main.bundlePath + "/Contents/XPCServices/Mio.xpc")

    enum Said: Int64 { case done = 1, none, locked, failed }

    /// 密码只交给自己人：标识对得上，并且和 Mio 是同一张证书签的
    private static let rule: String? = {
        var me: SecCode?, still: SecStaticCode?, own: SecRequirement?, text: CFString?
        guard SecCodeCopySelf([], &me) == errSecSuccess, let me, SecCodeCopyStaticCode(me, [], &still) == errSecSuccess, let still,
              SecCodeCopyDesignatedRequirement(still, [], &own) == errSecSuccess, let own, SecRequirementCopyString(own, [], &text) == errSecSuccess,
              let text = text as String?, let leaf = text.range(of: "certificate leaf = H\"") else { return nil }
        return "identifier \"io.github.aihyo.Mio.key\" and " + text[leaf.lowerBound...]
    }()

    typealias Answer = (said: Said, password: String?)

    /// 没有它，或者叫不动它时，返回空
    static func call(_ what: String, _ name: String, _ account: String, _ more: [String: String] = [:]) -> Answer? {
        guard here, let rule else { return nil }
        // 它可能正好在退出，刚开机时也可能很慢，没应就再叫
        for _ in 1...3 {
            let line = xpc_connection_create("io.github.aihyo.Mio.key", nil), checked = xpc_connection_set_peer_code_signing_requirement(line, rule) == 0
            // 它中途没了，系统会悄悄另开一个接上，那一个还没认过，所以这条线马上作废
            xpc_connection_set_event_handler(line) { _ in xpc_connection_cancel(line) }; xpc_connection_resume(line)
            defer { xpc_connection_cancel(line) }
            // 系统只在它回话时核对签名，说给它听的不管。所以先打招呼，认出是自己人才说正事
            guard checked else { return nil }
            guard tell(line, ["do": "hello"])?.said == .done else { continue }
            #if TRYOUT
            Thread.sleep(forTimeInterval: trial("PAUSE").flatMap(Double.init) ?? 0)
            #endif
            return tell(line, ["do": what, "name": name, "account": account].merging(more) { $1 })
        }
        return nil
    }

    #if TRYOUT
    private static func trial(_ key: String) -> String? { getenv("MIO_" + key).map { String(cString: $0) } }
    private static var patience: Double { trial("PATIENCE").flatMap(Double.init) ?? 5 }
    #else
    private static let patience = 5.0
    #endif

    /// 说一句，等它回话。平时几十毫秒，最多等五秒
    private static func tell(_ line: xpc_connection_t, _ words: [String: String]) -> Answer? {
        let m = xpc_dictionary_create(nil, nil, 0), box = Mutex<xpc_object_t?>(nil), heard = DispatchSemaphore(value: 0)
        for (key, value) in words { xpc_dictionary_set_string(m, key, value) }
        #if TRYOUT
        for key in ["CHAIN", "SLOW", "LIMIT"] { if let v = trial(key) { xpc_dictionary_set_string(m, key.lowercased(), v) } }
        #endif
        xpc_connection_send_message_with_reply(line, m, .global()) { back in box.withLock { $0 = back }; heard.signal() }
        guard heard.wait(timeout: .now() + patience) == .success, let back = box.withLock({ $0 }), xpc_get_type(back) == XPC_TYPE_DICTIONARY, let said = Said(rawValue: xpc_dictionary_get_int64(back, "said")) else { return nil }
        return (said, xpc_dictionary_get_string(back, "password").map { String(cString: $0) })
    }
}
