import AppKit

// 认账单的小进程，用完就退出，常驻的 Mio 不会因此变重。只在这台 Mac 上认，不联网，不存图。
//   MioRead <今天>    从标准输入读一张图，把看出来的订阅写到标准输出
//   MioRead pick      打开系统的“选窗口”界面，用户选了哪个窗口，就把它的画面写到标准输出
let picking = CommandLine.arguments.contains("pick")
// 平时由 Mio 掐时间。万一 Mio 没了、这边又卡住了，到点也得走，不能留在后台。选窗口要等人，给得长
alarm(picking ? 1860 : 200)
if picking {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    DispatchQueue.main.async { Picker.shared.open() }
    app.run()
} else {
    let data = FileHandle.standardInput.readDataToEndOfFile() as CFData
    guard let source = CGImageSourceCreateWithData(data, nil), let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any], let w = info[kCGImagePropertyPixelWidth] as? Double, let h = info[kCGImagePropertyPixelHeight] as? Double else { exit(4) }
    // 特别大的先缩小，不一下子吃掉几百兆内存；四千万像素，是两块 6K 屏幕。手机拍的常常是横着存的，要转正
    let k = min(1, (40_000_000 / (w * h)).squareRoot()), turned = (info[kCGImagePropertyOrientation] as? Int ?? 1) != 1
    let options: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: max(w, h) * k]
    guard w * h < 400_000_000, let image = k < 1 || turned ? CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) : CGImageSourceCreateImageAtIndex(source, 0, nil) else { exit(4) }
    await Eye.answer(image, scale: min(3, max(1, (info[kCGImagePropertyDPIWidth] as? Double ?? 72) / 72 * k)))
}
