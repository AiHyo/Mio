import Foundation
import MioCore
import Network

/// 和 Gmail 保持一条连接，平时只是挂着等它通知（IMAP IDLE），不定时去问。
/// 断了自动重连，并补上中间到的邮件。所有事情排成一队，一件件做。
public actor Mailman {
    public struct Server: Sendable {
        public var host: String, port: UInt16, secure: Bool
        public init(host: String, port: UInt16, secure: Bool) { self.host = host; self.port = port; self.secure = secure }
        public static let gmail = Server(host: "imap.gmail.com", port: 993, secure: true)
    }

    public enum State: Equatable, Sendable { case connecting, live, offline, refused(Refusal) }

    /// 记在本机的进度和摘要
    public struct Shelf: Codable, Equatable, Sendable {
        public var account = "", validity: UInt32 = 0, next: UInt32 = 0, letters: [Letter] = []
        public init(account: String = "") { self.account = account }
    }

    private enum Signal: Sendable { case opened(Int), blocked(Int), closed(Int), reply(Reply), broken, timeout(Int), nudge, work }
    private enum Job: Sendable { case mark([UInt32], read: Bool), read(UInt32, Int) }
    private enum Catch: Sendable { case body(MailBody), picture([UInt8]) }

    /// 隔这么久续一次。协议要求不超过 29 分钟。
    private static let renew = Duration.seconds(24 * 60)
    /// 只留 30 天；第一次最多列 200 封未读，其中最新的 50 封带一行摘要
    private static let keepDays = 30, most = 300, firstMost = 200, snippets = 50
    /// 一条命令最多收这么多字节，超过说明不对劲
    private static let flood = 24_000_000
    /// Gmail 说来了新邮件，搜索有时要过几秒才搜得到，所以隔一会儿再找两次
    private static let again = [Duration.seconds(5), .seconds(25)]
    /// 一分钟最多核对这么多次，再多就歇一分钟，免得服务器一直说有变化、我们一直问
    private static let mostRounds = 20
    /// 面板里不用滚动就能看到的这几封，正文提前取好，点开不用等。连同刚看过的，最多留这么多封
    private static let front = 10, mostBodies = 14
    /// 信里带的图一口一口取，中间让得开新邮件和刚点开的信。一口多少字节，看上一口取得快不快
    private var bite = 200_000

    private let server: Server, account: String, password: String
    private let onState: @Sendable (State) -> Void
    private let onUpdate: @Sendable (Shelf, _ fresh: [Letter]) -> Void
    private let onBodies: @Sendable ([UInt32: MailBody]) -> Void
    private var shelf: Shelf
    private var primaryOnly: Bool

    private var queue: [Signal] = []
    private var waiter: CheckedContinuation<Signal, Never>?
    private var jobs: [Job] = []
    /// 等着看正文的；已经知道由哪几块组成的邮件，再取正文就少问一次
    private var readers: [Int: CheckedContinuation<Catch?, Never>] = [:], lastReader = 0, shapes: [UInt32: Shape] = [:]
    /// 等着看的图，和取到一半的
    private var photos: [(id: UInt32, part: PicturePart, reader: Int)] = [], halves: [Int: [UInt8]] = [:]
    /// 取好的正文，只在内存里；最近取的排在后面
    private var bodies: [UInt32: MailBody] = [:], order: [UInt32] = []
    /// 鼠标停着的那封，多半马上要点。提前取不到的不反复取
    private var eyed: UInt32?, missing: Set<UInt32> = []
    /// 提前取的时候断了几次，中间一封都没取到。网太慢就不提前取了，免得一直断线、收不到新邮件
    private var slips = 0
    /// 收件箱打开了，可以取信；正在给点开的人取
    private var inside = false, serving = false
    private var link: NWConnection?
    private var reader = ReplyReader()
    private var epoch = 0, tag = 0, timer = 0, intake = 0
    private var arrived = false, changed = false, stale = true
    /// 收件箱里有几封
    private var count: UInt32 = 0
    /// 还要再找几次新邮件，各隔多久。从 waited 数起，中途去忙别的也不从头数
    private var looks: [Duration] = [] { didSet { waited = nil } }
    private var waited: ContinuousClock.Instant?
    /// 换过几次筛选条件；换之前问到的结果不要
    private var era = 0
    /// 核对期间，服务器又单独说过哪封没读、哪封读了，以后说的为准
    private var noted: [UInt32: Bool] = [:]
    /// 列表变了，还没告诉界面。攒到手头的消息都看完再说，一次标很多封也只更新一次
    private var dirty = false
    private var state: State?
    private var task: Task<Void, Never>?
    private var online = true, way = ""
    /// 网络断了，正在等它恢复；太久没恢复就重新连
    private var shaky: Task<Void, Never>?
    /// 密码不对或者被换掉了，不再干活
    private var over = false
    /// 最近一分钟里核对的时刻
    private var rounds: [ContinuousClock.Instant] = []
    /// 这个密码以前登录成功过
    private var trusted: Bool
    private let line = DispatchQueue(label: "mio.mail", qos: .utility)

    public init(server: Server = .gmail, account: String, password: String, trusted: Bool, shelf: Shelf, primaryOnly: Bool, onState: @escaping @Sendable (State) -> Void, onUpdate: @escaping @Sendable (Shelf, [Letter]) -> Void, onBodies: @escaping @Sendable ([UInt32: MailBody]) -> Void) {
        self.server = server; self.account = account; self.password = password; self.trusted = trusted; self.primaryOnly = primaryOnly; self.onState = onState; self.onUpdate = onUpdate; self.onBodies = onBodies
        self.shelf = shelf.account == account ? shelf : Shelf(account: account)
    }

    // MARK: 外面能做的

    public func start() {
        guard task == nil, !over else { return }
        task = Task { await run() }
    }

    public typealias Mark = (ids: [UInt32], read: Bool, validity: UInt32)

    /// 停下来就不能再开始。返回时连接已经挂断，交出还没告诉服务器的标记，给下一任接着办
    public func stop() -> [Mark] {
        task?.cancel(); task = nil; hangUp(); post(.broken); over = true; dismissReaders()
        return jobs.compactMap { if case .mark(let ids, let read) = $0 { (ids, read, shelf.validity) } else { nil } }
    }

    /// 刚唤醒、打开了面板：看看连接还通不通，顺便核对一遍。人要看，就算正歇着也马上去
    public func check() { stale = true; rounds = []; post(.nudge) }

    /// validity 是外面看到的编号是哪一套的。邮件重新编过号，同一个编号就是别的信了
    public func mark(_ ids: [UInt32], read: Bool, in validity: UInt32) {
        guard validity == shelf.validity else { return }
        for i in shelf.letters.indices where ids.contains(shelf.letters[i].id) { shelf.letters[i].unread = !read }
        jobs.append(.mark(ids, read: read)); onUpdate(shelf, []); post(.work)
    }

    /// 取一封信的正文。不改变已读状态，也不存下来。没取到就是空；不想等了就取消
    public func read(_ id: UInt32, in validity: UInt32) async -> MailBody? {
        guard validity == shelf.validity else { return nil }
        if let b = bodies[id] { return b }
        return if case .body(let b) = await wait(id, nil) { b } else { nil }
    }

    /// 取信里带着的一张图，交出来的是 base64
    public func read(_ p: PicturePart, of id: UInt32, in validity: UInt32) async -> [UInt8]? {
        guard validity == shelf.validity else { return nil }
        return if case .picture(let b) = await wait(id, p) { b } else { nil }
    }

    private func wait(_ id: UInt32, _ part: PicturePart?) async -> Catch? {
        lastReader += 1
        let me = lastReader
        return await withTaskCancellationHandler {
            await withCheckedContinuation { c in
                if over || Task.isCancelled { c.resume(returning: nil); return }
                readers[me] = c; if let part { photos.append((id, part, me)) } else { jobs.append(.read(id, me)) }
                post(.work)
            }
        } onCancel: { Task { await self.hand(nil, to: me) } }
    }

    /// 鼠标停在这封上，先取起来
    public func eye(_ id: UInt32) { if bodies[id] == nil, !missing.contains(id), slips < 3 { eyed = id; post(.work) } }

    private func hand(_ r: Catch?, to reader: Int) {
        jobs.removeAll { if case .read(_, reader) = $0 { true } else { false } }
        photos.removeAll { $0.reader == reader }; halves[reader] = nil; readers.removeValue(forKey: reader)?.resume(returning: r)
    }
    private func dismissReaders() { for r in Array(readers.keys) { hand(nil, to: r) } }

    public func show(primaryOnly on: Bool) { guard on != primaryOnly else { return }; primaryOnly = on; era += 1; shelf.letters = []; shelf.next = 0; looks = []; check() }

    /// 连接说网络断了或者恢复了。断了十秒就当断线，重新连；很快恢复的，看看它还通不通
    private func viable(_ ok: Bool, _ e: Int) {
        guard e == epoch else { return }
        if !ok { if shaky == nil { shaky = Task { if (try? await Task.sleep(for: .seconds(10))) != nil { post(.closed(e)) } } } } else if let s = shaky { s.cancel(); shaky = nil; post(.nudge) }
    }

    /// 断网恢复、换了网卡或网关才需要动，信号强弱变了不用管
    private func network(_ ok: Bool, _ now: String) {
        let moved = ok && (!online || (!way.isEmpty && now != way))
        online = ok; way = now
        if moved { post(.nudge) }
    }

    // MARK: 排队

    private func post(_ s: Signal) { if over { return }; if let w = waiter { waiter = nil; w.resume(returning: s) } else { queue.append(s) } }
    private func take() async -> Signal { if !queue.isEmpty { return queue.removeFirst() }; if dirty { dirty = false; onUpdate(shelf, []) }; return await withCheckedContinuation { waiter = $0 } }

    /// 到时间后往队里放一个 timeout。返回编号，只认自己那一个。
    /// 用系统的定时器：取消了就真的没了；Task.sleep 取消之后，到点还会白醒一次。
    /// 数的是电脑醒着的时间，拨钟不影响；睡醒时反正会来核对一遍
    private func alarm(_ after: Duration) -> (id: Int, timer: any DispatchSourceTimer) {
        timer += 1
        let id = timer, seconds = after / .seconds(1), t = DispatchSource.makeTimerSource(queue: line)
        t.schedule(deadline: .now() + seconds, leeway: .milliseconds(Int(seconds * 50)))
        t.setEventHandler { [weak self] in Task { await self?.post(.timeout(id)) } }
        t.resume()
        return (id, t)
    }

    // MARK: 主循环

    private func run() async {
        var tries = 0, refusals = 0
        while !Task.isCancelled {
            if tries == 0 { report(.connecting) }
            var since: ContinuousClock.Instant?
            do {
                try await open(); try await login(); refusals = 0; trusted = true; try await select()
                while !Task.isCancelled {
                    try await work()
                    if arrived || stale || changed { rounds.append(.now) }
                    if arrived, shelf.next > 0 { try await look(); try await work() }
                    if stale || changed { try await sync() }
                    report(.live); if since == nil { since = .now }
                    try await photograph()
                    try await prepare()
                    try await idle()
                }
            } catch MailError.refused(let why) {
                hangUp(); refusals += 1
                // 以前登录成功过的，Google 偶尔也会误说密码不对，隔几秒再试一次才算数
                if refusals > 1 || !trusted { over = true; queue = []; dismissReaders(); report(.refused(why)); return }
            } catch { hangUp() }
            guard !Task.isCancelled else { return }
            // 连上没多久就断的，越等越久，免得反复登录惹恼 Google
            if let since, .now - since > .seconds(60) { tries = 0 }
            report(.offline); dismissReaders(); stale = true; tries += 1
            await pause(.seconds(min(300, 1 << min(tries, 9))))
        }
    }

    private func report(_ s: State) { if s != state { state = s; onState(s) } }

    /// 没网时一直等到有网；有网时等一会儿再试。只有这时才盯着网络：平时也盯的话，Wi-Fi 信号一变就要醒一次
    private func pause(_ time: Duration) async {
        let monitor = NWPathMonitor(), a = alarm(time); defer { monitor.cancel(); a.timer.cancel() }
        way = ""
        monitor.pathUpdateHandler = { [weak self] p in let ok = p.status == .satisfied, way = "\(p.availableInterfaces.map(\.name)) \(p.gateways)"; Task { await self?.network(ok, way) } }
        monitor.start(queue: line)
        while !Task.isCancelled { switch await take() { case .timeout(a.id) where online: return; case .nudge where online: return; case .broken: return; default: continue } }
    }

    // MARK: 连接

    private func open() async throws {
        hangUp(); epoch += 1; reader = ReplyReader(); intake = 0; queue.removeAll { if case .reply = $0 { true } else { false } }
        let e = epoch, tcp = NWProtocolTCP.Options()
        // 由系统内核来探测断线，应用不用醒
        tcp.enableKeepalive = true; tcp.keepaliveIdle = 240; tcp.keepaliveInterval = 30; tcp.keepaliveCount = 4; tcp.connectionTimeout = 20
        let c = NWConnection(host: .init(server.host), port: .init(rawValue: server.port)!, using: NWParameters(tls: server.secure ? .init() : nil, tcp: tcp))
        c.stateUpdateHandler = { [weak self] s in
            switch s { case .ready: Task { await self?.post(.opened(e)) }; case .waiting: Task { await self?.post(.blocked(e)) }; case .failed, .cancelled: Task { await self?.post(.closed(e)) }; default: break }
        }
        c.viabilityUpdateHandler = { [weak self] ok in Task { await self?.viable(ok, e) } }
        link = c; c.start(queue: line)
        let a = alarm(.seconds(25)); defer { a.timer.cancel() }
        wait: while true {
            switch await take() {
            case .opened(e): break wait
            case .blocked(e), .closed(e), .broken: throw MailError.closed
            case .timeout(a.id): throw MailError.timeout
            default: continue
            }
        }
        receive(e)
        // 服务器先打招呼
        while true { switch await take() { case .reply(.note(let t)): if t.first?.string == "OK" || t.first?.string == "PREAUTH" { return }; throw MailError.closed; case .closed(e), .broken: throw MailError.closed; case .timeout(a.id): throw MailError.timeout; default: continue } }
    }

    private func receive(_ e: Int) {
        guard e == epoch, let link else { return }
        link.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { [weak self] data, _, end, error in Task { await self?.got(data, end || error != nil, e) } }
    }

    /// 处理完这一段才去收下一段，顺序不会乱
    private func got(_ data: Data?, _ end: Bool, _ e: Int) {
        guard e == epoch else { return }
        if let data { reader.feed(data); intake += data.count }
        guard intake < Self.flood else { post(.closed(e)); return }
        do { while let r = try reader.next() { post(.reply(r)) } } catch { post(.closed(e)); return }
        if end { post(.closed(e)) } else { receive(e) }
    }

    private func hangUp() { inside = false; shaky?.cancel(); shaky = nil; link?.stateUpdateHandler = nil; link?.viabilityUpdateHandler = nil; link?.cancel(); link = nil; epoch += 1 }

    private func write(_ s: String) throws {
        guard let link else { throw MailError.closed }
        let e = epoch
        link.send(content: Data(s.utf8), completion: .contentProcessed { [weak self] error in if error != nil { Task { await self?.post(.closed(e)) } } })
    }

    // MARK: 命令

    /// 发一条命令，等到它的答复。途中服务器说的别的话一并返回。
    @discardableResult private func command(_ text: String, limit: Duration = .seconds(40)) async throws -> [Reply] {
        try await serve()
        tag += 1; intake = 0
        let mine = "M\(tag)"
        try write("\(mine) \(text)\r\n")
        return try await answer(mine, limit)
    }

    private func answer(_ mine: String, _ limit: Duration) async throws -> [Reply] {
        let a = alarm(limit), e = epoch; defer { a.timer.cancel() }
        var notes: [Reply] = []
        while true {
            switch await take() {
            case .reply(.done(tag: mine, status: "OK", _, _)): return notes
            case .reply(.done(tag: mine, _, let code, let text)): throw MailError.failed(code: code, text: text)
            case .reply(let r): notes.append(r); notice(r)
            case .closed(e), .broken: throw MailError.closed
            case .timeout(a.id): throw MailError.timeout
            default: continue
            }
        }
    }

    /// 服务器随口告诉我们的变化
    private func notice(_ r: Reply) {
        switch r.event {
        case "EXISTS":
            // 同一个数会反复说，变多了才是来了新的
            guard case .note(let t) = r, let n = t[0].string.flatMap(UInt32.init) else { return }
            if n > count { arrived = true; looks = Self.again }
            count = n
        case "EXPUNGE": changed = true; count -= min(count, 1)
        case "VANISHED": changed = true; count = 0
        case "FETCH":
            // 别处读过或标回未读
            guard let f = r.fetched, let flags = f["FLAGS"]?.items else { return }
            // 连标题一起来的是最新的样子，之前单独说过的不算了
            if f["INTERNALDATE"] != nil { if let uid = Self.uid(f) { noted[uid] = nil }; return }
            guard let uid = Self.uid(f) else { changed = true; return }
            let unread = !Self.seen(flags)
            noted[uid] = unread
            if let i = shelf.letters.firstIndex(where: { $0.id == uid }), shelf.letters[i].unread != unread, !pending.contains(uid) { shelf.letters[i].unread = unread; dirty = true }
        default: break
        }
    }

    private static func uid(_ f: [String: Token]) -> UInt32? { f["UID"]?.string.flatMap(UInt32.init) }
    private static func seen(_ flags: [Token]) -> Bool { flags.contains { $0.string?.lowercased() == "\\seen" } }

    private func login() async throws {
        let secret = Data("\0\(account)\0\(password)".utf8).base64EncodedString()
        do { try await command("AUTHENTICATE PLAIN " + secret) } catch MailError.failed(let code, let text) {
            // 原话万一带着密码，就不往外传
            let safe = text.contains(secret) || text.contains(password) ? "" : text
            if let why = Refusal.judge(code: code, text: safe) { throw MailError.refused(why) }
            throw MailError.closed
        }
    }

    private func select() async throws {
        let r = try await command("SELECT INBOX")
        let validity = r.lazy.compactMap { $0.code("UIDVALIDITY") }.first ?? 0
        // 邮件编号全部作废了，排着队的标记也不能再用，否则会标到别的邮件上
        if shelf.validity != validity { shelf.validity = validity; shelf.next = 0; shelf.letters = []; jobs = []; shapes = [:]; bodies = [:]; order = []; missing = []; eyed = nil; onBodies([:]); dismissReaders() }
        upcoming = r.lazy.compactMap { $0.code("UIDNEXT") }.first ?? 0
        // 断开期间可能来过新邮件，先找一遍
        changed = false; stale = true; arrived = shelf.next > 0; looks = Self.again; inside = true
        // 重新连上，取不到的再试一次。连着两次一取就断的，可能就是那封弄的，跳过它
        if slips < 2 { missing = [] }
    }
    private var upcoming: UInt32 = 0

    private var filter: String { primaryOnly ? " X-GM-RAW \"category:primary\"" : "" }

    private func work() async throws {
        while let j = jobs.first {
            switch j {
            case .mark(let ids, let read):
                // 服务器不答应就算了，重新核对一遍；不能卡在这一条上，后面的邮件都收不到
                if !ids.isEmpty { do { try await command("UID STORE \(list(ids)) \(read ? "+" : "-")FLAGS.SILENT (\\Seen)") } catch MailError.failed { stale = true } }
                jobs.removeFirst()
            case .read:
                // 取正文的时候收不到新邮件，所以取完一封，有新来的就先去看它
                try await serve(); if arrived { return }
            }
        }
    }

    /// 有人点开了信正等着看：不管手上在忙什么，下一条命令之前先给他取。一次取一封
    private func serve() async throws {
        guard inside, !serving, let i = jobs.firstIndex(where: { if case .read = $0 { true } else { false } }), case .read(let id, let reader) = jobs.remove(at: i) else { return }
        serving = true; defer { serving = false }
        if let b = bodies[id] { hand(.body(b), to: reader); return }
        do { let b = try await body(id); if let b { store(b, id) }; hand(b.map(Catch.body), to: reader) } catch MailError.failed { hand(nil, to: reader) }
    }

    /// 信里带着的图不急，别的事都做完了才取。取完一口，有新的事就先去做，回头接着取
    private func photograph() async throws {
        while !photos.isEmpty, !due {
            let p = photos.removeFirst(), section = "BODY[\(p.part.number)]", asked = bite, start = ContinuousClock.now
            do {
                let answer = try await command("UID FETCH \(p.id) (UID BODY.PEEK[\(p.part.number)]<\(halves[p.reader]?.count ?? 0).\(asked)>)", limit: .seconds(25)), took = ContinuousClock.now - start
                bite = took < .seconds(1) ? min(asked * 2, 1_600_000) : took > .seconds(3) ? max(asked / 2, 100_000) : asked
                // 服务器会顺口说这封刚被读过，那句里没有图。等的工夫人走了，就不接着取
                if let more = answer.lazy.compactMap(\.fetched).filter({ Self.uid($0) == p.id }).compactMap({ $0.first { $0.key.hasPrefix(section) }?.value.data }).first, readers[p.reader] != nil {
                    halves[p.reader, default: []] += more
                    let all = halves[p.reader]!
                    if all.count >= Self.flood { hand(nil, to: p.reader) } else if more.count < asked { hand(.picture(p.part.encoding.lowercased() == "base64" ? all : Array(Data(MIME.decode(all, p.part.encoding)).base64EncodedString().utf8)), to: p.reader) } else { photos.insert(p, at: 0) }
                } else { hand(nil, to: p.reader) }
            } catch MailError.failed { hand(nil, to: p.reader) } catch { bite = 100_000; throw error }
            if arrived || stale || changed || !jobs.isEmpty { return }
        }
    }

    /// 到了该再找一次新邮件的时候。平时由 idle 定着闹钟，取图的时候自己看表
    private var due: Bool {
        guard let next = looks.first else { return false }
        let from = waited ?? .now; waited = from
        guard .now - from >= next else { return false }
        looks.removeFirst(); arrived = true; return true
    }

    /// 没别的事了，把前面几封的正文先取好。一封一封来，有要紧的事马上让开；网慢时一回最多取十秒，剩下的等下次核对完再接着
    private func prepare() async throws {
        let start = ContinuousClock.now
        while jobs.isEmpty, photos.isEmpty, !arrived, !stale, !changed, slips < 3, .now - start < .seconds(10) {
            guard let id = ([eyed].compactMap(\.self) + front).first(where: { bodies[$0] == nil && !missing.contains($0) }) else { eyed = nil; return }
            let before = slips; slips += 1; missing.insert(id)
            do { if let b = try await body(id, within: .seconds(10)) { store(b, id) } } catch MailError.failed {}
            if bodies[id] == nil { slips = before } else { missing.remove(id) }
        }
    }

    /// 列表里排在最前面的：没读的在前，和面板里一样
    private var front: [UInt32] {
        let new = shelf.letters.filter(\.unread).prefix(Self.front), old = shelf.letters.filter { !$0.unread }.prefix(Self.front - new.count)
        return (new + old).map(\.id)
    }

    /// 留在内存里。多了就扔掉最早取的，排在前面的不扔
    private func store(_ b: MailBody, _ id: UInt32) {
        guard shelf.letters.contains(where: { $0.id == id }) else { return }
        slips = 0; bodies[id] = b; order.removeAll { $0 == id }; order.append(id)
        let front = front; while bodies.count > Self.mostBodies, let i = order.firstIndex(where: { !front.contains($0) }) { bodies[order.remove(at: i)] = nil }
        onBodies(bodies)
    }

    /// 已经归档或删掉的，取回来是空的
    private func body(_ id: UInt32, within limit: Duration = .seconds(25)) async throws -> MailBody? {
        // 先问组成、再取正文，两趟加起来等这么久。超时就得断线，所以每趟至少给五秒：中间可能插队取了一封慢的
        let until = ContinuousClock.now + limit
        func ask(_ what: String, _ key: String) async throws -> [String: Token]? { try await command("UID FETCH \(id) (UID \(what))", limit: max(.seconds(5), until - .now)).lazy.compactMap(\.fetched).first { f in Self.uid(f) == id && f.keys.contains { $0.hasPrefix(key) } } }
        if shapes[id] == nil { shapes[id] = try await ask("BODYSTRUCTURE", "BODYSTRUCTURE")?["BODYSTRUCTURE"].map(Shape.init) }
        guard let shape = shapes[id] else { return nil }
        // 提前取的时候，人正好点开了这封，那边已经取来了
        try await serve(); if let b = bodies[id] { return b }
        // 最多取六段
        var parts: [TextPart] = [], more = false
        for p in shape.pieces.lazy.flatMap({ $0.html + $0.plain }) where !parts.contains(p) { if parts.count == 6 { more = true; break }; parts.append(p) }
        guard !parts.isEmpty else { return MailBody(shape) { _ in nil } }
        guard let f = try await ask(parts.map { "BODY.PEEK[\($0.number)]<0.\(MailBody.room($0))>" }.joined(separator: " "), "BODY[") else { return nil }
        var got = MailBody(shape) { p in f.first { $0.key.hasPrefix("BODY[\(p.number)]") }?.value.data }
        if more { got.cut = true }
        return got
    }

    /// 刚在 Mio 里标过、还没告诉服务器的，以 Mio 为准
    private var pending: Set<UInt32> { Set(jobs.flatMap { j -> [UInt32] in if case .mark(let ids, _) = j { ids } else { [] } }) }

    private func list(_ ids: [UInt32]) -> String { ids.map(String.init).joined(separator: ",") }

    /// 找新来的。最后一次找完，才把起点往后挪；在那之前靠列表里有没有来判断是不是新的
    private func look() async throws {
        // 让 Gmail 先刷新一下，不然搜到的可能还是旧结果。它顺口说的变化，接着一搜就都有了
        let mine = era
        try await command("NOOP"); arrived = false
        // 等的工夫换了筛选条件，列表要从头来，那是 sync 的事
        guard mine == era else { return }
        let from = shelf.next, last = looks.isEmpty
        let top = last ? try await search("UID \(from):*").filter { $0 >= from }.max() : nil
        let found = try await search("UID \(from):* UNSEEN\(filter)").filter { $0 >= from }.suffix(Self.most), known = Set(shelf.letters.map(\.id))
        let ids = found.filter { !known.contains($0) }, new = try await fetch(ids), got = Set(new.map(\.id))
        guard mine == era else { return }
        // 找的时候又来了新的，就还不能挪。有一时取不到的，停在它前面，下次核对时再取、再说
        if let top, looks.isEmpty { shelf.next = ids.first { !got.contains($0) } ?? min(top, .max - 1) + 1 }
        keep(new, fresh: new)
    }

    /// 核对一遍：哪些没读、哪些在别处读过或归档了。不管新来的，那是 look 的事
    private func sync() async throws {
        // 它顺口说的变化，接着一搜就都有了
        try await command("NOOP"); stale = false; changed = false; noted = [:]
        let mine = era, first = shelf.next == 0, p = (Day(Date(), in: .gmt) + -Self.keepDays).parts
        let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][p.month - 1]
        let unread = try await search("UNSEEN SINCE \(p.day)-\(month)-\(p.year)\(filter)"), known = Set(shelf.letters.map(\.id))
        let new = try await fetch(unread.suffix(first ? Self.firstMost : Self.most).filter { !known.contains($0) && (first || $0 < shelf.next) })
        // 以为没读、但服务器没列出来的，再单独问一次
        let listed = Set(unread), doubt = shelf.letters.filter { $0.unread && !listed.contains($0.id) }.map(\.id)
        var seen: Set<UInt32> = [], here: Set<UInt32> = []
        if !doubt.isEmpty {
            for f in try await command("UID FETCH \(list(doubt)) (UID FLAGS)").compactMap(\.fetched) {
                guard let id = Self.uid(f) else { continue }
                here.insert(id); if Self.seen(f["FLAGS"]?.items ?? []) { seen.insert(id) }
            }
        }
        guard mine == era else { return }
        shelf.letters.removeAll { doubt.contains($0.id) && !here.contains($0.id) }
        let mind = pending.union(noted.keys)
        for i in shelf.letters.indices where !mind.contains(shelf.letters[i].id) { let id = shelf.letters[i].id; if seen.contains(id) { shelf.letters[i].unread = false } else if listed.contains(id) { shelf.letters[i].unread = true } }
        if first { shelf.next = max(upcoming, min(unread.max() ?? 0, .max - 1) + 1) } else if unread.contains(where: { $0 >= shelf.next && !known.contains($0) }) { arrived = true; looks = Self.again }
        keep(new, fresh: [])
    }

    private func keep(_ new: [Letter], fresh: [Letter]) {
        let oldest = Date().addingTimeInterval(-Double(Self.keepDays) * 86_400)
        shelf.letters = Array((shelf.letters + new).filter { $0.date > oldest }.sorted { ($0.date, $0.id) > ($1.date, $1.id) }.prefix(Self.most))
        let kept = Set(shelf.letters.map(\.id)); dirty = false; shapes = shapes.filter { kept.contains($0.key) }
        if order.contains(where: { !kept.contains($0) }) { order.removeAll { !kept.contains($0) }; bodies = bodies.filter { kept.contains($0.key) }; onBodies(bodies) }
        onUpdate(shelf, fresh.filter { kept.contains($0.id) }.sorted { $0.id > $1.id })
    }

    private func search(_ what: String) async throws -> [UInt32] { try await command("UID SEARCH \(what)").compactMap(\.found).flatMap { $0 }.sorted() }

    private func headers(_ ids: [UInt32]) async throws -> [Reply] { try await command("UID FETCH \(list(ids)) (UID FLAGS INTERNALDATE X-GM-THRID BODYSTRUCTURE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT)])") }

    /// 只取发件人、标题和正文开头一小段。用 PEEK，不会变成已读。
    private func fetch(_ ids: [UInt32]) async throws -> [Letter] {
        var heads: [Reply] = [], letters: [UInt32: Letter] = [:], parts: [TextPart: [UInt32]] = [:]
        for start in stride(from: 0, to: ids.count, by: 100) {
            let some = Array(ids[start..<min(start + 100, ids.count)])
            // 有一封取不了，就改成一封封取，别让它拖累其他的
            do { heads += try await headers(some) } catch MailError.failed { for id in some where some.count > 1 { do { heads += try await headers([id]) } catch MailError.failed {} } }
        }
        let wanted = Set(ids), brief = Set(ids.suffix(Self.snippets))
        for f in heads.compactMap(\.fetched) {
            // 途中服务器单独说“这封读过了”，没有标题和日期，不能当成一封信
            guard let id = Self.uid(f), wanted.contains(id), f.keys.contains(where: { $0.hasPrefix("BODY[HEADER") }), let m = Letter(f, uid: id) else { continue }
            letters[id] = m
            guard let shape = f["BODYSTRUCTURE"].map(Shape.init) else { continue }
            shapes[id] = shape
            // 摘要用纯文本那份就够，小得多
            if brief.contains(id), let one = shape.pieces.first(where: { $0.picture == nil }), let p = one.plain.first ?? one.html.first { parts[p, default: []].append(id) }
        }
        // 正文位置和编码相同的一起取，少跑几趟。取不到就不显示摘要
        for (part, group) in parts {
            let replies: [Reply]
            do { replies = try await command("UID FETCH \(list(group)) (UID BODY.PEEK[\(part.number)]<0.\(part.html ? 12_000 : 2_000)>)") } catch MailError.failed { continue }
            for f in replies.compactMap(\.fetched) {
                guard let id = Self.uid(f), let body = f.first(where: { $0.key.hasPrefix("BODY[") })?.value.data else { continue }
                letters[id]?.snippet = MIME.snippet(body, encoding: part.encoding, charset: part.charset, html: part.html)
            }
        }
        // 就在这会儿，在手机上读了
        for (id, unread) in noted { letters[id]?.unread = unread }
        return ids.compactMap { letters[$0] }
    }

    // MARK: 等

    private func idle() async throws {
        // 歇着的时候，服务器再说有变化也先记着，本来要再找的也先不找
        let now = ContinuousClock.now; rounds.removeAll { now - $0 > .seconds(60) }
        var tired = rounds.count >= Self.mostRounds
        guard jobs.isEmpty, photos.isEmpty, !stale, tired || (!arrived && !changed) else { return }
        tag += 1; intake = 0
        let mine = "M\(tag)", e = epoch
        try write("\(mine) IDLE\r\n")
        let hello = alarm(.seconds(30)), long = alarm(Self.renew), next = tired ? alarm(.seconds(60)) : looks.first.map { let from = waited ?? .now; waited = from; return alarm(max(.zero, $0 - (.now - from))) }, nextID = next?.id ?? 0
        defer { hello.timer.cancel(); long.timer.cancel(); next?.timer.cancel() }
        // 要等服务器答应了，才能说“不等了”
        var ready = false, leave = false
        while !ready || !leave {
            switch await take() {
            case .reply(.ready): ready = true; hello.timer.cancel()
            // 没等我们说，它自己就不等了，或者根本不答应：当断线处理，隔一会儿再来
            case .reply(.done(tag: mine, _, _, _)): throw MailError.closed
            case .reply(let r): notice(r); if r.event == "BYE" { throw MailError.closed }; if !tired, arrived || changed { leave = true }
            case .closed(e), .broken: throw MailError.closed
            case .timeout(hello.id): throw MailError.timeout
            // 反正要续期，顺便核对一遍：Gmail 不一定会说哪些在手机上读过了
            case .timeout(long.id): stale = true; leave = true
            case .timeout(nextID) where tired: tired = false; rounds = []; if arrived || changed || !looks.isEmpty { leave = true }
            case .timeout(nextID): if waited != nil { looks.removeFirst() }; arrived = true; leave = true
            case .nudge, .work: leave = true
            default: continue
            }
        }
        // 一下来好几封、或者在别处批量归档时，等一等一起处理
        if arrived || changed { let a = alarm(.milliseconds(900)); loop: while true { switch await take() { case .timeout(a.id), .work: break loop; case .closed(e), .broken: throw MailError.closed; case .reply(let r): notice(r); default: continue } } }
        try write("DONE\r\n")
        // 唤醒后连接可能已经死了，十秒没回音就当断了；有人等着看信时五秒
        _ = try await answer(mine, .seconds(readers.isEmpty ? 10 : 5))
    }
}
