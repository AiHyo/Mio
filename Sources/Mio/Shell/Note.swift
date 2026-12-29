import AppKit
import MioCore
import MioMail

/// 一条要送出去的通知。猫咪卡片和系统通知用同样的内容。
struct Note: Identifiable {
    enum Kind { case charges([Reminder]), letters([Letter]) }
    let id = UUID()
    let kind: Kind
    let title: String
    let lines: [String]
    /// 扣款提醒弹出的那一天，“明天扣款”从它算起
    var day: Day?
    /// 只有一项时，卡片上带它的图标
    var brand: Brand?
    var name: String?
    /// “来一条试试”：只看样子，按钮不碰真的数据
    var demo = false

    /// sample 是存着的订阅里没有时，拿来演示的那个
    init(charges list: [Reminder], model: Model, on day: Day, sample: Subscription? = nil) {
        let items = list.compactMap { r in (model.sub(r.subscription) ?? sample).map { (r, $0) } }
        func what(_ c: Charge) -> String { Say.inline(c.trialEnd ? T("%@试用到期", Say.relative(c.day - day)) : T("%@扣款", Say.relative(c.day - day))) }
        kind = .charges(list); self.day = day
        if items.count == 1, let (r, s) = items.first {
            title = "\(s.name) \(what(r.charge))"
            lines = [[Money.text(s.amount, s.currency), model.card(s.card).map(Say.card)].compactMap(\.self).joined(separator: T("，"))]
            brand = model.brand(s); name = s.name
        } else {
            title = T("%d 个订阅快扣款了", items.count)
            lines = items.prefix(3).map { "\($1.name) \(what($0.charge))" + T("，") + Money.text($1.amount, $1.currency) } + (items.count > 3 ? [T("还有 %d 个", items.count - 3)] : [])
        }
    }

    init(letters list: [Letter], details: Bool) {
        kind = .letters(list)
        if list.count == 1, let m = list.first {
            title = details ? m.from : T("来了一封新邮件")
            lines = details ? [m.subject.isEmpty ? T("（没有标题）") : m.subject, m.snippet].filter { !$0.isEmpty } : [T("点开看看")]
        } else {
            title = T("来了 %d 封新邮件", list.count)
            var names: [String] = []
            for m in list where !names.contains(m.from) { names.append(m.from) }
            lines = details ? [names.prefix(3).joined(separator: T("、")) + (names.count > 3 ? T(" 等") : "")] : [T("点开看看")]
        }
    }

    var charges: [Reminder] { if case .charges(let l) = kind { l } else { [] } }
    var letters: [Letter] { if case .letters(let l) = kind { l } else { [] } }
    /// 只说了一封信的，点了直接看那封
    var letter: Letter? { letters.count == 1 && !demo ? letters[0] : nil }
    var isMail: Bool { if case .letters = kind { true } else { false } }
}

/// 人在不在电脑前。都是现问系统，不用一直盯着。
enum Presence {
    static var locked: Bool { Shelf.locked ?? ((CGSessionCopyCurrentDictionary() as? [String: Any])?["CGSSessionScreenIsLocked"] as? Bool) ?? false }
    /// 多久没碰键盘鼠标
    static var idle: TimeInterval { CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!) }
}
