#!/usr/bin/env python3
"""让开发版 Mio 照着剧本演一遍，检查结果。用临时数据，藏在别的窗口后面，不碰真实数据和通知中心。

    scripts/build.sh debug && scripts/rehearse.py          全部
    scripts/rehearse.py 准点 夜里                           只跑名字里有这些字的
"""
import json, os, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / 'build/Mio-dev.app/Contents/MacOS/Mio'
AX = ROOT / '.build/ax'


def sub(name, day, leads=(3, 1), **more):
    return {'name': name, 'amount': '20', 'currency': 'USD', 'cycle': {'count': 1, 'unit': 'month'}, 'anchor': day, 'leads': list(leads), **more}


class Mio:
    """启动一份 Mio，now 是假装的当前时间"""

    def __init__(self, subs=(), now=None, reminded='2026-01-01T00:00:00Z', settings=None, home=None, zone='Asia/Shanghai'):
        self.home = home or tempfile.mkdtemp(prefix='mio-')
        if home is None:
            Path(self.home, 'mio.json').write_text(json.dumps({'subscriptions': list(subs), 'settings': {'theme': 'light', **(settings or {})}, 'reminded': reminded}))
        env = {**os.environ, 'MIO_HOME': self.home, 'MIO_REHEARSE': 'quiet', 'TZ': zone, **({'MIO_NOW': now} if now else {})}
        self.p = subprocess.Popen([APP], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=env)
        time.sleep(0.5)

    def do(self, *lines):
        out = []
        for line in lines:
            if isinstance(line, (int, float)):
                time.sleep(line); continue
            self.p.stdin.write(line + '\n'); self.p.stdin.flush()
            while not (r := self.p.stdout.readline()).startswith('好 '):
                if not r: raise AssertionError(f'Mio 在“{line}”时退出了')
                out.append(r.rstrip())
        return out

    def state(self): return json.loads(next(l for l in self.do('state') if l.startswith('状态 '))[3:])

    def press(self, *names):
        for n in names:
            r = subprocess.run([AX, str(self.p.pid), 'press', n], capture_output=True, text=True)
            assert r.returncode == 0, r.stdout.strip() or r.stderr.strip()
            time.sleep(0.45)

    def text(self): return subprocess.run([AX, str(self.p.pid), 'tree'], capture_output=True, text=True).stdout

    def saved(self): return json.loads(Path(self.home, 'mio.json').read_text())

    def quit(self):
        self.p.stdin.close(); self.p.wait(6)
        assert self.p.returncode == 0, f'没有正常退出：{self.p.returncode}'
        return self.home


def same(got, want, what=''): assert got == want, f'{what} 应该是 {want!r}，实际是 {got!r}'


SCENES = {}
def scene(f): SCENES[f.__name__] = f; return f


# ---- 提醒时机 ----

@scene
def 准点弹出_重启不重复():
    m = Mio([sub('Claude', '2026-12-30')], now='2026-12-29T08:59:57', reminded='2026-12-27T01:00:05Z', settings={'quiet': True})
    s = m.state(); same(s['卡片'], '', '9 点前'); same(s['下次'], '12-29 09:00:00', '下次醒来')
    time.sleep(3.6); s = m.state(); same(s['卡片'], 'Claude 明天扣款', '9 点整'); same(s['内容'], ['$20.00'])
    home = m.quit(); m = Mio(home=home, now='2026-12-29T09:05:00'); time.sleep(0.4)
    same(m.state()['卡片'], '', '重启之后'); m.quit()

@scene
def 错过的合并成一条():
    m = Mio([sub('Claude', '2026-12-30'), sub('ChatGPT', '2027-01-01'), sub('早过了', '2026-12-20'), sub('还早', '2027-02-10')], now='2026-12-29T14:00:00')
    time.sleep(0.5); s = m.state(); same(s['卡片'], '2 个订阅快扣款了'); same(s['内容'], ['Claude 明天扣款，$20.00', 'ChatGPT 3 天后扣款，$20.00']); m.quit()

