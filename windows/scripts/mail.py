#!/usr/bin/env python3
"""在 Mac 上考 Windows 版的收信：真的连一个只在本机跑的假 Gmail，照着剧本演一遍。

    scripts/mail.py            全部
    scripts/mail.py 断线 图     只跑名字里有这些字的
"""
import json, subprocess, sys, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent / 'scripts'))
from gmail import Gmail

APP = None

def build():
    """编好收信的那部分，说出它在哪"""
    r = subprocess.run(['bash', '-ec', '. scripts/env.sh; cargo build -q --release -p mio-core --example mailman --target aarch64-apple-darwin; echo "${CARGO_TARGET_DIR:-target}"'], cwd=HERE.parent, stdout=subprocess.PIPE, text=True, check=True)
    return HERE.parent / r.stdout.split('\n')[-2] / 'aarch64-apple-darwin/release/examples/mailman'


class Man:
    """替界面和它说话，记下它说过的"""

    def __init__(self, g, shelf=None, password=None, trusted=True, primary=True, pace=1):
        self.g, self.state, self.states, self.shelf, self.fresh, self.bodies, self.got, self.left, self.opened, self.changes = g, None, [], shelf or {'letters': [], 'validity': 0, 'next': 0}, [], [], {}, None, None, 0
        self.p = subprocess.Popen([APP, str(g.port), password or g.password, str(int(trusted)), str(pace), str(int(primary)), *([json.dumps(shelf)] if shelf else [])], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.reader = 100; self.t = threading.Thread(target=self._hear, daemon=True); self.t.start()

    def _hear(self):
        for line in self.p.stdout:
            v = json.loads(line)
            if 'state' in v: self.state = v['state']; self.states.append(v['state'])
            elif 'shelf' in v: self.shelf = v['shelf']; self.changes += 1; [self.fresh.append(v['fresh'])] if v['fresh'] else None
            elif 'bodies' in v: self.bodies = v['bodies']
            elif 'left' in v: self.left = v['left']
            elif 'over' in v: self.opened = v['over']
            else: self.got[v['reader']] = v

    def say(self, *lines):
        for l in lines: self.p.stdin.write(l + '\n'); self.p.stdin.flush()

    def until(self, what, test, limit=6):
        end = time.time() + limit
        while time.time() < end:
            if test(): return
            time.sleep(0.02)
        raise AssertionError(f'等了 {limit} 秒没等到：{what}。{self.state} {self.shelf} {self.bodies} {self.got}\n{self.g.log[-15:]}')

    def live(self, limit=8): self.until('连上', lambda: self.state == 'live', limit); return self
    def letters(self): return [(l['subject'], l['unread']) for l in self.shelf['letters']]
    def names(self): return [l['subject'] for l in self.shelf['letters']]
    def unread(self): return sum(l['unread'] for l in self.shelf['letters'])
    def ready(self): by = {l['id']: l['subject'] for l in self.shelf['letters']}; return [by.get(i) for i in self.bodies]
    def mark(self, m, read=True): self.say(f'mark {m.uid} {int(read)} {self.shelf["validity"]}')
    def ask(self, m): self.reader += 1; self.say(f'read {m.uid} {self.shelf["validity"]} {self.reader}'); return self.reader
    def read(self, m, limit=6): n = self.ask(m); self.until(f'取到 {m.subject}', lambda: n in self.got, limit); return self.got[n]['body']
    def quit(self): self.p.stdin.close(); same(self.p.wait(9), 0); self.t.join(); return self.shelf


def same(got, want, what=''): assert got == want, f'{what} 应该是 {want!r}，实际是 {got!r}'

SCENES = {}
def scene(f): SCENES[f.__name__] = f; return f

LONG = '第一行\n\n' + '中间的话。' * 60 + '\n\n{}说到最后'


@scene
def 第一次连接_列出未读():
    g = Gmail(); g.put('Chase <bank@example.com>', '你的 12 月账单已经出来了', '还款截止日是 1 月 18 日。'); g.put(subject='很久以前', age=40 * 86400); g.put('看过的 <a@example.com>', '看过的', seen=True)
    g.put('商店 <shop@example.com>', '全场五折', category='promotions'); g.put('GitHub <noreply@example.com>', '=?乱=码', None, '<html><style>a{}</style><p>你的&nbsp;密钥</p><p>https://github.com/x 已添加</p>')
    m = Man(g, password='wrongwrongwrongw', trusted=False); m.until('不对', lambda: m.state == 'refused WrongPassword'); same(m.states, ['connecting', 'refused WrongPassword']); m.quit(); same(g.count('AUTHENTICATE'), 1)
    m = Man(g, trusted=False).live(); same([[l[k] for k in ('from', 'subject', 'snippet', 'unread')] for l in m.shelf['letters']], [['GitHub', '=?乱=码', '你的 密钥 已添加', True], ['Chase', '你的 12 月账单已经出来了', '还款截止日是 1 月 18 日。', True]]); same(m.fresh, [], '第一次不弹'); m.quit()

@scene
def 新邮件马上到_多封合并():
    g = Gmail(); m = Man(g).live(); time.sleep(.3); t = time.time(); g.put('Chase <bank@example.com>', '账单', '1 月 18 日还款'); m.until('来了', lambda: m.fresh); assert time.time() - t < 2, time.time() - t; same(m.fresh, [['账单']])
    for i in range(3): g.put(f'店{i} <{i}@example.com>', f'第{i}封'); time.sleep(.15)
    m.until('合并', lambda: len(m.fresh) == 2); same(m.fresh[1], ['第2封', '第1封', '第0封']); m.quit()

@scene
def 搜索慢半拍也只说一次_之后不再问():
    g = Gmail(); m = Man(g, pace=5).live(); g.settle(); start = len(g.log); g.put('Chase <bank@example.com>', '账单', lag=.8); time.sleep(.7); same(m.fresh, [])
    m.until('再找一次就有了', lambda: m.fresh == [['账单']], 4); m.until('最后一遍', lambda: 'UID SEARCH UID 101:*' in g.log, 8); g.settle()
    same([' '.join(l.split()[:2]) for l in g.log[start:]], ['NOOP', 'UID SEARCH', 'IDLE', 'NOOP', 'UID SEARCH', 'UID FETCH', 'UID FETCH', 'UID FETCH', 'IDLE', 'NOOP', 'UID SEARCH', 'UID SEARCH', 'IDLE'])
    n = len(g.log); time.sleep(3); same(g.log[n:], [], '空闲时不该再去问'); same(len(m.fresh), 1); shelf = m.quit(); m = Man(g, shelf).live(); time.sleep(1); same(m.fresh, []); m.quit()

@scene
def 一时取不到的_取到了照样说():
    g = Gmail(); m = Man(g, pace=5).live(); g.settle(); g.refuse = 'UID FETCH 101 '; g.put('Chase <bank@example.com>', '账单'); m.until('最后一遍', lambda: 'UID SEARCH UID 101:*' in g.log, 12); g.settle(); same((m.fresh, m.names()), ([], []))
    g.refuse = None; m.say('check'); m.until('取到了', lambda: m.fresh == [['账单']]); m.quit()

@scene
def 刚到就在手机上读了():
    g = Gmail(); m = Man(g).live(); g.sneak = True; g.put('Chase <bank@example.com>', '账单'); m.until('收到', lambda: m.names()); time.sleep(.6); same(m.letters(), [('账单', False)]); m.quit()

@scene
def 服务器说个不停也不跟着转():
    g = Gmail(); g.put(subject='甲'); m = Man(g).live(); g.chatty = True; g.put(subject='乙'); time.sleep(3); n = len(g.log); assert n < 120, n; time.sleep(4); same(len(g.log) - n, 0, '歇着时又问的'); g.put(subject='丙'); m.say('check'); m.until('人要看，还是马上去看', lambda: m.unread() == 3)
    g.lazy = 'SINCE'; n = g.count('SINCE'); m.say('check')
    while g.count('SINCE') == n: time.sleep(.02)
    g.put(subject='丁'); m.say('check'); m.until('正核对着又要看，也不能漏', lambda: m.unread() == 4, 3); m.quit()
    g = Gmail(); m = Man(g).live(); g.settle(); start = len(g.log); g.chatty = 'EXISTS'; g.put(subject='甲'); time.sleep(4); n = len(g.log); assert g.log[start:].count('NOOP') <= 40; time.sleep(3); same(len(g.log) - n, 0, '歇着时又问的'); m.quit()

@scene
def 正核对时换了筛选条件_从头列一遍():
    g = Gmail(); g.put(subject='甲'); m = Man(g).live(); g.settle(); g.lazy = 'NOOP'; n = g.count('NOOP'); g.put('论坛 <f@example.com>', '回复', category='forums')
    while g.count('NOOP') == n: time.sleep(.02)
    m.say('primary 0'); g.lazy = None; m.until('全部分类', lambda: m.unread() == 2); same((g.count('UID 0:*'), g.count('AUTHENTICATE')), (0, 1)); m.quit()

@scene
def 标记被拒绝也照样收信():
    g = Gmail(); a = g.put(subject='甲'); m = Man(g).live(); g.refuse = 'UID STORE'; n = m.changes; m.mark(a); m.until('先变已读，没改成又变回来', lambda: m.changes >= n + 2 and m.unread() == 1); same(a.seen, False); g.put('Chase <bank@example.com>', '账单'); m.until('后面的照样来', lambda: m.fresh == [['账单']]); same(g.count('AUTHENTICATE'), 1); m.quit()

@scene
def 一封取不了不拖累别的():
    g = Gmail(); g.put(subject='甲'); bad = g.put(subject='乙'); g.put(subject='丙'); g.refuse = tuple(f'UID FETCH {x}' for x in [f'101,{bad.uid},103', f'{bad.uid} ']); m = Man(g).live(); same(m.names(), ['丙', '甲']); m.quit()

@scene
def 全都不给时_问几封就停_下次再问():
    g = Gmail(); g.refuse = 'UID FETCH'
    for i in range(30): g.put(subject=f'第 {i} 封', quiet=True)
    m = Man(g).live(); g.settle(); n = g.count('UID FETCH'); assert n <= 20, n; g.refuse = None; m.say('check'); m.until('能问了就都列出来', lambda: m.unread() == 30); m.quit()

@scene
def 前面几封一直不给_后面的也收得到():
    g = Gmail(); m = Man(g).live(); g.settle(); g.refuse = tuple(f'UID FETCH {n}' for n in ['101', '102', '103', '104', '105', '106,']); [g.put(subject=f'不给的 {i}', quiet=True) for i in range(5)]; g.put('Chase <bank@example.com>', '账单', quiet=True); m.say('check'); g.settle(); m.say('check'); m.until('后面那封到了', lambda: m.fresh == [['账单']], 9)
    g.refuse = None; m.say('check'); m.until('肯给了就补上', lambda: len(m.names()) == 6, 9); same(len(m.fresh), 2); m.quit()

@scene
def 有一封大得收不下_跳过它():
    g = Gmail(); g.put(subject='甲'); g.put(subject='长' * 1_000_000); g.put(subject='乙'); m = Man(g).live(); m.until('别的照样列出来', lambda: sorted(m.names()) == ['乙', '甲'] and m.state == 'live', 20); g.settle(); n = g.count('AUTHENTICATE'); assert n <= 4, n
    g.put('Chase <bank@example.com>', '账单'); m.until('照常收信', lambda: m.fresh == [['账单']]); same(g.count('AUTHENTICATE'), n); m.quit()

@scene
def 不让挂着等也不会反复登录():
    g = Gmail(); m = Man(g).live(); g.refuse = 'IDLE'; g.drop(); time.sleep(7); n = g.count('AUTHENTICATE'); assert n <= 4, n; g.refuse = None; g.put('Chase <bank@example.com>', '账单'); m.until('恢复后补上', lambda: m.fresh == [['账单']], 10); m.quit()

@scene
def 邮件编号作废后重新列():
    g = Gmail(); a, b = g.put(subject='甲', text=LONG.format('甲')), g.put(subject='乙', text=LONG.format('乙')); m = Man(g).live(); m.until('取好', lambda: len(m.bodies) == 2); g.settle(); old = m.shelf['validity']; g.validity += 1; a.uid, b.uid = b.uid, a.uid; g.drop(); m.until('重新列出', lambda: m.shelf['validity'] == 8 and m.state == 'live' and len(m.bodies) == 2); same((m.fresh, m.unread()), ([], 2))
    assert '甲说到最后' in m.read(a) and '乙说到最后' in m.read(b)
    # 拿旧编号来说的都不算
    m.say(f'mark {a.uid} 1 {old}', f'read {a.uid} {old} 1'); m.until('不给', lambda: 1 in m.got); same(m.got[1]['body'], None); time.sleep(.3); same((a.seen, b.seen, m.unread()), (False, False, 2)); m.quit()

@scene
def 断线会重连并补上():
    g = Gmail(); old = g.put(subject='早就有的'); m = Man(g).live(); g.down = True; g.drop(); m.until('断线', lambda: m.state == 'offline'); g.put('Chase <bank@example.com>', '断线时来的'); g.down = False
    m.until('补上', lambda: m.state == 'live' and m.fresh == [['断线时来的']], 8); same(m.unread(), 2); shelf = m.quit(); g.put('Uber <u@example.com>', '没开 Mio 时来的'); g.letters.remove(old); m = Man(g, shelf).live(); m.until('重启后补上', lambda: m.fresh); same((m.fresh, m.names()), ([['没开 Mio 时来的']], ['没开 Mio 时来的', '断线时来的'])); m.quit()

@scene
def 密码失效就停下来():
    g = Gmail(); a = g.put(); m = Man(g).live(); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda: m.state == 'refused WrongPassword', 8); same(g.count('AUTHENTICATE'), 3, '再试一次才算数'); m.mark(a); m.say('stop'); m.until('走了', lambda: m.left is not None); same(m.opened, None); same(m.unread(), 1); m.quit(); same(g.count('AUTHENTICATE'), 3)

