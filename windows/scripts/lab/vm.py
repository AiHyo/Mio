#!/usr/bin/env python3
"""测试用的 Windows 虚拟机：装、开、关、截图、发真的鼠标键盘、传文件、启动程序。全程没有窗口，不占这台 Mac 的屏幕、鼠标和剪贴板。

  vm.py install          建一块空硬盘，自动装好 Windows（约二十分钟，中间不用管）
  vm.py start | stop     开机 | 正常关机
  vm.py shot 文件.png    截图
  vm.py run 程序 参数…   在桌面上开一个程序，等它结束，照样输出
  vm.py put 文件 去处 | get 文件 去处
"""
import json, os, shutil, socket, struct, subprocess, sys, threading, time
from pathlib import Path

DEV = Path(os.environ.get('MIO_DEV', Path.home() / 'Library/Developer/Mio')); HERE = Path(__file__).resolve().parent
VM = DEV / 'vm'; QEMU = next((DEV / 'qemu/root/qemu').iterdir()); ISO = DEV / 'downloads/windows/windows11-arm64-zh-cn.iso'; PORT = 7700


class Qmp:
    """和虚拟机的显示器、鼠标、键盘说话。"""
    one = None
    def __init__(self):
        self.s = socket.socket(socket.AF_UNIX); self.s.settimeout(30); here = os.getcwd(); os.chdir(VM)  # 套接字的路径不能太长
        try: self.s.connect('qmp.sock')
        finally: os.chdir(here)
        self.f = self.s.makefile('rw'); self.f.readline(); self('qmp_capabilities')

    def __call__(self, what, **args):
        self.f.write(json.dumps({'execute': what, 'arguments': args}) + '\n'); self.f.flush()
        while True:
            r = json.loads(self.f.readline())
            if 'return' in r: return r['return']
            if 'error' in r: raise RuntimeError(r['error']['desc'])

    def shot(self, path):
        try: self('screendump', filename=str(Path(path).resolve()), format='png', device='gpu', head=0)
        except RuntimeError: self('screendump', filename=str(Path(path).resolve()), format='png')
    def events(self, *e): self('input-send-event', events=list(e))
    def move(self, x, y, size): self.events(*({'type': 'abs', 'data': {'axis': a, 'value': round((v + 0.5) * 32767 / n)}} for a, v, n in (('x', x, size[0]), ('y', y, size[1]))))
    def button(self, down, which='left'): self.events({'type': 'btn', 'data': {'down': down, 'button': which}})
    def click(self, x, y, size, which='left', hold=0.04): self.move(x, y, size); time.sleep(0.05); self.button(True, which); time.sleep(hold); self.button(False, which)
    def wheel(self, up, times=1):
        for _ in range(times): self.button(True, 'wheel-up' if up else 'wheel-down'); self.button(False, 'wheel-up' if up else 'wheel-down')
    def key(self, *names, hold=60): self('send-key', keys=[{'type': 'qcode', 'data': n} for n in names], **{'hold-time': hold}); time.sleep(hold / 1000 + 0.03)

    PLAIN = {' ': 'spc', '-': 'minus', '=': 'equal', '.': 'dot', ',': 'comma', '/': 'slash', '\\': 'backslash', ';': 'semicolon', "'": 'apostrophe', '[': 'bracket_left', ']': 'bracket_right', '`': 'grave_accent', '\n': 'ret', '\t': 'tab'}
    UPPER = dict(zip('!@#$%^&*()_+{}|:"<>?~', ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0', 'minus', 'equal', 'bracket_left', 'bracket_right', 'backslash', 'semicolon', 'apostrophe', 'comma', 'dot', 'slash', 'grave_accent']))
    def type(self, text):
        for c in text:
            if c in self.UPPER or c.isupper(): self.key('shift', self.UPPER.get(c, c.lower()), hold=30)
            else: self.key(self.PLAIN.get(c, c), hold=30)


class Lab:
    """里面那个小工具（lab/）：在桌面上开程序，两头接上。"""
    door = threading.Lock()
    @staticmethod
    def dial(*parts, wait=10):
        with Lab.door: s = socket.create_connection(('127.0.0.1', PORT), wait); time.sleep(0.03)  # 一下子来好几个，虚拟机的网卡会掐掉几个
        s.settimeout(None); s.sendall('\t'.join(parts).encode() + b'\n'); return s
    @staticmethod
    def line(s):
        out = b''
        while not out.endswith(b'\n'):
            b = s.recv(1)
            if not b: break
            out += b
        out = out.decode().strip()
        if out.startswith('error') or not out: raise RuntimeError(out or '没有回话')
        return out
    @staticmethod
    def exact(s, n):
        out = b''
        while len(out) < n:
            b = s.recv(n - len(out))
            if not b: raise EOFError
            out += b
        return out
    @classmethod
    def put(cls, data, to):
        data = data if isinstance(data, bytes) else Path(data).read_bytes(); s = cls.dial('put', to, str(len(data))); s.sendall(data); cls.line(s); s.close()
    @classmethod
    def get(cls, path): s = cls.dial('get', path); n = int(cls.line(s)); data = cls.exact(s, n); s.close(); return data
    @classmethod
    def leave(cls, *args): s = cls.dial('leave', *args); pid = int(cls.line(s)); s.close(); return pid

    class Program:
        def __init__(self, *args): self.s = Lab.dial('run', *args); self.code = None
        def write(self, text): self.s.sendall(text.encode())
        def read(self):
            """下一段输出：(1 或 2, 内容)；结束了是 (0, 结束码)"""
            kind, n = struct.unpack('<BI', Lab.exact(self.s, 5)); data = Lab.exact(self.s, n)
            if kind == 0: self.code = struct.unpack('<i', data)[0]; return 0, self.code
            return kind, data
        def close(self): self.s.close()

    @classmethod
    def run(cls, *args, wait=120):
        p = cls.Program(*args); p.s.settimeout(wait); out = b''
        while True:
            kind, data = p.read()
            if kind == 0: p.close(); return data, out
            out += data
    @classmethod
    def ps(cls, script, wait=120): return cls.run('powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', '[Console]::OutputEncoding=[Text.Encoding]::UTF8;' + script, wait=wait)[1].decode('utf-8', 'replace').strip()


def running():
    """虚拟机只接一条线，一个脚本里大家共用"""
    try:
        Qmp.one = Qmp.one or Qmp(); Qmp.one('query-status')
        return Qmp.one
    except (OSError, ValueError): Qmp.one = None

def boot(*extra):
    if running(): raise SystemExit('已经开着')
    fw = QEMU / 'share/qemu'; log = open(VM / 'qemu.log', 'a')
    cmd = [QEMU / 'bin/qemu-system-aarch64', '-name', 'mio-test', '-M', 'virt,gic-version=3', '-accel', 'hvf', '-cpu', 'host', '-smp', '4', '-m', '6G',
           '-drive', f'if=pflash,format=raw,readonly=on,file={fw}/edk2-aarch64-code.fd', '-drive', f'if=pflash,format=raw,file={VM}/vars.fd',
           '-device', 'qemu-xhci', '-device', 'usb-kbd', '-device', 'usb-tablet', '-device', 'ramfb', '-device', 'virtio-gpu-pci,id=gpu,xres=1920,yres=1200',
           '-drive', f'if=none,id=disk,file={VM}/disk.qcow2,format=qcow2,discard=unmap,detect-zeroes=unmap', '-device', 'nvme,drive=disk,serial=mio,bootindex=0',
           '-netdev', f'user,id=net,hostfwd=tcp:127.0.0.1:{PORT}-:7700', '-device', 'virtio-net-pci,netdev=net', '-rtc', 'base=localtime',
           '-display', 'none', '-monitor', 'none', '-serial', 'none', '-qmp', 'unix:qmp.sock,server=on,wait=off', *extra]
    p = subprocess.Popen([str(c) for c in cmd], cwd=VM, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    for _ in range(50):
        time.sleep(0.2)
        if p.poll() is not None: raise SystemExit('没开起来：' + (VM / 'qemu.log').read_text()[-800:])
        if q := running(): return q
    raise SystemExit('没有回话')

def usb(name, file): return '-drive', f'if=none,id={name},file={file},media=cdrom,readonly=on', '-device', f'usb-storage,drive={name},id=usb-{name}' + (',bootindex=1' if name == 'cd' else '')

def awake(limit):
    end = time.time() + limit
    while time.time() < end:
        try:
            if Lab.run('cmd', '/c', 'echo ok', wait=20)[1].strip() == b'ok': return True
        except (OSError, EOFError, RuntimeError): time.sleep(3)
    return False

def install(index='3'):
    if (VM / 'disk.qcow2').exists(): raise SystemExit(f'已经有一块硬盘了：{VM}/disk.qcow2')
    VM.mkdir(parents=True, exist_ok=True); shutil.copy(QEMU / 'share/qemu/edk2-aarch64-vars.fd', VM / 'vars.fd')
    subprocess.run([QEMU / 'bin/qemu-img', 'create', '-q', '-f', 'qcow2', VM / 'disk.qcow2', '80G'], check=True)
    cfg = VM / f'config-{int(time.time())}'; cfg.mkdir(); (cfg / 'autounattend.xml').write_text((HERE / 'autounattend.xml').read_text().replace('@INDEX@', index))
    (cfg / 'first.cmd').write_bytes((HERE / 'first.cmd').read_text().replace('\n', '\r\n').encode()); shutil.copytree(DEV / 'downloads/drivers/picked', cfg / 'drivers', ignore=shutil.ignore_patterns('*.pdb'))
    shutil.copy(DEV / 'target/aarch64-pc-windows-gnullvm/release/mio-lab.exe', cfg)
    subprocess.run(['hdiutil', 'makehybrid', '-quiet', '-iso', '-joliet', '-default-volume-name', 'MIOCFG', '-o', VM / f'{cfg.name}.iso', cfg], check=True)
    q = boot(*usb('cd', ISO), *usb('cfg', VM / f'{cfg.name}.iso'))
    for _ in range(40): q.key('ret'); time.sleep(0.4)  # “按任意键从光盘启动”
    print('开始装了')

def start():
    q = boot(); print('醒了' if awake(180) else '没等到里面的小工具'); return q

def stop():
    q = running()
    if not q: return print('本来就关着')
    try: Lab.run('shutdown', '/s', '/t', '0', wait=20)
    except (OSError, EOFError, RuntimeError): q('system_powerdown')
    for _ in range(120):
        time.sleep(1)
        if not running(): return print('关好了')
    print('还没关掉')

if __name__ == '__main__':
    what, args = sys.argv[1] if len(sys.argv) > 1 else '', sys.argv[2:]
    if what == 'install': install(*args)
    elif what == 'start': start()
    elif what == 'stop': stop()
    elif what == 'wait': print('醒了' if awake(int(args[0])) else '没等到')
    elif what == 'shot': Qmp().shot(args[0])
    elif what == 'run': code, out = Lab.run(*args); sys.stdout.write(out.decode('utf-8', 'replace')); sys.exit(code)
    elif what == 'ps': print(Lab.ps(args[0]))
    elif what == 'put': Lab.put(*args)
    elif what == 'get': Path(args[1]).write_bytes(Lab.get(args[0]))
    else: sys.exit(__doc__)
