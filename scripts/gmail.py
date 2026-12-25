"""只在本机跑的假 Gmail，给 rehearse.py 用。说的是同一套 IMAP，可以随时投信、断线、改密码、装死、拒绝某条命令。"""
import base64, re, select, socket, threading, time
from email.header import Header


class Letter:
    def __init__(self, uid, who, subject, text, html, category, seen, age, lag, files, photos, lead):
        self.uid, self.who, self.subject, self.text, self.html, self.category, self.seen = uid, who, subject, text, html, category, seen; self.files, self.photos, self.lead = files, [(*p, 'BASE64')[:3] for p in photos], lead
        self.date = time.strftime('%d-%b-%Y %H:%M:%S +0000', time.gmtime(time.time() - age)); self.stamp = time.time() - age; self.shown = time.time() + lag
        name, address = re.match(r'(.*?)\s*<(.*)>', who).groups()
        self.head = f'From: {Header(name, "utf-8").encode()} <{address}>\r\nSubject: {Header(subject, "utf-8", maxlinelen=60).encode()}\r\n\r\n'.replace('\n ', '\r\n ').replace('\r\r', '\r').encode()

    def parts(self): return ([('PLAIN', self.text)] if self.text is not None else []) + ([('HTML', self.html)] if self.html is not None else [])

    def shape(self):
        one = [f'("TEXT" "{k}" ("CHARSET" "UTF-8") NIL NIL "BASE64" {len(t)} 1 NIL NIL NIL)' for k, t in self.parts()]
        main = one[0] if len(one) == 1 else f'({"".join(one)} "ALTERNATIVE" ("BOUNDARY" "x") NIL NIL)'
        photos = [f'("IMAGE" "PNG" NIL "<{c}>" NIL "{how}" {len(p) * 4 // 3} NIL ("INLINE" NIL) NIL)' for c, p, how in self.photos]; before, after = (photos, []) if self.lead else ([], photos)
        more = [f'("APPLICATION" "PDF" ("NAME" "{n}") NIL NIL "BASE64" 9000 NIL ("ATTACHMENT" ("FILENAME" "{n}")) NIL)' for n in (Header(f, 'utf-8').encode() for f in self.files)]
        return f'({"".join([*before, main, *after, *more])} "MIXED" ("BOUNDARY" "y") NIL NIL)' if photos or more else main

    def body(self, n):
        """n 是第几块，“1.2”是第一块里的第二块。图排在文字后面，lead 是排在前面"""
        parts, at = self.parts(), len(self.photos) + 1 if self.lead else 1; numbers = [f'{at}'] if len(parts) == 1 else [f'{at}.1', f'{at}.2'] if self.files or self.photos else ['1', '2']
        if n in numbers: return base64.encodebytes(parts[numbers.index(n)][1].encode()).replace(b'\n', b'\r\n')
        _, data, how = self.photos[int(n) - (1 if self.lead else 2)]; return base64.encodebytes(data).replace(b'\n', b'\r\n') if how == 'BASE64' else b'=\r\n'.join(b''.join(b'=%02X' % x for x in data[i:i + 25]) for i in range(0, len(data), 25))


def about(cmd, letters):
    """这句是不是在取其中一封的正文。取摘要只要一两千字节"""
    return '0000>' in cmd and any(f'FETCH {m.uid} ' in cmd for m in letters)