@scene
def 偶尔误说密码不对_再试就好():
    g = Gmail(); m = Man(g).live(); g.refuse = 'AUTHENTICATE'; g.drop(); m.until('断了', lambda: m.state == 'offline'); g.refuse = None; m.live(9); m.quit()

@scene
def 已读两边同步():
    g = Gmail(); a, b, c = g.put(subject='甲'), g.put(subject='乙'), g.put(subject='丙'); m = Man(g).live(); same(m.unread(), 3); g.read(a); m.until('手机上读了', lambda: m.unread() == 2); g.archive(b); m.until('手机上归档了', lambda: m.names() == ['丙', '甲']); n = m.changes; m.mark(c); m.until('告诉了 Gmail', lambda: c.seen); m.mark(c, False); m.until('撤销', lambda: not c.seen); time.sleep(.3); same((m.letters(), m.changes - n), ([('丙', True), ('甲', False)], 2)); m.quit()

@scene
def 停下来时没说完的交出来():
    g = Gmail(); a = g.put(subject='甲'); m = Man(g).live(); g.settle(); g.down = True; g.drop(); m.until('断线', lambda: m.state == 'offline'); m.mark(a); m.until('记下', lambda: m.unread() == 0); m.say('stop'); m.until('交出来', lambda: m.left is not None); same(m.left, [[[a.uid], True, 7]]); m.quit()

