#!/usr/bin/env python3
"""拿 Mac 版的剧本考 Windows 版：app/scripts/rehearse.py 里的场景原样搬来，在虚拟机里真的开一份 Mio 演一遍。

    scripts/play.py 断线 图     只跑名字里有这些字的
"""
import json, os, queue, re, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent; MAC = HERE.parent.parent / 'scripts'
sys.path[:0] = [str(HERE / 'lab'), str(MAC)]
import vm
from drive import EXE, moment

AT, FAR = 'C:\\mio\\play', '10.0.2.2'  # 从虚拟机里看，这台 Mac 就是这个地址


def sweep():
    """删掉以前演练留下的测试密码。攒到一千来条，凭据管理器就满了，新的存不进去"""
    to = 'C:\\mio\\sweep.ps1'; vm.Lab.put(HERE / 'lab/sweep.ps1', to); vm.Lab.run('powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', to)


def wire(x):
    """剧本里认出来的，换成这边小进程的写法：金额是字，周期是 [几, 什么]"""
    if isinstance(x, list): return [wire(v) for v in x]
    if not isinstance(x, dict): return x
    if set(x) == {'count', 'unit'}: return [x['count'], x['unit']]
    if set(x) <= {'amount', 'currency', 'cycle'} and 'amount' in x: return [str(x['amount']), x.get('currency'), wire(x.get('cycle'))]
    if set(x) == {'brand', 'kind', 'last4'} or set(x) == {'brand', 'last4'}: return [x['brand'], x.get('kind'), x['last4']]
    return {k: str(v) if k == 'amount' else wire(v) for k, v in x.items()}


