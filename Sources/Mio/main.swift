import AppKit

extension NSResponder {
    /// 监听窗口的程序（比如 AltTab）走了，系统有时不从名单里划掉，关窗时照样往它的旧端口号发通知。号码一旦被别的东西用上，Mio 就会被内核当场结束。所以没开旁白和切换控制时不收监听，读界面不受影响
    @objc func accessibilitySupportsNotifications() -> Bool { NSWorkspace.shared.isVoiceOverEnabled || NSWorkspace.shared.isSwitchControlEnabled }
}

// 系统会把每个窗口交给聚焦搜索，露出来的内容也接到屏幕智能上，每开一次面板都要叫醒好几个后台程序
UserDefaults.standard.register(defaults: ["NSEnableWindowTabIndexing": false, "NSIntelligenceCollectFrontAppOnly": true])
let app = NSApplication.shared, delegate = App()
app.setActivationPolicy(.accessory)
app.delegate = delegate
app.run()