@scene
def 点开就取_只问一句():
    g = Gmail(); a = g.put('DMIT <billing@dmit.io>', '自动续费失败', '纯文本那份', '<p>请在 12 月 29 日之前手动付款</p>', files=['账单.pdf']); b = g.put(subject='别的信'); g.shy = [a, b]; m = Man(g).live(); g.settle(); same(m.bodies, []); g.shy = []; start = len(g.log)
    same(m.read(a), '请在 12 月 29 日之前手动付款'); same([l for l in g.log[start:] if 'FETCH' in l and 'BODY' in l], ['UID FETCH 101 (UID BODY.PEEK[1.2]<0.300000> BODY.PEEK[1.1]<0.100000>)']); same(a.seen, False); g.letters.remove(b); same(m.read(b), None, '归档了的'); m.quit()

@scene
def 断线时点开_连上接着取():
    g = Gmail(); a = g.put(subject='甲', text='甲的正文在这里'); g.shy = [a]; m = Man(g).live(); g.settle(); g.shy = []; g.lazy, g.think = 'BODY.PEEK[1]<0.1', 1; n = m.ask(a); time.sleep(.4); g.drop(); m.until('这一回没取到', lambda: n in m.got); same(m.got[n]['body'], None); g.lazy = None; m.live(); same(m.read(a), '甲的正文在这里'); m.quit()

