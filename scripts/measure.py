#!/usr/bin/env python3
"""量一遍 Mio 的系统占用，约两分钟。超出预算就报错，改完代码跑一次就知道有没有变重。

    scripts/measure.py            先编译再量
    scripts/measure.py --quick    直接量上次编译的
    scripts/measure.py --long 30  开着 30 分钟，每分钟记一次，看会不会越用越多（不编译）

大小量的是正式版，其余量的是和它同样优化、能照剧本演的版本：12 个订阅、3 张卡，连着本机的假 Gmail，40 封邮件。
测试窗口被别的窗口完全盖住时，系统不真的画，指令数少一半，内存少 10 MB 左右。量完会说这次是哪一种，露着的才和平时用一样。
刚连上邮箱的头半分钟要多找两遍新邮件，“空闲”量的是那之后。
"""
import ctypes, json, os, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from datetime import date, timedelta
from pathlib import Path
from threading import Barrier

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import rehearse
from gmail import Gmail
from pictures import Pictures

# 项目：(预算, 单位, 说明)
BUDGET = {
    '安装大小': (6, 'MB'), '启动到能用': (600, '毫秒'), '启动后内存': (14, 'MB'), '用过之后的内存': (25, 'MB'), '再开关 20 次多占': (2, 'MB'), '面板开着时内存': (36, 'MB'), '管理窗口关掉后内存': (42, 'MB'),
    '第一次点开': (200, '毫秒'), '之后点开': (100, '毫秒'), '点开一封信': (100, '毫秒'), '再看 20 封信多占': (2, 'MB'), '看一封长信': (5000, '百万条指令'), '信里的图全部出来': (400, '毫秒'), '看着图时内存': (60, 'MB'), '看完图多占': (2, 'MB'), '空闲处理器': (0.01, '%'), '空闲唤醒': (0.2, '次/秒'), '面板开着不动时处理器': (1, '%'), '收一封邮件并弹卡片': (1000, '百万条指令'), '看一张账单截图': (1500, '毫秒'), '看完截图多占': (3, 'MB'),
}


class Usage(ctypes.Structure):
    """系统记的账：处理器时间、唤醒次数、内存、执行了多少条指令"""
    _fields_ = [('uuid', ctypes.c_uint8 * 16)] + [(n, ctypes.c_uint64) for n in 'user system idle_wake wake pagein wired resident footprint start exit child_user child_system child_idle child_wake child_pagein child_elapsed read written'.split()] + [('skip', ctypes.c_uint64 * 11), ('instructions', ctypes.c_uint64), ('rest', ctypes.c_uint64 * 28)]


libproc = ctypes.CDLL('/usr/lib/libproc.dylib')
base = (ctypes.c_uint32 * 2)(); ctypes.CDLL(None).mach_timebase_info(base); TICK = base[0] / base[1] / 1e9


def usage(pid):
    u = Usage()
    assert libproc.proc_pid_rusage(pid, 4, ctypes.byref(u)) == 0
    return {'cpu': (u.user + u.system) * TICK, 'wake': u.idle_wake + u.wake, 'mem': u.footprint / 1048576, 'work': u.instructions / 1e6}


def start():
    """开一份装着日常数据的 Mio。返回它、它的邮箱、启动用了多少毫秒"""
    g = Gmail(); page = '<style>.x{color:#333}</style>' + ''.join(f'<table style="width:600px"><tr><td style="padding:12px;font-family:Arial,sans-serif;font-size:15px"><h3>第 {k} 条</h3><p style="margin:0">这周更新了三个地方，<a href="https://example.com/{k}">点这里</a>看细节。</p></td></tr></table>' for k in range(40))
    for i in range(40): g.put(f'发件人{i % 9} <{i % 9}@example.com>', f'第 {i} 封邮件的标题', '正文的第一行，写得稍微长一点，和平时收到的差不多。', page, age=(40 - i) * 3600, seen=i % 3 == 0)
    today = date.today(); names = ['Claude Pro', 'ChatGPT Plus', 'iCloud+', 'YouTube Premium', 'GitHub Copilot', '1Password', 'DMIT', 'Netflix', 'Spotify', '健身房', 'Notion', '域名']
    day = lambda i: (today + timedelta(1 + i * 5)).isoformat(); subs = [rehearse.sub(n, day(i), group=['AI', '服务器', ''][i % 3], card=['招行 Visa 信用卡 1234', '工行 万事达 5678', 'PayPal', ''][i % 4], **rehearse.told(day(i), today.isoformat())) for i, n in enumerate(names)]
    home = tempfile.mkdtemp(prefix='mio-')
    Path(home, 'mio.json').write_text(json.dumps({'subscriptions': subs, 'settings': {'theme': 'light', 'mailAccount': 'me@example.com', 'quiet': False}}))
    t = time.time(); m = rehearse.Mio(home=home, gmail=g, wait=0); m.do('state'); took = (time.time() - t) * 1000
    m.until('连上', lambda s: s['邮箱'] == 'live'); return m, g, took