@scene
def 夜里不弹_早上一起弹():
    subs = [sub('Claude', '2026-12-30')]
    m = Mio(subs, now='2026-12-29T23:30:00'); s = m.state(); same(s['卡片'], '', '夜里'); same(s['待处理'], 1); same(s['下次'], '12-30 08:30:00'); m.quit()
    m = Mio(subs, now='2026-12-30T08:29:57'); same(m.state()['卡片'], ''); time.sleep(3.6); same(m.state()['卡片'], 'Claude 今天扣款', '8 点半'); m.quit()

@scene
def 关掉夜间不打扰就照常弹():
    m = Mio([sub('Claude', '2026-12-30')], now='2026-12-29T23:30:00', settings={'quiet': False}); time.sleep(0.4); same(m.state()['卡片'], 'Claude 明天扣款'); m.quit()

@scene
def 处理过和退订的不弹():
    m = Mio([sub('处理过', '2026-12-30', handled='2026-12-30'), sub('退订了', '2026-12-30', ended='2026-12-01'), sub('不用提醒', '2026-12-30', leads=())], now='2026-12-29T14:00:00')
    time.sleep(0.4); s = m.state(); same(s['卡片'], ''); same(s['待处理'], 0); same(s['下次'], '01-27 09:00:00', '下一期'); m.quit()

@scene
def 稍后到点再弹_撞上常规提醒只弹一次():
    m = Mio([sub('Claude', '2026-12-31', snooze={'due': '2026-12-31', 'until': '2026-12-30T01:00:00Z'})], now='2026-12-30T08:59:57', reminded='2026-12-28T02:00:00Z')
    same(m.state()['卡片'], '', '稍后期间'); time.sleep(3.6); same(m.state()['卡片'], 'Claude 明天扣款'); m.do('fold', 0.6); same(m.state()['卡片'], ''); m.do(1); same(m.state()['卡片'], '', '没有第二条'); m.quit()

@scene
def 改提醒天数和时间不会马上弹():
    m = Mio([sub('Claude', '2027-01-02', leads=(1,))], now='2026-12-30T14:00:00', reminded='2026-12-29T00:00:00Z')
    same(m.state()['卡片'], ''); m.do('leads 3,1', 0.4); s = m.state(); same(s['待处理'], 1, '面板里标红'); same(s['卡片'], '', '改天数')
    m.do('at 780', 0.4); same(m.state()['卡片'], '', '改时间'); same(m.state()['下次'], '01-01 13:00:00'); m.quit()

@scene
def 打开面板就算看到了():
    m = Mio([sub('Claude', '2026-12-30')], now='2026-12-29T14:00:00'); time.sleep(0.4); same(m.state()['卡片'], 'Claude 明天扣款')
    m.do('open', 0.8); s = m.state(); same(s['卡片'], '', '开面板后卡片收起'); same(s['面板'], True)
    home = m.quit(); m = Mio(home=home, now='2026-12-29T15:00:00'); time.sleep(0.4); same(m.state()['卡片'], ''); m.quit()


@scene
def 换个时区也按当地九点():
    for zone, stamp in [('America/New_York', '2026-12-28T00:00:00Z'), ('Pacific/Auckland', '2026-12-28T00:00:00Z'), ('Asia/Kolkata', '2026-12-28T06:00:00Z')]:
        m = Mio([sub('Claude', '2026-12-30')], now='2026-12-29T08:59:58', reminded=stamp, zone=zone)
        same(m.state()['卡片'], '', zone); time.sleep(2.6); same(m.state()['卡片'], 'Claude 明天扣款', zone); m.quit()


# ---- 按按钮 ----

NOW = '2026-12-24T14:00:00'
def one(m, name): return next(s for s in m.saved()['subscriptions'] if s['name'] == name)