@scene
def 一封接一封地点开_收信也不停():
    g = Gmail(); all = [g.put(subject=f'第{i}封', age=100 - i) for i in range(9)]; g.shy = list(g.letters); m = Man(g).live(); g.settle(); g.shy = []; start = len(g.log); g.lazy, g.think, g.chatty = '0000>', .6, 'EXISTS'; new = None
    def asked(x, what='0000>'): return next((i for i, l in enumerate(g.log) if i >= start and f'{x.uid} ' in l and what in l), None)
    for x in all: m.ask(x); m.until(f'在取{x.subject}', lambda: asked(x), 5); new = new or g.put(subject='新来的')
    assert asked(new, 'HEADER') < asked(all[-1]), g.log[start:]; m.until('列出来了', lambda: m.names()[0] == '新来的', 3); g.chatty = False; m.quit()

@scene
def 前面几封提前取好():
    g = Gmail(); [g.put(subject=f'第{i}封', text=LONG.format(i), age=(20 - i) * 3600) for i in range(14)]; m = Man(g).live(); m.until('取好', lambda: len(m.bodies) == 10); same(sorted(m.ready()), sorted(f'第{i}封' for i in range(4, 14))); g.settle(); same((any(x.seen for x in g.letters), m.unread()), (False, 14)); m.quit()