class Mio:
    """和 rehearse.py 里的那个一样用。数据在虚拟机里，要看的时候搬一份出来"""

    def __init__(self, subs=(), now=None, settings=None, home=None, zone='Asia/Shanghai', gmail=None, wait=0.5, mode='quiet', notes=False, locked=False, reader=None, site=None, update=None):
        fresh = home is None; self.here = home or tempfile.mkdtemp(prefix='mio-')
        if fresh: Path(self.here, 'mio.json').write_text(json.dumps({'subscriptions': list(subs), 'settings': {'theme': 'light', **(settings or {})}}))
        if update is not None: Path(self.here, 'update.json').write_text(json.dumps(update))
        if reader is not None: Path(self.here, 'reader.json').write_text(json.dumps(wire(reader)))
        self.there = f'{AT}\\{Path(self.here).name}'
        for f in Path(self.here).rglob('*'):
            if f.is_file(): vm.Lab.put(f, '\\'.join([self.there, *f.relative_to(self.here).parts]))
        env = [f'MIO_HOME={self.there}', 'MIO_PLAY=1', f'MIO_PICS={FAR}:{site.port if site else 9}', *([f'MIO_NOW={moment(now)}'] if now else []), *([f'MIO_MAIL={FAR}:{gmail.port}', f'MIO_PASS={gmail.password}'] if gmail else [])]
        self.p = vm.Lab.Program(*env, '--', AT + '\\Mio.exe', '--background'); self.q, self.code = queue.Queue(), None
        threading.Thread(target=self._hear, daemon=True).start(); self.do('')

    def _hear(self):
        rest = b''
        try:
            while True:
                kind, data = self.p.read()
                if kind == 0: self.code = data; break
                *lines, rest = (rest + data).split(b'\n')
                for l in lines: self.q.put(l.decode('utf-8', 'replace').rstrip('\r'))
        except (EOFError, OSError): pass
        self.q.put(None)

    def do(self, *lines):
        out = []
        for line in lines:
            if isinstance(line, (int, float)): time.sleep(line); continue
            if line.startswith(('import /', 'export /')):  # 剧本里写的是这台 Mac 上的路径
                what, f = line.split(' ', 1); to = f'{self.there}\\{Path(f).name}'
                if what == 'import': vm.Lab.put(f, to)
                out += self.do(f'{what} {to}')
                if what == 'export': Path(f).write_bytes(vm.Lab.get(to))
                continue
            if line.startswith('copy image /'):  # 把图放进去。没有这个文件的，拿名字当内容，假的识别靠它分清是哪张
                f = Path(line[11:]); to = f'{self.there}\\{f.name}'; vm.Lab.put(f if f.exists() else f.name.encode(), to); line = f'copy image {to}'
            self.p.write(line + '\n')
            while True:
                try: r = self.q.get(timeout=20)
                except queue.Empty: raise AssertionError(f'Mio 卡在“{line}”') from None
                if r is None: raise AssertionError(f'Mio 在“{line}”时退出了：{self.code}')
                if r == f'好 {line}': break
                if r.startswith('error'): raise AssertionError(r)
                out.append(r)
        return out

    def _try(self, line):
        for left in range(4, -1, -1):  # 好几份一起演时，页面可能还没滑到位，等一等
            out = self.do(line)
            if not left or not any(l.startswith('没按到') for l in out): break
            time.sleep(.25)
        if bad := [l for l in out if l.startswith('没按到')]: raise AssertionError(bad[0])
        return out
    def state(self): return json.loads(next(l for l in self.do('state') if l.startswith('状态 '))[3:])
    def press(self, *names):
        for n in names:
            try: self._try(f'press {n}')
            except AssertionError:
                # “已付”在卡片的菜单里
                if n != '已付': raise
                self._try('press 更多操作'); time.sleep(0.4); self._try(f'press {n}')
            time.sleep(0.45)
    def told(self, name='Claude', on='2026-12-29'): self.until(f'记下 {name}', lambda s: next(x for x in self.saved()['subscriptions'] if x['name'] == name).get('told', {}).get('on') == on, 3)
    def fill(self, name, text): self._try(f'fill {name}\t{text}')
    def typed(self, name): return json.loads(self._try(f'typed {name}')[0][3:])
    def text(self): return '\n'.join(json.loads(l[2:]) for l in self.do('text') if l.startswith('字 ')) + '\n'

    def until(self, what, test, limit=6):
        end = time.time() + limit
        while time.time() < end:
            if test(s := self.state()): return s
            time.sleep(0.1)
        raise AssertionError(f'等了 {limit} 秒没等到：{what}。现在是 {s}')

    def fetch(self):
        """把虚拟机里现在有的文件搬出来，没了的也去掉"""
        found = vm.Lab.run('cmd', '/c', f'chcp 65001 >nul & dir /s /b /a-d {self.there}')[1].decode('utf-8', 'replace').split('\r\n'); names = [n[len(self.there) + 1:] for n in found if n]
        folder = tempfile.mkdtemp(prefix='mio-')
        for n in names:
            try: data = vm.Lab.get(f'{self.there}\\{n}')
            except RuntimeError: continue  # 刚列出来就没了：正在存的临时文件
            for to in {n, n.replace('cache\\', '')}: f = Path(folder, *to.split('\\')); f.parent.mkdir(parents=True, exist_ok=True); f.write_bytes(data)
        self.here, old = folder, self.here; return folder
    home = property(fetch)
    def saved(self): return json.loads(vm.Lab.get(self.there + '\\mio.json'))

    def quit(self):
        self.p.write('quit\n'); end = time.time() + 9
        while self.code is None and time.time() < end: time.sleep(0.02)
        assert self.code == 0, f'没有正常退出：{self.code}'
        return self.fetch()


def helpers(m): return [int(x) for l in m.do('helpers') if l.startswith('小进程') for x in l.split()[1:]]
def kill(m, pid): vm.Lab.run('taskkill', '/f', '/pid', str(pid))
def lines(m):
    """Mio 和它的小进程连着哪些端口"""
    mine = {l.split()[1] for l in m.do('helpers')}; out = vm.Lab.run('netstat', '-ano')[1].decode('utf-8', 'replace')
    return {int(p[2].rsplit(':', 1)[1]) for p in (l.split() for l in out.splitlines()) if len(p) == 5 and p[4] in mine and p[3] == 'ESTABLISHED'}


def imports(tool):
    """本体一开起来就带着哪些能上网站的本事。这边只有一个程序，取图的那份本事要用到才载入"""
    data = EXE.read_bytes(); names = subprocess.run([str(EXE.parents[3] / 'downloads/llvm/llvm-mingw-20261215-ucrt-macos-universal/bin/llvm-readobj'), '--coff-imports', str(EXE)], capture_output=True, text=True, check=True).stdout.lower()
    return 'URLSession' if (any(x in names for x in ('winhttp', 'wininet', 'urlmon')) if tool == 'Mio' else 'winhttp.dll'.encode('utf-16le') in data) else ''