@scene
def 写一句话就能添加():
    m = Mio(now=NOW); m.do('open', 0.7); m.press('添加订阅'); m.do(0.3, 'type 健身房 300元 每季 1月19日', 0.4); m.press('添加“健身房”'); m.do(0.4); m.press('添加'); m.do(0.6)
    s = one(m, '健身房'); same((s['amount'], s['currency'], s['cycle'], s['anchor'], s['leads']), ('300', 'CNY', {'count': 3, 'unit': 'month'}, '2027-01-19', [7, 1]))
    assert '已添加 健身房' in m.text(), '没有提示已添加'; m.press('撤销'); same(m.saved()['subscriptions'], [], '撤销添加'); m.quit()

@scene
def 点图标添加_没填完不能点():
    m = Mio(now=NOW); m.do('open', 0.7); m.press('添加订阅', 'DMIT'); m.do(0.5, 'type 36.9', 0.3)
    m.press('选择日期', '下个月', '1月2日 周六'); m.do(0.3); m.press('季', '添加'); m.do(0.5)
    s = one(m, 'DMIT'); same((s['icon'], s['amount'], s['anchor'], s['cycle']['count']), ('dmit', '36.9', '2027-01-02', 3)); m.quit()
    m = Mio(now=NOW); m.do('open', 0.7); m.press('添加订阅', 'DMIT'); m.do(0.4)
    try: m.press('添加')
    except AssertionError: pass
    else: raise AssertionError('没填完时“添加”应该是灰的')
    same(m.saved()['subscriptions'], [], '没填完就点添加'); m.quit()

@scene
def 编辑后自动保存():
    m = Mio([sub('ChatGPT Plus', '2026-12-30', card='Visa 1234', group='AI')], now=NOW); m.do('open', 0.7); m.press('ChatGPT Plus'); m.do(0.4)
    m.press('年'); s = one(m, 'ChatGPT Plus'); same((s['cycle'], s['leads'], s['anchor']), ({'count': 1, 'unit': 'year'}, [14, 3, 1], '2026-12-30'), '改成每年')
    m.press('7 天'); same(one(m, 'ChatGPT Plus')['leads'], [14, 7, 3, 1]); m.press('AI'); same(one(m, 'ChatGPT Plus')['group'], '', '点一下取消分组')
    m.press('正在试用'); s = one(m, 'ChatGPT Plus'); same((s['trial'], s['leads']), (True, [3, 1])); assert '试用到期日' in m.text(); m.press('返回'); assert '12月30日试用到期' in m.text(), m.text(); m.quit()

@scene
def 退订要确认_能恢复():
    m = Mio([sub('Netflix', '2027-01-20')], now=NOW); m.do('open', 0.7); m.press('Netflix', '标记为已退订'); assert '已经退订 Netflix 了吗' in m.text(); m.press('还没有'); same(one(m, 'Netflix').get('ended'), None, '取消后')
    m.press('标记为已退订', '是，已经退订了'); m.do(0.4); same(one(m, 'Netflix')['ended'], '2026-12-24'); assert '一年少花 $240.00' in m.text()
    m.press('撤销'); same(one(m, 'Netflix').get('ended'), None, '撤销后'); m.press('Netflix', '标记为已退订', '是，已经退订了')
    m.do('window subs', 0.9); m.press('已退订', 'Netflix'); m.do(0.4); m.press('重新启用'); same(one(m, 'Netflix').get('ended'), None, '重新启用后'); m.quit()

@scene
def 删除要确认_不能恢复():
    m = Mio([sub('加错的', '2027-01-20'), sub('留着的', '2027-01-21')], now=NOW); m.do('open', 0.7); m.press('加错的', '删除'); assert '删除后不能恢复' in m.text(); m.press('取消'); same(len(m.saved()['subscriptions']), 2, '取消后')
    m.press('删除', '永久删除'); m.do(0.4); same([s['name'] for s in m.saved()['subscriptions']], ['留着的']); assert '撤销' not in m.text(), '删除不该能撤销'; m.quit()

