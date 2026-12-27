import Foundation
import Sparkle

/// 检查和安装新版，做完就退出。一行行说给 Mio 听：
///   check    found 版本号 | none | fail 错误号
///   install  progress 0～1 | installing | fail 错误号
/// 不碰 NSApplication：一碰，系统就会把它当成又开了一个 Mio。
final class Desk: NSObject, SPUUpdaterDelegate, SPUUserDriver {
    var size = 0.0, got = 0.0, last = -1

    func say(_ line: String) { try? FileHandle.standardOutput.write(contentsOf: Data((line + "\n").utf8)) }
    func leave(_ line: String) -> Never { say(line); exit(0) }
    func fail(_ e: Error) -> Never {
        let e = e as NSError
        leave(e.domain == SUSparkleErrorDomain && e.code == Int(SUError.noUpdateError.rawValue) ? "none" : "fail \(e.code)")
    }
    /// 下载算前九成，解开算最后一成。变了 1% 才说一次
    func step(_ part: Double) { let n = Int(min(max(part, 0), 1) * 100); if n > last { last = n; say("progress \(Double(n) / 100)") } }

    #if DEBUG || REHEARSAL
    func feedURLString(for updater: SPUUpdater) -> String? { ProcessInfo.processInfo.environment["MIO_FEED"] }
    #endif
    func updater(_ updater: SPUUpdater, didFindValidUpdate item: SUAppcastItem) { if !installing { leave("found \(item.displayVersionString)") } }
    func updaterDidNotFindUpdate(_ updater: SPUUpdater, error: any Error) { fail(error) }
    func updater(_ updater: SPUUpdater, didAbortWithError error: any Error) { fail(error) }
    func updater(_ updater: SPUUpdater, shouldDownloadReleaseNotesForUpdate item: SUAppcastItem) -> Bool { false }

    // 用户在 Mio 里已经点过“更新”，这里一路答应
    func show(_ request: SPUUpdatePermissionRequest, reply: @escaping (SUUpdatePermissionResponse) -> Void) { reply(.init(automaticUpdateChecks: false, sendSystemProfile: false)) }
    func showUserInitiatedUpdateCheck(cancellation: @escaping () -> Void) {}
    func showUpdateFound(with item: SUAppcastItem, state: SPUUserUpdateState, reply: @escaping (SPUUserUpdateChoice) -> Void) { reply(.install) }
    func showUpdateReleaseNotes(with data: SPUDownloadData) {}
    func showUpdateReleaseNotesFailedToDownloadWithError(_ error: any Error) {}
    func showUpdateNotFoundWithError(_ error: any Error, acknowledgement: @escaping () -> Void) { fail(error) }
    func showUpdaterError(_ error: any Error, acknowledgement: @escaping () -> Void) { fail(error) }
    func showDownloadInitiated(cancellation: @escaping () -> Void) { step(0) }
    func showDownloadDidReceiveExpectedContentLength(_ length: UInt64) { size = Double(length) }
    func showDownloadDidReceiveData(ofLength length: UInt64) { got += Double(length); if size > 0 { step(got / size * 0.9) } }
    func showDownloadDidStartExtractingUpdate() { step(0.9) }
    func showExtractionReceivedProgress(_ progress: Double) { step(0.9 + progress * 0.1) }
    func showReady(toInstallAndRelaunch reply: @escaping (SPUUserUpdateChoice) -> Void) { say("installing"); reply(.install) }
    func showInstallingUpdate(withApplicationTerminated terminated: Bool, retryTerminatingApplication retry: @escaping () -> Void) {}
    func showUpdateInstalledAndRelaunched(_ relaunched: Bool, acknowledgement: @escaping () -> Void) { acknowledgement(); exit(0) }
    func dismissUpdateInstallation() {}
    func showUpdateInFocus() {}
}

let installing = CommandLine.arguments.dropFirst().first == "install"
// Mio 先走了，往断掉的管道里写也不能死：还要等新版装完
signal(SIGPIPE, SIG_IGN)
let desk = Desk(), updater = SPUUpdater(hostBundle: .main, applicationBundle: .main, userDriver: desk, delegate: desk)
do { try updater.start() } catch { desk.fail(error) }
if installing { updater.checkForUpdates() } else { updater.checkForUpdateInformation() }
RunLoop.main.run()
