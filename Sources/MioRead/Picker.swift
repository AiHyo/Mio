import AppKit
@preconcurrency import ScreenCaptureKit
import UniformTypeIdentifiers

/// 系统自带的“选窗口”界面。用户亲手选了，macOS 才把那个窗口的画面交过来，不需要“屏幕录制”权限
final class Picker: NSObject {
    static let shared = Picker()
    private var stream: SCStream?, done = false, scale = 1.0, mio: DispatchSourceProcess?

    func open() {
        // 叫它来的 Mio 没了，就没人要这张图了。登记之前就没了的，等不到通知，所以登记完再核对一遍
        let boss = getppid()
        mio = DispatchSource.makeProcessSource(identifier: boss, eventMask: .exit, queue: .main); mio?.setEventHandler { exit(5) }; mio?.resume()
        guard boss > 1, getppid() == boss else { exit(5) }
        let picker = SCContentSharingPicker.shared; picker.add(self)
        var c = SCContentSharingPickerConfiguration(); c.allowedPickerModes = [.singleWindow]; c.allowsChangingSelectedContent = false
        picker.defaultConfiguration = c; picker.isActive = true; picker.present(using: .window)
        // 界面开了以后，只有用户选了或者取消才会关，这边收不回来。所以要一直等，不能界面还在，选了却没人接。
        // 半小时没动静，是人走开了
        DispatchQueue.main.asyncAfter(deadline: .now() + 1800) { [self] in if !done { exit(5) } }
    }

    private func take(_ filter: SCContentFilter) {
        guard !done else { return }
        done = true
        let c = SCStreamConfiguration(), k = Double(filter.pointPixelScale); scale = k
        c.width = Int(filter.contentRect.width * k); c.height = Int(filter.contentRect.height * k); c.showsCursor = false; c.pixelFormat = kCVPixelFormatType_32BGRA
        // 开一路画面，取到第一帧就关。不能用现成的“拍一张”（SCScreenshotManager）：窗口是用户亲手选的，它也照样要“屏幕录制”权限，还会弹窗
        let s = SCStream(filter: filter, configuration: c, delegate: nil); stream = s
        do { try s.addStreamOutput(self, type: .screen, sampleHandlerQueue: .main) } catch { exit(6) }
        s.startCapture { if $0 != nil { exit(6) } }
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [self] in if stream != nil { exit(6) } }
    }

    private func got(_ image: CGImage) {
        stream = nil; SCContentSharingPicker.shared.isActive = false
        let data = NSMutableData()
        guard let to = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil) else { exit(6) }
        CGImageDestinationAddImage(to, image, [kCGImagePropertyDPIWidth: 72 * scale, kCGImagePropertyDPIHeight: 72 * scale] as CFDictionary)
        guard CGImageDestinationFinalize(to) else { exit(6) }
        FileHandle.standardOutput.write(data as Data); exit(0)
    }
}

extension Picker: SCContentSharingPickerObserver {
    nonisolated func contentSharingPicker(_ picker: SCContentSharingPicker, didUpdateWith filter: SCContentFilter, for stream: SCStream?) { DispatchQueue.main.async { self.take(filter) } }
    nonisolated func contentSharingPicker(_ picker: SCContentSharingPicker, didCancelFor stream: SCStream?) { exit(5) }
    nonisolated func contentSharingPickerStartDidFailWithError(_ error: any Error) { exit(6) }
}

extension Picker: SCStreamOutput {
    nonisolated func stream(_ s: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
        // 刚开始的几帧可能是空的，或者只画了一半，等到画完整的那一帧
        let info = (CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]])?.first
        guard info?[.status] as? Int == SCFrameStatus.complete.rawValue, let pixels = buffer.imageBuffer else { return }
        let ci = CIImage(cvImageBuffer: pixels)
        guard let image = CIContext().createCGImage(ci, from: ci.extent) else { return }
        s.stopCapture { _ in }
        DispatchQueue.main.async { if self.stream != nil { self.got(image) } }
    }
}
