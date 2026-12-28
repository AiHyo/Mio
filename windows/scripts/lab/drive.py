"""在虚拟机里打开演练版的 Mio，用真的鼠标键盘去点，读回画面上有什么。"""
import datetime, json, os, queue, sys, threading, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); import vm

SCREEN = (1920, 1200)
EXE = Path(os.environ.get('CARGO_TARGET_DIR', Path.home() / 'Library/Developer/Mio/target')) / 'aarch64-pc-windows-gnullvm/release/Mio.exe'

DATA = 'C:\\mio\\data'

def sample(settings=None, extra=()):
    """样稿里的那几条订阅，配 2026-12-24 用"""
    cards = {'visa': ('visa', 'credit', '1234', ''), 'mc': ('mastercard', 'debit', '5678', '家里')}; ids = {k: f'00000000-0000-0000-0001-00000000000{i}' for i, k in enumerate(cards)}
    rows = [('Claude Pro', '20', 'USD', 'month', '2026-12-25', 'visa', 'AI', [1, 3]), ('YouTube Premium', '79.99', 'TRY', 'month', '2026-12-26', 'mc', '娱乐', [1, 3]), ('ChatGPT Plus', '20', 'USD', 'month', '2026-12-30', 'visa', 'AI', [1]),
            ('1Password', '35.88', 'USD', 'year', '2027-01-09', 'visa', '工具', [7, 3]), ('iCloud+', '9.99', 'USD', 'month', '2027-01-14', None, '工具', [1]), ('DMIT', '36.90', 'USD', 'quarter', '2027-01-18', 'mc', '服务器', [7, 3]), ('GitHub Copilot', '10', 'USD', 'month', '2027-01-21', 'visa', 'AI', [1]), *extra]
    cycles = {'month': (1, 'month'), 'quarter': (3, 'month'), 'half': (6, 'month'), 'year': (1, 'year'), 'week': (1, 'week')}; subs = []
    for i, (name, amount, currency, cycle, day, card, group, leads) in enumerate(rows):
        n, u = cycles[cycle]; s = dict(id=f'00000000-0000-0000-0000-0000000000{i:02}', name=name, amount=amount, currency=currency, cycle=dict(count=n, unit=u), anchor=day, leads=leads, group=group, trial=False)
        subs.append(s | ({'card': ids[card]} if card else {}))
    subs.append(dict(id='00000000-0000-0000-0000-000000000099', name='Adobe', amount='54.99', currency='USD', cycle=dict(count=1, unit='month'), anchor='2026-12-10', leads=[1], group='工具', trial=False, ended='2026-11-30'))
    return dict(version=2, subscriptions=subs, cards=[dict(id=ids[k], brand=b, kind=t, last4=n, group=g) for k, (b, t, n, g) in cards.items()], settings=settings or {})

def moment(text):
    """北京时间的某一刻，从 1970 年数起的秒数"""
    return int(datetime.datetime.fromisoformat(text + '+08:00').timestamp())

class Spot:
    def __init__(self, line):
        role, self.name, self.value, x, y, w, h, on, whole = line[5:].split('\t')
        self.role, (self.x, self.y, self.w, self.h) = role, map(float, (x, y, w, h)); self.on, self.whole = on == 'true', whole == 'true'
    center = property(lambda s: (s.x + s.w / 2, s.y + s.h / 2))
    def __repr__(self): return f"{self.role} {self.name!r}{' = ' + repr(self.value) if self.value else ''} @{self.x:.0f},{self.y:.0f} {self.w:.0f}×{self.h:.0f}{'' if self.on else ' 灰的'}{'' if self.whole else ' 露不全'}"