# 没填成的，Mac 版在底下弹一句，这边写在添加页最上面那一条里
READING = {"s['提示']": "s['没填成']", "m.state()['提示']": "m.state()['没填成']", '这张图没看成，再试一次': '这张图没看成', "m.press('取消'); same(m.state()['在看']": "m.press('停下'); same(m.state()['在看']", "'选账单窗口'": "'截图'"}
# 面板比 Mac 的宽几个点，图也就大一点；叫法不一样的几处
WORDS = {
    "rglob('*') if p.is_file()}, {'.json'}, '图不写进硬盘')": "rglob('*') if p.is_file() and p.name != 'update.txt'}, {'.json'}, '图不写进硬盘')",
    "assert not Path(home, 'updating.txt').exists()": "assert not Path(m.home, 'updating.txt').exists()",
    "m.do('update go', 1); home = m.quit(); time.sleep(1.6); same(Path(home, 'update.log')": "m.do('update check', 0.6, 'update go', 1); m.quit(); time.sleep(1.6); same(Path(m.home, 'update.log')",
    "'progress 0.42', 1.5, ": "'progress 0.42', 4, ", "time.sleep(1.4); assert '没有更新成'": "time.sleep(4); assert '没有更新成'", "'拖进“应用程序”'": "'所在的文件夹不让改'",
    "now = plistlib.loads((Path(APP).parent.parent / 'Info.plist').read_bytes())['CFBundleShortVersionString']": "now = re.search(r'version = \"(.+?)\"', Path(WINDOWS, 'Cargo.toml').read_text())[1]",
    "any(p.name.startswith('mio-damaged') for p in Path(home).iterdir())": "any(p.name.startswith('mio-damaged') for p in Path(m.home).iterdir())",
    "assert '登录时打开' in m.text()": "assert '开机时打开 Mio' in m.text()", "'Open at login'": "'Open Mio at startup'", "'ログイン時に開く'": "'起動時に Mio を開く'", "'登入時打開'": "'開機時打開 Mio'", "'登录时打开', 'Claude 明天扣款'": "'开机时打开 Mio', 'Claude 明天扣款'",
    "same(m.saved()['version'], 2); same(Path(home, 'Backups/format-1.json').read_text(), old); m.quit()": "same(m.saved()['version'], 2); same(Path(m.home, 'Backups/format-1.json').read_text(), old); home = m.quit()",
    "same(Path(home, 'Backups/format-1.json').read_text(), old, '不会被盖掉')": "same(Path(m.home, 'Backups/format-1.json').read_text(), old, '不会被盖掉')",
    "m = Mio(claude(), now='2026-12-29T08:50:00'); m.do('note 1', 0.35, 'jump 660'": "m = Mio([sub('ChatGPT', '2026-12-29', leads=()), *claude()], now='2026-12-29T08:50:00'); m.do('note 1', 0.35, 'jump 660'",  # 同一条正亮着时这边不会重送，所以先送另一条

    "m.do('unlock', 0.4); same(m.state()['卡片'], 'Claude 明天扣款', '解锁')": "m.do('unlock', 1.8); same(m.state()['卡片'], 'Claude 明天扣款', '解锁')",  # 刚解锁时桌面还没露出来，等一下才弹
    "m.do('note 2', 0.3); same(m.state()['卡片'], '2 个订阅快扣款了', '同类的并成一张')": "m.do('note 2', 1.6); same(m.state()['卡片'], '2 个订阅快扣款了', '同类的并成一张')",  # 收回去重新送，比当场换慢一点

    "same(len(m.state()['系统弹了']), 2, '到点再弹')": "same(len(m.state()['系统弹了']), 1, '到点再弹')",  # 点过的那条，系统自己收走
    "m.do('fold', 1.3); same(m.state()['卡片'], 'GitHub', '接着说邮件": "m.do('fold', 3.6); same(m.state()['卡片'], 'GitHub', '接着说邮件",  # 刚唤醒的三秒里先不说邮件
    '356×148': '360×150', '356×89': '360×90', '356×119': '360×120', '356×267': '360×270', '356×178': '360×180', '160×160': '162×162', '密码没能存进钥匙串': '密码没能存进凭据管理器', 'os.kill(p, 9)': 'kill(m, p)', "same(subprocess.run(['pgrep', '-P', str(m.p.pid)], capture_output=True, text=True).stdout, ''": 'same(helpers(m), []', "subprocess.run(['nm', '-u', Path(APP).with_name(tool)], capture_output=True, text=True, check=True).stdout": 'imports(tool)'}
