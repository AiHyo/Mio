#!/usr/bin/env python3
"""真的更新一遍：开着旧版，从本机的假下载站拿新版，看它换好、自己再打开；再试几种做了手脚的，都不能换。约半分钟。
先运行 scripts/build.sh check。用的是临时的标识、密钥和数据，不碰正在用的 Mio。"""
import base64, functools, http.server, os, plistlib, shutil, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent; D = Path(tempfile.mkdtemp(prefix='mio-update-')).resolve(); WEB = D / 'web'; WEB.mkdir()

def key(name):
    f = D / name; out = subprocess.run(['openssl', 'genpkey', '-algorithm', 'ed25519', '-outform', 'DER'], capture_output=True, check=True).stdout
    f.write_text(base64.b64encode(out[-32:]).decode())
    pem = subprocess.run(['openssl', 'pkey', '-inform', 'DER', '-pubout', '-outform', 'DER'], input=out, capture_output=True, check=True).stdout
    return f, base64.b64encode(pem[-32:]).decode()

class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a): pass
site = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Quiet, directory=WEB)); threading.Thread(target=site.serve_forever, daemon=True).start(); URL = f'http://127.0.0.1:{site.server_port}'
GOOD, PUBLIC = key('good'); BAD, _ = key('bad')

def app(folder, name, version, build):
    a = D / folder / 'Mio.app'; subprocess.run(['ditto', ROOT / 'build/Mio-check.app', a], check=True); home = D / f'home-{name}'; home.mkdir(exist_ok=True)
    p = a / 'Contents/Info.plist'; i = plistlib.loads(p.read_bytes())
    i.update(CFBundleIdentifier=f'io.github.aihyo.Mio.try.{name}', CFBundleShortVersionString=version, CFBundleVersion=build, SUPublicEDKey=PUBLIC, NSAppTransportSecurity={'NSAllowsLocalNetworking': True})
    i['LSEnvironment'] |= {'MIO_REHEARSE': 'quiet', 'MIO_HOME': str(home), 'MIO_STAY': '1'}
    p.write_bytes(plistlib.dumps(i)); subprocess.run(['codesign', '--force', '--sign', '-', '--options', 'runtime', a], check=True, capture_output=True); return a

def pids(a): return subprocess.run(['pgrep', '-f', f'^{a}/Contents/MacOS/Mio$'], capture_output=True, text=True).stdout.split()
def version(a): return plistlib.loads((a / 'Contents/Info.plist').read_bytes())['CFBundleShortVersionString']
def tool(a, what, feed): return subprocess.run([a / 'Contents/MacOS/MioUpdate', what], env={**os.environ, 'MIO_FEED': f'{URL}/{feed}'}, capture_output=True, text=True, timeout=60).stdout.split('\n')[:-1]

def pack(name, build='99', signer=GOOD, feeder=GOOD, spoil=None):
    """做一份新版和它的清单。spoil 是签完名再动手脚"""
    new = app(f'new-{name}', name, '9.9', build); z = WEB / f'{name}.dmg'; x = WEB / f'{name}.xml'
    subprocess.run(['hdiutil', 'create', '-quiet', '-fs', 'APFS', '-format', 'ULFO', '-srcfolder', new.parent, z], check=True)
    subprocess.run([ROOT / 'scripts/appcast.sh', z, '9.9', build, f'{URL}/{name}.dmg', signer, x], check=True, capture_output=True)
    if feeder != signer:
        t = x.read_text(); x.write_text(t[t.index('<rss'):t.index('<!-- sparkle-signatures')]); s = next((ROOT / '.build').glob('**/Sparkle/bin/sign_update')); subprocess.run([s, '--ed-key-file', feeder, x], check=True, capture_output=True)
    if spoil: spoil(z, x)
    return f'{name}.xml'

def flip(z, x): b = bytearray(z.read_bytes()); b[len(b) // 2] ^= 1; z.write_bytes(b)
def reword(z, x): x.write_text(x.read_text().replace('9.9', '9.8', 1))
CASES = {'改过安装包': dict(spoil=flip), '改过清单': dict(spoil=reword), '别人签的安装包': dict(signer=BAD, feeder=GOOD), '全是别人签的': dict(signer=BAD, feeder=BAD), '比现在还旧': dict(build='1')}

def refuse(n, title, kw):
    name = f'bad{n}'; old = app(f'old-{name}', name, '1.0', '50'); got = tool(old, 'install', pack(name, **kw))
    ok = version(old) == '1.0' and got[-1] == ('none' if title == '比现在还旧' else got[-1]) and got[-1].split()[0] in ('fail', 'none') and 'installing' not in got
    return ok, f'{title}：{got[-1]}'

def good():
    old = app('old-good', 'good', '1.0', '50'); feed = pack('good'); said = tool(old, 'check', feed)
    if said != ['found 9.9']: return False, f'没看到新版 {said}'
    i = plistlib.loads((old / 'Contents/Info.plist').read_bytes())['LSEnvironment']; p = subprocess.Popen([old / 'Contents/MacOS/Mio'], env={**os.environ, **i, 'MIO_FEED': f'{URL}/{feed}'}, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, text=True); time.sleep(1); before = pids(old)
    if before != [str(p.pid)]: return False, f'旧版没开起来 {before}'
    p.stdin.write('update\n'); p.stdin.flush(); end = time.time() + 20
    while time.time() < end and not (p.poll() is not None and version(old) == '9.9' and pids(old) and pids(old) != before): time.sleep(0.2)
    time.sleep(1.5); after = pids(old); told = not (D / 'home-good/updating.txt').exists(); sound = subprocess.run(['codesign', '--verify', '--deep', '--strict', old]).returncode == 0; again = tool(old, 'check', feed)
    for x in after: subprocess.run(['kill', x])
    return version(old) == '9.9' and len(after) == 1 and after != before and sound and told and p.returncode == 0 and again == ['none'], f'更新后 {version(old)}，进程 {before} → {after}，签名{"完好" if sound else "坏了"}，再查 {again}'

if __name__ == '__main__':
    with ThreadPoolExecutor(6) as pool: jobs = [('更新', pool.submit(good))] + [(t, pool.submit(refuse, n, t, k)) for n, (t, k) in enumerate(CASES.items())]
    bad = 0
    for t, j in jobs:
        try: ok, text = j.result()
        except Exception as e: ok, text = False, f'{t}：{e!r}'
        bad += not ok; print('✓' if ok else '✘', text)
    sys.exit(bool(bad))