class Mio:
    home = DATA
    def __init__(self, *args, put=True, exe=EXE, at='C:\\mio\\Mio.exe', data=None, now='2026-12-24T11:45', env=()):
        """data 是开始时有的数据；None 接着用上次的，{} 是什么都没有"""
        self.q = vm.running() or sys.exit('虚拟机没开'); home = f'{DATA}-{time.time_ns()}' if data is not None else Mio.home; Mio.home = home
        if put:
            vm.Lab.ps('Stop-Process -Name Mio -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 300')  # 上一轮留下的占着文件，换不了
            vm.Lab.put(str(exe), at)
        if data: vm.Lab.put(json.dumps(data, ensure_ascii=False).encode(), home + '\\mio.json')
        self.p = vm.Lab.Program(f'MIO_HOME={home}', *([f'MIO_NOW={moment(now)}'] if now else []), *env, '--', at, *(args or ['--background'])); self.out = queue.Queue(); self.log = []
        threading.Thread(target=self._read, daemon=True).start()
    def _read(self):
        rest = ''
        try:
            while True:
                kind, data = self.p.read()
                if kind == 0: self.out.put(f'exit {data}'); return
                rest += data.decode('utf-8', 'replace')
                *lines, rest = rest.split('\n')
                for l in lines: self.log.append(l.strip()); self.out.put(l.strip())
        except (EOFError, OSError): self.out.put('gone')
    def say(self, line): self.p.write(line + '\n')
    def wait(self, start, limit=5):
        end = time.time() + limit
        while True:
            try: l = self.out.get(timeout=max(0.01, end - time.time()))
            except queue.Empty: raise SystemExit(f'没等到 {start}，最后几行：{self.log[-5:]}')
            if l.startswith('error') or l.startswith('exit') and start != 'exit': print('！！', l)
            if l.startswith(start): return l
    def ask(self, line, start, limit=5): self.say(line); return self.wait(start, limit)
    def tree(self):
        self.say('tree'); spots = []
        while (l := self.wait('', 5)) != 'end':
            if l.startswith('node '): spots.append(Spot(l))
        return spots
    def find(self, name, role=None):
        # 大框的名字里也含着里面的字，名字最短的才是要找的那个
        if all := [s for s in self.tree() if name in s.name and (role is None or s.role.startswith(role))]: return min(all, key=lambda s: len(s.name))
        raise SystemExit(f'画面上没有 {name}')
    def mem(self): return tuple(map(float, self.ask('mem', 'mem').split()[1:]))
    def move(self, x, y): self.q.move(x, y, SCREEN)
    def click(self, name, role=None, dx=0, which='left'):
        s = self.find(name, role)
        for _ in range(20):  # 还在滑的，等它停下来
            time.sleep(0.06); old, s = s, self.find(name, role)
            if s.center == old.center: break
        x, y = s.center; self.q.click(x + dx, y, SCREEN, which); return s
    def shot(self, file): self.q.shot(file)
    def quit(self): self.say('quit'); self.wait('exit', 8)

class Ear:
    """从外面听 Mio，和讲述人用的是同一套接口。命令：hear、now、press 名字、focus 名字、write 名字=字、under x y。news 是它主动说的"""
    def __init__(self):
        vm.Lab.put(str(EXE.parent / 'examples/ear.exe'), 'C:\\mio\\ear.exe'); self.news, self.out = [], queue.Queue()
        self.p = vm.Lab.Program('C:\\mio\\ear.exe'); threading.Thread(target=self._read, daemon=True).start(); self._until('ready')
    def _read(self):
        rest = b''
        try:
            while True:
                kind, data = self.p.read()
                if kind == 0: self.out.put('.'); return
                *lines, rest = (rest + data).split(b'\n')
                for l in lines: l = l.decode('utf-8', 'replace').rstrip(); (self.news.append if l.startswith('!') else self.out.put)(l)
        except (EOFError, OSError): self.out.put('.')
    def _until(self, mark): return list(iter(lambda: self.out.get(timeout=15), mark))
    def __call__(self, line): self.p.write(line + '\n'); return self._until('.')

def crop(file, x, y, w, h, to=None, zoom=1):
    os.system(f"sips -c {round(h)} {round(w)} --cropOffset {round(y)} {round(x)} '{file}' --out '{to or file}' >/dev/null" + (f" && sips -z {round(h * zoom)} {round(w * zoom)} '{to or file}' >/dev/null" if zoom != 1 else ''))