def windows(space):
    """Mac 上靠“密码存得慢”拖住的几个场景，这边存得快，改成让服务器答得慢。还有一个要看它自己退出的"""
    scene, Gmail, NOW, ME, same, linked = (space[x] for x in ('scene', 'Gmail', 'NOW', 'ME', 'same', 'linked'))

    @scene
    def 新版本的数据不碰():
        home = tempfile.mkdtemp(prefix='mio-'); words = '{"version": 9, "items": {}}'; Path(home, 'mio.json').write_text(words)
        try: Mio(home=home, now=NOW)
        except AssertionError as e: same(str(e), 'Mio 在“”时退出了：0')
        else: raise AssertionError('应该自己退出')
        there = f'{AT}\\{Path(home).name}'; same(vm.Lab.run('cmd', '/c', f'dir /s /b /a-d {there}')[1].decode().split(), [there + '\\mio.json']); same(vm.Lab.get(there + '\\mio.json').decode(), words)

    def go(m, who, word): m.do('window mail', 0.9); m.fill('Gmail 邮箱', who); m.fill('应用专用密码', word); m.press('连接')

    @scene
    def 连到一半又去连别的邮箱_只留后一个的密码():
        g = Gmail(); g.lazy, g.think = 'AUTHENTICATE', 2.5; m = Mio(now=NOW, gmail=g)
        for who in ('first@example.com', 'second@example.com'): go(m, who, g.password); m.do('shut', 0.4)
        m.until('连上后一个', lambda s: s['邮箱'] == 'live', 12); m.do(1); same((m.state()['钥匙串'], m.saved()['settings']['mailAccount']), (['second@example.com'], 'second@example.com')); m.quit()

    @scene
    def 同一个地址又连一次没连成_头一次的密码也不留():
        g = Gmail(); g.lazy, g.think = 'AUTHENTICATE', 3; m = Mio(now=NOW, gmail=g); go(m, ME, g.password); m.do('shut', 0.4); go(m, ME, 'wrongwrongwrong1')
        m.until('第二次没连成', lambda s: '邮箱或密码不对' in m.text(), 9); m.do(3); same((m.state()['钥匙串'], m.saved()['settings'].get('mailAccount')), ([], None)); m.quit()

    @scene
    def 连别的连到一半又回头连原来的_别的邮箱的信不留():
        g = Gmail(); g.put(subject='旧邮箱的信'); m = linked(g); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); g.letters.clear(); g.put(subject='新邮箱的信'); g.lazy, g.think = 'AUTHENTICATE', 2
        for who, word in ('other@example.com', g.password), (ME, 'wrongwrongwrong1'): go(m, who, word); m.do('shut', 0.4)
        m.do(5); s = m.state(); same((s['邮箱'], s['信'], m.saved()['settings']['mailAccount'], s['钥匙串']), ('broken', [], ME, [ME])); m.quit()

    @scene
    def 旧邮箱上标的已读_不标到新邮箱里():
        # 两个邮箱里碰巧有同一个编号的信
        g = Gmail(); g.put(subject='旧邮箱的信'); m = linked(g); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); m.do('open mail', 0.7, 'read 0', 0.7); same(m.state()['未读'], 0); m.do('close', 0.4)
        g.letters.clear(); g.next = 101; b = g.put(subject='新邮箱的信'); go(m, 'other@example.com', g.password); m.until('连上新的', lambda s: s['邮箱'] == 'live' and s['信']); m.do(1); same((b.seen, m.state()['未读']), (False, 1)); m.quit()

    # ---- 看账单：只有这边有的 ----
    bill, one, at = (space[x] for x in ('bill', 'one', 'at'))

    @scene
    def 看账单_剪贴板里有图就多一条():
        m = Mio(now=NOW, reader=[[bill('甲')], {'code': 2}]); m.do('open add', 0.7); t = m.text(); assert '截图' in t and '认一下刚复制的图' not in t, t
        m.do('close', 0.5, 'copy image', 'open add', 0.7); assert '认一下刚复制的图' in m.text(); same(m.state()['在看'], False, '不点就不读')
        m.press('认一下刚复制的图'); m.until('填好', at('add', 'new')); m.press('返回'); m.do(0.4); assert '认一下刚复制的图' not in m.text(), '看过的那张不再提'
        m.do('copy image', 'paste'); m.until('没装识别', lambda s: s['没填成'] == '没装识别'); m.press('去打开'); same(m.state()['去了'], 'ms-settings:regionlanguage'); m.quit()

    @scene
    def 看账单_没截就从哪来回哪去():
        m = Mio(now=NOW, reader=[{'code': 5, 'after': 0.8}, {'code': 5}]); m.do('open add', 0.7, 'type 网', 0.3); m.press('截图'); same(m.state()['面板'], False, '先让开'); m.until('回来了', lambda s: s['面板']); s = m.state(); same((s['停在'], s['搜索'], s['在看']), (['add'], '网', False))
        m.do('close', 0.5, 'scan', 1.2); same(m.state()['面板'], False, '按快捷键来的，没截就算了'); m.quit()

    @scene
    def 看账单_拖进来():
        m = Mio(now=NOW, reader=[[bill('甲')], [bill('乙')]]); m.do('open', 0.7, 'drop C:\\图.png'); m.until('填好', at('add', 'new')); same(m.state()['草稿'], '甲 20 ')
        m.do('drop C:\\图.png', 1); same(m.state()['草稿'], '甲 20 ', '填到一半的不会被盖掉'); m.quit()

