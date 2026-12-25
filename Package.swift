// swift-tools-version: 6.2
import Foundation
import PackageDescription

let small: [SwiftSetting] = [.unsafeFlags(["-Osize"], .when(configuration: .release))]

// 只装了命令行工具、没装 Xcode 时，测试用的宏插件要自己指路
let plugins = "/Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing"
let testing: [SwiftSetting] = FileManager.default.fileExists(atPath: plugins) ? [.unsafeFlags(["-plugin-path", plugins])] : []

let package = Package(
    name: "Mio",
    platforms: [.macOS(.v26)],
    targets: [
        // 只有规则，没有界面：日期、周期、提醒、金额、邮件协议。全部有自动测试。
        .target(name: "MioCore", swiftSettings: small),
        .executableTarget(
            name: "Mio",
            dependencies: ["MioCore"],
            swiftSettings: small + [.defaultIsolation(MainActor.self)],
            linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release))]
        ),
        // 认账单截图的小进程，用的时候才打开，认完就退出
        .executableTarget(name: "MioRead", dependencies: ["MioCore"], swiftSettings: small + [.defaultIsolation(MainActor.self)], linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release))]),
        // 替 Mio 读写钥匙串的小程序。编好签好就不再动，见 Sources/MioKey/main.swift
        .executableTarget(name: "MioKey", swiftSettings: small, linkerSettings: [.unsafeFlags(["-Xlinker", "-dead_strip"], .when(configuration: .release))]),
        .testTarget(name: "MioCoreTests", dependencies: ["MioCore"], exclude: ["Bills"], swiftSettings: testing),
    ]
)
