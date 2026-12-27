// swift-tools-version: 6.2
import Foundation
import PackageDescription

let small: [SwiftSetting] = [.unsafeFlags(["-Osize"], .when(configuration: .release))]
// 模块里公开的东西，编译器默认都当成有人在用，链接时去不掉。这几个只给自己用，说明白了，每个程序就只带自己用得到的
let shared = small + [.unsafeFlags(["-Xfrontend", "-internalize-at-link"], .when(configuration: .release))]

// 只装了命令行工具、没装 Xcode 时，测试用的宏插件要自己指路
let plugins = "/Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing"
let testing: [SwiftSetting] = FileManager.default.fileExists(atPath: plugins) ? [.unsafeFlags(["-plugin-path", plugins])] : []

let package = Package(
    name: "Mio",
    platforms: [.macOS(.v26)],
    targets: [
        // 只有规则，没有界面，全部有自动测试。邮件单独放：认账单的小进程用不着，不必带上
        .target(name: "MioCore", swiftSettings: shared),
        .target(name: "MioMail", dependencies: ["MioCore", "MioAsk"], swiftSettings: shared),
        // 请小进程取图时说的话。单独放，小进程就不用带着订阅和账单的代码
        .target(name: "MioAsk", swiftSettings: shared),
        .executableTarget(
            name: "Mio",
            dependencies: ["MioCore", "MioMail", "MioAsk"],
            swiftSettings: small + [.defaultIsolation(MainActor.self)],
            linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release))]
        ),
        // 认账单截图的小进程，用的时候才打开，认完就退出
        .executableTarget(name: "MioRead", dependencies: ["MioCore"], swiftSettings: small + [.defaultIsolation(MainActor.self)], linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release))]),
        // 取信里图片的小进程，点开信才打开，看完就退出
        .executableTarget(name: "MioPic", dependencies: ["MioAsk"], swiftSettings: small, linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release))]),
        // 检查和安装新版的小进程。Sparkle 只有它带着，常驻的 Mio 不加载
        .executableTarget(name: "MioUpdate", dependencies: ["Sparkle"], swiftSettings: small + [.defaultIsolation(MainActor.self)], linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release)), .unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]),
        .binaryTarget(name: "Sparkle", url: "https://github.com/sparkle-project/Sparkle/releases/download/2.11.1/Sparkle-for-Swift-Package-Manager.zip", checksum: "a2117a9371eae8058cee212525e16c0613b553ab068e66e70642e3b0a3ef9628"),
        // 替 Mio 读写钥匙串的小程序。编好签好就不再动，见 Sources/MioKey/main.swift
        .executableTarget(name: "MioKey", swiftSettings: small, linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release))]),
        .testTarget(name: "MioCoreTests", dependencies: ["MioCore", "MioMail", "MioAsk"], exclude: ["Bills"], swiftSettings: testing),
    ]
)
