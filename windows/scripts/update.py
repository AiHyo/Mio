#!/usr/bin/env python3
"""真的更新一遍。本机开一个假 GitHub，虚拟机里的 Mio 去查、去下载、去换。用法：scripts/update.py <旧的演练版> <新的演练版> <一开就倒的程序>"""
import http.server, json, subprocess, sys, tempfile, threading, time
from pathlib import Path
HERE = Path(__file__).resolve().parent; sys.path[:0] = [str(HERE), str(HERE / 'lab')]
import drive, vm
from sign import SSL, sign

OLD, NEW, BAD = map(Path, sys.argv[1:4]); ROOM = Path(tempfile.mkdtemp(prefix='mio-update-')); LAB = 'C:\\mio\\update'
FEED = '/github.com/AiHyo/Mio/releases/latest/download/mio-windows.json'; SHELF = 'https://github.com/AiHyo/Mio/releases/download/v9/'

def key(name):
    p = ROOM / name; subprocess.run([SSL, 'ecparam', '-name', 'prime256v1', '-genkey', '-noout', '-out', p], check=True); return p
def public(p): return subprocess.run([SSL, 'ec', '-in', p, '-pubout', '-outform', 'DER'], capture_output=True, check=True).stdout[-64:].hex()
OURS, OTHER = key('ours'), key('other')

class Hub(http.server.BaseHTTPRequestHandler):
    """真的 GitHub 也是先转去另一个网站再给文件"""
    pages, asked = {}, []
    def do_GET(self):
        Hub.asked.append(self.path); page = Hub.pages.get(self.path)
        if page is None: self.send_error(404); return
        if isinstance(page, str): self.send_response(302); self.send_header('Location', page); self.send_header('Content-Length', '0'); self.end_headers(); return
        data, slow = page if isinstance(page, tuple) else (page, 0); self.send_response(200); self.send_header('Content-Length', str(len(data))); self.end_headers()
        try:
            for i in range(0, len(data), 65536): self.wfile.write(data[i:i + 65536]); time.sleep(slow)
        except OSError: pass
    def log_message(self, *a): pass
hub = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Hub); threading.Thread(target=hub.serve_forever, daemon=True).start()
ENV = [f'MIO_PICS=10.0.2.2:{hub.server_address[1]}', f'MIO_KEY={public(OURS)}']

def shelf(exe=NEW, version='0.2.0', by=OURS, url=SHELF + 'Mio.exe', give=None, sheet=lambda s: s, slow=0, host='objects.githubusercontent.com'):
    """摆好一次发布"""
    data = Path(exe).read_bytes(); to = ROOM / 'sheet.json'; sign(exe, version, url, by, to); Hub.asked.clear()
    Hub.pages = {FEED: 'https://github.com/x/sheet', '/github.com/x/sheet': sheet(to.read_text()).encode(), '/' + url[8:]: f'https://{host}/Mio.exe', f'/{host}/Mio.exe': (data if give is None else give(data), slow)}

def lab(*words): return vm.Lab.run(*words, wait=90)[1].decode('utf-8', 'replace').split('\n')
def ask(*args, env=ENV): return [l.strip() for l in lab(*env, '--', LAB + '\\Mio.exe', '--update', *args) if l.strip()]
def files(): return sorted(vm.Lab.ps(f"Get-ChildItem '{LAB}' | % {{ $_.Name + '=' + $_.Length }}").split())
def same(got, want, what): print(('✓ ' if got == want else '✘ ') + what + ('' if got == want else f'\n    应该是 {want}\n    实际是 {got}')); FAILS.append(what) if got != want else None
def size(p): return Path(p).stat().st_size
FAILS = []

def put(exe): vm.Lab.ps('Stop-Process -Name Mio -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 400'); vm.Lab.put(str(exe), LAB + '\\Mio.exe')

def checks():
    put(OLD); swap = lambda a, b: lambda s: s.replace(a, b)
    shelf(); same(ask('check'), ['found 0.2.0'], '有新版')
    shelf(by=OTHER); same(ask('check'), ['fail 4005'], '别人的钥匙签的')
    shelf(sheet=swap('0.2.0', '0.3.0')); same(ask('check'), ['fail 4005'], '签完以后改过版本号')
    shelf(sheet=lambda s: '{}'); same(ask('check'), ['fail 4005'], '清单不成样子')
    shelf(sheet=lambda s: s + ' ' * 70000); same(ask('check')[0][:4], 'fail', '清单大得离谱')
    shelf(version='0.1.0'); same(ask('check'), ['none'], '就是现在这一版')
    shelf(version='0.0.9'); same(ask('check'), ['none'], '比现在的还旧')
    shelf(url='https://example.com/Mio.exe'); same(ask('check'), ['fail 4005'], '下载网址不在自己的发布页')
    Hub.pages = {}; same(ask('check'), ['none'], '这次发布里没有 Windows 版')
    shelf(); Hub.pages[FEED] = 'https://example.com/sheet'; Hub.pages['/example.com/sheet'] = Hub.pages['/github.com/x/sheet']; same((ask('check'), '/example.com/sheet' in Hub.asked), (['fail 2001'], False), '被转去别的网站，不跟过去')
    same(ask('check', env=['MIO_PICS=10.0.2.2:9', ENV[1]]), ['fail 2001'], '连不上')

