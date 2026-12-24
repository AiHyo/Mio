import AppKit
import Carbon.HIToolbox

/// 全局快捷键。用系统登记的方式，不需要“辅助功能”权限，平时也不占用什么。
final class Hotkey {
    /// 有几个快捷键时，靠编号分清按的是哪个
    private let id: UInt32
    private var ref: EventHotKeyRef?
    private var handler: EventHandlerRef?
    private(set) var current: String?
    var onPress: () -> Void = {}

    init(id: UInt32) { self.id = id }

    /// 存成“修饰键-按键”。至少要有 ⌃⌥⌘ 之一，免得和打字冲突。
    static func encode(_ code: UInt16, _ flags: NSEvent.ModifierFlags) -> String? {
        let mods = [(NSEvent.ModifierFlags.control, controlKey), (.option, optionKey), (.shift, shiftKey), (.command, cmdKey)].filter { flags.contains($0.0) }.reduce(0) { $0 | $1.1 }
        return mods & (controlKey | optionKey | cmdKey) == 0 ? nil : "\(mods)-\(code)"
    }

    /// 备份文件里写什么都有可能，不像快捷键的一律当没有
    private static func split(_ text: String) -> (mods: UInt32, code: UInt32)? {
        let p = text.split(separator: "-").compactMap { UInt32($0) }, all = UInt32(controlKey | optionKey | shiftKey | cmdKey)
        return p.count == 2 && p[0] & ~all == 0 && p[0] & ~UInt32(shiftKey) != 0 && p[1] < 128 ? (p[0], p[1]) : nil
    }

    static func title(_ text: String) -> String {
        guard let (mods, code) = split(text) else { return "" }
        let signs = [(controlKey, "⌃"), (optionKey, "⌥"), (shiftKey, "⇧"), (cmdKey, "⌘")].filter { Int(mods) & $0.0 != 0 }.map(\.1).joined()
        let names: [Int: String] = [kVK_Space: T("空格"), kVK_Return: "↩", kVK_Tab: "⇥", kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_UpArrow: "↑", kVK_DownArrow: "↓", kVK_F1: "F1", kVK_F2: "F2", kVK_F3: "F3", kVK_F4: "F4", kVK_F5: "F5", kVK_F6: "F6", kVK_F7: "F7", kVK_F8: "F8", kVK_F9: "F9", kVK_F10: "F10", kVK_F11: "F11", kVK_F12: "F12"]
        let name = names[Int(code)] ?? letter(code)
        return signs + (name.count > 1 ? " " : "") + name
    }

    /// 这个键在当前键盘上印的字
    private static func letter(_ code: UInt32) -> String {
        guard let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(), let raw = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) else { return "?" }
        let data = Unmanaged<CFData>.fromOpaque(raw).takeUnretainedValue() as Data
        var dead: UInt32 = 0, chars = [UniChar](repeating: 0, count: 4), n = 0
        data.withUnsafeBytes { b in _ = UCKeyTranslate(b.bindMemory(to: UCKeyboardLayout.self).baseAddress!, UInt16(code), UInt16(kUCKeyActionDisplay), 0, UInt32(LMGetKbdType()), OptionBits(kUCKeyTranslateNoDeadKeysBit), &dead, 4, &n, &chars) }
        return String(utf16CodeUnits: chars, count: n).uppercased()
    }

    /// 换成新的；空的表示取消。被占用时返回假，并保留原来的。
    func use(_ text: String?) -> Bool {
        guard !Shelf.staged, text != current else { return true }
        var new: EventHotKeyRef?
        if let text, let (mods, code) = Self.split(text) {
            install()
            guard RegisterEventHotKey(code, mods, EventHotKeyID(signature: 0x4D49_4F21, id: id), GetEventDispatcherTarget(), 0, &new) == noErr else { return false }
        }
        if let ref { UnregisterEventHotKey(ref) }
        ref = new; current = text
        return true
    }

    /// 一起换几个，返回哪些是照着要求来的。各换各的，登记不上的接着用原来的；
    /// 要用到别人原来的键时，得先都放开再登记，这时有一个不成就全部退回去，不然有人会两头落空
    static func settle(_ keys: [(key: Hotkey, text: String?)]) -> [Bool] {
        let was = keys.map(\.key.current)
        func each(_ texts: [String?]) -> [Bool] { zip(keys, texts).map { $0.key.use($1) } }
        let want = keys.map(\.text), none = [String?](repeating: nil, count: keys.count)
        guard want.indices.contains(where: { i in want[i] != nil && was.indices.contains { $0 != i && was[$0] == want[i] } }) else { return each(want) }
        _ = each(none); let ok = each(want)
        guard ok.contains(false) else { return ok }
        _ = each(none); _ = each(was)
        return zip(want, was).map { $0 == $1 }
    }

    private func install() {
        guard handler == nil else { return }
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(GetEventDispatcherTarget(), { _, event, me in
            let hotkey = Unmanaged<Hotkey>.fromOpaque(me!).takeUnretainedValue()
            var key = EventHotKeyID()
            GetEventParameter(event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil, MemoryLayout<EventHotKeyID>.size, nil, &key)
            guard key.id == hotkey.id else { return OSStatus(eventNotHandledErr) }
            DispatchQueue.main.async { MainActor.assumeIsolated { hotkey.onPress() } }
            return noErr
        }, 1, &spec, Unmanaged.passUnretained(self).toOpaque(), &handler)
    }
}
