"""在虚拟机里打开演练版的 Mio，用真的鼠标键盘去点，读回画面上有什么。"""
import os, queue, sys, threading, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); import vm

SCREEN = (1920, 1200)
EXE = Path(os.environ.get('CARGO_TARGET_DIR', Path.home() / 'Library/Developer/Mio/target')) / 'aarch64-pc-windows-gnullvm/release/Mio.exe'

class Spot:
    def __init__(self, line):
        role, self.name, self.value, x, y, w, h, on, whole = line[5:].split('\t')
        self.role, (self.x, self.y, self.w, self.h) = role, map(float, (x, y, w, h)); self.on, self.whole = on == 'true', whole == 'true'
    center = property(lambda s: (s.x + s.w / 2, s.y + s.h / 2))
    def __repr__(self): return f"{self.role} {self.name!r}{' = ' + repr(self.value) if self.value else ''} @{self.x:.0f},{self.y:.0f} {self.w:.0f}×{self.h:.0f}{'' if self.on else ' 灰的'}{'' if self.whole else ' 露不全'}"

class Mio:
    def __init__(self, *args, put=True, exe=EXE, at='C:\\mio\\Mio.exe'):
        self.q = vm.running() or sys.exit('虚拟机没开')
        if put: vm.Lab.put(str(exe), at)
        self.p = vm.Lab.Program(at, *args); self.out = queue.Queue(); self.log = []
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
        for s in self.tree():
            if name in s.name and (role is None or s.role.startswith(role)): return s
        raise SystemExit(f'画面上没有 {name}')
    def mem(self): return tuple(map(float, self.ask('mem', 'mem').split()[1:]))
    def move(self, x, y): self.q.move(x, y, SCREEN)
    def click(self, name, role=None, dx=0, which='left'):
        s = self.find(name, role); x, y = s.center; self.q.click(x + dx, y, SCREEN, which); return s
    def shot(self, file): self.q.shot(file)
    def quit(self): self.say('quit'); self.wait('exit', 8)

def crop(file, x, y, w, h, to=None, zoom=1):
    os.system(f"sips -c {round(h)} {round(w)} --cropOffset {round(y)} {round(x)} '{file}' --out '{to or file}' >/dev/null" + (f" && sips -z {round(h * zoom)} {round(w * zoom)} '{to or file}' >/dev/null" if zoom != 1 else ''))