@scene
def 正忙着的时候_先取点开的那封():
    g = Gmail(); all = [g.put(subject=f'第{i}封', text=LONG.format(i), age=(30 - i) * 3600) for i in range(24)]; asked = lambda x: next((i for i, l in enumerate(g.log) if f'FETCH {x.uid} ' in l and '0000>' in l), 999)
    g.far = .12; m = Man(g).live(); m.until('取了几封', lambda: len(m.bodies) == 2, 9); m.read(all[9]); assert asked(all[9]) < asked(all[16]), g.log[-20:]
    g.settle(); n = len(g.log); m.say('check'); time.sleep(.05); m.read(all[8]); g.settle(); assert n <= asked(all[8]) < next(i for i, l in enumerate(g.log) if i >= n and 'SEARCH' in l), g.log[n:]
    m.say(f'eye {all[5].uid}'); m.until('先取起来', lambda: '第5封' in m.ready()); g.far = 0
    for i in range(0, 12): m.read(all[i])
    assert len(m.bodies) <= 14 and all_in([f'第{i}封' for i in range(14, 24)], m.ready()), m.ready(); m.quit()

def all_in(some, pool): return all(x in pool for x in some)

@scene
def 提前取不到的_不反复去问():
    g = Gmail(); a = g.put(subject='甲', text=LONG.format('甲')); g.shy = [a]; m = Man(g).live(); g.settle(); m.say('check'); g.settle(); same(sum('0000>' in l for l in g.log), 1); g.shy = []; assert '甲说到最后' in m.read(a); m.quit()

@scene
def 有一封一取就断线_跳过它():
    g = Gmail(); g.put(subject='甲'); m = Man(g).live(); g.settle(); g.deadly = [g.put(subject='坏的', quiet=True, age=9)]; g.shy = [g.put(subject='不给的', quiet=True)]; m.say('check'); m.until('试两次就不碰了', lambda: g.count('AUTHENTICATE') == 3 and m.state == 'live', 15); g.settle()
    n = len(m.fresh); g.put('Chase <bank@example.com>', '账单'); m.until('照常收信', lambda: m.fresh[n:] == [['账单']]); m.until('别的照样提前取', lambda: sorted(m.ready()) == sorted(['账单', '甲'])); same(g.count('AUTHENTICATE'), 3); m.quit()

@scene
def 新邮件正要说_在手机上读过了():
    for later in (False, True):
        g = Gmail(); old = g.put(subject='旧信', age=60); g.shy = [old]; m = Man(g).live(); g.settle(); g.shy = []; g.later = later; g.lazy = word = 'UID SEARCH UID' if later else 'HEADER'; n = g.count(word); g.gossip = g.put(subject='新信')
        while g.count(word) == n: time.sleep(.02)
        m.ask(old); m.until('列出来了', lambda: len(m.names()) == 2, 4); same((g.gossip, m.letters()[0]), (None, ('新信', later))); m.quit()

