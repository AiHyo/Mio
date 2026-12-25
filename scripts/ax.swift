import AppKit
// 用法：ax <进程号> tree、listen、press <按钮名>、focus <输入框名>，或 value <输入框名>
// 通过系统的无障碍接口读和按 Mio 的按钮，rehearse.py 用它代替手点。终端需要“辅助功能”权限。
let pid = Int32(CommandLine.arguments[1])!, mode = CommandLine.arguments[2], name = CommandLine.arguments.count > 3 ? CommandLine.arguments[3] : ""
let app = AXUIElementCreateApplication(pid); AXUIElementSetMessagingTimeout(app, 2)
func read(_ e: AXUIElement, _ k: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, k as CFString, &v) == .success ? v : nil }
func label(_ e: AXUIElement) -> String { ["AXDescription", "AXTitle", "AXValue", "AXPlaceholderValue"].compactMap { read(e, $0) as? String }.first { !$0.isEmpty } ?? "" }
func walk(_ e: AXUIElement, _ d: Int = 0, _ visit: (AXUIElement, Int) -> Bool) -> Bool { if visit(e, d) { return true }; for c in (d < 40 ? read(e, "AXChildren") as? [AXUIElement] : nil) ?? [] where walk(c, d + 1, visit) { return true }; return false }
let windows = (read(app, "AXWindows") as? [AXUIElement] ?? []).filter { label($0) != "背景板" }
if mode == "tree" { print("窗口", windows.count); for w in windows { _ = walk(w) { e, d in let l = label(e), r = read(e, "AXRole") as? String ?? "?"; if !l.isEmpty || r == "AXButton" { print(String(repeating: "  ", count: d) + r, l) }; return false } }; exit(0) }
if mode == "listen" { var o: AXObserver?; AXObserverCreate(pid, { _, _, _, _ in }, &o); for e in [app] + windows { print(AXObserverAddNotification(o!, e, kAXUIElementDestroyedNotification as CFString, nil) == .notificationUnsupported ? "不收" : "收了") }; exit(0) }
if mode == "value" { for w in windows { if walk(w, 0, { e, _ in guard (read(e, "AXRole") as? String)?.hasPrefix("AXText") == true, read(e, "AXDescription") as? String == name else { return false }; print(read(e, "AXValue") as? String ?? ""); return true }) { exit(0) } } }
if mode == "focus" { for w in windows { if walk(w, 0, { e, _ in (read(e, "AXRole") as? String)?.hasPrefix("AXText") == true && read(e, "AXDescription") as? String == name && AXUIElementSetAttributeValue(e, "AXFocused" as CFString, kCFBooleanTrue) == .success }) { print("点进了 \(name)"); exit(0) } }; print("找不到输入框 \(name)"); exit(1) }
func presses(_ e: AXUIElement) -> Bool { var names: CFArray?; return AXUIElementCopyActionNames(e, &names) == .success && (names as? [String])?.contains("AXPress") == true && read(e, "AXEnabled") as? Bool != false && read(e, "AXRole") as? String != "AXStaticText" }
for exact in [true, false] {
    if !exact, windows.contains(where: { walk($0, 0, { e, _ in read(e, "AXRole") as? String == "AXButton" && label(e) == name && read(e, "AXEnabled") as? Bool == false }) }) { print("“\(name)”是灰的"); exit(1) }
    for w in windows { if walk(w, 0, { e, _ in let l = label(e); return (exact ? l == name : l.contains(name)) && presses(e) && AXUIElementPerformAction(e, "AXPress" as CFString) == .success }) { print("按了 \(name)"); exit(0) } }
}
print("找不到 \(name)"); exit(1)