class Gmail:
    def __init__(self, password='abcdefghijklmnop'):
        self.password, self.letters, self.next, self.log, self.idle, self.live, self.down, self.dead = password, [], 101, [], set(), set(), False, False
        self.refuse, self.validity, self.slow = None, 7, 0
        # 每次都顺口说一句没有编号的“有变化”，写成 EXISTS 就是每次都说又多了一封；取正文时插一句“这封在手机上读过了”；同时最多有过几条连接
        self.chatty, self.sneak, self.most, self.extra = False, False, 0, 0
        # 正忙着答话时来的信，下次答话前先说一声。平时不说，等它自己来问
        self.polite, self.owed = False, {}
        # 含有这几个字的命令，想几秒再回答；一来一回要多久，真的 Gmail 隔着大洋要 0.25 秒
        self.lazy, self.think, self.far = None, 1, 0
        # 这几封的正文先不给；这几封一来取正文就断线
        self.shy, self.deadly = [], []
        # 下次答正文的时候，顺口说这封在手机上读过了；later 是说完又在手机上标回了未读
        self.gossip, self.later = None, False
        self.lock = threading.RLock(); self.sock = socket.create_server(('127.0.0.1', 0)); self.port = self.sock.getsockname()[1]
        threading.Thread(target=self._listen, daemon=True).start()

    # ---- 剧本里用的 ----

    def put(self, who='GitHub <noreply@example.com>', subject='新邮件', text='正文的第一行', html=None, category='primary', seen=False, age=0, quiet=False, lag=0, files=(), photos=(), lead=False):
        """photos 是信里自己带着的图：名字、内容，编码不是 base64 的再写上编码。lag 是说了来信之后，还要过几秒才搜得到。真的 Gmail 就会这样"""
        with self.lock:
            m = Letter(self.next, who, subject, text, html, category, seen, age, lag, files, photos, lead); self.next += 1; self.letters.append(m)
            if not quiet: self._tell(f'* {len(self.letters)} EXISTS')
            return m

    def read(self, m, seen=True):
        """在手机上读了"""
        with self.lock: m.seen = seen; self._tell(f'* {self.letters.index(m) + 1} FETCH (UID {m.uid} FLAGS ({chr(92) + "Seen" if seen else ""}))')

    def archive(self, m):
        with self.lock: n = self.letters.index(m) + 1; self.letters.remove(m); self._tell(f'* {n} EXPUNGE')

    def renumber(self):
        """邮件编号全部作废，从头编"""
        with self.lock:
            self.validity += 1; self.next = 5
            for m in self.letters: m.uid = self.next; self.next += 1

    def drop(self):
        """断线"""
        for c in list(self.live):
            try: c.shutdown(socket.SHUT_RDWR)
            except OSError: pass

    def settle(self):
        """等到它安静下来，只剩挂着等通知"""
        n = -1
        while n != len(self.log) or self.log[-1] != 'IDLE': n = len(self.log); time.sleep(0.6)

    def count(self, word): return sum(1 for l in self.log if word in l)

    # ---- 协议 ----

    def _tell(self, line):
        for c in list(self.idle): self._send(c, line)
        if self.polite: [self.owed.setdefault(c, []).append(line) for c in self.live - self.idle]

    def _send(self, c, data):
        if self.dead: return
        if self.far: time.sleep(self.far)
        try: c.sendall(data if isinstance(data, bytes) else (data + '\r\n').encode())
        except OSError: pass

    def _listen(self):
        while True:
            c, _ = self.sock.accept()
            if self.down: c.close(); continue
            threading.Thread(target=self._talk, args=(c,), daemon=True).start()

    def _talk(self, c):
        if self.slow: time.sleep(0.05)
        self.live.add(c); self.most = max(self.most, len(self.live)); self._send(c, '* OK Gimap ready for requests')
        waiting = None
        try:
            for raw in c.makefile('rb'):
                line = raw.decode().rstrip('\r\n')
                if self.dead: continue
                answer = None
                if self.slow and 'AUTHENTICATE' in line and select.select([c], [], [], self.slow)[0]: break  # 对方等不及，先挂断了
                with self.lock:
                    if waiting:
                        assert line == 'DONE', line
                        self.idle.discard(c); self._send(c, f'{waiting} OK IDLE terminated (Success)'); waiting = None; continue
                    tag, cmd = line.split(' ', 1); self.log.append(re.sub(r'(AUTHENTICATE PLAIN) .*', r'\1', cmd))
                    if about(cmd, self.deadly): break
                    if (self.refuse and cmd.startswith(self.refuse)) or about(cmd, self.shy): self._send(c, f'{tag} NO [CANNOT] Not allowed (Failure)')
                    elif cmd == 'IDLE': waiting = tag; self.idle.add(c); self._send(c, '+ idling')
                    else:
                        if self.chatty: self.extra += 1; self._send(c, f'* {len(self.letters) + self.extra} EXISTS' if self.chatty == 'EXISTS' else '* 1 FETCH (FLAGS (\\Seen))')
                        answer = self._answer(tag, cmd)
                if answer:
                    if self.lazy and self.lazy in cmd: time.sleep(self.think)
                    for line in self.owed.pop(c, []): self._send(c, line)
                    self._send(c, answer)
        except OSError: pass
        finally: self.idle.discard(c); self.live.discard(c); c.close()

    def _answer(self, tag, cmd):
        if cmd.startswith('AUTHENTICATE PLAIN '):
            _, user, password = base64.b64decode(cmd.split(' ')[2]).decode().split('\0')
            if password == self.password: return f'* CAPABILITY IMAP4rev1 UNSELECT IDLE X-GM-EXT-1 UIDPLUS\r\n{tag} OK {user} authenticated (Success)'
            return f'{tag} NO [AUTHENTICATIONFAILED] Invalid credentials (Failure)'
        if cmd == 'SELECT INBOX': return f'* FLAGS (\\Answered \\Flagged \\Draft \\Deleted \\Seen)\r\n* OK [PERMANENTFLAGS (\\Seen \\*)] Flags permitted.\r\n* OK [UIDVALIDITY {self.validity}] UIDs valid.\r\n* {len(self.letters)} EXISTS\r\n* 0 RECENT\r\n* OK [UIDNEXT {self.next}] Predicted next UID.\r\n{tag} OK [READ-WRITE] INBOX selected. (Success)'
        if cmd == 'NOOP': return f'{tag} OK Success'
        if cmd.startswith('UID SEARCH '):
            ready = [m for m in self.letters if m.shown <= time.time()]; found = [m for m in ready if not m.seen] if 'UNSEEN' in cmd else ready
            if r := re.search(r'UID (\d+):\*', cmd[11:]): top = max([m.uid for m in ready], default=0); found = [m for m in found if m.uid >= int(r[1]) or m.uid == top]
            if 'category:primary' in cmd: found = [m for m in found if m.category == 'primary']
            if r := re.search(r'SINCE (\S+)', cmd): since = time.mktime(time.strptime(r[1], '%d-%b-%Y')); found = [m for m in found if m.stamp >= since]
            return f'* SEARCH{"".join(f" {m.uid}" for m in found)}\r\n{tag} OK SEARCH completed (Success)'
        if r := re.fullmatch(r'UID STORE (\S+) ([+-])FLAGS\.SILENT \(\\Seen\)', cmd):
            for m in self.letters:
                if str(m.uid) in r[1].split(','): m.seen = r[2] == '+'
            return f'{tag} OK Success'
        if r := re.fullmatch(r'UID FETCH (\S+) \((.*)\)', cmd):
            out = b''
            for n, m in enumerate(self.letters, 1):
                if str(m.uid) not in r[1].split(','): continue
                want, item = r[2], [f'UID {m.uid}'.encode()]
                if self.gossip and '0000>' in want: x = self.gossip; self.gossip = None; x.seen = not self.later; out += b'* %d FETCH (UID %d FLAGS (\\Seen))\r\n' % (self.letters.index(x) + 1, x.uid)
                if self.sneak and 'BODY.PEEK[1]' in want: m.seen = True; out += b'* %d FETCH (UID %d FLAGS (\\Seen))\r\n' % (n, m.uid)
                if 'X-GM-THRID' in want: item.insert(0, f'X-GM-THRID {0x1234567890 + m.uid}'.encode())
                if 'INTERNALDATE' in want: item.append(f'INTERNALDATE "{m.date}"'.encode())
                if 'FLAGS' in want: item.append(b'FLAGS (\\Seen)' if m.seen else b'FLAGS ()')
                if 'BODYSTRUCTURE' in want: item.append(b'BODYSTRUCTURE ' + m.shape().encode())
                if 'HEADER.FIELDS' in want: item.append(b'BODY[HEADER.FIELDS (FROM SUBJECT)] {%d}\r\n%s' % (len(m.head), m.head))
                for p in re.finditer(r'BODY\.PEEK\[([\d.]+)\]<(\d+)\.(\d+)>', want): b = m.body(p[1])[int(p[2]):][:int(p[3])]; item.append(b'BODY[%s]<%d> {%d}\r\n%s' % (p[1].encode(), int(p[2]), len(b), b))
                out += b'* %d FETCH (%s)\r\n' % (n, b' '.join(item))
            return out + f'{tag} OK Success\r\n'.encode()
        return f'{tag} BAD Unknown command'