@scene
def 鼠标一直在列表上动_新邮件照时补查():
    g = Gmail(); all = [g.put(subject=f'第{i}封', age=(40 - i) * 3600) for i in range(30)]; m = Man(g).live(); m.until('取好', lambda: len(m.bodies) == 10); g.settle(); t = time.time(); g.put(subject='新来的', lag=2.5)
    for i in range(17, 0, -1):
        m.say(f'eye {all[i].uid}'); time.sleep(.4)
        if m.names()[0] == '新来的': break
    same((m.names()[0], time.time() - t < 7), ('新来的', True)); m.quit()

@scene
def 大照片慢慢取_不耽误收信():
    data = bytes(range(256)) * 9000; g = Gmail(); a = g.put('妈妈 <mom@example.com>', '照片', None, '<p>昨天拍的</p><img src="cid:a@x" width=600>', photos=(('a@x', data),)); m = Man(g).live(); m.until('取好', lambda: m.bodies); g.settle(); g.far, g.polite, start = .4, True, len(g.log); m.say(f'picture 2 BASE64 3000000 {a.uid} 7 1'); time.sleep(.7); g.gossip = a; g.put('Chase <bank@example.com>', '账单'); m.until('新邮件先到', lambda: m.fresh == [['账单']]); same(1 in m.got, False)
    m.until('图取到了', lambda: 1 in m.got, 20); same((m.got[1]['size'], m.got[1]['sum']), (len(data), sum(data))); bites = [int(l.split('.')[-1].split('>')[0]) for l in g.log[start:] if 'PEEK[2]' in l]; same(bites[0], 200_000); same(max(bites), 1_600_000); m.say(f'picture 3 BASE64 10 {a.uid} 7 2'); time.sleep(.2); m.say('leave 2'); g.settle(); m.quit()

@scene
def 取着大照片_到点照样再找一次新邮件():
    g = Gmail(); data = bytes(range(256)) * 11000; a = g.put(subject='照片', photos=(('a@x', data),)); m = Man(g).live(); m.until('取好', lambda: m.bodies); g.settle(); g.far, g.polite = 1.2, True; m.say(f'picture 2 BASE64 4000000 {a.uid} 7 1'); time.sleep(2); g.put(subject='晚到的', lag=6)
    m.until('照片没取完，信先到', lambda: m.fresh, 21); same(1 in m.got, False); m.quit()

@scene
def 换网时短暂断一下不重连_久了才重连():
    g = Gmail(); m = Man(g, pace=5).live(); g.settle(); m.say('net 0'); time.sleep(.8); m.say('net 1'); time.sleep(1.5); same(g.count('AUTHENTICATE'), 1); m.say('net 0'); m.until('断了', lambda: m.state == 'offline', 4); time.sleep(3); same(g.count('AUTHENTICATE'), 1, '没网时不试'); m.say('net 1'); m.until('有网就连', lambda: m.state == 'live', 3); m.quit()

@scene
def 服务器装死也能恢复():
    g = Gmail(); m = Man(g, pace=4).live(); g.settle(); g.dead = True; g.put(subject='装死时来的', quiet=True); m.say('check'); m.until('发现断了', lambda: m.state == 'offline', 5); g.dead = False; m.until('恢复', lambda: m.fresh == [['装死时来的']], 9); m.quit()

@scene
def 连不上时停得下来():
    g = Gmail(); g.down = True; m = Man(g); m.until('断', lambda: m.state == 'offline'); t = time.time(); m.quit(); assert time.time() - t < 1; same(m.states, ['connecting', 'offline'])


def run(name):
    t = time.time()
    try: SCENES[name](); return name, None, time.time() - t
    except Exception as e: return name, f'{type(e).__name__}: {e}', time.time() - t

if __name__ == '__main__':
    APP = build(); names = [n for n in SCENES if not sys.argv[1:] or any(a in n for a in sys.argv[1:])]
    with ThreadPoolExecutor(12) as pool: done = list(pool.map(run, names))
    for name, bad, took in done: print(f'{"不对" if bad else "好"}  {name}  {took:.1f} 秒' + (f'\n    {bad}' if bad else ''))
    bad = sum(1 for d in done if d[1]); print(f'{len(done) - bad} 个对，{bad} 个不对'); sys.exit(bool(bad))
