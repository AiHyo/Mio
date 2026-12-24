import AppKit

/// 平时看不见的主菜单。没有它，输入框里的 ⌘C、⌘V、⌘Z 都不起作用。
enum MainMenu {
    static func install() {
        let bar = NSMenu()
        func menu(_ title: String, _ items: [(String, Selector?, String)]) {
            let m = NSMenu(title: title), holder = NSMenuItem()
            for (name, action, key) in items { if let action { m.addItem(NSMenuItem(title: name, action: action, keyEquivalent: key)) } else { m.addItem(.separator()) } }
            holder.submenu = m; bar.addItem(holder)
        }
        menu("Mio", [(T("隐藏 Mio"), #selector(NSApplication.hide(_:)), "h"), ("", nil, ""), (T("退出 Mio"), #selector(NSApplication.terminate(_:)), "q")])
        menu(T("编辑"), [(T("撤销"), Selector(("undo:")), "z"), (T("重做"), Selector(("redo:")), "Z"), ("", nil, ""), (T("剪切"), #selector(NSText.cut(_:)), "x"), (T("拷贝"), #selector(NSText.copy(_:)), "c"), (T("粘贴"), #selector(NSText.paste(_:)), "v"), (T("全选"), #selector(NSText.selectAll(_:)), "a")])
        menu(T("窗口"), [(T("关闭"), #selector(NSWindow.performClose(_:)), "w"), (T("最小化"), #selector(NSWindow.performMiniaturize(_:)), "m")])
        NSApp.mainMenu = bar
    }
}