# 只有 Mac 才有的事，或者在这边另外考的
SKIP = (
    '正在存密码时退出', '退出时没删完的密码', '断开后马上退出',  # 凭据管理器一写就好，没有“还没存完就退出了”
    '选窗口时点了取消',  # 系统截图不说自己出没出错，没截到就当是不截了
    '真的认一张图',  # 系统自带的识别认得没那么准，拿 93 道题另外考
    '小进程不回话', '一直不回话',  # 要重试、等系统准备，是 Mac 上才有的
    '复制的是什么',  # 拿真的剪贴板考
    '系统通知_准点弹一条', '没开着时系统替弹', '睡醒时后备先弹了', '系统没收下', '锁屏和夜里后备', '等系统回话', '系统一声不吭', '退出时手上没送完', '后备换内容',  # Mac 的后备是预先排给通知中心的，这边是任务计划到点把 Mio 叫起来，拿真的任务考
    '没有屏幕时',  # Windows 总有一个屏幕
    '管理窗口往下滚',  # 滚动的那块本来就从标题下面开始
    '换个时区',  # 时区跟着系统，规则和 Mac 版逐题核对过
    '外面的程序来监听', '没存上的不写已保存', '减弱动态效果_摸小猫', '换花色_菜单栏',  # 要用这台 Mac 上的工具看
    '没开系统通知就引导', '在系统设置里一打开', '从没问过的', '更新后先说明再读密码', '弹过通知后图标', '菜单栏深浅一变',  # Mac 的许可、钥匙串和菜单栏
)

def scenes():
    source = (MAC / 'rehearse.py').read_text()
    for a, b in WORDS.items(): source = source.replace(a, b)
    head, rest = source.split('\n# ---- 看账单 ----\n'); mine, tail = rest.split('\n# ---- 许可 ----\n')
    for a, b in READING.items(): mine = mine.replace(a, b)
    source = head + '\n# ---- 看账单 ----\n' + mine + '\n# ---- 许可 ----\n' + tail
    space = {'WINDOWS': HERE.parent, 're': re, '__name__': 'rehearse', '__file__': str(MAC / 'rehearse.py')}; exec(compile(source, str(MAC / 'rehearse.py'), 'exec'), space)
    space.update(imports=imports, Mio=Mio, helpers=helpers, lines=lines, kill=kill); windows(space); return space

if __name__ == '__main__':
    space = scenes(); all = space['SCENES']; first = list(all).index('第一次连接_列出未读但不弹')
    picked = [(n, f) for i, (n, f) in enumerate(all.items()) if (any(a in n for a in sys.argv[1:]) if len(sys.argv) > 1 else i >= first) and not n.startswith(SKIP)]
    vm.running() or sys.exit('虚拟机没开'); vm.Lab.ps('Stop-Process -Name Mio -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 300'); sweep(); vm.Lab.put(str(EXE), AT + '\\Mio.exe')
    def show(item): r = space['run'](item); print(f'{"✘" if r[1] else "✓"} {r[0]}  {r[2]:.1f}s' + (f'\n    {r[1]}' if r[1] else ''), flush=True); return r
    with ThreadPoolExecutor(int(os.environ.get('MIO_HANDS', 4))) as pool: results = list(pool.map(show, picked))
    bad = sum(1 for r in results if r[1]); print(f'{len(results) - bad} 个通过，{bad} 个失败'); sys.exit(bad > 0)
