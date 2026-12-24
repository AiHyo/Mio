import Foundation
import MioCore
import Observation

/// 邮箱。收信部分在接入 Gmail 时补上，这里先放界面要用的状态。
@Observable final class MailBox {
    enum State: Equatable { case off, connecting, live, offline, broken }
    private(set) var state = State.off
    private(set) var letters: [Letter] = []
    @ObservationIgnored private let folder: URL

    init(folder: URL) { self.folder = folder }

    func open(_ letter: Letter) {}
    func mark(_ ids: [UInt32], unread: Bool) { for i in letters.indices where ids.contains(letters[i].id) { letters[i].unread = unread } }
    /// 只给界面演示和测试用
    func preview(_ list: [Letter], state: State) { letters = list; self.state = state }

    var unread: [Letter] { state == .off ? [] : letters.filter(\.unread) }
}