def grow(pid, step):
    """这件事反复做，内存会不会一直涨。系统记的数偶尔会自己跳三五 MB，跳过就不再动，有时正好跨在两轮中间，所以做三轮，每轮都涨才是真的涨"""
    mem = [usage(pid)['mem']]
    for _ in range(3): step(); mem.append(usage(pid)['mem'])
    return min(b - a for a, b in zip(mem, mem[1:]))


def over(pid, seconds):
    """这几秒里平均用了多少处理器（%），一秒醒几次"""
    a = usage(pid); time.sleep(seconds); b = usage(pid)
    return (b['cpu'] - a['cpu']) / seconds * 100, (b['wake'] - a['wake']) / seconds


def idle():
    """等连接后的补查都做完，再看平时挂着的样子。看两段，取小的：有人在用电脑时，别的应用偶尔会来敲一下门"""
    m, _, _ = start(); time.sleep(36); two = [over(m.p.pid, 12) for _ in range(2)]; m.quit(); return [min(x) for x in zip(*two)]


def letter():
    """点开一封很长的信。列表里只有这一封，面板要从矮长到高，这样最费"""
    g = Gmail(); g.put(subject='条款有变', html='<h2>条款</h2>' + ''.join(f'<h3>{i}. Section</h3><p>' + 'We may change this service from time to time and will tell you before we do. ' * 5 + f'<a href="https://example.com/{i}">more</a></p><ul><li>one</li><li>two</li></ul><table><tr><td>项目</td><td>$ {i}.00</td></tr></table>' for i in range(120)))
    m = rehearse.linked(g); m.do('open mail', 1, 'read 0', 1.2, 'back', 0.6); a = usage(m.p.pid); m.do('read 0', 1.2); b = usage(m.p.pid); m.quit(); return b['work'] - a['work']


def posters():
    """一封接一封地看全是图的信，每封 8 张大图：图多久出来，看着时占多少，收起面板后还多多少。
    旁边开一个照着做、信里只有字的。系统记的内存偶尔自己跳三五 MB，几个程序一起跳，两边一减就不算在图头上"""
    w, plain, gate = Pictures(), '<p>只有字。</p>' * 30, Barrier(2); [w.put(f'cdn.example.com/{i}.png', 1200, 1400, (i * 20, 90, 200), heavy=150_000) for i in range(8)]
    def run(art):
        g = Gmail(); [g.put(subject=f'第 {k} 封', html='<br>'.join(f'<img src="https://cdn.example.com/{i}.png" width=600>' for i in range(8)) if art else plain, age=9) for k in range(8)]; g.put(subject='没有图的', html=plain)
        m = rehearse.drawn(g, w); m.do('open mail', 1, 'read 0', 1, 'back', 0.4, 'close', 1.6); gate.wait(60); first, times, mem = usage(m.p.pid)['mem'], [], []
        for _ in range(2):
            m.do('open mail', 0.8)
            for i in range(1, 9): t = time.time(); m.do(f'read {i}'); art and rehearse.art(m, *['356×415'] * 8); times.append((time.time() - t) * 1000); m.do(0.3); mem.append(usage(m.p.pid)['mem']); m.do('back', 0.35)
            m.do('close', 1.6)
        gate.wait(60); left = usage(m.p.pid)['mem'] - first; assert not rehearse.helpers(m), '取图的小进程没有退出'; m.quit(); return sorted(times)[8], max(mem), left
    with ThreadPoolExecutor() as pool: (shown, most, left), (_, _, usual) = pool.map(run, (True, False))
    return shown, most, left - usual


def long(minutes):
    """像平时那样挂着：每 5 分钟来一封邮件、打开一次面板，其余时间不碰"""
    m, g, _ = start(); m.do(3); pid = m.p.pid; print('分钟    处理器%   唤醒/秒   内存MB', flush=True)
    for i in range(1, minutes + 1):
        busy = i % 5 == 0
        if busy: g.put(f'发件人 <{i}@example.com>', f'第 {i} 分钟的邮件'); m.do(4, 'open', 1, 'tab mail', 0.5, 'close')
        cpu, wake = over(pid, 60 - 5.6 * busy); print(f'{i:4d}   {cpu:7.3f}   {wake:7.2f}   {usage(pid)["mem"]:7.2f}{"   来邮件，开过面板" if busy else ""}', flush=True)
    m.quit()


