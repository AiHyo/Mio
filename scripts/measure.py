#!/usr/bin/env python3
"""量一遍 Mio 的系统占用，约一分钟。超出预算就报错，改完代码跑一次就知道有没有变重。

    scripts/measure.py            先编译再量
    scripts/measure.py --quick    直接量上次编译的

量的是和正式版同样优化的版本：12 个订阅，连着本机的假 Gmail，40 封邮件。
"""
import ctypes, json, os, subprocess, sys, tempfile, time
from datetime import date, timedelta
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import rehearse
from gmail import Gmail

# 项目：(预算, 单位, 说明)
BUDGET = {
    '安装大小': (5, 'MB'), '启动到能用': (600, '毫秒'), '启动后内存': (20, 'MB'), '用过之后的内存': (40, 'MB'), '再开关 20 次多占': (3, 'MB'), '面板开着时内存': (45, 'MB'), '管理窗口关掉后内存': (48, 'MB'),
    '第一次点开': (200, '毫秒'), '之后点开': (100, '毫秒'), '空闲处理器': (0.05, '%'), '空闲唤醒': (1, '次/秒'), '面板开着不动时处理器': (1, '%'), '收一封邮件并弹卡片': (250, '毫秒处理器时间'),
}


class Usage(ctypes.Structure):
    """系统记的账：处理器时间、唤醒次数、内存"""
    _fields_ = [('uuid', ctypes.c_uint8 * 16)] + [(n, ctypes.c_uint64) for n in 'user system idle_wake wake pagein wired resident footprint start exit child_user child_system child_idle child_wake child_pagein child_elapsed read written'.split()] + [('rest', ctypes.c_uint64 * 40)]


libproc = ctypes.CDLL('/usr/lib/libproc.dylib')
base = (ctypes.c_uint32 * 2)(); ctypes.CDLL(None).mach_timebase_info(base); TICK = base[0] / base[1] / 1e9


def usage(pid):
    u = Usage()
    assert libproc.proc_pid_rusage(pid, 4, ctypes.byref(u)) == 0
    return {'cpu': (u.user + u.system) * TICK, 'wake': u.idle_wake + u.wake, 'mem': u.footprint / 1048576}


def main():
    if '--quick' not in sys.argv: subprocess.run([ROOT / 'scripts/build.sh', 'check'], check=True, stdout=subprocess.DEVNULL)
    app = ROOT / 'build/Mio-check.app'; rehearse.APP = app / 'Contents/MacOS/Mio'
    got = {'安装大小': sum(f.stat().st_size for f in app.rglob('*') if f.is_file()) / 1e6}

    g = Gmail()
    for i in range(40): g.put(f'发件人{i % 9} <{i % 9}@example.com>', f'第 {i} 封邮件的标题', '正文的第一行，写得稍微长一点，和平时收到的差不多。', age=(40 - i) * 3600, seen=i % 3 == 0)
    today = date.today(); names = ['Claude Pro', 'ChatGPT Plus', 'iCloud+', 'YouTube Premium', 'GitHub Copilot', '1Password', 'DMIT', 'Netflix', 'Spotify', '健身房', 'Notion', '域名']
    subs = [rehearse.sub(n, (today + timedelta(1 + i * 5)).isoformat(), group=['AI', '服务器', ''][i % 3]) for i, n in enumerate(names)]
    home = tempfile.mkdtemp(prefix='mio-'); stamp = time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
    Path(home, 'mio.json').write_text(json.dumps({'subscriptions': subs, 'settings': {'theme': 'light', 'mailAccount': 'me@example.com', 'quiet': False}, 'reminded': stamp}))

    # 刚编译完第一次运行，系统要先检查签名，不算数
    warm = rehearse.Mio(wait=0); warm.do('state'); warm.quit()
    t = time.time(); m = rehearse.Mio(home=home, gmail=g, wait=0); m.do('state'); got['启动到能用'] = (time.time() - t) * 1000
    pid = m.p.pid; clock = lambda what: float(next(l for l in m.do(what) if l.startswith('耗时'))[3:])
    m.until('连上', lambda s: s['邮箱'] == 'live'); m.do(3); got['启动后内存'] = usage(pid)['mem']

    a = usage(pid); time.sleep(20); b = usage(pid)
    got['空闲处理器'] = (b['cpu'] - a['cpu']) / 20 * 100; got['空闲唤醒'] = (b['wake'] - a['wake']) / 20

    got['第一次点开'] = clock('clock panel'); m.do(1.2); a = usage(pid); time.sleep(5); b = usage(pid)
    got['面板开着不动时处理器'] = (b['cpu'] - a['cpu']) / 5 * 100; m.do('tab mail', 0.6); got['面板开着时内存'] = usage(pid)['mem']
    m.do('close', 1.6); got['用过之后的内存'] = first = usage(pid)['mem']
    times = []
    for i in range(20): times.append(clock('clock panel')); m.do(0.35, *(['tab mail', 0.2] if i % 2 else []), 'close', 0.3)
    m.do(1.6); got['之后点开'] = sorted(times)[len(times) // 2]; got['再开关 20 次多占'] = usage(pid)['mem'] - first

    a = usage(pid); g.put('Chase <bank@example.com>', '账单', '1 月 18 日还款'); m.do(2.6, 'fold', 1.2); b = usage(pid); got['收一封邮件并弹卡片'] = (b['cpu'] - a['cpu']) * 1000
    m.do('window subs', 1.2, 'window mail', 0.5, 'window look', 0.5, 'shut', 2); got['管理窗口关掉后内存'] = usage(pid)['mem']; m.quit()

    bad = 0
    for name, (limit, unit) in BUDGET.items():
        v = got[name]; ok = v <= limit; bad += not ok
        print(f'{"✓" if ok else "✘"} {name}{"　" * (12 - len(name))}{v:8.2f} {unit}（预算 {limit}）')
    print('都在预算内' if not bad else f'{bad} 项超出预算'); return bad


if __name__ == '__main__': sys.exit(main() > 0)
