#!/usr/bin/env python3
"""让开发版 Mio 照着剧本演一遍，检查结果。用临时数据，藏在别的窗口后面，不碰真实数据和通知中心。

    scripts/build.sh debug && scripts/rehearse.py          全部
    scripts/rehearse.py 准点 夜里                           只跑名字里有这些字的
    scripts/build.sh check && scripts/rehearse.py --check  演和正式版同样优化的那份
"""
import calendar, json, os, plistlib, re, shutil, struct, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gmail import Gmail
from pictures import Pictures, blank, png

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / 'build/Mio-dev.app/Contents/MacOS/Mio'
AX = ROOT / '.build/ax'


def sub(name, day, leads=(3, 1), **more):
    return {'name': name, 'amount': '20', 'currency': 'USD', 'cycle': {'count': 1, 'unit': 'month'}, 'anchor': day, 'leads': list(leads), **more}


def told(due, on): return {'told': {'due': due, 'on': on}}


class Mio:
    """启动一份 Mio，now 是假装的当前时间"""

    def __init__(self, subs=(), now=None, settings=None, home=None, zone='Asia/Shanghai', gmail=None, wait=0.5, mode='quiet', notes=False, locked=False, reader=None, site=None, update=None):
        self.home = home or tempfile.mkdtemp(prefix='mio-')
        if home is None:
            Path(self.home, 'mio.json').write_text(json.dumps({'subscriptions': list(subs), 'settings': {'theme': 'light', **(settings or {})}}))
        if reader is not None: Path(self.home, 'reader.json').write_text(json.dumps(reader))
        if update is not None: Path(self.home, 'update.json').write_text(json.dumps(update))
        # 从终端直接开的，系统不会带上 Info.plist 里写的环境，这里补上，和平时双击打开的一样
        env = {**os.environ, **plistlib.loads((Path(APP).parent.parent / 'Info.plist').read_bytes()).get('LSEnvironment', {}), **({'MIO_READER': str(ROOT / 'scripts/reader.py')} if reader is not None else {}), **({'MIO_UPDATER': str(ROOT / 'scripts/updater.py')} if update is not None else {}), 'MIO_HOME': self.home, 'MIO_PICS': str(site.port if site else 9), 'MIO_REHEARSE': mode, 'TZ': zone, **({'MIO_NOW': now} if now else {}), **({'MIO_MAIL': str(gmail.port), 'MIO_PASS': gmail.password} if gmail else {}), **({'MIO_LOCKED': str(locked)} if locked else {}), **({'MIO_NOTES': '1' if notes == 'slow' else '0.02'} if notes else {})}
        self.p = subprocess.Popen([APP], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=env)
        time.sleep(wait)
        # 电脑忙的时候，半秒不够它把后备交给系统。想在它没准备好时动手的，自己写 wait
        if notes is True and wait == 0.5: self.until('准备好', lambda s: s['准备好'])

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

    def fill(self, name, text):
        r = subprocess.run([AX, str(self.p.pid), 'focus', name], capture_output=True, text=True); assert r.returncode == 0, r.stdout.strip(); self.do(0.15, f'retype {text}', 0.15)

    def until(self, what, test, limit=6):
        """等到某个状态出现，最多等这么多秒"""
        end = time.time() + limit
        while time.time() < end:
            if test(s := self.state()): return s
            time.sleep(0.1)
        raise AssertionError(f'等了 {limit} 秒没等到：{what}。现在是 {s}')

    def told(self, name='Claude', on='2026-12-29'):
        """等到记下“提醒过了”。字都滑出来了才会记，比卡片出现晚半秒"""
        self.until(f'记下 {name}', lambda s: next(x for x in self.saved()['subscriptions'] if x['name'] == name).get('told', {}).get('on') == on, 3)

    def text(self): return subprocess.run([AX, str(self.p.pid), 'tree'], capture_output=True, text=True).stdout

    def typed(self, name):
        """输入框里现在写着什么"""
        r = subprocess.run([AX, str(self.p.pid), 'value', name], capture_output=True, text=True); assert r.returncode == 0, r.stdout.strip(); return r.stdout.rstrip('\n')

    def saved(self): return json.loads(Path(self.home, 'mio.json').read_text())

    def quit(self):
        self.p.stdin.close(); self.p.wait(9)
        assert self.p.returncode == 0, f'没有正常退出：{self.p.returncode}'
        return self.home


def same(got, want, what=''): assert got == want, f'{what} 应该是 {want!r}，实际是 {got!r}'


SCENES = {}
def scene(f): SCENES[f.__name__] = f; return f


# ---- 提醒时机 ----