def main():
    app = ROOT / 'build/Mio-check.app'; rehearse.APP = app / 'Contents/MacOS/Mio'
    if '--long' in sys.argv: return long(int(sys.argv[-1]))
    if '--quick' not in sys.argv:
        # 正式版也编一遍：大小以它为准，也免得只有演练版能编过
        for p in [subprocess.Popen([ROOT / 'scripts/build.sh', kind], stdout=subprocess.DEVNULL) for kind in ('check', 'release')]:
            if p.wait(): sys.exit('没有编译成功')
    got = {'安装大小': sum(f.stat().st_size for f in (ROOT / 'build/Mio.app').rglob('*') if f.is_file() and not f.is_symlink()) / 1e6}

    # 刚编译完第一次运行，系统要先检查签名，不算数
    warm = rehearse.Mio(wait=0); warm.do('state'); warm.quit(); subprocess.run([app / 'Contents/MacOS/MioPic'], stdin=subprocess.DEVNULL)
    bill = ROOT / 'scripts/sample.png'; subprocess.run([app / 'Contents/MacOS/MioRead', date.today().isoformat()], input=bill.read_bytes(), capture_output=True, timeout=240)  # 这台电脑头一次认字要准备半分钟
    with ThreadPoolExecutor() as pool:
        calm = pool.submit(idle); time.sleep(2)
        m, g, got['启动到能用'] = start(); pid = m.p.pid; clock = lambda what: float(next(l for l in m.do(what) if l.startswith('耗时'))[3:])
        m.do(3); got['启动后内存'] = usage(pid)['mem']; seen = []; look = lambda: seen.append('窗口露着' in m.do('cover'))

        got['第一次点开'] = clock('clock panel'); m.do(1.2); look(); got['面板开着不动时处理器'], _ = over(pid, 5); m.do('tab mail', 0.6); got['面板开着时内存'] = usage(pid)['mem']
        m.do('close', 1.6); got['用过之后的内存'] = usage(pid)['mem']
        times = []
        def reopen():
            for i in range(10): times.append(clock('clock panel')); m.do(0.35, *(['tab mail', 0.2] if i % 2 else []), 'close', 0.3)
            m.do(1.3)
        got['再开关 20 次多占'] = grow(pid, reopen) * 2; got['之后点开'] = sorted(times)[len(times) // 2]

        # 从点下去到看见正文，网络和真的一样，一来一回 0.25 秒
        m.do('open mail', 0.8); s = m.state(); near = [i for i, x in enumerate(s['信']) if x[1] in s['取好']]; g.far = 0.25; times = []
        for i in near[:8]: times.append(clock(f'clock panel {i}')); m.do('back', 0.4)
        # 读一次页面上的字，系统的辅助功能就一直跟着，会慢一半，所以放在最后
        got['点开一封信'] = sorted(times)[len(times) // 2]; m.do(f'read {near[0]}'); assert '第 3 条' in m.text(), '正文没有马上出来'; g.far = 0; m.do('close', 1)

        # 看信也一样，先看过一封再开始算
        m.do('open mail', 0.8, 'read 0', 0.8, 'back', 0.4, 'close', 1.6)
        def read():
            m.do('open mail', 0.8)
            for i in range(20): m.do(f'read {i}', 0.2, 'back', 0.1)
            m.do('close', 1.6)
        got['再看 20 封信多占'] = grow(pid, read)

        # 先手动打开一次“新建订阅”页：第一次用哪一页都要多占一点，不算在看截图头上
        m.do('open add', 0.8, 'new 甲', 0.8); m.press('返回', '返回'); m.do('close', 1.6); times = []
        def scan(): m.do(f'copy image {bill}', 'open add', 0.8); t = time.time(); m.do('paste'); m.until('填好', lambda s: s['草稿'] == 'Spotify 11.99 Visa 1234', 20); times.append((time.time() - t) * 1000); m.do(0.6); m.press('返回', '返回'); m.do('close', 1.6)
        got['看完截图多占'] = grow(pid, scan); got['看一张账单截图'] = max(times); assert subprocess.run(['pgrep', '-P', str(pid)], capture_output=True).returncode, '认账单的小进程没有退出'

        a = usage(pid); g.put('Chase <bank@example.com>', '账单', '1 月 18 日还款'); m.do(2.6); look(); m.do('fold', 1.2); b = usage(pid); got['收一封邮件并弹卡片'] = b['work'] - a['work']  # 不用处理器时间：跑在快核还是慢核上能差一倍，指令数不变
        m.do('window subs', 1.2); look(); m.do('window cards', 0.9, 'window mail', 0.5, 'window look', 0.5, 'shut', 2); got['管理窗口关掉后内存'] = usage(pid)['mem']; m.quit()
        got['空闲处理器'], got['空闲唤醒'] = calm.result(); last = pool.submit(posters); got['看一封长信'] = letter(); got['信里的图全部出来'], got['看着图时内存'], got['看完图多占'] = last.result()

    bad = 0
    for name, (limit, unit) in BUDGET.items():
        v = got[name]; ok = v <= limit; bad += not ok
        print(f'{"✓" if ok else "✘"} {name}{"　" * (12 - len(name))}{v:8.2f} {unit}（预算 {limit}）')
    print('都在预算内' if not bad else f'{bad} 项超出预算', '量的时候窗口露着，和平时用一样' if all(seen) else '量的时候窗口被别的窗口盖住了，有些数会偏小', sep='。'); return bad


if __name__ == '__main__': sys.exit((main() or 0) > 0)
