import AppKit

// 认账单的小进程，用完就退出，常驻的 Mio 不会因此变重。只在这台 Mac 上认，不联网，不存图。
//   MioRead <今天>    从标准输入读一张图，把看出来的订阅写到标准输出
//   MioRead pick      打开系统的“选窗口”界面，用户选了哪个窗口，就把它的画面写到标准输出
if CommandLine.arguments.contains("pick") {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    DispatchQueue.main.async { Picker.shared.open() }
    app.run()
} else {
    let data = FileHandle.standardInput.readDataToEndOfFile() as CFData
    guard let source = CGImageSourceCreateWithData(data, nil), let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { exit(4) }
    await Eye.answer(image)
}