def refusals():
    put(OLD); before = [f'Mio.exe={size(OLD)}']; boss = vm.Lab.ps('(Get-Process explorer)[0].Id').strip(); last = lambda who=boss: ask('install', who)[-1]
    shelf(give=lambda d: d[:5000] + bytes([d[5000] ^ 1]) + d[5001:]); same((last(), files()), ('fail 4005', before), '安装包改过一个字节')
    shelf(give=lambda d: d[:-1000]); same((last(), files()), ('fail 4005', before), '安装包少一截')
    shelf(give=lambda d: d + b'0' * 1000); same((last()[:4], files()), ('fail', before), '安装包多一截')
    shelf(host='example.com'); same((last(), files(), any('example.com' in a for a in Hub.asked)), ('fail 2001', before, False), '安装包被转去别的网站')
    shelf(); same((last('0'), files(), fetched()), ('fail 4005', before, False), 'Mio 已经走了，就不下载')
    p = vm.Lab.Program(*ENV, '--', LAB + '\\Mio.exe', '--update', 'install', boss); p.s.settimeout(60); out = b''
    while b'installing' not in out: out += p.read()[1]
    time.sleep(1); ready = files(); p.close(); time.sleep(2); same((ready, files()), ([*before, f'Mio.new.exe={size(NEW)}'], before), 'Mio 没点头，下载好了也不换；它走了，就收拾干净')
    vm.Lab.ps(f"icacls '{LAB}' /deny 'mio:(WD,AD)' | Out-Null"); shelf(); got = last(); vm.Lab.ps(f"icacls '{LAB}' /remove:d mio | Out-Null"); same((got, files()), ('fail 1005', before), '文件夹不让改')

def version(): return vm.Lab.ps(f"(Get-Process Mio -ErrorAction SilentlyContinue | ? {{$_.Path -eq '{LAB}\\Mio.exe'}} | % {{ $_.MainModule.FileVersionInfo.FileVersion }}) -join ','").strip()
def start(): put(OLD); m = drive.Mio(put=False, at=LAB + '\\Mio.exe', data=drive.sample(), now='2026-12-24T11:45', env=ENV); time.sleep(2.5); return m
def text(home): return vm.Lab.ps(f"Test-Path '{home}\\updating.txt'").strip()

def fetched(): return any(a.endswith('.com/Mio.exe') for a in Hub.asked)
def until(want, limit=25):
    """换好要几秒，等到了就往下走"""
    end = time.time() + limit
    while version() != want and time.time() < end: time.sleep(.5)
    return version()

def renews():
    shelf(slow=0.02); m = start(); home = drive.Mio.home; m.say('open'); time.sleep(3); m.shot(ROOM / 'found.png'); m.click('更新', 'Button'); time.sleep(.6); m.shot(ROOM / 'going.png'); same((until('0.2.0'), fetched()), ('0.2.0', True), '换上新版，自己重新打开')
    time.sleep(1.5); m.shot(ROOM / 'landed.png'); same(text(home), 'False', '说过一声就不再说'); time.sleep(5); same(files(), [f'Mio.exe={size(NEW)}'], '旧的收拾掉了')
    shelf(BAD); m = start(); home = drive.Mio.home; m.say('open'); time.sleep(3); m.click('更新', 'Button'); m.wait('exit', 20); same((until('0.1.0'), fetched()), ('0.1.0', True), '新版一开就倒，换回旧版')
    time.sleep(1.5); m.shot(ROOM / 'back.png'); same(text(home), 'False', '也说过一声'); time.sleep(5); same(files(), [f'Mio.exe={size(OLD)}'], '没用的也收拾掉了')
    shelf(slow=0.3); m = start(); home = drive.Mio.home; m.say('open'); time.sleep(3); m.click('更新', 'Button'); time.sleep(2); m.shot(ROOM / 'half.png'); m.quit(); time.sleep(1.5); same((version(), text(home), fetched()), ('', 'False', True), '下载到一半退出，就不更新了')
    m = drive.Mio(put=False, at=LAB + '\\Mio.exe', data=drive.sample(), env=ENV); time.sleep(7); same((version(), files()), ('0.1.0', [f'Mio.exe={size(OLD)}']), '再打开还是原来那份，没留下半截的'); m.quit()

if not vm.running(): sys.exit('虚拟机没开')
for part in sys.argv[4:] or ['checks', 'refusals', 'renews']: globals()[part]()
print('截图在', ROOM); sys.exit(f'{len(FAILS)} 样不对' if FAILS else 0)