@scene
def 准点弹出_重启不重复():
    m = Mio([sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-27'))], now='2026-12-29T08:59:57')
    s = m.state(); same(s['卡片'], '', '9 点前'); same(s['下次'], '12-29 09:00:00', '下次醒来')
    time.sleep(3.6); s = m.state(); same(s['卡片'], 'Claude 明天扣款', '9 点整'); same(s['内容'], ['$20.00']); m.told()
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
def 这期已付_不再提醒也不算钱_能撤销():
    m = Mio([sub('DMIT', '2026-12-29')], now='2026-12-24T22:00:00', notes=True); m.do('open', 0.8); assert '$20.00' in m.text(); same(m.state()['下次'], '12-26 09:00:00')
    m.do('cursor DMIT', 0.5); m.press('已付'); s = m.until('记下', lambda s: s['下次'] == '01-26 09:00:00', 3); t = m.text(); assert '12月29日已付，下次 1月29日' in t and '$0.00' in t, t
    same(m.saved()['subscriptions'][0]['paid'], '2026-12-29'); assert all(d.startswith('01-') or d.startswith('02-') for d in s['系统排着'][:4]), s['系统排着']
    m.press('撤销'); m.until('变回来', lambda s: s['下次'] == '12-26 09:00:00', 3); same('paid' in m.saved()['subscriptions'][0], False)
    # 编辑页最上面也有，标完就在原处撤销
    m.do('edit DMIT', 0.8); assert '12月29日这期付过了？' in m.text(); m.press('已付'); t = m.text(); assert '12月29日这期已付' in t and '1月29日 周五' in t and '会在 1月26日、1月28日' in t, t; m.press('撤销'); assert '12月29日这期付过了？' in m.text(); m.quit()

@scene
def 提醒弹出来了才想起来付过():
    m = Mio([sub('DMIT', '2026-12-29')], now='2026-12-28T14:00:00', notes=True); m.until('弹出', lambda s: s['卡片'] == 'DMIT 明天扣款'); m.told('DMIT', '2026-12-28'); m.press('已付'); s = m.until('收起', lambda s: s['卡片'] == '' and s['待处理'] == 0, 3); same(s['下次'], '01-26 09:00:00'); m.quit()
    # 橙色卡片上的，和系统通知上的
    m = Mio([sub('DMIT', '2026-12-29', **told('2026-12-29', '2026-12-28'))], now='2026-12-28T14:00:00'); m.do('open', 0.8); m.press('已付'); m.until('标上', lambda s: s['待处理'] == 0, 3); same(m.saved()['subscriptions'][0]['paid'], '2026-12-29'); m.quit()
    m = Mio([sub('DMIT', '2026-12-29')], now='2026-12-28T14:00:00', settings={'noteStyle': 'system'}, notes=True); m.until('系统弹了', lambda s: s['系统弹了'] == ['DMIT 明天扣款']); m.do('click paid', 0.3); same(m.state()['待处理'], 0); same(m.saved()['subscriptions'][0]['paid'], '2026-12-29')
    # 过了扣款日才去点旧通知上的“已付”，说的还是那一期
    m.do('close'); m.quit()
    m = Mio([sub('DMIT', '2026-12-29', **told('2026-12-29', '2026-12-28')), sub('试用', '2026-12-30', trial=True)], now='2026-12-31T14:00:00'); m.do('open', 0.8); assert '12月29日，已过预计扣款日' in m.text(); m.do('edit DMIT', 0.8); m.press('已付'); m.press('返回'); assert '1月29日，每月' in m.text()
    # 补付的是过去那一期，标错了也撤得回来
    m.do('edit DMIT', 0.8); assert '12月29日这期已付' in m.text(); m.press('撤销'); assert '12月29日这期付过了？' in m.text(); same('paid' in one(m, 'DMIT'), False); m.quit()

@scene
def 标成已付时约好的稍后_撤销后接着算():
    # 还没到点就撤销的，到点照样弹；过了点才撤销的，人就在面板前，直接标红，不再弹
    for undo, card in [('jump 0', 'DMIT 明天扣款'), ('jump 7300', '')]:
        m = Mio([sub('DMIT', '2026-12-29', paid='2026-12-29', snooze={'due': '2026-12-29', 'until': '2026-12-28T08:00:00Z'}, **told('2026-12-29', '2026-12-28'))], now='2026-12-28T14:00:00'); m.do(undo, 'open', 0.7); same((m.state()['待处理'], m.state()['图标']), (0, ''))
        m.do('edit DMIT', 0.8); m.press('撤销'); m.do('close', 0.5, 'jump 0' if card == '' else 'jump 7300', 'wake'); s = m.until('标红', lambda s: s['待处理'] == 1 and s['图标'] == '红', 4); m.do(0.6); same(m.state()['卡片'], card); m.quit()

@scene
def 离扣款还远_不给标已付():
    # 昨天刚扣过，下一期还有一个月。这时标“已付”多半是弄错了
    m = Mio([sub('DMIT', '2026-12-29', handled='2026-12-29'), sub('试用', '2027-01-02', trial=True)], now='2026-12-30T14:00:00'); m.do('fold', 0.4, 'open', 0.8); t = m.text(); assert '已付' not in t, t
    m.do('edit DMIT', 0.8); assert '付过了' not in m.text(); m.do('close', 0.5); m.quit()

@scene
def 稍后到点再弹_撞上常规提醒只弹一次():
    m = Mio([sub('Claude', '2026-12-31', snooze={'due': '2026-12-31', 'until': '2026-12-30T01:00:00Z'}, **told('2026-12-31', '2026-12-28'))], now='2026-12-30T08:59:57')
    same(m.state()['卡片'], '', '稍后期间'); time.sleep(3.6); same(m.state()['卡片'], 'Claude 明天扣款'); m.do('fold', 0.6); same(m.state()['卡片'], ''); m.do(1); same(m.state()['卡片'], '', '没有第二条'); m.quit()

@scene
def 改提醒天数和时间不会马上弹():
    m = Mio([sub('Claude', '2027-01-02', leads=(1,))], now='2026-12-30T14:00:00')
    same(m.state()['卡片'], ''); m.do('leads 3,1', 0.4); s = m.state(); same(s['待处理'], 1, '面板里标红'); same(s['卡片'], '', '改天数')
    m.do('at 780', 0.4); same(m.state()['卡片'], '', '改时间'); same(m.state()['下次'], '01-01 13:00:00'); m.quit()

@scene
def 打开面板就算看到了():
    m = Mio([sub('Claude', '2026-12-30')], now='2026-12-29T14:00:00'); time.sleep(0.4); same(m.state()['卡片'], 'Claude 明天扣款')
    m.do('open', 0.8); s = m.state(); same(s['卡片'], '', '开面板后卡片收起'); same(s['面板'], True)
    home = m.quit(); m = Mio(home=home, now='2026-12-29T15:00:00'); time.sleep(0.4); same(m.state()['卡片'], ''); m.quit()


@scene
def 换个时区也按当地九点():
    for zone in ['America/New_York', 'Pacific/Auckland', 'Asia/Kolkata']:
        m = Mio([sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-27'))], now='2026-12-29T08:59:58', zone=zone)
        same(m.state()['卡片'], '', zone); time.sleep(2.6); same(m.state()['卡片'], 'Claude 明天扣款', zone); m.told(); m.quit()
    # 从上海飞到纽约，当地又到了同一天，不再说一遍
    home = m.home; m = Mio(home=home, now='2026-12-29T09:30:00', zone='America/New_York'); time.sleep(0.4); same(m.state()['卡片'], '', '往西飞'); m.quit()

@scene
def 没有屏幕时先留着():
    m = Mio([sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-27'))], now='2026-12-29T08:59:58'); m.do('blind'); time.sleep(3.2); same(m.state()['卡片'], ''); m.do('note 1'); same(m.state()['卡片'], '')
    m.do('see', 0.4); same(m.state()['卡片'], 'Claude 明天扣款', '接上屏幕'); m.told(); m.quit()

@scene
def 锁屏时压着_解锁再弹():
    m = Mio([sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-27'))], now='2026-12-29T08:59:58'); m.do('lock'); time.sleep(3.2); same(m.state()['卡片'], '', '锁屏时'); m.do('unlock', 0.4); same(m.state()['卡片'], 'Claude 明天扣款', '解锁'); m.quit()

@scene
def 扣款的先说_邮件排到后面():
    m = Mio([sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-27')), sub('ChatGPT', '2026-12-31', leads=(1,))], now='2026-12-29T08:59:58'); m.do('letter 1', 0.5); same(m.state()['卡片'], 'GitHub')
    m.until('扣款的顶上来', lambda s: s['卡片'] == 'Claude 明天扣款'); m.do('note 2', 0.3); same(m.state()['卡片'], '2 个订阅快扣款了', '同类的并成一张'); m.do('fold'); m.until('再说邮件', lambda s: s['卡片'] == 'GitHub'); m.do('fold', 1.2); same(m.state()['卡片'], ''); m.quit()

@scene
def 试用过完变成普通订阅():
    m = Mio([sub('Claude', '2026-12-20', trial=True, cycle={'count': 1, 'unit': 'year'})], now='2026-12-27T09:30:00'); m.do('open', 0.6); assert '已过预计扣款日' in m.text(); home = m.quit(); m = Mio(home=home, now='2026-12-28T09:30:00')
    s = one(m, 'Claude'); same((s['trial'], s['anchor'], s['leads']), (False, '2026-12-20', [14, 3, 1])); m.quit()

@scene
def 时钟拨错又拨回来_试用到期日还在():
    m = Mio([sub('Claude', '2026-12-30', trial=True)], now='2026-12-24T14:00:00'); m.do('jump 1468800', 'wake', 0.3); same(m.state()['下次'], '01-27 09:00:00', '拨到 1 月 10 日'); m.do('jump -1468800', 'wake', 0.3); same(m.state()['下次'], '12-27 09:00:00', '拨回来'); m.quit()

@scene
def 面板停在别的页面时到点_收起再弹():
    subs = [sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-27'))]; m = Mio(subs, now='2026-12-29T08:50:00'); m.do('open', 0.6, 'tab mail', 0.3, 'jump 660', 'wake', 0.3); same((m.state()['卡片'], one(m, 'Claude')['told']['on']), ('', '2026-12-27'), '正看着邮件页')
    m.do('close', 0.6); same(m.state()['卡片'], 'Claude 明天扣款', '收起之后'); m.told(); m.quit()
    m = Mio(subs, now='2026-12-29T08:50:00'); m.do('open', 0.6, 'jump 660', 'wake', 0.3); same(one(m, 'Claude')['told']['on'], '2026-12-29', '首页开着就算看到了'); m.do('close', 0.8); same(m.state()['卡片'], ''); m.quit()

@scene
def 改别的设置不会吞掉夜里压着的():
    subs = [sub('Claude', '2026-12-30')]; m = Mio(subs, now='2026-12-29T23:30:00'); m.do('theme dark', 0.3); same(m.state()['卡片'], '', '夜里'); m.do('jump 32460', 'wake', 0.4); same(m.state()['卡片'], 'Claude 今天扣款', '早上照样弹'); m.quit()
    m = Mio(subs, now='2026-12-29T23:30:00'); m.do('window remind', 0.8); m.press('夜间不打扰'); m.do(0.3); same(m.state()['卡片'], 'Claude 明天扣款', '关掉夜间不打扰，马上补弹'); m.quit()

@scene
def 排着队就退出_重启后补弹():
    m = Mio([sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-27'))], now='2026-12-29T08:50:00'); m.do('letter 1', 0.8, 'jump 660', 'wake'); same(m.state()['卡片'], 'GitHub', '邮件还没让开'); home = m.quit()
    m = Mio(home=home, now='2026-12-29T09:02:00'); m.do(0.4); same(m.state()['卡片'], 'Claude 明天扣款'); m.quit()

@scene
def 卡片还没展开就被收走_不算提醒过():
    m = Mio(claude(), now='2026-12-29T08:50:00'); m.do('jump 660', 'wake', 'open mail', 0.6); same((m.state()['卡片'], one(m, 'Claude')['told']['on']), ('', '2026-12-27'), '正要弹就打开了邮件页'); m.do('close', 0.6); same(m.state()['卡片'], 'Claude 明天扣款', '收起之后'); m.told(); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00'); m.do('jump 660', 'wake', 0.25, 'open mail', 0.6); same(one(m, 'Claude')['told']['on'], '2026-12-27', '字还没出来就打开了邮件页'); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00'); m.do('note 1', 0.35, 'jump 660', 'wake', 0.25, 'open mail', 0.6); same(one(m, 'Claude')['told']['on'], '2026-12-27', '刚换上新内容就被收走'); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00', notes=True); m.do('jump 600', 'wake', 'open', 0.6); same((one(m, 'Claude')['told']['on'], m.state()['系统排着'][0]), ('2026-12-29', '01-27 09:00:45'), '正要弹就打开了首页，后备也撤掉'); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00'); m.do('jump 660', 'wake'); home = m.quit(); m = Mio(home=home, now='2026-12-29T09:02:00'); m.do(0.4); same(m.state()['卡片'], 'Claude 明天扣款', '正要弹就退出了'); m.quit()

@scene
def 邮件让位的空档里再来一次_也只弹一张():
    m = Mio(claude(), now='2026-12-29T08:50:00'); m.do('letter 1', 0.8, 'jump 660', 'wake', 0.5, 'wake', 0.3); same(m.state()['卡片'], 'Claude 明天扣款'); m.told(); m.do('fold', 1.3); same(m.state()['卡片'], 'GitHub', '接着说邮件，不是再说一遍扣款'); m.do('fold', 1.2); same(m.state()['卡片'], ''); m.quit()

@scene
def 补弹过的_当天不再弹第二条():
    m = Mio([sub('Claude', '2026-12-31')], now='2026-12-30T08:29:57'); time.sleep(3.6); m.do(0.5); s = m.state(); same((s['卡片'], s['下次']), ('Claude 明天扣款', '01-28 09:00:00')); m.quit()

@scene
def 正收起面板时到点_照样弹():
    m = Mio(claude(), now='2026-12-29T08:50:00'); m.do('open', 0.6, 'close', 'jump 660', 0.6); same(m.state()['卡片'], 'Claude 明天扣款'); m.quit()


# ---- 系统通知，用的是假的通知中心 ----

SYS = {'noteStyle': 'system'}
SEEN = {'setupSeen': True}
def claude(**more): return [sub('Claude', '2026-12-30', **{**told('2026-12-30', '2026-12-27'), **more})]

@scene
def 系统通知_准点弹一条_后备撤掉():
    m = Mio(claude(), now='2026-12-29T08:59:58', settings=SYS, notes=True); same(m.state()['系统排着'][0], '12-29 09:00:45', '后备'); time.sleep(3); s = m.state(); same((s['系统弹了'], s['卡片'], s['系统排着'][0]), (['Claude 明天扣款'], '', '01-27 09:00:45')); same(one(m, 'Claude')['told']['on'], '2026-12-29')
    m.do('open', 0.6); same(m.state()['系统弹了'], [], '打开面板就清掉'); m.quit()

@scene
def 没开着时系统替弹_启动后不重复():
    for style in ['cat', 'system']:
        home = Mio(claude(), now='2026-12-29T08:50:00', settings={'noteStyle': style}, notes=True).quit(); m = Mio(home=home, now='2026-12-29T09:05:00', notes=True); m.do(0.4); s = m.state(); same((s['系统弹了'], s['卡片']), (['Claude 明天扣款'], ''), style); same(one(m, 'Claude')['told']['on'], '2026-12-29'); m.quit()

@scene
def 睡醒时后备先弹了_只留一条():
    m = Mio(claude(), now='2026-12-29T08:50:00', settings=SYS, notes=True); m.do('jump 900', 'wake', 0.4); s = m.state(); same((s['系统弹了'], s['卡片']), (['Claude 明天扣款'], '')); same(one(m, 'Claude')['told']['on'], '2026-12-29'); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00', notes=True); m.do('jump 900', 'wake'); m.told(); m.do(0.1); s = m.state(); same((s['系统弹了'], s['卡片']), ([], 'Claude 明天扣款'), '猫送来时换成卡片'); m.quit()

@scene
def 系统没收下就由猫来送():
    m = Mio(claude(), now='2026-12-29T08:50:00', settings=SYS, notes=True); m.do('refuse', 'jump 620', 'wake'); m.told(); same(m.state()['卡片'], 'Claude 明天扣款'); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00', settings=SYS, notes=True); m.do('refuse', 'blind', 'jump 620', 'wake', 0.4); same((m.state()['卡片'], one(m, 'Claude')['told']['on']), ('', '2026-12-27'), '也没有屏幕'); m.do('see', 0.4); same(m.state()['卡片'], 'Claude 明天扣款', '接上屏幕'); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00', settings=SYS, notes=True); m.do('refuse', 'letter 1', 0.8, 'jump 600', 'wake'); m.until('邮件让开', lambda s: s['卡片'] == 'Claude 明天扣款'); m.do(2); same(m.state()['卡片'], 'Claude 明天扣款', '不会和邮件挤来挤去'); m.do('fold', 1.3); same(m.state()['卡片'], 'GitHub'); m.quit()

@scene
def 锁屏和夜里后备也不弹():
    m = Mio(claude(), now='2026-12-29T08:50:00', settings=SYS, notes=True); m.do('lock', 'jump 630', 'wake', 0.3); s = m.state(); same((s['系统弹了'], s['系统排着'][0]), ([], '01-27 09:00:45'), '锁屏'); m.do('unlock', 0.4); same(m.state()['系统弹了'], ['Claude 明天扣款'], '解锁'); m.quit()
    m = Mio([sub('Claude', '2026-12-30', leads=(1,))], now='2026-12-29T14:00:00', settings={**SYS, 'remindAt': 23 * 60 + 30}, notes=True); same(m.state()['系统排着'][0], '12-29 22:59:45', '不跨进夜里'); m.quit()

def slow(*then, now='2026-12-29T08:50:00', style='system'):
    """通知中心每句话都要等一秒才回。8:50 打开，等它准备好，再照着做"""
    m = Mio(claude(), now=now, settings={'noteStyle': style}, notes='slow', wait=2.8); m.do(*then); return m

@scene
def 等系统回话时情形变了_按新的来():
    m = slow('jump 600', 'wake', 0.3, 'lock', 2.4); s = m.state(); same((s['系统弹了'], one(m, 'Claude')['told']['on']), ([], '2026-12-27'), '刚要弹就锁屏了'); m.do('unlock'); m.until('解锁', lambda s: s['系统弹了'] == ['Claude 明天扣款']); m.quit()
    m = slow('refuse', 'jump 600', 'wake', 1.4, 'handle Claude', 1.6); s = m.state(); same((s['系统弹了'], s['卡片']), ([], ''), '已经点了知道了，系统没收下也不用猫再送'); m.quit()
    m = slow('jump 600', 'wake', 1.4, 'at 600', 1.2, 'jump 3600', 'wake', 2.6); s = m.state(); same((s['系统弹了'], s['卡片']), (['Claude 明天扣款'], ''), '提醒时间改到十点，不能再说一遍'); m.quit()

@scene
def 系统一声不吭_由猫来送_之后也不重复():
    m = Mio(claude(), now='2026-12-29T08:50:00', settings=SYS, notes=True); m.until('准备好', lambda s: s['系统排着']); m.do('hang', 'jump 600', 'wake'); m.until('猫来送', lambda s: s['卡片'] == 'Claude 明天扣款'); m.do(0.4, 'hang no', 0.4); s = m.state(); same((s['系统弹了'], s['系统排着'][0]), ([], '01-27 09:00:45'), '恢复之后'); m.quit()
    m = slow('jump 600', 'wake', 0.6, 'hang'); m.until('交到一半没了回音，也由猫来送', lambda s: s['卡片'] == 'Claude 明天扣款'); m.do(0.4, 'hang no', 1.4); same(m.state()['系统弹了'], [], '恢复之后，晚到的那条要撤回'); m.quit()

def left(home):
    """退出后系统手上还有的，只看今年的"""
    at = lambda x: time.strftime('%Y-%m-%d %H:%M:%S', time.gmtime(x['date'] + 978307200 + 8 * 3600))
    return [(x['title'], at(x)[5:16]) for x in json.loads(Path(home, '假的通知中心.json').read_text()) if at(x) < '2027']

@scene
def 退出时手上没送完的_留给系统():
    def again(home, what): m = Mio(home=home, now='2026-12-29T09:05:00', notes=True); m.do(0.4); s = m.state(); same((s['系统弹了'], s['卡片']), (['Claude 明天扣款'], ''), f'{what}，再打开'); m.quit()
    for what, steps in {'正问着系统': ['jump 600', 'wake'], '刚交给系统': ['jump 600', 'wake', 1.3], '锁着屏': ['lock', 'jump 600', 'wake', 0.3]}.items(): home = slow(*steps).quit(); same(left(home), [('Claude 明天扣款', '12-29 09:00')], what); again(home, what)
    home = Mio([sub('Claude', '2026-12-30')], now='2026-12-29T23:30:00', settings=SYS, notes=True).quit(); same(left(home), [('Claude 今天扣款', '12-30 08:30')], '夜里压着的，早上弹')
    home = Mio(home=home, now='2026-12-29T23:40:00', notes='slow', wait=1.6).quit(); same(left(home), [('Claude 今天扣款', '12-30 08:30')], '夜里又打开，还没准备好就退出')
    home = Mio([sub('Claude', '2026-12-31')], now='2026-12-29T23:30:00', settings=SYS, notes=True).quit(); same(left(home), [('Claude 明天扣款', '12-30 09:00')], '第二天本来就有一条的，不另外补')
    for now in ['08:40', '09:02']: m = Mio(home=shutil.copytree(home, home + now), now=f'2026-12-30T{now}:00', notes=True); m.do(0.6); s = m.state(); same((s['系统弹了'], s['卡片'], s['下次']), (['Claude 明天扣款'], '', '01-28 09:00:00'), f'第二天 {now} 再打开，只有一条'); m.quit()
    m = Mio(claude(), now='2026-12-29T08:50:00', notes=True); m.do('lock', 'jump 900', 'wake', 0.3); home = m.quit(); same(left(home), [('Claude 明天扣款', '12-29 09:00')], '睡过了头又锁着屏，系统弹过的不再弹')
    home = Mio(claude(), now='2026-12-29T08:50:00', notes=True).quit(); home = Mio(home=home, now='2026-12-29T08:52:00', notes='slow', wait=0.3).quit(); same(left(home), [('Claude 明天扣款', '12-29 09:00')], '刚打开就退出，上次留下的还在')
    m = slow('lock', 'jump 600', 'wake', 0.2); m.p.stdin.write('quit\n'); m.p.stdin.flush(); m.p.wait(9)  # 无论如何都退得掉

@scene
def 后备换内容_没换成时旧的还在():
    def two(*steps): m = Mio([sub('甲', '2026-12-30', leads=()), sub('乙', '2026-12-31', leads=(2,))], now='2026-12-28T12:00:00', notes=True); m.do('refuse', 'leads 1', 0.3, *steps, 0.3); return left(m.quit())
    same(two(), [('乙 后天扣款', '12-29 09:00')], '新的没收下'); same(two('leads', 0.3, 'handle 乙'), [], '后来又不需要了'); same(two('refuse no', 'wake'), [('2 个订阅快扣款了', '12-29 09:00')], '恢复之后')
    m = Mio([*claude(), sub('ChatGPT', '2026-12-31', snooze={'due': '2026-12-31', 'until': '2026-12-29T00:55:00Z'}, **told('2026-12-31', '2026-12-28'))], now='2026-12-29T08:50:00', notes=True); m.do('lock', 'jump 330', 'wake', 0.3)
    m.do(f"jump {calendar.timegm((2026, 12, 29, 1, 0, 42)) + 0.3 - m.state()['现在']}"); same(sorted(left(m.quit())), [('ChatGPT 后天扣款', '12-29 09:00'), ('ChatGPT 明天扣款', '12-30 09:00'), ('Claude 明天扣款', '12-29 09:00')], '退出时补的和排着的撞上同一秒')

@scene
def 系统通知上的按钮():
    m = Mio(claude(), now='2026-12-29T09:30:00', settings=SYS, notes=True); m.do(0.3, 'click two', 0.3); same(one(m, 'Claude')['snooze']['until'], '2026-12-29T03:30:00Z', '2 小时后'); s = m.state(); same((s['下次'], s['系统排着'][0]), ('12-29 11:30:00', '12-29 11:30:45'))
    m.do('jump 7230', 'wake', 0.4); same(len(m.state()['系统弹了']), 2, '到点再弹'); m.do('click ok', 0.3); same(one(m, 'Claude')['handled'], '2026-12-30'); m.quit()
    g = Gmail(); a = g.put('Chase <bank@example.com>', '旧的'); m = linked(g, notes=True, **SYS); b = g.put('Chase <bank@example.com>', '账单'); m.until('系统弹了', lambda s: s['系统弹了'] == ['Chase']); same(m.state()['卡片'], ''); m.do('click read', 0.4); same((a.seen, b.seen), (False, True)); m.quit()


# ---- 按按钮 ----

NOW = '2026-12-24T14:00:00'
def one(m, name): return next(s for s in m.saved()['subscriptions'] if s['name'] == name)

@scene
def 写一句话就能添加():
    m = Mio(now=NOW); m.do('open', 0.7); m.press('添加订阅'); m.do(0.3, 'type 健身房 300元 每季 1月19日', 0.4); m.press('添加“健身房”'); m.do(0.4); m.press('添加'); m.do(0.6)
    s = one(m, '健身房'); same((s['amount'], s['currency'], s['cycle'], s['anchor'], s['leads']), ('300', 'CNY', {'count': 3, 'unit': 'month'}, '2027-01-19', [7, 1]))
    assert '已添加 健身房' in m.text(), '没有提示已添加'; m.press('撤销'); same(m.saved()['subscriptions'], [], '撤销添加'); m.quit()

# ---- 没填完的留着 ----

@scene
def 填到一半面板收起_再打开接着填():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00'); m.do('open', 0.7)
    m.press('添加订阅'); m.do('type dmit 10.9 as3-pro-tiny', 0.3, 'close', 0.6); same(m.state()['面板'], False)
    m.do('open', 0.7); s = m.state(); same(s['停在'], ['add'], '回到添加页'); same(s['搜索'], 'dmit 10.9 as3-pro-tiny')
    m.press('添加“DMIT as3-pro-tiny”'); same(m.state()['草稿'], 'DMIT as3-pro-tiny 10.9 '); m.press('添加银行卡', 'Visa'); m.fill('末四位', '1234'); m.press('添加')
    m.do('close', 0.6, 'open', 0.7); s = m.state(); same(s['停在'], ['add', 'new'], '回到新建页'); same(s['草稿'], 'DMIT as3-pro-tiny 10.9 Visa 1234')
    # 隔了一夜，草稿也还在
    m.do('close', 0.6, 'jump 60000', 'open', 0.7); same(m.state()['草稿'], 'DMIT as3-pro-tiny 10.9 Visa 1234', '第二天')
    # 按返回退到底，就是不要了
    m.press('返回', '返回'); same(m.state()['停在'], []); m.do('close', 0.6, 'open', 0.7); s = m.state(); same(s['停在'], [], '退出后不再出现'); same(s['草稿'], ''); same(s['搜索'], ''); same(len(m.saved()['subscriptions']), 1); m.quit()

@scene
def 点通知进来不被草稿挡住():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00'); m.do('open', 0.7, 'new DMIT', 0.5, 'close', 0.6)
    m.do('open mail', 0.7); same(m.state()['停在'], [], '点邮件通知，看到的是邮件'); m.do('close', 0.6)
    m.do('open', 0.7); same(m.state()['停在'], ['new'], '平常打开，草稿还在'); m.press('返回'); m.quit()

@scene
def 编辑是随改随存_再打开回到首页():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00'); m.do('open', 0.7, 'edit Claude', 0.5); m.fill('金额', '25'); m.do('close', 0.6)
    same(m.saved()['subscriptions'][0]['amount'], '25'); m.do('open', 0.7); same(m.state()['停在'], []); m.quit()

# ---- 银行卡 ----

def cards(m): return m.state()['卡']

@scene
def 表单里点一下就选卡_再点取消():
    m = Mio([sub('Claude', '2027-01-20', card='招行 Visa 信用卡 1234'), sub('Notion', '2027-01-21')], now=NOW); same(cards(m), ['Visa 信用卡，尾号 1234，招行：Claude']); m.do('open', 0.7, 'edit Notion', 0.6)
    m.press('Visa 信用卡，尾号 1234，招行'); same(cards(m), ['Visa 信用卡，尾号 1234，招行：Claude、Notion']); same(one(m, 'Notion')['card'], one(m, 'Claude')['card']); m.press('Visa 信用卡，尾号 1234，招行'); assert 'card' not in one(m, 'Notion')
    # 没有的当场加，加完回来就选着；同一张不会存两份
    m.press('添加银行卡', '万事达', '借记卡'); m.fill('末四位', '5678'); m.press('添加'); same(m.state()['停在'][-1][:4], 'edit'); same(cards(m)[-1], '万事达 借记卡，尾号 5678：Notion')
    m.press('添加银行卡', 'Visa'); m.fill('末四位', '1234'); m.press('添加'); same(cards(m), ['Visa 信用卡，尾号 1234，招行：Claude、Notion', '万事达 借记卡，尾号 5678：']); m.do('close', 0.5, 'note 2'); same(m.state()['内容'][0], 'Claude 27 天后扣款，$20.00')
    m.do('fold', 0.6, 'note'); same(m.state()['内容'], ['$20.00，Visa 1234']); m.quit()

@scene
def 加卡填到一半面板收起_再打开接着填():
    m = Mio([sub('Claude', '2027-01-20'), sub('Notion', '2027-01-21')], now=NOW); m.do('open', 0.7, 'new DMIT', 0.4); m.press('添加银行卡'); m.do('close', 0.6, 'open', 0.7); same(m.state()['停在'], ['new'], '一个字没写的卡不用留')
    m.press('添加银行卡', 'Visa'); m.fill('末四位', '12'); m.do('close', 0.6, 'open', 0.7); s = m.state(); same((s['停在'], s['新卡']), (['new', 'card(nil)'], 'Visa 信用卡，尾号 12')); same(m.typed('末四位'), '12'); m.fill('末四位', '1234'); m.press('添加'); same(m.state()['草稿'], 'DMIT 0 Visa 1234')
    # 盖在编辑页上的也留着。导入了一份没有这个订阅的备份，也不会剩一张空白页
    f = Path(m.home, '别处来的.json'); f.write_text(json.dumps({'subscriptions': [sub('Notion', '2027-01-21')], 'cards': m.saved()['cards'], 'version': 2})); m.press('返回'); m.do('edit Claude', 0.4); m.press('添加银行卡', 'JCB'); m.do('close', 0.6, f'import {f}', 0.3, 'open', 0.7); same(m.state()['停在'], ['card(nil)']); m.press('返回')
    # 这中间订阅删掉了，卡照样加得进去
    m.do('edit Notion', 0.5); m.press('添加银行卡', '银联'); m.do('close', 0.6, 'window subs', 0.8); m.press('Notion', '删除', '永久删除'); m.do('shut', 0.5, 'open', 0.7); same(m.state()['停在'], ['card(nil)']); m.fill('末四位', '0088'); m.press('添加'); m.do(0.3)
    same(cards(m), ['Visa 信用卡，尾号 1234：', '银联 信用卡，尾号 0088：']); assert '已添加 银联 0088' in m.text(); m.press('撤销'); same(cards(m), ['Visa 信用卡，尾号 1234：']); m.quit()

@scene
def 只选了借记卡的也留着():
    m = Mio([sub('Claude', '2027-01-20')], now=NOW); m.do('open', 0.7, 'card', 0.5); m.press('借记卡'); m.do('close', 0.6, 'open', 0.7); s = m.state(); same((s['停在'], s['新卡']), (['card(nil)'], '借记卡')); m.quit()

@scene
def 新建到一半绕去改卡_草稿还在():
    m = Mio([sub('Claude', '2027-01-20', card='Visa 1234')], now=NOW); m.do('open', 0.7, 'new DMIT', 0.4); m.press('Visa，尾号 1234'); m.do('card 1234', 0.5); m.press('Claude'); m.do(0.3); same(len(m.state()['停在']), 3)
    m.do('close', 0.6, 'open', 0.7); s = m.state(); same((s['停在'], s['草稿']), (['new'], 'DMIT 0 Visa 1234')); m.quit()

@scene
def 新分组写完直接点添加():
    m = Mio([sub('Claude', '2027-01-20', group='AI')], now=NOW); m.do('open add', 0.8, 'type DMIT 10元 每月 1月19日', 0.4); m.press('添加“DMIT”', '新分组'); m.do('type 服务器', 0.3, 'close', 0.6, 'open', 0.7); assert '服务器' in m.text(), '收起面板时丢了'
    m.press('添加银行卡', 'Visa'); m.fill('末四位', '1234'); m.press('新分组'); m.do('type 招行', 0.2); m.press('添加'); same(m.saved()['cards'][0]['group'], '招行'); m.press('新分组'); m.do('type 云', 0.2); m.press('添加'); m.do(0.3); same(one(m, 'DMIT')['group'], '云')
    # 写到一半删光了，还是原来那个
    m.do('edit DMIT', 0.5); m.press('新分组'); m.do('type 临时', 0.9); same(one(m, 'DMIT')['group'], '临时'); m.do('retype ', 0.9); same(one(m, 'DMIT')['group'], '云'); m.quit()

@scene
def 写新分组时按Esc_只退掉它():
    m = Mio([sub('Claude', '2027-01-20', group='AI')], now=NOW); m.do('open', 0.7, 'edit Claude', 0.6); m.press('新分组'); m.do('type 临时', 0.8); same(one(m, 'Claude')['group'], '临时')
    m.do('tap esc', 0.8); same(len(m.state()['停在']), 1, '还在这一页'); same(one(m, 'Claude')['group'], 'AI', '回到原来的'); m.do('tap esc', 0.5); same(m.state()['停在'], [], '再按一次才退回去')
    # 填到一半的新卡，不会跟着一起丢
    m.do('card', 0.5); m.press('Visa'); m.fill('末四位', '1234'); m.press('新分组'); m.do('type 招', 0.3, 'tap esc', 0.4); same(m.state()['新卡'], 'Visa 信用卡，尾号 1234')
    m.do('window cards', 0.9); m.quit()

@scene
def 盖在下面的页不抢快捷键():
    m = Mio([sub('Claude', '2027-01-20')], now=NOW); m.do('open add', 0.8, 'type DMIT 10元 每月 1月19日', 0.4); m.press('添加“DMIT”', '添加银行卡', 'Visa'); m.fill('末四位', '1234'); m.do('tap return', 0.6); s = m.state(); same((s['停在'], s['草稿']), (['add', 'new'], 'DMIT 10 Visa 1234'), '先加卡')
    m.do('tap return', 0.6); same(m.state()['停在'], []); same(cards(m), ['Visa 信用卡，尾号 1234：DMIT']); m.do('edit DMIT', 0.6, 'tap n', 0.4); same(len(m.state()['停在']), 1); m.do('back', 0.5, 'tap n', 0.5); same(m.state()['停在'], ['add']); m.quit()

@scene
def 外面的程序来监听_一概不收_界面照样能读():
    m = Mio([sub('Claude', '2027-01-20')], now=NOW); m.do('open', 0.6, 'window subs', 0.9)
    same(subprocess.run([AX, str(m.p.pid), 'listen'], capture_output=True, text=True).stdout.split(), ['不收'] * 3); assert 'Claude' in m.text(); m.quit()


@scene
def 没存上的不写已保存_窗口里也说一声():
    m = Mio([sub('Claude', '2027-01-20', card='Visa 1234')], now=NOW); m.do('window cards', 0.9); m.press('Visa，尾号 1234', '借记卡'); m.do(0.3); assert '已保存' in m.text()
    try: os.chmod(m.home, 0o500); m.press('虚拟卡'); m.do(0.3); t = m.text(); assert '没有存上' in t and '已保存' not in t, t
    finally: os.chmod(m.home, 0o700)
    m.press('信用卡'); m.do(0.3); assert '已保存' in m.text(); same(m.saved()['cards'][0]['kind'], 'credit')
    # 写字的隔一会儿才存，存进去了才说；没存上的，“已添加”不能盖掉它
    m.do(1.8); m.fill('末四位', '5678'); assert '已保存' not in m.text(), '还没存就说存了'; m.do(0.8); assert '已保存' in m.text(); m.press('返回')
    try: os.chmod(m.home, 0o500); m.press('添加', 'JCB'); m.fill('末四位', '0088'); m.press('添加'); m.do(0.2); t = m.text(); assert '没有存上' in t and '已添加' not in t, t
    finally: os.chmod(m.home, 0o700)
    m.quit()

@scene
def 两个窗口改同一张卡():
    m = Mio([sub('Claude', '2027-01-20', card='Visa 1234'), sub('ChatGPT', '2027-01-21', card='万事达 5678'), sub('Notion', '2027-01-22')], now=NOW); m.do('window cards', 0.9); m.press('Visa，尾号 1234'); m.do(0.4)
    m.do('open', 0.7, 'card Visa', 0.5); m.fill('末四位', '9999'); m.do('close', 0.7); same(m.typed('末四位'), '9999', '窗口里那一格也变了')
    # 在窗口里记成用这张付，又去面板里换了一张：撤销前一步时，后选的那张留着
    m.press('Notion'); m.do('open', 0.6, 'edit Notion', 0.5); m.press('万事达，尾号 5678'); m.do('close', 0.5); m.press('撤销'); same(cards(m), ['Visa，尾号 9999：Claude', '万事达，尾号 5678：ChatGPT、Notion']); m.quit()

@scene
def 只留末四位():
    m = Mio([sub('Claude', '2027-01-20')], now=NOW); m.do('open', 0.7, 'card', 0.6); m.press('Visa'); m.fill('末四位', '1234'); m.do('type 5', 0.2); same(m.typed('末四位'), '1234', '多打一位的不理'); m.fill('末四位', '4111 1111 1111 9876'); same(m.typed('末四位'), '9876', '粘了整个卡号'); m.fill('末四位', 'a'); same(m.typed('末四位'), '9876', '误按的字母不算')
    m.press('新分组'); m.do('type 招商银行 4111 1111 1111 1234', 0.3); same(m.typed('新分组'), '招商银行 1234', '先去掉卡号再截短'); m.do('retype ', 0.2)
    m.press('其他'); m.fill('种类', '我的 4111 1111 1111 1234'); same(m.typed('种类'), '我的 1234', '种类里粘了整个卡号'); m.fill('种类', 'PayPal'); m.fill('末四位', ''); m.press('添加'); m.do(0.3); same(cards(m), ['PayPal：']); assert '4111' not in Path(m.home, 'mio.json').read_text()
    # 自己写的“VISA”就是 Visa，不会多出一种
    m.do('card', 0.6); m.press('其他'); m.fill('种类', 'VISA'); m.fill('末四位', '1234'); m.press('添加'); m.do(0.3); same(m.saved()['cards'][1]['brand'], 'visa'); m.quit()

@scene
def 改一张卡_用它的订阅都跟着变():
    m = Mio([sub('Claude', '2027-01-20', card='Visa 1234'), sub('ChatGPT', '2027-02-21', card='Visa 1234'), sub('Notion', '2027-01-22')], now=NOW); m.do('window cards', 0.9); t = m.text(); assert '2 个订阅' in t and '未来 30 天 $20.00' in t, t
    m.press('Visa，尾号 1234'); m.fill('末四位', '56'); same(cards(m)[0][:12], 'Visa，尾号 1234', '没凑够四位的不存'); m.fill('末四位', '5678'); m.press('虚拟卡'); m.do(0.8); same(cards(m), ['Visa 虚拟卡，尾号 5678：Claude、ChatGPT']); c = m.saved()['cards'][0]; same((c['brand'], c['kind'], c['last4']), ('visa', 'virtual', '5678'))
    # 还没选卡的，在这里点一下就记上
    m.press('Notion'); same(cards(m), ['Visa 虚拟卡，尾号 5678：Claude、ChatGPT、Notion']); m.press('撤销'); same(cards(m), ['Visa 虚拟卡，尾号 5678：Claude、ChatGPT'])
    m.press('Claude'); m.do(0.4); assert '多久扣一次' in m.text(); m.press('返回', '返回'); m.do(0.4); assert 'Visa 虚拟卡，尾号 5678, 2 个订阅' in m.text(), m.text(); m.quit()

@scene
def 删卡要确认_能撤销():
    m = Mio([sub('Claude', '2027-01-20', card='Visa 1234'), sub('ChatGPT', '2027-01-21', card='Visa 1234'), sub('旧的', '2027-01-22', card='Visa 1234', ended='2026-12-01'), sub('DMIT', '2027-01-23', card='万事达 5678')], now=NOW); m.do('open', 0.7, 'card 1234', 0.4, 'window cards', 0.9); m.press('Visa，尾号 1234, 2 个订阅', '删除')
    assert '3 个订阅记着这张卡' in m.text(), m.text(); m.press('取消'); same(len(cards(m)), 2); m.press('删除'); m.do(0.3); m.press('删除'); m.do(0.4); same(cards(m), ['万事达，尾号 5678：DMIT']); same(m.state()['停在'], [], '面板里开着的那一页也退掉'); assert not any('card' in s for s in m.saved()['subscriptions'][:3])
    # 撤销前给其中一个选了别的卡，不把它改回去
    m.do('edit ChatGPT', 0.6); m.press('万事达，尾号 5678', '撤销'); same(cards(m), ['Visa，尾号 1234：Claude、旧的', '万事达，尾号 5678：ChatGPT、DMIT']); m.quit()

@scene
def 卡的分组():
    m = Mio([sub('Claude', '2027-01-20', card='招行 Visa 1234'), sub('ChatGPT', '2027-01-21', card='万事达 5678'), sub('DMIT', '2027-01-23', card='招行 银联 0088')], now=NOW); same([c.split('：')[0] for c in cards(m)], ['Visa，尾号 1234，招行', '银联，尾号 0088，招行', '万事达，尾号 5678']); m.do('window cards', 0.9); assert '没分组' in m.text()
    m.do('cardgroup 招行 招商银行', 0.3); assert '招商银行' in m.text(); m.do('cardgroup 招商银行', 0.4); same([c.split('：')[0] for c in cards(m)], ['Visa，尾号 1234', '万事达，尾号 5678', '银联，尾号 0088']); assert '没分组' not in m.text(); m.press('撤销'); same(cards(m)[1], '银联，尾号 0088，招商银行：DMIT')
    m.press('万事达，尾号 5678', '新分组'); m.do('type 工商银行北京分行国贸支行', 0.2, 'type 营业部', 0.2); same(m.typed('新分组'), '工商银行北京分行国贸支行', '太长的'); m.press('招商银行'); m.do(0.3); same(m.saved()['cards'][1]['group'], '招商银行'); m.quit()

@scene
def 以前写的卡自动变成卡_原来的文件留着():
    old = json.dumps({'version': 1, 'subscriptions': [sub('Claude', '2027-01-20', card='招行 Visa ••1234'), sub('ChatGPT', '2027-01-21', card='招行visa1234'), sub('DMIT', '2027-01-22', card='老婆的卡'), sub('Notion', '2027-01-23', card='')], 'settings': {'theme': 'light'}}, ensure_ascii=False); home = tempfile.mkdtemp(prefix='mio-'); Path(home, 'mio.json').write_text(old)
    m = Mio(home=home, now=NOW); same(cards(m), ['Visa，尾号 1234，招行：Claude、ChatGPT', '老婆的卡：DMIT']); m.do('end DMIT', 0.3); same(m.saved()['version'], 2); same(Path(home, 'Backups/format-1.json').read_text(), old); m.quit()
    m = Mio(home=home, now=NOW); same(cards(m), ['Visa，尾号 1234，招行：Claude、ChatGPT', '老婆的卡：DMIT']); f = Path(home, '旧备份.json'); f.write_text(old.replace('1234', '9999')); m.do(f'import {f}', 0.3); same(cards(m)[0], 'Visa，尾号 9999，招行：Claude、ChatGPT'); same(Path(home, 'Backups/format-1.json').read_text(), old, '不会被盖掉'); m.quit()

@scene
def 截图里写着卡():
    visa, amex = {'brand': 'visa', 'last4': '1234'}, {'brand': 'amex', 'last4': '3005'}
    m = Mio([sub('Claude', '2027-01-20', card='招行 Visa 信用卡 1234')], now=NOW, reader=[[bill('Netflix', cards=[visa])], [bill('Figma', cards=[amex])], [bill('Linear', cards=[visa, amex])], [bill('GitHub', cards=[{'brand': '', 'last4': '7777'}])], [bill('iCloud', cards=[{'brand': '', 'kind': 'debit', 'last4': '5555'}])]])
    def shoot(name): m.do('open', 0.6, 'copy image', 'paste'); m.until('填好', lambda s: s['停在'] == ['add', 'new'] and not s['在看']); m.do(0.4); assert name in m.state()['草稿']
    shoot('Netflix'); same(m.state()['草稿'], 'Netflix 20 Visa 1234', '存过的直接选好'); assert '页面上' not in m.text(); m.press('添加'); m.do(0.5)
    shoot('Figma'); same(m.state()['草稿'], 'Figma 20 '); assert '页面上写着这张，点一下存起来' in m.text(); m.press('美国运通，尾号 3005'); same(m.state()['草稿'], 'Figma 20 美国运通 3005'); m.do(0.3); assert '页面上' not in m.text(); m.press('添加'); m.do(0.5)
    shoot('Linear'); same(m.state()['草稿'], 'Linear 20 ', '好几张的不猜'); assert '页面上有几张卡' in m.text(); m.press('美国运通，尾号 3005'); same(m.state()['草稿'], 'Linear 20 美国运通 3005'); m.press('添加'); m.do(0.5)
    shoot('GitHub'); same(m.state()['草稿'], 'GitHub 20 '); assert '页面上' not in m.text(), '看不出是哪种卡的不提'; m.press('添加'); m.do(0.5)
    shoot('iCloud'); m.press('借记卡，尾号 5555'); same(m.state()['草稿'], 'iCloud 20 借记卡 5555'); m.press('添加'); m.do(0.4); same(cards(m), ['Visa 信用卡，尾号 1234，招行：Claude、Netflix', '美国运通，尾号 3005：Figma、Linear', '借记卡，尾号 5555：iCloud']); m.quit()

# ---- 看账单 ----

def bill(name='Claude', amount=20, cycle=(1, 'month'), day='2027-01-09', **more):
    b = {'name': name, 'currency': 'USD', 'trial': False, 'stopped': False, 'amounts': [], 'days': [], 'cards': [], **more}
    if amount: b['amount'] = amount
    if cycle: b['cycle'] = {'count': cycle[0], 'unit': cycle[1]}
    if day: b['day'] = day
    return b

def called(m): return Path(m.home, 'reader.log').read_text().split()
def at(*pages): return lambda s: s['停在'] == list(pages) and not s['在看']

@scene
def 粘贴账单就填好_点添加才保存():
    m = Mio(now=NOW, reader=[[bill(brand='claude', amount=17.99, cycle=(3, 'month'))]]); m.do('open', 0.7, 'copy image', 'paste'); s = m.state(); same(s['停在'], ['add'], '在列表里按 ⌘V 就行'); same(s['在看'], True); assert '正在看账单' in m.text()
    m.until('填好', at('add', 'new')); same(m.state()['草稿'], 'Claude 17.99 '); assert '按截图填好了' in m.text(); same(m.saved()['subscriptions'], [], '还没保存')
    m.press('添加'); m.do(0.6); s = one(m, 'Claude'); same((s['amount'], s['currency'], s['cycle'], s['anchor'], s['icon'], s.get('trial', False)), ('17.99', 'USD', {'count': 3, 'unit': 'month'}, '2027-01-09', 'claude', False)); same(called(m), ['2026-12-24']); m.quit()

@scene
def 截图里拿不准的_要点一下才能添加():
    m = Mio(now=NOW, reader=[[bill('甲', cycle=None, day=None, days=['2027-01-08', '2027-08-01'])]]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('填好', at('add', 'new')); time.sleep(0.5)
    t = m.text(); assert '还差扣款周期、扣款日' in t and '分不清是哪天' in t, t
    try: m.press('添加'); raise SystemError('没填完也能添加')
    except AssertionError: pass
    m.press('8月1日', '年', '添加'); m.do(0.6); s = one(m, '甲'); same((s['cycle'], s['anchor']), ({'count': 1, 'unit': 'year'}, '2027-08-01')); m.quit()

@scene
def 只写了符号的_要选是哪种货币():
    m = Mio(now=NOW, settings={'language': 'zh-Hans'}, reader=[[bill('甲', amount=10.99, currency=None)]]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('填好', at('add', 'new')); time.sleep(0.5); t = m.text(); assert '还差货币' in t and '16 天后扣款' in t, t
    try: m.press('添加'); raise SystemError('没选货币也能添加')
    except AssertionError: pass
    m.quit()

@scene
def 一张截图里好几个_一个个加():
    m = Mio(now=NOW, reader=[[bill('甲'), bill('乙', day='2027-02-03'), bill('丙')]]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('列出来', at('add', 'found')); time.sleep(0.5); assert '找到 3 个订阅' in m.text()
    m.press('甲', '添加'); same(m.state()['认到'], ['甲，加了', '乙', '丙'], '加完一个回到单子'); same(m.state()['停在'], ['add', 'found'])
    m.press('撤销'); same(m.state()['认到'], ['甲', '乙', '丙'], '撤销后又能加'); same(m.saved()['subscriptions'], [])
    m.press('乙', '添加'); m.do('close', 0.6, 'open', 0.7); same(m.state()['认到'], ['甲', '乙，加了', '丙'], '收起再打开，单子还在')
    m.press('甲', '添加', '丙', '添加'); m.do(0.4); same(m.state()['停在'], [], '全加完回到列表'); same([s['name'] for s in m.saved()['subscriptions']], ['乙', '甲', '丙']); m.quit()

@scene
def 不再扣款的先问_看不出来的说清楚():
    m = Mio(now=NOW, reader=[[bill('甲', day=None, stopped=True)], [], {'code': 3}, [bill('甲', day=None, stopped=True)]]); m.do('open add', 0.7, 'copy image', 'paste'); s = m.until('先问', lambda s: s['问']); same(s['问'], '这个订阅不会再扣款了'); time.sleep(0.4); m.press('不用记了'); same(m.state()['停在'], ['add'])
    m.do('paste'); m.until('没看出来', lambda s: s['提示'].startswith('没看出订阅信息')); same(m.state()['停在'], ['add'])
    m.do('paste'); m.until('没看成', lambda s: s['提示'].startswith('这张图没看成'))
    m.do('paste'); m.until('先问', lambda s: s['问']); time.sleep(0.4); m.press('还是要记'); same(m.state()['停在'], ['add', 'new']); m.quit()

@scene
def 小进程不回话就换一个再来():
    # 等待时间按十分之一算：先等 8 秒，再等 20 秒，最后一次 150 秒
    m = Mio(now=NOW, reader=[[bill('甲')], {'hang': True}, {'hang': True}, [bill('乙')], {'code': 9}, {'after': 1.8, 'bills': [bill('丙')]}]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('第一次', at('add', 'new')); same(m.state()['草稿'], '甲 20 '); m.press('返回')
    m.do('paste'); m.until('第三个回话了', at('add', 'new')); same(m.state()['草稿'], '乙 20 '); same(len(called(m)), 4); same(m.state()['头一次'], False); m.press('返回')
    # 出过一次错，下一次就当没准备过：等久一点，并且说明
    m.do('paste'); m.until('没看成', lambda s: s['提示']); m.do('paste', 1.6); same(m.state()['头一次'], True); assert '第一次用要准备半分钟左右' in m.text(); m.until('还是填好了', at('add', 'new')); same(m.state()['草稿'], '丙 20 '); m.quit()

@scene
def 选了哪个金额_周期就跟着哪个():
    both = {**bill('Notion'), 'amount': None, 'cycle': None, 'amounts': [{'amount': 8, 'currency': 'USD', 'cycle': {'count': 1, 'unit': 'month'}}, {'amount': 96, 'currency': 'USD', 'cycle': {'count': 1, 'unit': 'year'}}]}
    half = {**both, 'amounts': [both['amounts'][0], {'amount': 96, 'currency': 'USD'}]}
    m = Mio(now=NOW, reader=[[both], [half]]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('认出来', at('add', 'new')); m.do(0.4); assert '还差金额、扣款周期' in m.text(), m.text()
    m.press('$8.00 每月'); m.do(0.3); assert '一年约 $96.00' in m.text(); m.press('$96.00 每年'); m.do(0.3); t = m.text(); assert '一年约 $96.00' in t and '按截图填好了' in t, t; m.press('返回'); m.do(0.4)
    # 另一个没写是多久一次：先点了每月的，再换成它，周期要重新选
    m.do('paste'); m.until('认出来', at('add', 'new')); m.do(0.4); m.press('$8.00 每月'); m.do(0.3); assert '按截图填好了' in m.text(); m.press('$96.00'); m.do(0.3); assert '还差扣款周期' in m.text(), m.text(); m.quit()

@scene
def 换一个金额_上一个带来的都不算():
    offers = [{'amount': 10.5, 'currency': 'EUR', 'cycle': {'count': 4, 'unit': 'week'}}, {'amount': 1200}]
    m = Mio(now=NOW, reader=[[{**bill('甲'), 'amount': None, 'currency': None, 'cycle': None, 'amounts': offers}]]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('认出来', at('add', 'new')); m.do(0.4)
    m.press('€10.50 每 4 周'); m.do(0.3); assert '按截图填好了' in m.text(), m.text(); same((m.typed('金额'), m.typed('间隔')), ('10.50', '4'))
    m.press('1200'); m.do(0.3); t = m.text(); assert '还差货币、扣款周期' in t and '每隔' not in t, t; same(m.typed('金额'), '1200')
    m.press('€10.50 每 4 周'); m.do(0.3); m.press('添加'); m.do(0.5); s = one(m, '甲'); same((s['amount'], s['currency'], s['cycle']), ('10.5', 'EUR', {'count': 4, 'unit': 'week'})); m.quit()

@scene
def 看到一半走开_回来接着填():
    slow = {'after': 0.7, 'bills': [bill('甲')]}
    m = Mio(now=NOW, reader=[{'after': 2.6, 'bills': [bill('甲')]}, slow, {'after': 0.7, 'bills': []}]); m.do('open add', 0.7, 'copy image', 'paste', 0.3, 'close', 0.6, 'open', 0.5); s = m.state(); same((s['停在'], s['在看']), (['add'], True), '还没看完就回来'); m.until('填好', at('add', 'new')); m.press('返回', '返回')
    m.do('open add', 'paste', 0.3, 'close'); m.until('看完了', lambda s: not s['在看']); same(m.state()['面板'], False, '不会自己弹出来'); m.do('open', 0.7); s = m.state(); same((s['停在'], s['草稿']), (['add', 'new'], '甲 20 '), '看完了才回来'); m.press('返回', '返回')
    m.do('open add', 'paste', 0.3, 'close'); m.until('看完了', lambda s: not s['在看']); m.do('open', 0.5); same(m.state()['提示'][:7], '没看出订阅信息', '没看出来的，回来也说一声'); m.quit()

@scene
def 看账单时取消或退回去_就不要了():
    slow = {'after': 1, 'bills': [bill('甲')]}
    m = Mio(now=NOW, reader=[slow]); m.do('open add', 0.7, 'copy image', 'paste', 0.4); m.press('取消'); same(m.state()['在看'], False); m.do(1); same(m.state()['停在'], ['add'], '取消')
    m.do('paste', 0.3); m.press('返回'); m.do(1.4); s = m.state(); same((s['停在'], s['草稿']), ([], ''), '退回去')
    m.do('open add', 0.4, 'paste', 0.3); m.press('返回'); m.do('close', 1.4, 'open', 0.6); s = m.state(); same((s['停在'], s['草稿']), ([], ''), '退回去再收起，下次打开也不出现')
    m.do('open add', 0.4, 'paste', 0.3); m.press('返回'); m.do('open add', 1.4); same(m.state()['停在'], ['add'], '退回去又进来，旧的不算数'); m.press('返回')
    # 等着的时候自己挑了一个，不会被截图的结果顶掉
    m.do('open add', 0.4, 'paste', 0.3, 'new 自己填的', 1.4); s = m.state(); same((s['停在'], s['草稿']), (['add', 'new'], '自己填的 0 ')); m.quit()

@scene
def 手填到一半又去截图_两份都在():
    m = Mio(now=NOW, reader=[{}, [bill('截图的')]]); m.do('open', 0.7, 'new 手填的', 0.4, 'scan'); same(m.state()['面板'], False, '给要选的窗口让开'); m.until('选好就亮出来', lambda s: s['面板']); m.until('填好', at('add', 'new')); same(m.state()['草稿'], '截图的 20 '); same(called(m), ['pick', '2026-12-24'])
    time.sleep(0.4); m.press('添加'); m.do(0.4, 'close', 0.6, 'open', 0.7); s = m.state(); same((s['停在'], s['草稿']), (['new'], '手填的 0 ')); m.quit()
    # 截图没看出来，改成自己写：写的字和先前那份草稿都不丢
    m = Mio(now=NOW, reader=[{}, []]); m.do('open', 0.7, 'new 手填的', 0.4, 'scan'); m.until('没看出来', lambda s: s['面板'] and s['停在'] == ['add'] and '没看出' in s['提示']); m.do('type Claude 20', 0.3, 'close', 0.6, 'open', 0.7); s = m.state(); same((s['停在'], s['搜索']), (['add'], 'Claude 20'))
    m.press('返回'); m.do('close', 0.6, 'open', 0.7); s = m.state(); same((s['停在'], s['草稿']), (['new'], '手填的 0 ')); m.quit()

@scene
def 收着时看完两张_一张都不丢():
    slow = lambda n: {'after': 0.6, 'bills': [bill(n)]}
    m = Mio(now=NOW, reader=[slow('甲'), slow('乙')]); m.do('open add', 0.7, 'copy image', 'paste', 0.2, 'close'); m.until('甲看完', lambda s: not s['在看']); m.do('open', 0.6, 'close', 0.5, 'open add', 0.5); same(m.state()['草稿'], '甲 20 ')
    m.press('返回'); m.do('paste', 0.2, 'close'); m.until('乙看完', lambda s: not s['在看']); m.do('open', 0.6); same(m.state()['草稿'], '乙 20 '); m.quit()

@scene
def 写到一半去选窗口_写的还在():
    m = Mio(now=NOW, reader=[{}, [bill('截图的')]]); m.do('open add', 0.7, 'type Claude 20', 0.4, 'scan'); m.until('填好', at('add', 'new')); same(m.state()['草稿'], '截图的 20 '); time.sleep(0.4); m.press('添加'); m.do(0.5, 'close', 0.6, 'open', 0.7)
    same(m.state()['停在'], ['add']); assert 'Claude' in m.text() and '20' in m.text(), m.text(); m.quit()

@scene
def 一连粘贴两次_只看后一张():
    m = Mio(now=NOW, reader=[{'of': {'甲图': {'after': 0.8, 'bills': [bill('甲')]}, '乙图': [bill('乙')]}}]); [Path(m.home, n).write_text(n) for n in ('甲图', '乙图')]
    for gap in (0.3, 0):  # 前一张已经在看了，和还没来得及看
        m.do('open add', 0.6, f'copy image {m.home}/甲图', 'paste', gap, f'copy image {m.home}/乙图', 'paste'); m.until('填好', at('add', 'new')); same(m.state()['草稿'], '乙 20 '); m.do(1.2); s = m.state(); same((s['停在'], s['草稿']), (['add', 'new'], '乙 20 '), '前一张回来晚了，不算数'); m.press('返回', '返回')
    m.quit()

@scene
def 前一张没看成_不挡着后一张():
    m = Mio(now=NOW, reader=[{'after': 0.5, 'code': 6}, {}, {'after': 0.7, 'bills': [bill('乙')]}]); m.do('open add', 0.7, 'copy image', 'paste', 0.1, 'close'); m.until('第一张没看成', lambda s: not s['在看'])
    m.do(0.5, 'scan'); m.until('选好就亮出来', lambda s: s['面板']); m.do('close'); m.until('看完了', lambda s: not s['在看']); m.do(0.4, 'open', 0.6); s = m.state(); same((s['停在'], s['草稿'], s['提示']), (['add', 'new'], '乙 20 ', '')); m.quit()

@scene
def 一直不回话_不留在后台():
    # 平常等三次，头一次用只等一次。演练里等的时间是平时的十分之一
    left = lambda m: subprocess.run(['pgrep', '-P', str(m.p.pid)], capture_output=True, text=True).stdout.split()
    m = Mio(now=NOW, reader=[[bill('甲')], {'hang': True}]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('准备好了', at('add', 'new')); m.press('返回'); m.do('paste', 0.4); assert left(m), '正在看'
    m.until('三次都没回话', lambda s: not s['在看'], 25); s = m.state(); same((s['提示'], s['停在'], len(called(m)), left(m)), ('这张图没看成，再试一次', ['add'], 4, []))
    m.do(3.5, 'paste'); m.until('没看成过的，只等一次', lambda s: not s['在看'], 25); same((len(called(m)), left(m)), (5, [])); m.quit()

@scene
def 选窗口界面开着_就一直等():
    """系统的界面开了就收不回来，只有选了或取消才会关。先走开一会儿再选，也得有人接；没人接了，再按一次要能接上"""
    m = Mio(now=NOW, reader=[{'after': 10}, [bill('甲')], {'hang': True}, {}, [bill('乙')]]); m.do('scan'); m.until('过了很久才选', at('add', 'new'), 20); same(m.state()['草稿'], '甲 20 '); m.press('返回'); m.do('close', 0.6)
    m.do('scan', 0.8, 'scan'); m.until('再按一次', at('add', 'new')); same(m.state()['草稿'], '乙 20 '); same(subprocess.run(['pgrep', '-P', str(m.p.pid)], capture_output=True, text=True).stdout, '', '不留在后台'); m.quit()

@scene
def 选窗口跨过零点_按选的那天算():
    m = Mio(now='2026-12-24T23:59:57', reader=[{'after': 5}, [bill('甲')]]); m.do('scan'); m.until('过了零点才选', at('add', 'new'), 12); same(called(m), ['pick', '2026-12-25']); m.quit()

@scene
def 自己选的货币_收起再打开还算数():
    m = Mio(now=NOW, reader=[[{**bill('甲'), 'amount': None, 'currency': None, 'amounts': [{'amount': 15}, {'amount': 1200}]}]]); m.do('open add', 0.7, 'copy image', 'paste'); m.until('认出来', at('add', 'new')); m.do(0.4); m.press('15'); m.do(0.3); assert '还差货币' in m.text(), m.text()
    m.do('currency CNY', 0.3); assert '还差' not in m.text(), m.text(); m.do('close', 0.6, 'open', 0.7); m.press('1200'); m.do(0.3); assert '还差' not in m.text(), '选过的货币不能丢'
    m.press('添加'); m.do(0.5); s = one(m, '甲'); same((s['amount'], s['currency']), ('1200', 'CNY')); m.quit()

@scene
def 选窗口时点了取消_什么都不发生():
    m = Mio(now=NOW, reader=[{'code': 5}, {'code': 6}]); m.do('scan', 1); s = m.state(); same((s['面板'], s['在看'], s['停在']), (False, False, [])); m.do('open', 0.6); same(m.state()['提示'], ''); m.do('close', 0.6)
    m.do('scan', 1, 'open', 0.5); same(m.state()['提示'], '这张图没看成，再试一次', '出了错要说'); m.quit()

@scene
def 在管理窗口里也能看账单():
    m = Mio(now=NOW, reader=[[bill('甲')], {}, [bill('乙')]]); m.do('window subs', 1, 'copy image', 'paste window', 1.4); m.press('添加'); m.do(0.4); same([s['name'] for s in m.saved()['subscriptions']], ['甲'])
    m.press('添加', '选账单窗口'); m.do(1.6); assert '按截图填好了' in m.text(); same(m.state()['面板'], False, '结果回到窗口里'); m.press('添加'); m.do(0.4); same([s['name'] for s in m.saved()['subscriptions']], ['甲', '乙']); m.quit()

@scene
def 复制的是什么_分得清():
    m = Mio(now=NOW, reader=[[]]); png = str(ROOT / 'Resources/Mio.png'); Path(m.home, '截图.png').write_bytes(b'x'); m.do('open add', 0.7)
    assert '没当成图' not in m.do('copy image', 'paste'); assert '没当成图' not in m.do(f'copy file {m.home}/截图.png', 'paste'), '访达里复制的图片'
    assert '没当成图' in m.do('copy cells', 'paste'), '表格里复制的几格还是文字'; assert '没当成图' in m.do('copy text', 'paste')
    m.until('都看完了', lambda s: not s['在看']); time.sleep(0.5); m.press('粘贴账单截图'); same(m.state()['提示'], '剪贴板里没有图。先按 ⌃⇧⌘4 截下账单，再来粘贴'); m.quit()

@scene
def 真的认一张图():
    """用真的小进程。刚编译完第一次认，系统要准备半分钟左右"""
    m = Mio(now='2026-12-24T14:00:00'); m.do('open add', 0.7, f'copy image {ROOT}/scripts/sample.png', 'paste'); s = m.until('认出来', lambda s: not s['在看'], 160); same((s['停在'], s['草稿']), (['add', 'new'], 'Spotify 11.99 ')); m.do(0.4); m.press('添加'); m.do(0.5)
    s = one(m, 'Spotify'); same((s['amount'], s['currency'], s['cycle'], s['anchor'], s['icon']), ('11.99', 'GBP', {'count': 1, 'unit': 'month'}, '2027-01-21', 'spotify')); m.quit()

# ---- 许可 ----

@scene
def 没开系统通知就引导一次_开了马上消失():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00', notes=True); m.do('access denied', 'open', 0.8); same(m.state()['许可'], 'denied'); assert '让提醒更可靠' in m.text()
    m.press('去打开 允许系统通知'); assert '去系统设置' in m.do('state')
    m.do('close', 0.6, 'access allowed', 'open', 0.9); same(m.state()['许可'], 'allowed'); assert '让提醒更可靠' not in m.text()
    m.do('login off', 0.4); assert '登录时打开 Mio' in m.text(); m.press('去打开 登录时打开 Mio'); assert '让提醒更可靠' not in m.text(); m.do('login off', 0.4); m.press('不再提示'); same(m.saved()['settings']['setupSeen'], True); m.quit()

def asked(m): p = Path(m.home, 'update.log'); return [x for x in p.read_text().split() if x != '说完'] if p.exists() else []

@scene
def 有新版时首页说一声_一天只查一次_点叉就不提():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00', settings=SEEN, update={'check': ['found 9.9']}); time.sleep(0.4); same(asked(m), [], '刚启动不查')
    m.do('open', 1); assert 'Mio 有新版 9.9' in m.text(); m.do('close', 0.5, 'open', 0.6, 'wake', 0.5); same(asked(m), ['check'], '同一天')
    m.press('这一版不再提示'); assert '有新版' not in m.text(); m.do('close', 0.5, 'jump 90000', 'wake', 0.6); same(asked(m), ['check'] * 2, '第二天'); m.do('open', 0.7); assert '有新版' not in m.text(), '点过叉的'
    m.do('close', 0.5, 'window general', 1.2); assert '有新版 9.9' in m.text(); m.press('看看改了什么'); same(m.state()['去了'], 'https://github.com/AiHyo/Mio/releases/latest')
    m.press('自动检查更新'); same(m.saved()['settings']['autoUpdate'], False); m.do('jump 90000', 'wake', 0.6); same(asked(m), ['check'] * 2, '关掉以后'); m.press('自动检查更新'); m.do('jump -200000', 'wake', 0.6); same(asked(m), ['check'] * 3, '时钟往回拨过'); m.quit()

@scene
def 更新时看得到进度_没成也说清楚_换好后说一声():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00', settings=SEEN, update={'check': ['found 9.9'], 'install': ['progress 0.42', 1.5, 'fail 4005']})
    m.do('open', 1); m.press('更新'); assert '正在更新 42%' in m.text(); same(Path(m.home, 'updating.txt').read_text(), '9.9'); time.sleep(1.4); assert '没有更新成' in m.text(), m.text(); assert '有新版 9.9' in m.text(); assert not Path(m.home, 'updating.txt').exists(); home = m.quit()
    now = plistlib.loads((Path(APP).parent.parent / 'Info.plist').read_bytes())['CFBundleShortVersionString']; Path(home, 'updating.txt').write_text(now); m = Mio(home=home, now='2026-12-29T14:05:00'); time.sleep(1.3); assert f'已更新到 {now}' in m.text(), m.text(); assert not Path(home, 'updating.txt').exists(); m.quit()

@scene
def 更新下载到一半退出就不更新了_在换的不打断():
    def one(said, want):
        m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00', settings=SEEN, update={'check': ['found 9.9'], 'install': [said, 1.5]}); m.do('update go', 1); home = m.quit(); time.sleep(1.6); same(Path(home, 'update.log').read_text().split().count('说完'), want, said)
    one('progress 0.2', 1); one('installing', 2)

@scene
def 自己点检查更新_最新和连不上说得不一样():
    def one(word, want): m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00', settings={**SEEN, 'autoUpdate': False}, update={'check': [word]}); m.do('window general', 1.2); m.press('检查更新'); m.until(want, lambda s: want in m.text(), 3); m.quit()
    one('none', '已经是最新版'); one('fail 2001', '连不上 GitHub'); one('fail 1005', '拖进“应用程序”')

@scene
def 在系统设置里一打开_设置页马上变():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00', notes=True, settings={'noteStyle': 'system'}); m.do('access denied', 'window remind', 1.4)
    assert '被关掉了，现在还是由猫来送' in m.text(); m.do('access allowed'); m.until('页面变成已打开', lambda s: s['许可'] == 'allowed', 3); time.sleep(0.4); t = m.text(); assert '已打开' in t and '被关掉了' not in t; m.quit()

@scene
def 从没问过的_点了打开才去问():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00', notes=True); m.do('access unasked', 'open', 0.8); same(m.state()['许可'], 'unasked', '不会自己去问'); m.press('去打开 允许系统通知'); m.until('允许了', lambda s: s['许可'] == 'allowed', 3); m.quit()

@scene
def 更新后先说明再读密码():
    g = Gmail(); g.put('Chase <bank@example.com>', '账单'); m = Mio([], settings={'mailAccount': 'cat@example.com'}, gmail=g, locked=True)
    s = m.until('先说明', lambda s: s['问'] == 'Mio 更新好了'); same(s['邮箱'], 'locked', '还没去读')
    m.press('以后再说'); same(m.state()['邮箱'], 'locked'); assert '始终允许' in m.text()
    # 说明被点掉了，邮件还停着，菜单栏的猫不能装作没事
    m.do('close', 0.5); same(m.state()['图标'], '蓝'); m.do('open', 0.6); assert '邮件' in m.text() and '!' in m.text(), m.text(); m.do('tab mail', 0.5); m.press('继续'); m.until('连上', lambda s: s['邮箱'] == 'live' and s['未读'] == 1, 8)
    # 还没让读密码的时候标了已读，连上以后要补给 Gmail，不能变回未读
    m.do('close', 1.5); home = m.home; m.quit(); g.put('Notion <n@example.com>', '周报'); m = Mio(home=home, gmail=g, locked=True); m.until('先说明', lambda s: s['问'] == 'Mio 更新好了'); m.press('以后再说'); same(m.state()['未读'], 1)
    m.press('全部已读'); same(m.state()['未读'], 0); m.press('继续'); m.until('连上', lambda s: s['邮箱'] == 'live' and s['未读'] == 1, 8); time.sleep(0.5); same([l.seen for l in g.letters], [True, False], '第一封补标了已读，新来的那封还没读'); m.quit()
    # 有自己的证书时，问过这一次就不再问
    m = Mio([], settings={'mailAccount': 'cat@example.com'}, gmail=g, locked='last'); m.until('先说明', lambda s: s['问'] == 'Mio 更新好了'); t = m.text(); assert '以后更新不再问' in t and '始终允许' not in t, t; m.quit()

@scene
def 弹过通知后图标还在原位():
    m = Mio([sub('Claude', '2027-01-20')], now='2026-12-29T14:00:00'); before = m.do('aligned')
    assert '画在' in before[0], before
    m.do('letter 1', 1.2); same(m.do('aligned'), before, '弹一次之后'); m.do('fold', 0.5, 'note 1', 1.2); same(m.do('aligned'), before, '再弹一次之后'); m.quit()

@scene
def 菜单栏深浅一变_图标跟着换():
    for subs in ([], [sub('Claude', '2026-12-30')]):
        m = Mio(subs, now='2026-12-29T14:00:00')
        for look, face in (('light', '描边'), ('dark', '实心'), ('light', '描边')): same(m.do(f'bar {look}', 0.2, 'bar')[0].split()[1], face, look)
        m.quit()

@scene
def 摸小猫_按下就往手这边靠_蹭完回去():
    m = Mio(claude(), now=NOW); m.do('open', 0.7); rest = m.state()['小猫']
    for x, way in ((340, '往左蹭'), (380, '往右蹭')):
        m.do(f'down {x} 104', 0.05); same(m.state()['小猫'], way, '按着的时候'); m.do(f'up {x} 104'); m.until('蹭完', lambda s: s['小猫'] == rest, 3)
    m.press('摸摸猫'); same(m.state()['小猫'], '往右蹭', '用旁白按'); m.quit()

@scene
def 连摸三下小猫才笑_叼着信不张嘴():
    m = Mio(claude(), now=NOW); m.do('open', 0.7); rest = m.state()['小猫']
    def pat(n):
        for _ in range(n): m.do('down 380 104', 0.05, 'up 380 104', 0.15)
        return m.state()['小猫']
    same(pat(2), '往右蹭'); same(pat(1), '笑开了'); m.until('笑完', lambda s: s['小猫'] == rest, 3); same(pat(1), '往右蹭', '过一会儿再摸，从头算起'); m.do('mail live', 'tab mail', 0.8); same(m.state()['小猫'], 'mail', '有信了，马上叼起来')
    same(pat(3), '往右蹭', '嘴里有信'); m.quit()

@scene
def 减弱动态效果_摸小猫只换表情_身子不动():
    def one(job):
        calm, subs, pose = job; m = Mio(subs, now=NOW); m.do(f'calm {"on" if calm else "off"}', 'open', 3.6); same(m.state()['姿势'], pose)
        def pat(n, face, posture, what):
            m.until('静下来，偶尔眨一下眼不算', lambda x: x['猫在动'] == 0, 1); m.do(*['down 380 104', 0.05, 'up 380 104', 0.07] * n); s = m.state(); same((s['小猫'], s['姿势'], s['猫在动'] > 0), (face, posture, not calm), what)
        pat(3, '眯着眼' if calm else '笑开了', pose if calm else 'joy', '摸三下'); m.until('回到原样', lambda x: x['小猫'] == pose, 3)
        m.do('mail live', 'tab mail', 0.6 if calm else 3.4); pat(1, '眯着眼' if calm else '往右蹭', 'mail', '叼着信'); m.quit()
    with ThreadPoolExecutor(4) as pool: list(pool.map(one, [(calm, subs, pose) for calm in (True, False) for subs, pose in ((claude(), 'sleep'), ([sub('Claude', '2026-12-25')], 'awake'))]))

@scene
def 面板里不显示猫_弹窗和管理窗口里也没有_卡片照样由猫送():
    def one(on):
        m = Mio(claude() + [sub('Netflix', '2027-01-12', card='招行 Visa 信用卡 1234')], now=NOW, settings={'showCat': on})
        def seen(*steps): m.do(*steps, 0.7); return m.state()['几只猫']
        got = [seen('open'), seen('mail live', 'tab mail'), seen('tab subs', 'edit Claude')]; m.press('退订'); got += [seen(), seen('close', 'note 1'), seen('fold', 'window subs')]
        got += [seen('window look') - 4]; same(got, [1, 1, 1, 2, 1, 0, 0] if on else [0, 0, 0, 0, 1, 0, 0], '面板、邮件页、编辑页、弹窗、卡片、管理窗口、外观页'); m.quit()
    with ThreadPoolExecutor(2) as pool: list(pool.map(one, (True, False)))

@scene
def 换花色_菜单栏图标的花纹跟着换():
    m = Mio(now=NOW); looks = [(m.do(f'coat {c}', 0.1), m.do('bar'))[1][0] for c in ('patch', 'cream', 'apricot', 'grey')]; same(len(set(looks)), 4, str(looks)); m.quit()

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
    m = Mio([sub('Netflix', '2027-01-20')], now=NOW); m.do('open', 0.7); m.press('Netflix', '标记为已退订'); assert '已经退订 Netflix 了吗' in m.text(); m.press('还没退订'); same(one(m, 'Netflix').get('ended'), None, '取消后')
    m.press('标记为已退订', '是，已经退订了'); m.do(0.4); same(one(m, 'Netflix')['ended'], '2026-12-24'); assert '一年少花 $240.00' in m.text()
    m.press('撤销'); same(one(m, 'Netflix').get('ended'), None, '撤销后'); m.press('Netflix', '标记为已退订', '是，已经退订了')
    m.do('window subs', 0.9); m.press('已退订', 'Netflix'); m.do(0.4); m.press('重新启用'); same(one(m, 'Netflix').get('ended'), None, '重新启用后'); m.quit()

@scene
def 删除要确认_不能恢复():
    m = Mio([sub('加错的', '2027-01-20'), sub('留着的', '2027-01-21')], now=NOW); m.do('open', 0.7); m.press('加错的', '删除'); assert '删除后不能恢复' in m.text(); m.press('取消'); same(len(m.saved()['subscriptions']), 2, '取消后')
    m.press('删除', '永久删除'); m.do(0.4); same([s['name'] for s in m.saved()['subscriptions']], ['留着的']); assert '撤销' not in m.text(), '删除不该能撤销'; m.quit()

@scene
def 知道了只管这一期():
    m = Mio([sub('Claude', '2026-12-25', **told('2026-12-25', '2026-12-24'))], now=NOW); m.do('open', 0.7); same(m.state()['待处理'], 1); m.press('知道了'); m.do(0.6)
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
    for word in ('万事达', '5678', 'mastercard'): m.fill('搜索订阅', word); t = m.text(); assert '没有找到' not in t and 'Claude' not in t and 'DMIT' in t, t
    m.fill('搜索订阅', '')
    m.press('外观', '蓝灰', '深色'); s = m.saved()['settings']; same((s['coat'], s['theme']), ('grey', 'dark')); m.press('提醒', '夜间不打扰'); same(m.saved()['settings']['quiet'], False); m.quit()

@scene
def 备份能导出和导入():
    m = Mio([sub('Claude', '2027-01-20'), sub('ChatGPT', '2027-01-21')], now=NOW, settings={'mailAccount': 'me@example.com'}); f = m.home + '/备份.json'
    m.do(f'export {f}'); assert 'me@example.com' not in Path(f).read_text(), '备份里不该有邮箱地址'; m.do('end Claude', f'import {f}', 0.3); same(one(m, 'Claude').get('ended'), None); same(m.saved()['settings']['mailAccount'], 'me@example.com', '邮箱连接不变')
    assert any(p.name.startswith('before-import') for p in Path(m.home, 'Backups').iterdir()), '导入前没有留一份'; Path(f).write_text('不是备份'); assert '导入失败' in ''.join(m.do(f'import {f}')); same(len(m.saved()['subscriptions']), 2); m.quit()

@scene
def 导入后设置马上生效():
    g = Gmail(); g.put('商店 <shop@example.com>', '全场五折', category='promotions'); m = linked(g); same(m.state()['未读'], 0); f = Path(m.home, '别处来的.json')
    f.write_text(json.dumps({'subscriptions': [sub('Claude', '2026-12-25')], 'settings': {'primaryOnly': False, 'theme': 'dark'}})); m.do(f'import {f}'); m.until('推广邮件也列出来', lambda s: s['未读'] == 1); s = m.state(); same((s['订阅'], s['卡片'], s['邮箱']), (1, 'Claude 明天扣款', 'live'), '该提醒的也照常提醒')
    f.write_text(json.dumps({'version': 9, 'subscriptions': []})); assert 'newer' in ''.join(m.do(f'import {f}')); same(len(m.saved()['subscriptions']), 1, '新版的备份不能导入'); m.quit()

@scene
def 撤销只改回那一项():
    m = Mio([sub('Claude', '2026-12-25', **told('2026-12-25', '2026-12-24'))], now=NOW); m.do('open', 0.7); m.press('知道了'); m.do(0.5, 'leads 7,2'); m.press('撤销'); s = one(m, 'Claude'); same((s.get('handled'), s['leads']), (None, [7, 2])); m.quit()

@scene
def 试试看不碰真数据():
    g = Gmail(); a = g.put('Chase <bank@example.com>', '账单'); m = linked(g); m.do('import ' + str(write(m.home, [sub('Claude', '2026-12-25', **told('2026-12-25', '2026-12-24'))])), 'window remind', 0.9); m.press('来一条试试'); m.do(0.6); same(m.state()['卡片'], 'Claude 明天扣款'); m.press('知道了'); m.do(0.6); same((m.state()['卡片'], one(m, 'Claude').get('handled')), ('', None))
    m.do('window mail', 0.6); m.press('来一封试试'); m.do(0.6); same(m.state()['卡片'], 'Chase'); m.press('标为已读'); m.do(0.8); same((m.state()['未读'], a.seen), (1, False)); m.quit()

@scene
def 一个订阅都没有_也能看看提醒的样子():
    for style in ('cat', 'system'):
        m = Mio(now=NOW, notes=True, settings={'noteStyle': style}); m.do('window remind', 0.9); m.press('来一条试试'); m.do(0.6); s = m.state()
        if style == 'cat': same(s['卡片'], '示例订阅 明天扣款'); m.press('已付'); m.do(0.8); same(m.state()['卡片'], '')
        else: same((s['卡片'], len(s['系统弹了'])), ('', 1)); assert '示例订阅 明天扣款' in str(s['系统弹了']), s['系统弹了']
        same((m.state()['订阅'], m.saved()['subscriptions']), (0, [])); m.quit()

@scene
def 管理窗口往下滚_内容不盖住标题():
    m = Mio([sub(n, '2027-01-20') for n in 'ABCDEFGHIJKLMN'], now=NOW)
    for pane in ('subs', 'cards', 'mail', 'remind', 'look', 'general'):
        said = m.do(f'window {pane}', 0.7, 'scroll 400')[-1]; tall = int(re.search(r'露出 (\d+)', said)[1]); assert tall < 540, f'{pane}：窗口高 578，滚动的那块有 {tall}，伸到标题里去了'
    m.quit()

@scene
def 新版本的数据不碰():
    home = tempfile.mkdtemp(prefix='mio-'); f = Path(home, 'mio.json'); f.write_text('{"version": 9, "items": {}}'); m = Mio(home=home, now=NOW); out = m.p.communicate(timeout=6)[0]; assert '打不开：' in out, out; same(m.p.returncode, 0); same([p.name for p in Path(home).iterdir()], ['mio.json']); same(f.read_text(), '{"version": 9, "items": {}}')

@scene
def 数据坏了用备份_并且说明():
    home = tempfile.mkdtemp(prefix='mio-'); Path(home, 'Backups').mkdir(); Path(home, 'Backups/mio-2026-12-23.json').write_text(json.dumps({'subscriptions': [sub('Claude', '2027-01-20')]})); Path(home, 'mio.json').write_text('{坏了')
    m = Mio(home=home, now=NOW); m.do('open', 0.8); t = m.text(); assert '已用备份恢复' in t and '12月23日' in t, t; m.press('知道了'); m.do('leads 7', 0.3); same(one(m, 'Claude')['leads'], [7]); assert any(p.name.startswith('mio-damaged') for p in Path(home).iterdir()); m.quit()

@scene
def 换语言马上生效():
    m = Mio([sub('Claude', '2026-12-30', **told('2026-12-30', '2026-12-29')), sub('Gym', '2027-01-20')], now='2026-12-29T14:00:00'); m.do('window general', 0.8); assert '登录时打开' in m.text()
    for lang, word, title in [('en-US', 'Open at login', 'Claude due tomorrow'), ('en-GB', 'Open at login', 'Claude due tomorrow'), ('ja', 'ログイン時に開く', 'Claude 明日支払い'), ('zh-Hant', '登入時打開', 'Claude 明天扣款'), ('zh-Hans', '登录时打开', 'Claude 明天扣款')]:
        m.do(f'lang {lang}', 0.4); assert word in m.text(), (lang, m.text()); m.do('note 1', 0.7); same(m.state()['卡片'], title, lang); m.do('fold', 0.5)
    m.do('lang en-GB', 0.3); same(m.saved()['settings']['language'], 'en-GB'); home = m.quit()
    m = Mio(home=home, now='2026-12-29T15:00:00'); m.do('open', 0.8); assert 'Next 30 days' in m.text() and 'Subscriptions' in m.text(), m.text(); m.quit()


# ---- 邮箱，连的是本机的假 Gmail ----

ME = 'me@example.com'
def write(home, subs): f = Path(home, '临时备份.json'); f.write_text(json.dumps({'subscriptions': subs})); return f
def linked(g, home=None, notes=False, subs=(), ahead=True, site=None, **settings):
    """已经连好、第一次列完的状态。ahead=False 是正文一封都没能提前取到，点开了才去取"""
    if home is None:
        home = tempfile.mkdtemp(prefix='mio-'); Path(home, 'mio.json').write_text(json.dumps({'subscriptions': list(subs), 'settings': {'theme': 'light', 'mailAccount': ME, **settings}}))
    if not ahead: g.shy = list(g.letters)
    m = Mio(home=home, now=NOW, gmail=g, notes=notes, site=site); m.until('连上', lambda s: s['邮箱'] == 'live')
    if not ahead: g.settle(); same(m.state()['取好'], []); g.shy = []
    return m

@scene
def 第一次连接_列出未读但不弹():
    g = Gmail(); g.put('Chase <bank@example.com>', '你的 12 月账单已经出来了', '还款截止日是 1 月 18 日。'); g.put(subject='很久以前', age=40 * 86400); g.put('看过的 <a@example.com>', '看过的', seen=True)
    g.put('商店 <shop@example.com>', '全场五折', category='promotions'); g.put('GitHub <noreply@example.com>', '=?乱=码', None, '<html><style>a{}</style><p>你的&nbsp;密钥</p><p>https://github.com/x 已添加</p>')
    m = Mio(now=NOW, gmail=g); m.do('window mail', 1); m.fill('Gmail 邮箱', ME); m.fill('应用专用密码', 'wrong wrong wrong w'); m.press('连接'); m.do(0.6); assert '不是登录密码' in m.text(), m.text(); same(m.state()['邮箱'], 'off')
    m.fill('应用专用密码', 'abcd efgh ijkl mnop'); m.press('连接'); s = m.until('连上', lambda s: s['邮箱'] == 'live'); m.do(0.8)
    same(s['信'], [['GitHub', '=?乱=码', '你的 密钥 已添加', '未读'], ['Chase', '你的 12 月账单已经出来了', '还款截止日是 1 月 18 日。', '未读']]); same(m.state()['卡片'], '', '第一次不弹'); assert '连上了' in m.text(); same(m.saved()['settings']['mailAccount'], ME)
    home = m.quit(); assert not any('abcdefghijklmnop' in p.read_text(errors='ignore') for p in Path(home).rglob('*') if p.is_file() and p.name != '钥匙串.json'), '密码不该写进文件'  # 那个是演练用的假钥匙串

@scene
def 新邮件马上弹_多封合并():
    g = Gmail(); m = linked(g); asked = len(g.log); t = time.time(); g.put('Chase <bank@example.com>', '账单', '1 月 18 日还款'); s = m.until('卡片', lambda s: s['卡片']); took = time.time() - t
    same((s['卡片'], s['内容'], s['未读']), ('Chase', ['账单', '1 月 18 日还款'], 1)); assert took < 2.5, f'太慢了：{took:.1f} 秒'; m.until('看完自己收起', lambda s: not s['卡片'], 9)
    for i in range(3): g.put(f'店{i} <{i}@example.com>', f'第{i}封'); time.sleep(0.15)
    s = m.until('合并', lambda s: '3' in s['卡片']); same((s['卡片'], s['内容']), ('来了 3 封新邮件', ['店2、店1、店0'])); m.quit()

@scene
def 搜索慢半拍也只弹一次_之后不再问():
    """Gmail 说来了信，有时要过几秒才搜得到。隔 5 秒、25 秒再各找一次，然后就安静地等。"""
    g = Gmail(); m = linked(g); g.settle(); start = len(g.log); g.put('Chase <bank@example.com>', '账单', lag=3); time.sleep(2); same(m.state()['卡片'], '', '还搜不到')
    s = m.until('再找一次就有了', lambda s: s['卡片'], 7); same(s['内容'][0], '账单'); m.do('fold', 0.6); wait(g, 'UID SEARCH UID 101:*', lambda: same(m.state()['卡片'], '', '不该再弹'))
    g.settle(); same([' '.join(l.split()[:2]) for l in g.log[start:]], ['NOOP', 'UID SEARCH', 'IDLE', 'NOOP', 'UID SEARCH', 'UID FETCH', 'UID FETCH', 'UID FETCH', 'IDLE', 'NOOP', 'UID SEARCH', 'UID SEARCH', 'IDLE'], '一封邮件前后问的话'); n = len(g.log); time.sleep(3); same(g.log[n:], [], '空闲时不该再去问服务器'); home = m.quit(); m = linked(g, home); m.do(1.5); same(m.state()['卡片'], '', '重启后也不再弹'); m.quit()

def wait(g, line, check=lambda: None, limit=36):
    """等服务器收到这一句：找新邮件的第三遍，最后才会不带条件地搜一次"""
    end = time.time() + limit
    while line not in g.log:
        assert time.time() < end, f'等了 {limit} 秒没等到 {line}'
        time.sleep(0.3); check()

@scene
def 一时取不到的_取到了照样弹():
    """三遍都取不到，就停在它前面，下次核对时再取"""
    g = Gmail(); m = linked(g); g.settle(); g.refuse = 'UID FETCH 101 '; g.put('Chase <bank@example.com>', '账单'); wait(g, 'UID SEARCH UID 101:*'); g.settle(); s = m.state(); same((s['卡片'], s['未读']), ('', 0), '还取不到')
    g.refuse = None; m.do('wake'); same(m.until('取到了', lambda s: s['卡片'])['内容'][0], '账单'); m.quit()

@scene
def 刚到就在手机上读了_不弹():
    g = Gmail(); m = linked(g); g.sneak = True; g.put('Chase <bank@example.com>', '账单'); m.until('收到', lambda s: s['信']); m.do(1); s = m.state(); same((s['卡片'], s['未读']), ('', 0)); m.quit()

@scene
def 服务器说个不停也不跟着转():
    g = Gmail(); g.put(subject='甲'); m = linked(g); g.chatty = True; g.put(subject='乙'); time.sleep(3); n = len(g.log); assert n < 120, f'3 秒里问了 {n} 句'; time.sleep(6); same(len(g.log) - n, 0, '歇着时又问的'); g.put(subject='丙'); m.do('wake'); m.until('人要看，还是马上去看', lambda s: s['未读'] == 3)
    g.lazy = 'SINCE'; n = g.count('SINCE'); m.do('wake')
    while g.count('SINCE') == n: time.sleep(0.05)
    g.put(subject='丁'); m.do('wake'); m.until('正核对着又要看，也不能漏', lambda s: s['未读'] == 4, 3); m.quit()
    # 每问一句都说又来了新的，其实没有
    g = Gmail(); m = linked(g); g.settle(); start = len(g.log); g.chatty = 'EXISTS'; g.put(subject='甲'); time.sleep(4); n = len(g.log); assert g.log[start:].count('NOOP') <= 40, f'一分钟里核对了 {g.log[start:].count("NOOP")} 次'; time.sleep(6); same(len(g.log) - n, 0, '歇着时又问的'); m.quit()

@scene
def 正核对时换了筛选条件_从头列一遍():
    g = Gmail(); a = g.put(subject='甲'); m = linked(g); g.settle(); m.do('window mail', 0.9); g.lazy = 'NOOP'; n = g.count('NOOP'); g.put('论坛 <f@example.com>', '回复', category='forums')
    while g.count('NOOP') == n: time.sleep(0.02)
    m.press('只提醒主要分类'); g.lazy = None; m.until('全部分类', lambda s: s['未读'] == 2); same((g.count('UID 0:*'), g.count('AUTHENTICATE')), (0, 1), '发错的命令、登录次数'); m.quit()

@scene
def 自动重试不打断手动连接():
    g = Gmail(); g.put(); m = linked(g); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); g.slow = 2; m.do('window mail', 0.9); m.fill('应用专用密码', 'changedchangedch'); m.press('连接'); m.do('stale', 'wake', 0.2, 'stale', 'open', 0.5); m.until('用新密码连上', lambda s: s['邮箱'] == 'live'); m.quit()

@scene
def 标记被拒绝也照样收信():
    g = Gmail(); a = g.put(subject='甲'); m = linked(g); g.refuse = 'UID STORE'; m.do('open', 0.6, 'tab mail', 0.4); m.press('全部已读'); m.until('没改成就变回未读', lambda s: s['未读'] == 1); same(a.seen, False); m.do('close', 0.4)
    g.put('Chase <bank@example.com>', '账单'); m.until('后面的照样来', lambda s: s['卡片'] == 'Chase'); same(g.count('AUTHENTICATE'), 1, '不用重连'); m.quit()

@scene
def 一封取不了不拖累别的():
    g = Gmail(); g.put(subject='甲'); bad = g.put(subject='乙'); g.put(subject='丙'); g.refuse = tuple(f'UID FETCH {x}' for x in [f'101,{bad.uid},103', f'{bad.uid} ']); m = linked(g); same([x[1] for x in m.state()['信']], ['丙', '甲']); m.quit()

@scene
def 不让挂着等也不会反复登录():
    g = Gmail(); m = linked(g); g.refuse = 'IDLE'; g.drop(); time.sleep(7); n = g.count('AUTHENTICATE'); assert n <= 4, f'登录了 {n} 次'; g.refuse = None; g.put('Chase <bank@example.com>', '账单'); m.until('恢复后补上', lambda s: s['卡片'] == 'Chase', 10); m.quit()

@scene
def 邮件编号作废后重新列():
    g = Gmail(); a, b = g.put(subject='甲'), g.put(subject='乙'); m = linked(g); g.renumber(); g.drop(); m.until('断线', lambda s: s['邮箱'] != 'live'); s = m.until('重新列出', lambda s: s['邮箱'] == 'live' and s['未读'] == 2); m.do(1); same(m.state()['卡片'], '', '旧信不再弹')
    m.do('open', 0.6, 'tab mail', 0.4); m.press('甲'); m.do('close', 0.4); g.put('Chase <bank@example.com>', '账单'); m.until('新信照常', lambda s: s['卡片'] == 'Chase'); m.quit()

@scene
def 连到一半重来_只留一条连接():
    g = Gmail(); g.put(); g.slow = 4; m = Mio(now=NOW, gmail=g)
    for i in range(2): m.do('window mail', 0.8); m.fill('Gmail 邮箱', ME); m.fill('应用专用密码', 'abcd efgh ijkl mnop'); m.press('连接'); m.do('shut', 0.5)
    m.until('连上', lambda s: s['邮箱'] == 'live', 12); m.do(1); same((len(g.live), g.most), (1, 1), '现在的、同时最多的连接数'); same(m.saved()['settings']['mailAccount'], ME); m.quit()

@scene
def 断线会重连并补上():
    g = Gmail(); old = g.put(subject='早就有的'); m = linked(g); g.down = True; g.drop(); m.until('断线', lambda s: s['邮箱'] == 'offline'); g.put('Chase <bank@example.com>', '断线时来的'); g.down = False
    s = m.until('补上', lambda s: s['邮箱'] == 'live' and s['卡片'], 8); same((s['内容'][0], s['未读']), ('断线时来的', 2)); m.do('fold', 0.4)
    home = m.quit(); g.put('Uber <u@example.com>', '没开 Mio 时来的'); g.letters.remove(old); m = linked(g, home); s = m.until('重启后补上', lambda s: s['卡片']); same((s['卡片'], s['未读']), ('Uber', 2), '重启后只弹新的，归档的也去掉'); m.quit()

@scene
def 密码失效就停下来说明():
    g = Gmail(); g.put(seen=True); m = linked(g); same(m.state()['图标'], ''); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); n = g.count('AUTHENTICATE'); time.sleep(3); same(g.count('AUTHENTICATE'), n, '不该一直重试')
    same(m.state()['图标'], '蓝', '邮件停了，要让人看得见'); m.do('open', 0.7, 'tab mail', 0.6); assert '密码失效了' in m.text(); m.do('close', 0.3, 'window mail', 0.9); m.fill('应用专用密码', 'changedchangedch'); m.press('连接'); m.until('重新连上，猫又睡了', lambda s: s['邮箱'] == 'live' and s['图标'] == ''); m.quit()

@scene
def 已读两边同步():
    g = Gmail(); a, b, c = g.put(subject='甲'), g.put(subject='乙'), g.put(subject='丙'); m = linked(g); same(m.state()['未读'], 3); g.read(a); m.until('手机上读了', lambda s: s['未读'] == 2); g.archive(b); m.until('手机上归档了', lambda s: s['未读'] == 1 and len(s['信']) == 2)
    m.do('open', 0.7, 'tab mail', 0.5); m.press('全部已读'); m.do(0.4); same(c.seen, True, '告诉了 Gmail'); m.press('撤销'); m.do(0.4); same(c.seen, False, '撤销'); m.press('丙'); m.until('看到正文就算读了', lambda s: s['未读'] == 0); m.do(0.3); same(c.seen, True); m.do('aside', 0.3); s = m.state(); same((s['停在'], s['未读'], c.seen), ([], 1, False), '留着回头再看'); m.quit()

BILL = '<style>.p{display:none}</style><div class="p">预览字</div><p>您的信用卡扣款失败，金额 $10.90 USD。请在 12 月 29 日之前手动付款，以免服务中断。</p><p><a href="https://www.dmit.io/pay?id=1" style="padding:9px 20px;background:#08f">去付款</a></p><img src="https://track.example.com/1.gif">'

@scene
def 点一封信_在面板里看正文():
    g = Gmail(); a = g.put('DMIT, Inc. <billing@dmit.io>', '自动续费失败', '纯文本那份', BILL, files=['账单.pdf']); g.put(subject='别的信'); m = linked(g, ahead=False); start = len(g.log); g.lazy = 'BODY.PEEK[1.2]'
    m.do('open', 0.7, 'tab mail', 0.5); m.press('自动续费失败'); same((m.state()['停在'], a.seen), (['信 自动续费失败'], False), '正文还没到，不算读过'); m.until('读过了', lambda s: s['未读'] == 1); m.do(0.6); t = m.text()
    assert '请在 12 月 29 日之前手动付款' in t and '账单.pdf' in t and '预览字' not in t and '纯文本' not in t, t
    same((a.seen, m.state()['去了']), (True, ''), '没有打开浏览器'); same([l for l in g.log[start:] if 'FETCH' in l and 'BODY' in l], ['UID FETCH 101 (UID BODY.PEEK[1.2]<0.300000> BODY.PEEK[1.1]<0.100000>)'], '只问一句')
    m.press('去付款'); same(m.state()['去了'], 'https://www.dmit.io/pay?id=1'); m.press('账单.pdf'); assert m.state()['去了'].startswith('https://mail.google.com/mail/?authuser=me@example.com#all/'), m.state()['去了']
    m.press('返回'); same(m.state()['停在'], [])
    home = m.quit(); assert not any('以免服务中断' in p.read_text(errors='ignore') for p in Path(home).rglob('*') if p.is_file()), '正文不该存下来'

@scene
def 断线时点开_连上自动显示_归档了的说清楚():
    g = Gmail(); a, b = g.put(subject='甲', text='甲的正文在这里'), g.put(subject='乙'); m = linked(g, ahead=False); g.shy = [b]; g.down = True; g.drop(); m.until('断线', lambda s: s['邮箱'] == 'offline')
    m.do('open', 0.7, 'tab mail', 0.5); m.press('甲'); assert '连上后自动显示正文' in m.text(), m.text(); same(a.seen, False); g.down = False; m.until('连上就取', lambda s: s['未读'] == 1, 9); m.do(0.5); assert '连上后自动' not in m.text()
    m.press('返回'); g.settle(); g.shy = []; g.letters.remove(b); m.press('乙'); m.do(0.5); t = m.text(); assert '可能已经归档或删掉了' in t, t; same(m.state()['未读'], 1, '没看到就还是未读')
    g.letters.append(b); m.press('再试一次'); m.until('取到了', lambda s: s['未读'] == 0); m.quit()

@scene
def 重试时走开_不算读过():
    g = Gmail(); a = g.put(subject='甲'); m = linked(g, ahead=False); m.do('open mail', 0.8); g.letters.remove(a); m.press('甲'); m.do(0.5); assert '可能已经归档或删掉了' in m.text()
    g.letters.append(a); g.lazy, g.think = 'BODY.PEEK[1]', 2.5; m.press('再试一次', '返回'); m.do(2.4); same((m.state()['停在'], a.seen, m.state()['未读']), ([], False, 1)); m.quit()

@scene
def 一封接一封地点开_收信也不停():
    # 上一封还在取，下一封已经点开等着了。这时真来了一封新的，服务器还每次都说又来了
    g = Gmail(); all = [g.put(subject=f'第{i}封', age=100 - i) for i in range(9)]; m = linked(g, ahead=False); m.do('open mail', 0.8); start = len(g.log); g.lazy, g.think, g.chatty = '0000>', 0.6, 'EXISTS'; new = None
    def asked(x, what='0000>'): return next((i for i, l in enumerate(g.log) if i >= start and f'{x.uid} ' in l and what in l), None)
    for x in all:
        m.do('back', f"read {next(i for i, y in enumerate(m.state()['信']) if y[1] == x.subject)}"); m.until(f'在取{x.subject}', lambda s: asked(x), 5); new = new or g.put(subject='新来的')
    assert asked(new, 'HEADER') < asked(all[-1]), g.log[start:]; m.until('列出来了', lambda s: s['信'][0][1] == '新来的', 3); g.chatty = False; m.quit()

LONG = '第一行\n\n' + '中间的话。' * 60 + '\n\n{}说到最后'

@scene
def 前面几封提前取好_点开当场就有():
    g = Gmail(); all = [g.put(subject=f'第{i}封', text=LONG.format(i), age=(20 - i) * 3600) for i in range(14)]; m = linked(g); s = m.until('取好', lambda s: len(s['取好']) == 10); same(s['取好'], [f'第{i}封' for i in range(13, 3, -1)], '列表里最前面的')
    g.settle(); same((any(x.seen for x in all), m.state()['未读']), (False, 14), '还没看，不算读过')
    # 断着网也能看；一闪就退回去的不算读过
    g.down = True; g.drop(); m.until('断线', lambda s: s['邮箱'] == 'offline'); m.do('open mail', 0.7, 'read 2'); assert '11说到最后' in m.text(); m.do(0.5, 'back', 0.6, 'read 3', 0.15, 'back', 0.8); same([x[1] for x in m.state()['信'] if x[3] == '已读'], ['第11封'])
    g.down = False; m.do('wake'); m.until('连上再告诉 Gmail', lambda s: all[11].seen, 9); same([x.seen for x in all].count(True), 1)
    home = m.quit(); assert not any('说到最后' in p.read_text(errors='ignore') for p in Path(home).rglob('*') if p.is_file()), '正文不该写进硬盘'

@scene
def 正忙着的时候_先取点开的那封():
    g = Gmail(); all = [g.put(subject=f'第{i}封', text=LONG.format(i), age=(30 - i) * 3600) for i in range(24)]; asked = lambda x: next((i for i, l in enumerate(g.log) if f'FETCH {x.uid} ' in l and '0000>' in l), 999)
    # 正在提前取别的
    g.far = 0.12; m = linked(g); m.until('取了几封', lambda s: len(s['取好']) == 2, 9); m.do('open mail', 'read 14'); m.until('取到了', lambda s: '第9封' in s['取好']); assert asked(all[9]) < asked(all[16]), g.log[-20:]
    # 正在核对收件箱
    g.settle(); m.do('back', 0.5, 'stale', 'close', 0.4); n = len(g.log); m.do('open mail', 0.05, 'read 15'); m.until('取到了', lambda s: '第8封' in s['取好']); g.settle(); assert n <= asked(all[8]) < next(i for i, l in enumerate(g.log) if i >= n and 'SEARCH' in l), g.log[n:]
    # 鼠标停在上面就开始取；留着的一共不超过 14 封，最前面 10 封一直在
    m.do('back', 0.4, 'eye 18'); m.until('先取起来', lambda s: s['信'][18][1] in s['取好']); g.far = 0
    for i in range(12, 21): m.do(f'read {i}', 0.3, 'back', 0.1)
    s = m.state(); assert len(s['取好']) <= 14 and all_in([x[1] for x in s['信'] if x[3] == '未读'][:10], s['取好']), s['取好']; m.quit()

def all_in(some, pool): return all(x in pool for x in some)

@scene
def 提前取不到的_不反复去问_点开时再取():
    g = Gmail(); a = g.put(subject='甲', text=LONG.format('甲')); m = linked(g, ahead=False); g.shy = [a]; m.do('stale', 'open mail', 0.8, 'close', 0.4); g.settle(); same(sum('0000>' in l for l in g.log), 1); g.shy = []
    # 不到半秒就退回去，或者收起了面板，不算读过
    m.do('open mail', 0.7, 'read 0', 0.25); same(m.state()['取好'], ['甲']); m.do('back', 0.8, 'read 0', 0.2, 'close', 0.8); same((a.seen, m.state()['未读']), (False, 1)); m.do('open', 0.7); m.until('看到了', lambda s: a.seen); assert '甲说到最后' in m.text(); m.quit()

@scene
def 有一封一取就断线_跳过它():
    # 前面还有一封总说不行的，也不会因为它又从头试起
    g = Gmail(); g.put(subject='甲'); m = linked(g); g.settle(); g.deadly = [g.put(subject='坏的', quiet=True, age=9)]; g.shy = [g.put(subject='不给的', quiet=True)]; m.do('wake'); m.until('试两次就不碰了', lambda s: g.count('AUTHENTICATE') == 3 and s['邮箱'] == 'live', 15); g.settle()
    g.put('Chase <bank@example.com>', '账单'); m.until('照常收信', lambda s: s['卡片'] == 'Chase'); m.until('别的照样提前取', lambda s: s['取好'] == ['账单', '甲']); same(g.count('AUTHENTICATE'), 3); m.quit()

@scene
def 提前取到一半_插进来一封慢的_不断线():
    g = Gmail(); all = [g.put(subject=f'第{i}封', age=i * 60) for i in range(12)]; home = linked(g).quit(); m = linked(g, home=home); m.until('取好', lambda s: len(s['取好']) == 10); g.settle(); n = g.count('AUTHENTICATE'); m.do('open mail', 0.7)
    a, b = all[10:]; g.far, g.lazy, g.think = 1, f'{b.uid} (UID BODY.PEEK', 8; m.do('eye 10')
    while not g.count(f'{a.uid} (UID BODYSTRUCTURE'): time.sleep(0.02)
    m.do('read 11'); m.until('点的那封', lambda s: b.subject in s['取好'], 14); m.until('先前那封', lambda s: a.subject in s['取好'], 4); same(g.count('AUTHENTICATE'), n); m.quit()

@scene
def 新邮件正要说_在手机上读过了():
    # 刚拿到新邮件的标题，先去取人点开的旧信，服务器这时顺口说新的那封读过了
    g = Gmail(); g.put(subject='旧信', age=60); m = linked(g, ahead=False); m.do('open mail', 0.7); g.lazy = 'HEADER'; n = g.count('HEADER'); g.gossip = g.put(subject='新信')
    while g.count('HEADER') == n: time.sleep(0.02)
    m.do('read 0'); s = m.until('列出来了', lambda s: len(s['信']) == 2, 4); same((g.gossip, s['信'][0][1], s['信'][0][3]), (None, '新信', '已读')); m.quit()
    # 说完又标回了未读，随后拿到的标题才是最新的
    g = Gmail(); g.put(subject='旧信', age=60); m = linked(g, ahead=False); m.do('open mail', 0.7); g.lazy, g.later = 'UID SEARCH UID', True; n = g.count('UID SEARCH UID'); g.gossip = g.put(subject='新信')
    while g.count('UID SEARCH UID') == n: time.sleep(0.02)
    m.do('read 0'); s = m.until('列出来了', lambda s: len(s['信']) == 2, 4); same((g.gossip, s['信'][0][1], s['信'][0][3]), (None, '新信', '未读')); m.quit()

@scene
def 鼠标一直在列表上动_新邮件照时补查():
    # 说了来信却还搜不到，5 秒后该再找一次
    g = Gmail(); [g.put(subject=f'第{i}封', age=(40 - i) * 3600) for i in range(30)]; m = linked(g); m.until('取好', lambda s: len(s['取好']) == 10); g.settle(); m.do('open mail', 0.6); t = time.time(); g.put(subject='新来的', lag=2.5)
    for i in range(12, 29):
        m.do(f'eye {i}', 0.4)
        if m.state()['信'][0][1] == '新来的': break
    same((m.state()['信'][0][1], time.time() - t < 7), ('新来的', True), '鼠标还在动的时候'); m.quit()

@scene
def 密码失效时看的信_连上后补告诉_Gmail():
    g = Gmail(); a = g.put(subject='甲', text=LONG.format('甲')); m = linked(g); m.until('取好', lambda s: s['取好']); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); m.do('open mail', 0.7, 'read 0', 0.7); assert '甲说到最后' in m.text(); same((m.state()['未读'], a.seen), (0, False))
    # 先填错一次也不会丢
    m.do('close', 0.4, 'window mail', 0.9); m.fill('Gmail 邮箱', ME); m.fill('应用专用密码', 'wrongwrongwrong1'); m.press('连接'); m.do(0.6); assert '邮箱或密码不对' in m.text(), m.text(); same(a.seen, False); m.fill('应用专用密码', g.password); m.press('连接'); m.until('补上', lambda s: a.seen and s['未读'] == 0); m.quit()

@scene
def 重新编号的当口_旧列表上点的不算():
    # 甲和一封没列出来的广告换了编号。新列表还没到，这时点“全部已读”，不能标到广告上
    g = Gmail(); a, ad = g.put(subject='甲'), g.put(subject='广告', category='promotions'); m = linked(g); g.settle(); m.do('open mail', 0.7); g.validity += 1; a.uid, ad.uid = ad.uid, a.uid; g.lazy, g.think, n = 'NOOP', 1.5, g.count('SELECT'); g.drop()
    while g.count('SELECT') == n: time.sleep(0.02)
    time.sleep(0.2); m.press('全部已读'); g.lazy = None; m.until('连上', lambda s: s['邮箱'] == 'live'); g.settle(); same((a.seen, ad.seen, m.state()['未读']), (False, False, 1)); m.quit()

@scene
def 邮件重新编号_不会显示成别的信():
    g = Gmail(); a, b = (g.put(subject=x, text=LONG.format(x)) for x in '甲乙'); m = linked(g); m.until('取好', lambda s: len(s['取好']) == 2); g.settle(); g.validity += 1; a.uid, b.uid = b.uid, a.uid; g.drop(); m.until('断线', lambda s: s['邮箱'] != 'live'); m.until('重新取好', lambda s: s['邮箱'] == 'live' and len(s['取好']) == 2, 9)
    m.do('open mail', 0.7); m.press('甲'); t = m.text(); assert '甲说到最后' in t and '乙说到最后' not in t, t; m.quit()

@scene
def 换了邮箱_旧的信不留着():
    g = Gmail(); g.put(subject='旧邮箱的信'); m = linked(g); m.do('open mail', 0.8); m.press('旧邮箱的信'); m.do(0.4, 'close', 0.5, 'window mail', 0.9); m.press('断开', '断开'); m.do(0.5, 'shut', 0.4, 'open', 0.7); same(m.state()['停在'], []); assert '旧邮箱的信' not in m.text(); m.quit()

@scene
def 换一个邮箱来连_旧的密码也不留():
    g = Gmail(); g.put(subject='旧邮箱的信'); m = Mio(now=NOW, gmail=g); m.do('window mail', 0.9); m.fill('Gmail 邮箱', ME); m.fill('应用专用密码', g.password); m.press('连接'); m.until('连上', lambda s: s['邮箱'] == 'live'); same(m.state()['钥匙串'], [ME]); m.do('shut', 0.4, 'open mail', 0.8); m.press('旧邮箱的信'); m.do(0.4, 'close', 0.4)
    g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); m.do('window mail', 0.9); m.fill('Gmail 邮箱', 'other@example.com'); m.fill('应用专用密码', g.password); m.press('连接'); m.until('连上新的', lambda s: s['邮箱'] == 'live')
    m.do(0.3); same((m.state()['钥匙串'], m.saved()['settings']['mailAccount']), (['other@example.com'], 'other@example.com')); m.do('shut', 0.4, 'open', 0.7); same(m.state()['停在'], []); m.quit()

@scene
def 密码存不进钥匙串_不留下新邮箱的东西():
    g = Gmail(); g.put(subject='旧邮箱的信'); m = linked(g); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); g.letters.clear(); g.put(subject='新邮箱的信')
    m.do('key full', 'window mail', 0.9); m.fill('Gmail 邮箱', 'other@example.com'); m.fill('应用专用密码', g.password); m.press('连接'); m.do(1.5); assert '密码没能存进钥匙串' in m.text(), m.text(); s = m.state(); same((s['邮箱'], s['信'], m.saved()['settings']['mailAccount']), ('broken', [], ME)); m.do(1); home = m.quit(); assert '新邮箱的信' not in Path(home, 'mail.json').read_text()

@scene
def 连到一半又去连别的邮箱_只留后一个的密码():
    g = Gmail(); m = Mio(now=NOW, gmail=g); m.do('key 4')
    for who in ('first@example.com', 'second@example.com'): m.do('window mail', 0.9); m.fill('Gmail 邮箱', who); m.fill('应用专用密码', g.password); m.press('连接'); m.do('shut', 0.4)
    m.until('连上后一个', lambda s: s['邮箱'] == 'live', 12); m.do(4.5); same((m.state()['钥匙串'], m.saved()['settings']['mailAccount']), (['second@example.com'], 'second@example.com')); m.quit()

@scene
def 同一个地址又连一次没连成_头一次的密码也不留():
    # 第二次慢慢登录的时候，头一次的密码正好存完
    g = Gmail(); m = Mio(now=NOW, gmail=g); m.do('key 3')
    def go(word): m.do('window mail', 0.9); m.fill('Gmail 邮箱', ME); m.fill('应用专用密码', word); m.press('连接')
    go(g.password); g.lazy, g.think = 'AUTHENTICATE', 2; m.do('shut', 0.4); go('wrongwrongwrong1'); m.do(3); assert '邮箱或密码不对' in m.text(), m.text(); m.do(3.5); same((m.state()['钥匙串'], m.saved()['settings'].get('mailAccount')), ([], None)); m.quit()

@scene
def 连别的连到一半又回头连原来的_别的邮箱的信不留():
    g = Gmail(); g.put(subject='旧邮箱的信'); m = linked(g); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); g.letters.clear(); g.put(subject='新邮箱的信'); m.do('key 3')
    for who, word in ('other@example.com', g.password), (ME, 'wrongwrongwrong1'): m.do('window mail', 0.9); m.fill('Gmail 邮箱', who); m.fill('应用专用密码', word); m.press('连接'); m.do('shut', 0.4)
    m.do(1.5); s = m.state(); same((s['邮箱'], s['信'], m.saved()['settings']['mailAccount']), ('broken', [], ME)); m.quit()

@scene
def 正在存密码时退出_不留下没人要的密码():
    g = Gmail(); m = Mio(now=NOW, gmail=g); m.do('key 1', 'window mail', 0.9); m.fill('Gmail 邮箱', ME); m.fill('应用专用密码', g.password); m.press('连接'); same(m.state()['钥匙串'], []); home = m.quit()
    same((json.loads(Path(home, '钥匙串.json').read_text()), m.saved()['settings'].get('mailAccount')), ({}, None))

@scene
def 退出时没删完的密码_下次启动补删():
    # 先连好一个，再去连别的，密码正在慢慢存的时候又换一个、又退出
    g = Gmail(); m = Mio(now=NOW, gmail=g)
    def go(who): m.do('window mail', 0.9); m.fill('Gmail 邮箱', who); m.fill('应用专用密码', g.password); m.press('连接'); m.do('shut', 0.4)
    go(ME); m.until('连上', lambda s: s['邮箱'] == 'live'); was = g.password; g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); m.do('key 4'); go('first@example.com'); go('second@example.com'); home = m.quit()
    left = json.loads(Path(home, '钥匙串.json').read_text()); assert ME in left and len(left) > 1, left; g.password = was
    m = Mio(home=home, now=NOW, gmail=g); m.until('接着连原来的', lambda s: s['邮箱'] == 'live'); same(m.state()['钥匙串'], [ME]); m.quit()

@scene
def 断开后马上退出_等密码删完():
    g = Gmail(); m = linked(g); m.do('key 1.5', 'window mail', 0.9); m.press('断开', '断开'); t = time.time(); m.quit(); assert 0.6 < time.time() - t < 3, time.time() - t

@scene
def 取正文取到一半断线_连上接着取():
    g = Gmail(); a = g.put(subject='甲', text='甲的正文在这里'); m = linked(g, ahead=False); m.do('open', 0.7, 'tab mail', 0.5); g.lazy = 'BODY.PEEK[1]'; m.press('甲'); g.drop(); m.until('断线', lambda s: s['邮箱'] == 'offline'); g.lazy = None
    m.until('连上再取', lambda s: s['未读'] == 0, 9); m.do(0.5); assert '连上后自动' not in m.text(); g.put(subject='乙'); m.until('还照常收信', lambda s: s['未读'] == 1); m.quit()

@scene
def 看着信就能标已付():
    g = Gmail(); g.put('DMIT, Inc. <billing@dmit.io>', '自动续费失败', '扣款失败，请手动付款'); g.put('DMIT, Inc. <news@dmit.io>', '周报', '这周上了新机房'); g.put('Notion <team@mail.notion.so>', '发票', '下次付款是二月')
    m = linked(g, subs=[sub('DMIT as3-pro-tiny', '2026-12-29', amount='10.90'), sub('Notion', '2027-02-20')]); m.do('open', 0.7, 'tab mail', 0.5); m.press('周报'); m.do(0.5); assert '已付' not in m.text(), '没说付款的事'; m.press('返回', '发票'); m.do(0.5); assert '已付' not in m.text(), '还早着的不问'; m.press('返回')
    m.press('自动续费失败'); m.do(0.5); assert 'DMIT as3-pro-tiny' in m.text(); m.press('已付'); m.do(0.5); t = m.text(); assert '12月29日已付，下次 1月29日' in t, t; same(one(m, 'DMIT as3-pro-tiny')['paid'], '2026-12-29')
    m.press('撤销'); m.do(0.3); same('paid' in one(m, 'DMIT as3-pro-tiny'), False); same(m.state()['停在'], ['信 自动续费失败']); m.quit()
    g = Gmail(); g.put('DMIT, Inc. <billing@dmit.io>', '自动续费失败', '扣款失败，请手动付款'); m = linked(g, subs=[sub('DMIT', '2026-12-23')]); m.do('open mail', 0.8); m.press('自动续费失败'); m.do(0.5); m.press('已付'); m.do(0.5); t = m.text(); assert '12月23日已付，下次 1月23日' in t, t; m.press('撤销'); m.do(0.3); assert '12月23日，已过预计扣款日' in m.text(), m.text(); m.quit()

@scene
def 看信时收起_两分钟内再打开还停在这封():
    g = Gmail(); g.put(subject='验证码', text='482913'); m = linked(g); m.do('open', 0.7, 'new 健身房', 0.5, 'close', 0.5); g.put('Chase <bank@example.com>', '账单', '一月还款'); m.until('卡片', lambda s: s['卡片'] == 'Chase'); m.do(1); m.press('打开'); s = m.until('直接看这封', lambda s: s['面板'] and s['未读'] == 1); same(s['停在'], ['信 账单'])
    m.do(0.5, 'close', 0.5, 'open', 0.7); same(m.state()['停在'], ['信 账单'], '去别处看一眼再回来'); assert '一月还款' in m.text(); m.press('返回'); same(m.state()['停在'], []); m.do('close', 0.5, 'open', 0.7); same(m.state()['停在'], ['new'], '没填完的还在')
    m.do('close', 0.5, 'jump 1', 'open mail', 0.7); m.press('验证码'); m.do(0.4, 'close', 0.5, 'jump 130', 'open', 0.7); assert '信 验证码' not in m.state()['停在'], '过了两分钟就回首页'; m.quit()

@scene
def 系统通知里点一封信_直接看它():
    g = Gmail(); m = linked(g, notes=True, **SYS); g.put('Chase <bank@example.com>', '账单'); m.until('系统弹了', lambda s: s['系统弹了'] == ['Chase']); m.do('click open'); s = m.until('面板里看', lambda s: s['面板'] and s['未读'] == 0); same((s['停在'], s['去了']), (['信 账单'], ''))
    m.do('close', 0.6); [g.put(f'店{i} <{i}@example.com>', f'第{i}封', quiet=i < 1) for i in range(2)]; m.until('合并成一条', lambda s: s['系统弹了'] == ['来了 2 封新邮件']); m.do('click open', 0.7); s = m.state(); same((s['停在'], s['面板']), ([], True), '好几封就看列表'); assert '第0封' in m.text()
    m.do('close', 0.6); two = [g.put(f'馆{i} <{i}@example.com>', f'馆{i}', quiet=i < 1) for i in range(2)]; m.until('又合并成一条', lambda s: s['系统弹了'] == ['来了 2 封新邮件']); g.archive(two[0]); m.until('归档了一封', lambda s: '馆0' not in str(s['信'])); m.do('click open', 0.7); same(m.state()['停在'], [], '剩一封也看列表'); same(two[1].seen, False); m.quit()

@scene
def 哪些邮件不弹():
    g = Gmail(); m = linked(g, muted=['shop@example.com']); g.put('商店 <Shop@example.com>', '又来了'); m.until('静音的也列出来', lambda s: s['未读'] == 1); g.put('论坛 <f@example.com>', '回复', category='forums'); time.sleep(1.5); s = m.state(); same((s['卡片'], s['未读']), ('', 1))
    m.do('open', 0.6, 'tab mail', 0.3); g.put(subject='正看着邮件页'); m.until('直接出现在列表里', lambda s: s['未读'] == 2); same(m.state()['卡片'], ''); m.do('close', 0.4, 'window mail', 0.8); m.press('只提醒主要分类'); m.until('全部分类', lambda s: s['未读'] == 3); same(m.state()['卡片'], '', '切换分类不弹'); m.quit()
    m = Mio(home=m.home, now='2026-12-24T23:40:00', gmail=g); m.until('连上', lambda s: s['邮箱'] == 'live'); g.put(subject='夜里来的'); m.until('夜里也收', lambda s: s['未读'] == 4); same(m.state()['卡片'], '', '夜里只亮小点'); m.quit()


# ---- 信里的图，去本机的假网站取 ----

def poster(w):
    """整封都是图：商标、一张大图切成三条、页脚一行小字，最后是一张记“打开了”的"""
    w.put('cdn.example.com/logo.png', 280, 80, clear=True); [w.put(f'cdn.example.com/{i}.png', 1200, 500, (200, 60 * i, 90)) for i in (1, 2, 3)]
    rows = ''.join(f'<tr><td><a href="https://www.example.com/go{i}"><img src="https://cdn.example.com/{i}.png" width=600 alt="第{i}条"></a></td></tr>' for i in (1, 2, 3))
    return f'<table width=600><tr><td><img src="https://cdn.example.com/logo.png" width=140 alt="Webshare"></td></tr>{rows}</table><p style="font-size:11px">点这里退订</p><img src="https://t.example.com/open?u=1" width=1 height=1>'
WHOLE = ['140×40', *['356×148'] * 3]
CODE = 'gAAx7Kq2mTzR9wVbYc4LhPnQe8sJdFuXo3iWkZr6HvMtBy1CaNfE5GjUlSpD0'

def shown(m): return next((l[2:].split() for l in m.do('pics') if l.startswith('图 ')), [])
def art(m, *want, limit=6):
    """等到这封信的图成了这样"""
    end = time.time() + limit
    while (got := shown(m)) != list(want): assert time.time() < end, f'图应该是 {want}，实际是 {got}'; time.sleep(0.05)
def helpers(m): return [int(x) for x in subprocess.run(['pgrep', '-P', str(m.p.pid)], capture_output=True, text=True).stdout.split()]
def drawn(g, w, **more): return linked(g, site=w, autoPictures=True, **more)
def lines(m):
    """Mio 和它的小进程连着哪些端口"""
    out = subprocess.run(['lsof', '-nP', '-a', '-i', '-p', ','.join(map(str, [m.p.pid, *helpers(m)]))], capture_output=True, text=True).stdout; return {int(x) for x in re.findall(r'->\S+:(\d+)', out)}

@scene
def 点开信只连Gmail_答应了才取图():
    """这是答应用户的：点开信，发信人没法知道。网页里能让人去别处拿东西的写法都放上，再看 Mio 到底连了谁"""
    w, g = Pictures(), Gmail(); w.put('cdn.example.com/bg.png', 600, 200); own = png(300, 300)
    sly = f'<html><head><link rel="stylesheet" href="https://t.example.com/a.css"><link rel="preload" href="https://t.example.com/p"><style>@import url(https://t.example.com/b.css); @font-face{{font-family:x;src:url(https://t.example.com/f.woff)}} td{{background:url(https://cdn.example.com/bg.png)}}</style></head><body background="https://cdn.example.com/bg.png"><img src="http://links.example.com/s/eo/{CODE * 3}/{CODE[:43]}/21" width=1 height=1 style="display:none"><img src="https://url1234.mail.example.com/wf/open?upn=u001.{CODE}" alt="" width="1" height="1"><img srcset="https://cdn.example.com/bg.png 2x" width=600><picture><source srcset="https://cdn.example.com/bg.png"></picture><video poster="https://cdn.example.com/bg.png" src="https://t.example.com/v"></video><iframe src="https://t.example.com/i"></iframe><object data="https://t.example.com/o"></object><input type=image src="https://cdn.example.com/bg.png"><bgsound src="https://t.example.com/s"><div style="background-image:url(https://t.example.com/d)">你的账号有新动静</div>'
    for more, photos in (('', ()), ('<p><img src="cid:a@x" width=300></p>', (('a@x', own),))): g.put('Webshare <hello@example.com>', '通知', '看网页版', sly + more + '</body></html>', photos=photos)
    a = g.put('Webshare <hello@example.com>', '新功能', '看网页版', poster(w)); g.put(subject='没追踪的', html='<p>你好</p><img src="https://cdn.example.com/1.png" width=600>')
    # 本体里根本没有能去网站取东西的代码，只有取图的小进程有
    can = lambda tool: re.search(r'URLSession|URLConnection|WKWebView|AsyncImage', subprocess.run(['nm', '-u', Path(APP).with_name(tool)], capture_output=True, text=True, check=True).stdout) is not None; same([can(x) for x in ('Mio', 'MioPic')], [False, True])
    # 以前的版本默认是取的，存下的那一项不再算数
    m = linked(g, site=w, pictures=True); around = lambda: set().union(*(lines(m) for _ in range(12))); m.do('open mail', 0.8, 'read 1'); same((around(), shown(m), helpers(m), w.log), ({g.port}, ['没取'] * 4, [], []), '只连 Gmail'); m.until('点开就算看过', lambda s: a.seen)
    t = m.text(); assert '拦下 1 个追踪，图片没有加载' in t and all(f'第{i}条' in t for i in (1, 2, 3)) and '没取到' not in t, t; same(t.count('Webshare'), 1, '商标的说明就是发件人，不重复写')
    m.do('back', 0.5, 'read 3'); same((around(), shown(m), helpers(m), w.log), ({g.port}, [], [], []), '写法再多也不去'); t = m.text(); assert '拦下 2 个追踪' in t and '你的账号有新动静' in t and '没有加载' not in t, t
    # 信里自己带着的照样有。拆它的小进程也不去别处
    m.do('back', 0.5, 'read 2'); same((around(), w.log), ({g.port}, [])); art(m, '300×300'); m.do('back', 0.5, 'read 0', 0.5); assert '为保护隐私，没有加载图片' in m.text(), m.text(); m.do('back', 0.5)
    # 答应了，也只取给人看的。退回去再点开还在；别的信、收起以后，都要重新答应
    m.do('read 1'); m.press('显示图片'); art(m, *WHOLE); m.do(0.4); t = m.text(); assert '没有加载' not in t and '拦下 1 个追踪' in t, t; mine = [f'cdn.example.com/{n}.png' for n in ('1', '2', '3', 'logo')]; same(sorted(w.log), mine); m.do('back', 0.5, 'read 1', 0.5); same((shown(m), len(w.log)), (WHOLE, 4)); assert '没有加载' not in m.text()
    m.do('back', 0.5, 'read 0', 0.5); same(shown(m), ['没取']); m.do('back', 0.5, 'read 1', 0.4, 'close', 0.6, 'open', 0.8); same((shown(m), len(w.log)), (['没取'] * 4, 4)); assert '拦下 1 个追踪，图片没有加载' in m.text()
    # 取到一半走开的，回来不接着取
    w.log.clear(); w.slow = {'cdn.example.com/2.png': 3}; m.press('显示图片'); m.until('正在取', lambda s: len(w.log) == 4); m.do('back', 0.6, 'read 1', 0.8); same((shown(m), len(w.log), helpers(m)), (['140×40', '356×148', '没取', '356×148'], 4, [])); assert '图片没有加载' in m.text(); w.slow = {}; m.press('显示图片'); art(m, *WHOLE); same(len(w.log), 5)
    # 设置里打开，以后点开就有
    m.do('close', 0.4, 'window mail', 0.9); assert '点开信只连 Gmail' in m.text(); m.press('自动显示图片'); assert '点开信就去取图' in m.text(); m.do('shut', 0.4, 'open', 0.8); art(m, *WHOLE); m.do('back', 0.5, 'read 0'); art(m, '356×148'); kept = m.saved()['settings']; same((kept['autoPictures'], 'pictures' in kept), (True, False)); m.quit()

@scene
def 自动显示图片_追踪的不取():
    w, g = Pictures(), Gmail(); a = g.put('Webshare <hello@example.com>', '新功能', '看网页版', poster(w)); g.put(subject='别的', html=poster(w)); m = drawn(g, w); m.until('提前取好正文', lambda s: len(s['取好']) == 2); m.do('open mail', 0.8, 'eye 1', 0.6); same(w.log, [], '没点开就不去取')
    m.do('read 1'); art(m, *WHOLE); same(sorted(w.log), [f'cdn.example.com/{n}.png' for n in ('1', '2', '3', 'logo')]); assert not any('Mio' in h or 'ookie' in h for h in w.heads), w.heads[0]
    m.until('看过了', lambda s: a.seen); t = m.text(); at = [t.index(x) for x in ('Webshare\n', '第1条', '第2条', '第3条', '点这里退订')]; same(at, sorted(at), '按原来的顺序'); assert '张图片' not in t and '拦下 1 个追踪' in t, t; m.press('第2条'); same(m.state()['去了'], 'https://www.example.com/go2')
    # 退回去再点开，图还在；收起面板就放掉，再打开重新取
    m.do('back', 0.5, 'read 1'); same((shown(m), len(w.log)), (WHOLE, 4)); m.do('close', 0.6, 'open', 0.8); art(m, *WHOLE); same(len(w.log), 8); same({p.suffix for p in Path(m.quit()).rglob('*') if p.is_file()}, {'.json'}, '图不写进硬盘')

@scene
def 会暴露自己的图_点一下才取():
    """去掉编号就人人一样的，照常取；去不掉的，先只写说明。看不见的那几张，怎么点都不取"""
    w, g = Pictures(), Gmail(); w.put('cdn.example.com/logo.png?w=280', 280, 80); w.put(f'img.example.com/{CODE}/hero.png', 1200, 500); w.put('ad.example.com/imp?e=me@example.com', 1200, 300); mine = [n for n in w.files if 'logo' not in n]
    g.put('商店 <shop@example.com>', '优惠', '看网页版', f'<p>今天有优惠</p><img src="https://cdn.example.com/logo.png?w=280&utm_id={CODE}" width=140><p><img src="https://img.example.com/{CODE}/hero.png" width=600 alt="给你的礼物"></p><p>下面是广告</p><img src="https://ad.example.com/imp?e=me@example.com" width=600 alt="买鞋"><img src="https://cdn.example.com/spacer.gif" width=1 height=20><img src="https://t.example.com/open?u=1" width=1 height=1><div style="display:none"><img src="https://t.example.com/beacon/{CODE}"></div>')
    m = drawn(g, w); m.do('open mail', 0.8, 'read 0'); art(m, '140×40', '没取', '没取'); m.do(0.5); t = m.text(); assert all(x in t for x in ('2 张图可能让发信人知道你看过', '拦下 2 个追踪', '给你的礼物', '买鞋')) and '没取到' not in t, t; same(w.log, ['cdn.example.com/logo.png?w=280'])
    m.press('照样显示'); art(m, '140×40', '356×148', '356×89'); m.do(0.4); t = m.text(); assert '可能让发信人' not in t and '没取到' not in t, t; same(sorted(w.log), sorted(['cdn.example.com/logo.png?w=280'] + mine))
    # 退回去再点开，图还在；收起面板放掉以后，又要先问
    m.do('back', 0.5, 'read 0', 0.5); same((shown(m), len(w.log)), (['140×40', '356×148', '356×89'], 3)); assert '可能让发信人' not in m.text(); m.do('close', 0.6, 'open', 0.8); art(m, '140×40', '没取', '没取'); assert '2 张图可能让发信人知道你看过' in m.text(); same(w.log[3:], ['cdn.example.com/logo.png?w=280'])
    # 先问过了，还是没取到的，能再试。退回去再点开，又是先问，不提上回没取到
    whole, w.files = w.files, {}; m.press('照样显示'); m.do(0.8); assert '2 张图片没取到' in m.text(), m.text(); m.do('back', 1, 'read 0', 0.8); t = m.text(); assert '2 张图可能让发信人知道你看过' in t and '没取到' not in t, t
    m.press('照样显示'); m.do(0.8); assert '2 张图片没取到' in m.text(), m.text(); w.files = whole; m.press('再试一次'); art(m, '140×40', '356×148', '356×89'); assert not any('t.example.com' in x or 'spacer' in x for x in w.log), w.log; m.quit()

@scene
def 私人邮箱寄来的_网上的图先问一声():
    """只寄给一个人的信，图叫什么都等于认出了你。信里自己带着的照片不经过别人，照常显示"""
    w, g = Pictures(), Gmail(); w.put('cdn.example.com/a.png', 600, 200); g.put('小王 <someone@gmail.com>', '照片', None, f'<p>看看这个</p><img src="cid:a@x" width=300><p><img src="https://cdn.example.com/a.png?utm_id={CODE}" width=600></p>', photos=(('a@x', png(300, 300)),)); m = linked(g, site=w); m.do('open mail', 0.8, 'read 0')
    art(m, '300×300', '没取'); m.do(0.4); assert '1 张图可能让发信人知道你看过' in m.text(), m.text(); same(w.log, []); m.press('照样显示'); art(m, '300×300', '356×119'); same(w.log, ['cdn.example.com/a.png']); m.quit()

@scene
def 整封都要先问的_点一下就都出来():
    """不用先点“显示图片”再点“照样显示”。没答应的也算看过；正在取的，出来了才算"""
    w, g = Pictures(), Gmail(); risky = 'ad.example.com/imp?e=1'; w.put(risky, 1200, 500); page = f'<img src="https://{risky}" width=600>'; a, b = (g.put(subject=x, text=None, html=page) for x in '甲乙')
    m = drawn(g, w); m.do('open mail', 0.8, 'read 1'); m.until('开着自动的，也先问，也算看过', lambda s: a.seen); same((shown(m), w.log), (['没取'], [])); m.quit()
    m = linked(g, site=w); w.slow[risky] = 2; m.do('open mail', 0.8, 'read 0'); m.press('照样显示'); m.do(1.2); same((shown(m), b.seen), (['等'], False), '图还在路上'); art(m, '356×148'); m.until('看过了', lambda s: b.seen); m.do('aside', 0.6); m.until('又是未读', lambda s: not b.seen)
    m.do('close', 0.6); w.log.clear(); m.do('open mail', 0.8, 'read 0', 0.1); m.press('照样显示'); same(w.log, [risky]); art(m, '356×148'); m.until('看过了', lambda s: b.seen); m.quit()

@scene
def 接着往下答应_先取的不重来():
    """一步一步分开取。照片取到一半、普通的图还在路上，点了“照样显示”，它们不能从头再来；再试一次也只试没取到的那一步"""
    w, g = Pictures(), Gmail(); plain, risky = 'cdn.example.com/a.png', 'ad.example.com/imp?e=1'; w.put(plain, 1200, 400); w.put(risky, 1200, 500); w.slow = {plain: 2.5}
    g.put('商店 <shop@example.com>', '优惠', None, f'<p>今天有优惠</p><p><img src="cid:a@x" width=600></p><p><img src="https://{plain}" width=600></p><p><img src="https://{risky}" width=600></p>', photos=(('a@x', png(1200, 900, (200, 90, 60), heavy=1_500_000)),)); m = linked(g, site=w); g.settle(); m.do('open mail', 0.7); g.far, g.polite = 0.5, True
    m.do('read 0'); m.until('照片取到一半', lambda s: g.count('PEEK[2]') > 1); m.press('显示图片'); m.until('普通的在路上', lambda s: w.log); m.press('照样显示'); art(m, '等', '等', '356×148'); art(m, '356×267', '356×119', '356×148', limit=14)
    same((g.count('PEEK[2]<0.'), sorted(w.log)), (1, [risky, plain]), '每样只从头取一回')
    keep = w.files.pop(risky); m.do('close', 0.6, 'open', 0.8); w.slow = {plain: 4}; w.log.clear(); m.press('显示图片'); m.press('照样显示'); m.until('没取到', lambda s: '1 张图片没取到' in m.text()); same(shown(m)[1], '等'); w.files[risky] = keep; m.press('再试一次'); art(m, '356×267', '356×119', '356×148', limit=14); same(sorted(w.log), [risky, risky, plain])
    # 三步都在取的时候走开，小进程一个不剩
    m.do('close', 0.6); g.far = 3; m.do('open', 0.8); w.slow = {plain: 4, risky: 4}; w.log.clear(); m.press('显示图片'); m.press('照样显示'); m.until('三步都在取', lambda s: len(w.log) == 2 and len(helpers(m)) == 3); m.do('back', 0.8); same(helpers(m), [], '走开了'); m.quit()

@scene
def 先问的和没取到的_各管各的():
    """没取到的能单独再试，不用先答应别的；小图也点得出来；点了又走开的，回来还是先问"""
    w, g = Pictures(), Gmail(); big, risky = 'cdn.example.com/a.png', 'ad.example.com/icon?u=1'; w.put(risky, 40, 40)
    g.put('商店 <shop@example.com>', '优惠', None, f'<p>今天有优惠</p><p><img src="https://{big}" width=600 alt="新品"></p><p><img src="https://{risky}" width=40 height=40 alt="会员"></p>'); m = drawn(g, w); m.do('open mail', 0.8, 'read 0')
    art(m, '没有', '没取'); m.do(0.4); t = m.text(); assert '1 张图可能让发信人知道你看过' in t and '1 张图片没取到' in t, t; w.put(big, 1200, 400); m.press('再试一次'); art(m, '356×119', '没取'); same(w.log, [big] * 2)
    w.slow[risky] = 3; m.press('照样显示'); m.until('正在取', lambda s: risky in w.log); m.do('back', 0.5, 'read 0', 0.5); same(shown(m), ['356×119', '没取']); assert '1 张图可能让发信人知道你看过' in m.text(), m.text()
    w.slow.clear(); m.press('照样显示'); art(m, '356×119', '40×40'); m.do(0.4); assert '张图' not in m.text(), m.text(); same(w.log, [big] * 2 + [risky] * 2); m.quit()

@scene
def 只有小图标的信_也说一声():
    """整封只有几个小图、又没有说明的，不能是一片空白"""
    w, g = Pictures(), Gmail(); [w.put(f'cdn.example.com/{i}.png', 80, 80) for i in (1, 2)]; g.put(subject='甲', text=None, html=''.join(f'<img src="https://cdn.example.com/{i}.png" width=40 height=40>' for i in (1, 2))); g.put(subject='乙', text=None, html='<p>正文</p><img src="https://cdn.example.com/1.png" width=40 height=40>')
    m = linked(g, site=w); m.do('open mail', 0.8, 'read 0', 0.6); same(shown(m), ['没取']); assert '没有加载图片' not in m.text(), '只差一个小图标，不问'; m.do('back', 0.5, 'read 1', 0.6); assert '没有加载图片' in m.text(), m.text(); m.press('显示图片'); art(m, '40×40', '40×40')
    # 整封只有一个商标的，说明就是发件人的名字，也得写出来
    g.put('Acme Support <a@example.com>', '丙', None, '<img src="https://cdn.example.com/1.png" width=40 height=40 alt="Acme Support">'); g.put('Acme Support <a@example.com>', '丁', None, '<p>正文</p><p><a href="https://www.example.com/help"><img src="https://cdn.example.com/1.png" width=600 alt="Support"></a></p><p><img src="https://cdn.example.com/2.png" width=600 alt="Acme logo"></p>'); m.do('back', 0.4); m.until('收到', lambda s: len(s['信']) == 4)
    m.do('read 1', 0.6); same(m.text().count('Acme Support'), 2, m.text()); m.do('back', 0.5, 'read 0', 0.6); t = m.text(); assert 'Acme logo' not in t, t; m.press('Support'); same(m.state()['去了'], 'https://www.example.com/help'); m.quit()

@scene
def 图没取到_说一声_能再试():
    w, g = Pictures(), Gmail(); g.put(subject='甲', html=poster(w)); whole = w.files; w.files = {n: d for n, d in whole.items() if '1.png' in n}; m = linked(g, site=w); m.do('open mail', 0.8, 'read 0', 0.3); m.press('显示图片'); art(m, '没有', '356×148', '没有', '没有'); m.do(0.4); t = m.text(); assert '3 张图片没取到' in t and '第3条' in t, t
    w.files = whole; m.press('再试一次'); art(m, *WHOLE); m.do(0.4); assert '没取到' not in m.text(); same(w.log.count('cdn.example.com/1.png'), 1, '有了的不重复取'); m.quit()

@scene
def 断着网点开的_连上后图自己出来():
    w, g = Pictures(), Gmail(); g.put(subject='甲', html=poster(w) + '<p><img src="cid:a@x" width=300></p>', photos=(('a@x', png(300, 300)),)); whole = w.files; m = drawn(g, w); m.until('提前取好正文', lambda s: s['取好']); w.files = {}; g.down = True; g.drop(); m.until('断线', lambda s: s['邮箱'] == 'offline')
    m.do('open mail', 0.8, 'read 0'); gone = lambda: shown(m)[:4] == ['没有'] * 4; m.until('没取到', lambda s: gone()); m.do(0.4); assert '张图片没取到' in m.text(), m.text(); w.files = whole; m.do(0.5); same(gone(), True, '没连上就不去取'); g.down = False; m.until('连上', lambda s: s['邮箱'] == 'live', 9); art(m, *WHOLE, '300×300'); m.do(0.4); assert '没取到' not in m.text(); m.quit()

@scene
def 连上得比图早_没取到的也自己补():
    """两步各有一张慢的。先说没取到的那步补完了，后一步也得补"""
    w, g = Pictures(), Gmail(); risky = 'ad.example.com/imp?e=1'; g.put(subject='甲', html=poster(w) + f'<p><img src="https://{risky}" width=600></p>'); w.put(risky, 1200, 500); whole = w.files; m = drawn(g, w); m.until('提前取好正文', lambda s: s['取好']); w.files = {}; w.slow = {'cdn.example.com/2.png': 9, risky: 11}; g.down = True; g.drop(); m.until('断线', lambda s: s['邮箱'] == 'offline')
    m.do('open mail', 0.8, 'read 0', 0.4); m.press('照样显示'); g.down = False; m.until('连上', lambda s: s['邮箱'] == 'live', 9); same(shown(m).count('等'), 2, '两步各有一张在等'); w.files = whole; w.slow = {}; art(m, *WHOLE, '356×148', limit=16); m.do(0.4); assert '没取到' not in m.text(); m.quit()

@scene
def 取着大照片_到点照样再找一次新邮件():
    """Gmail 说来了信，头一次没搜到，5 秒后要再找。那时照片还没取完，不能等它"""
    g = Gmail(); g.put('妈妈 <mom@example.com>', '照片', None, '<p>昨天拍的</p><img src="cid:a@x" width=600>', photos=(('a@x', png(1200, 900, (200, 90, 60), heavy=3_000_000)),)); m = linked(g); g.settle(); m.do('open mail', 0.7); g.far, g.polite = 1.2, True; m.do('read 0', 2.5); g.put(subject='晚到的', lag=6)
    m.until('照片没取完，信先到', lambda s: s['信'][0][1] == '晚到的', 21); same(shown(m)[0], '等'); m.quit()

@scene
def 并排的图少了一张_说明和链接还在():
    w, g = Pictures(), Gmail(); w.put('e.example.com/1.png', 600, 600); cell = lambda i, more='padding:0 8px': f'<td style="{more}"><a href="https://www.example.com/go{i}"><img src="https://e.example.com/{i}.png" width=280 height=280 alt="第{i}双鞋"></a></td>'
    g.put(subject='甲', html=f'<p>新到的</p><table><tr>{cell(1)}{cell(2)}</tr></table><table><tr>{cell(3)}{cell(4)}</tr></table>'); m = drawn(g, w); m.do('open mail', 0.8, 'read 0'); art(m, '160×160', '没有', '没有', '没有'); m.do(0.4); t = m.text(); assert '3 张图片没取到' in t and all(f'第{i}双鞋' in t for i in (1, 2, 3, 4)), t; m.press('第2双鞋'); same(m.state()['去了'], 'https://www.example.com/go2'); m.quit()

@scene
def 离开这封信_小进程马上关掉():
    w, g = Pictures(), Gmail(); a = g.put(subject='甲', html=poster(w)); w.slow = {'cdn.example.com/2.png': 4}; m = drawn(g, w); same(helpers(m), []); m.do('open mail', 0.8, 'read 0'); art(m, '140×40', '356×148', '等', '356×148'); same(len(helpers(m)), 1); m.do('back', 1); same(helpers(m), [], '走开了')
    w.slow = {}; m.do('read 0'); art(m, *WHOLE); m.do(0.4); same(helpers(m), [], '取完了'); same(w.log.count('cdn.example.com/1.png'), 1)
    # 取到一半，小进程自己没了
    w.slow = {'cdn.example.com/2.png': 4}; m.do('close', 0.6, 'open', 0.5); art(m, '140×40', '356×148', '等', '356×148'); [os.kill(p, 9) for p in helpers(m)]; art(m, '140×40', '356×148', '没有', '356×148'); m.do(0.4); assert '1 张图片没取到' in m.text(); m.do('close', 0.6); same(helpers(m), []); m.quit()

@scene
def 整封都是图的_图出来了才算看过():
    w, g = Pictures(), Gmail(); a = g.put(subject='甲', html=poster(w)); w.slow = dict.fromkeys(w.files, 1.5); m = drawn(g, w); m.do('open mail', 0.8, 'read 0', 1.1); same((a.seen, m.state()['未读']), (False, 1), '图还没出来'); m.until('图出来了', lambda s: a.seen, 5)
    b = g.put(subject='乙', html=poster(w)); w.files = {}; w.slow = {}; m.do('back', 0.4); m.until('收到', lambda s: s['未读'] == 1); m.do('read 0'); art(m, *['没有'] * 4); m.do(0.9); same((b.seen, m.state()['未读']), (False, 1), '一张都没取到'); m.quit()

@scene
def 信里自己带着的照片_慢慢取也不耽误收信():
    g = Gmail(); photo = png(1200, 900, (200, 90, 60), (60, 130, 90), heavy=2_400_000); a = g.put('妈妈 <mom@example.com>', '照片', None, '<p>昨天拍的</p><p><img src="cid:a@x" width=600></p><p>还有一张在后面</p>', photos=(('a@x', photo), ('b@x', png(300, 300)))); m = linked(g); g.settle(); m.do('open mail', 0.7); g.far, g.polite, n = 0.4, True, len(g.log); m.do('read 0', 0.7); g.gossip = a; g.put(subject='新来的', html='<p>你好</p>'); assert '还有一张在后面' in m.text()
    m.until('新邮件照样到', lambda s: s['信'][0][1] == '新来的'); same(shown(m)[0], '等'); art(m, '356×267', '300×300', limit=14); asked = [i for i, l in enumerate(g.log) if i >= n and 'PEEK[2]' in l]; assert len(asked) > 3 and next(i for i, l in enumerate(g.log) if 'FETCH 102 ' in l and 'HEADER' in l) < asked[-1], g.log[n:]
    # 取到一半断线，连上接着看
    m.do('close', 0.6); g.settle(); m.do('open', 0.3); k = g.count('PEEK[2]'); m.do(0.7); assert g.count('PEEK[2]') > k; g.drop(); g.far = 0; m.until('连上', lambda s: s['邮箱'] == 'live', 9); art(m, '356×267', '300×300', limit=9); same(g.count('AUTHENTICATE'), 2); m.quit()

@scene
def 照片放在最前面的信_摘要和图都在():
    g = Gmail(); g.put('妈妈 <mom@example.com>', '照片', '昨天在海边拍的', None, photos=[('a@x', png(300, 200), 'QUOTED-PRINTABLE'), ('b@x', png(200, 100))], lead=True); m = linked(g); m.do('open mail', 0.8); assert '昨天在海边拍的' in m.text(), m.text(); m.do('read 0'); art(m, '300×200', '200×100'); assert '昨天在海边拍的' in m.text(); m.quit()

@scene
def 图片网站乱来也不怕():
    w, g = Pictures(), Gmail(); files = {'bomb.png': blank(8000, 7000), 'page.png': b'<html>' + b'x' * 5000, 'loop.png': 'https://e.example.com/loop.png', 'home.png': 'https://192.168.1.1/a.png', 'huge.png': png(9, 9, heavy=13_000_000), 'cut.png': png(600, 300, heavy=4000)[:3000], 'dot.png': png(1, 1), 'tall.png': blank(300, 160_000), 'good.png': png(600, 300)}
    for n, d in files.items(): w.put('e.example.com/' + n, d)
    g.put(subject='甲', html='<p>正文在这里</p>' + ''.join(f'<p><img src="https://e.example.com/{n}" alt="{n[:4]}图"></p>' for n in files)); m = drawn(g, w); m.do('open mail', 0.8, 'read 0'); art(m, *['没有'] * 7, '300×20000', '356×178', limit=9); m.do(0.4); t = m.text(); assert '正文在这里' in t and '6 张图片没取到' in t, t; assert not any('192.168' in x for x in w.log), w.log; m.quit()

@scene
def 面板开着时在面板里说():
    g = Gmail(); m = linked(g); m.do('open', 0.7); g.put('Chase <bank@example.com>', '账单'); m.until('收到', lambda s: s['未读'] == 1); m.do(0.4); assert 'Chase 发来新邮件' in m.text(), m.text(); same(m.state()['卡片'], '')
    for i in range(35): g.put(subject=f'第{i}封', seen=False, quiet=i < 34)
    m.until('全部收到', lambda s: s['未读'] == 36); m.do('tab mail', 0.5); t = m.text(); assert '还有 6 封，去 Gmail 看' in t, t; m.press('全部已读'); m.do(0.6); same(all(x.seen for x in g.letters), True); m.quit()

@scene
def 锁屏时来的等解锁再说():
    g = Gmail(); m = linked(g); m.do('lock'); a = g.put('甲 <a@example.com>', '在手机上读了'); g.put('乙 <b@example.com>', '还没读'); m.until('收到', lambda s: s['未读'] == 2); same(m.state()['卡片'], '', '锁屏时'); a.seen = True
    m.do('unlock'); s = m.until('解锁后', lambda s: s['卡片'], 8); same((s['卡片'], s['未读']), ('乙', 1)); m.quit()

@scene
def 服务器装死也能恢复():
    g = Gmail(); m = linked(g); g.dead = True; g.put(subject='装死时来的', quiet=True); m.do('wake'); m.until('发现断了', lambda s: s['邮箱'] == 'offline', 14); g.dead = False; s = m.until('恢复', lambda s: s['邮箱'] == 'live' and s['卡片'], 10); same(s['内容'][0], '装死时来的'); m.quit()

@scene
def 断开后什么都不留():
    g = Gmail(); g.put(); m = linked(g); m.do(1.3); assert Path(m.home, 'mail.json').exists(); m.do('window mail', 0.9); m.press('断开', '断开'); m.do(0.5); s = m.state(); same((s['邮箱'], s['未读'], s['信']), ('off', 0, [])); same(m.saved()['settings'].get('mailAccount'), None)
    g.put(); time.sleep(1.2); same(m.state()['信'], []); assert not Path(m.home, 'mail.json').exists(); same(len(g.live), 0, '连接也断了'); m.quit()


def run(item):
    name, f = item
    t = time.time()
    try: f(); return name, None, time.time() - t
    except Exception as e: return name, f'{type(e).__name__}: {e}', time.time() - t


if __name__ == '__main__':
    if '--check' in sys.argv: sys.argv.remove('--check'); APP = ROOT / 'build/Mio-check.app/Contents/MacOS/Mio'
    AX.parent.mkdir(exist_ok=True)
    if not AX.exists() or AX.stat().st_mtime < (ROOT / 'scripts/ax.swift').stat().st_mtime:
        subprocess.run(['swiftc', '-O', ROOT / 'scripts/ax.swift', '-o', AX], check=True)
    picked = sorted(((n, f) for n, f in SCENES.items() if len(sys.argv) < 2 or any(a in n for a in sys.argv[1:])), key=lambda x: x[1].__doc__ is None)  # 有说明的那几个最久，先跑
    warm = Mio(wait=0); warm.do('state'); warm.quit(); subprocess.run([Path(APP).parent / 'MioPic'], stdin=subprocess.DEVNULL)  # 刚编译完第一次打开，系统要先检查签名，慢
    with ThreadPoolExecutor(10) as pool: results = list(pool.map(run, picked))
    for name, error, t in results: print(f'{"✘" if error else "✓"} {name}  {t:.1f}s' + (f'\n    {error}' if error else ''))
    bad = sum(1 for r in results if r[1])
    print(f'{len(results) - bad} 个通过，{bad} 个失败'); sys.exit(bad > 0)