@scene
def 知道了只管这一期():
    m = Mio([sub('Claude', '2026-12-25')], now=NOW, reminded='2026-12-24T05:00:00Z'); m.do('open', 0.7); same(m.state()['待处理'], 1); m.press('知道了'); m.do(0.6)
    same(one(m, 'Claude')['handled'], '2026-12-25'); same(m.state()['待处理'], 0); assert '明天扣款，不再提醒' in m.text(); m.press('撤销'); same(one(m, 'Claude').get('handled'), None); m.press('知道了'); m.do(0.6)
    home = m.quit(); m = Mio(home=home, now='2027-01-24T14:00:00'); time.sleep(0.4); s = m.state(); same((s['待处理'], s['卡片']), (1, 'Claude 明天扣款'), '下一期'); m.quit()

@scene
def 卡片上点知道了():
    m = Mio([sub('Claude', '2026-12-25'), sub('Netflix', '2026-12-26')], now=NOW); m.do(1.2); m.press('全部知道了'); m.do(0.5)
    same([one(m, 'Claude')['handled'], one(m, 'Netflix')['handled']], ['2026-12-25', '2026-12-26']); same(m.state()['卡片'], ''); m.quit()

@scene
def 窗口里搜索和分组():
    m = Mio([sub('Claude', '2027-01-20', group='AI'), sub('ChatGPT', '2027-01-21', group='AI'), sub('DMIT', '2027-01-22', group='服务器', card='万事达 5678')], now=NOW); m.do('window subs', 1)
    t = m.text(); assert '一年 $480.00' in t and '服务器' in t; m.do('group AI 人工智能', 0.4); assert '人工智能' in m.text()
    m.do('group 人工智能', 0.4); assert '没分组' in m.text(); same(one(m, 'Claude')['group'], ''); m.press('撤销'); same(one(m, 'Claude')['group'], '人工智能', '撤销解散')
    m.press('外观', '黑猫', '深色'); s = m.saved()['settings']; same((s['coat'], s['theme']), ('black', 'dark')); m.press('提醒', '夜间不打扰'); same(m.saved()['settings']['quiet'], False); m.quit()

@scene
def 备份能导出和导入():
    m = Mio([sub('Claude', '2027-01-20'), sub('ChatGPT', '2027-01-21')], now=NOW, settings={'mailAccount': 'me@example.com'}); f = m.home + '/备份.json'
    m.do(f'export {f}'); assert 'me@example.com' not in Path(f).read_text(), '备份里不该有邮箱地址'; m.do('end Claude', f'import {f}', 0.3); same(one(m, 'Claude').get('ended'), None); same(m.saved()['settings']['mailAccount'], 'me@example.com', '邮箱连接不变')
    assert any(p.name.startswith('before-import') for p in Path(m.home, 'Backups').iterdir()), '导入前没有留一份'; Path(f).write_text('不是备份'); assert '导入失败' in ''.join(m.do(f'import {f}')); same(len(m.saved()['subscriptions']), 2); m.quit()


def run(item):
    name, f = item
    t = time.time()
    try: f(); return name, None, time.time() - t
    except Exception as e: return name, f'{type(e).__name__}: {e}', time.time() - t


if __name__ == '__main__':
    AX.parent.mkdir(exist_ok=True)
    if not AX.exists() or AX.stat().st_mtime < (ROOT / 'scripts/ax.swift').stat().st_mtime:
        subprocess.run(['swiftc', '-O', ROOT / 'scripts/ax.swift', '-o', AX], check=True)
    picked = [(n, f) for n, f in SCENES.items() if len(sys.argv) < 2 or any(a in n for a in sys.argv[1:])]
    with ThreadPoolExecutor(4) as pool: results = list(pool.map(run, picked))
    for name, error, t in results: print(f'{"✘" if error else "✓"} {name}  {t:.1f}s' + (f'\n    {error}' if error else ''))
    bad = sum(1 for r in results if r[1])
    print(f'{len(results) - bad} 个通过，{bad} 个失败'); sys.exit(bad > 0)
