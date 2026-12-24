#!/usr/bin/env python3
"""让开发版 Mio 照着剧本演一遍，检查结果。用临时数据，藏在别的窗口后面，不碰真实数据和通知中心。

    scripts/build.sh debug && scripts/rehearse.py          全部
    scripts/rehearse.py 准点 夜里                           只跑名字里有这些字的
"""
import json, os, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gmail import Gmail

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / 'build/Mio-dev.app/Contents/MacOS/Mio'
AX = ROOT / '.build/ax'


def sub(name, day, leads=(3, 1), **more):
    return {'name': name, 'amount': '20', 'currency': 'USD', 'cycle': {'count': 1, 'unit': 'month'}, 'anchor': day, 'leads': list(leads), **more}


class Mio:
    """启动一份 Mio，now 是假装的当前时间"""

    def __init__(self, subs=(), now=None, reminded='2026-01-01T00:00:00Z', settings=None, home=None, zone='Asia/Shanghai', gmail=None, wait=0.5, mode='quiet'):
        self.home = home or tempfile.mkdtemp(prefix='mio-')
        if home is None:
            Path(self.home, 'mio.json').write_text(json.dumps({'subscriptions': list(subs), 'settings': {'theme': 'light', **(settings or {})}, 'reminded': reminded}))
        env = {**os.environ, 'MIO_HOME': self.home, 'MIO_REHEARSE': mode, 'TZ': zone, **({'MIO_NOW': now} if now else {}), **({'MIO_MAIL': str(gmail.port), 'MIO_PASS': gmail.password} if gmail else {})}
        self.p = subprocess.Popen([APP], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=env)
        time.sleep(wait)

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
    m = Mio([sub('Claude', '2026-12-25')], now=NOW, reminded='2026-12-24T05:00:00Z'); m.do('open', 0.7); same(m.state()['待处理'], 1); m.press('知道了'); m.do(0.6)
    same(one(m, 'Claude')['handled'], '2026-12-25'); same(m.state()['待处理'], 0); assert '明天扣款，不再提醒' in m.text(); m.press('撤销'); same(one(m, 'Claude').get('handled'), None); m.press('知道了'); m.do(0.6)
    home = m.quit(); m = Mio(home=home, now='2027-01-24T14:00:00'); time.sleep(0.4); s = m.state(); same((s['待处理'], s['卡片']), (1, 'Claude 明天扣款'), '下一期'); m.quit()

@scene
def 卡片上点知道了():
    m = Mio([sub('Claude', '2026-12-25'), sub('Netflix', '2026-12-26')], now=NOW); m.do(1.2); m.press('全部知道了'); m.do(0.5)
    same([one(m, 'Claude')['handled'], one(m, 'Netflix')['handled']], ['2026-12-25', '2026-12-26']); same(m.state()['卡片'], ''); m.quit()

@scene
def 系统通知没开时说一次():
    m = Mio([sub('Claude', '2027-01-20')], now=NOW); m.do('open', 0.7); assert '系统通知' not in m.text(); m.do('denied', 0.4); assert '退出 Mio 后就没法提醒你' in m.text(); m.press('不再提示'); m.do(0.3); assert '系统通知' not in m.text(); same(m.saved()['settings']['hintSeen'], True); m.quit()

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

@scene
def 换语言马上生效():
    m = Mio([sub('Claude', '2026-12-30'), sub('Gym', '2027-01-20')], now='2026-12-29T14:00:00', reminded='2026-12-29T05:00:00Z'); m.do('window general', 0.8); assert '登录时打开' in m.text()
    for lang, word, title in [('en-US', 'Open at login', 'Claude due tomorrow'), ('en-GB', 'Open at login', 'Claude due tomorrow'), ('ja', 'ログイン時に開く', 'Claude 明日支払い'), ('zh-Hant', '登入時打開', 'Claude 明天扣款'), ('zh-Hans', '登录时打开', 'Claude 明天扣款')]:
        m.do(f'lang {lang}', 0.4); assert word in m.text(), (lang, m.text()); m.do('note 1', 0.7); same(m.state()['卡片'], title, lang); m.do('fold', 0.5)
    m.do('lang en-GB', 0.3); same(m.saved()['settings']['language'], 'en-GB'); home = m.quit()
    m = Mio(home=home, now='2026-12-29T15:00:00'); m.do('open', 0.8); assert 'Next 30 days' in m.text() and 'Subscriptions' in m.text(), m.text(); m.quit()


# ---- 邮箱，连的是本机的假 Gmail ----

ME = 'me@example.com'
def linked(g, home=None, **settings):
    """已经连好、第一次列完的状态"""
    if home is None:
        home = tempfile.mkdtemp(prefix='mio-'); Path(home, 'mio.json').write_text(json.dumps({'subscriptions': [], 'settings': {'theme': 'light', 'mailAccount': ME, **settings}, 'reminded': '2026-01-01T00:00:00Z'}))
    m = Mio(home=home, now=NOW, gmail=g); m.until('连上', lambda s: s['邮箱'] == 'live'); return m

@scene
def 第一次连接_列出未读但不弹():
    g = Gmail(); g.put('Chase <bank@example.com>', '你的 12 月账单已经出来了', '还款截止日是 1 月 18 日。'); g.put(subject='很久以前', age=40 * 86400); g.put('看过的 <a@example.com>', '看过的', seen=True)
    g.put('商店 <shop@example.com>', '全场五折', category='promotions'); g.put('GitHub <noreply@example.com>', '=?乱=码', None, '<html><style>a{}</style><p>你的&nbsp;密钥</p><p>https://github.com/x 已添加</p>')
    m = Mio(now=NOW, gmail=g); m.do('window mail', 1); m.fill('Gmail 地址', ME); m.fill('应用专用密码', 'wrong wrong wrong w'); m.press('连接'); m.do(0.6); assert '不是登录密码' in m.text(), m.text(); same(m.state()['邮箱'], 'off')
    m.fill('应用专用密码', 'abcd efgh ijkl mnop'); m.press('连接'); s = m.until('连上', lambda s: s['邮箱'] == 'live'); m.do(0.8)
    same(s['信'], [['GitHub', '=?乱=码', '你的 密钥 已添加', '未读'], ['Chase', '你的 12 月账单已经出来了', '还款截止日是 1 月 18 日。', '未读']]); same(m.state()['卡片'], '', '第一次不弹'); assert '连上了' in m.text(); same(m.saved()['settings']['mailAccount'], ME)
    home = m.quit(); assert not any('abcdefghijklmnop' in p.read_text(errors='ignore') for p in Path(home).rglob('*') if p.is_file()), '密码不该写进文件'

@scene
def 新邮件马上弹_多封合并():
    g = Gmail(); m = linked(g); asked = len(g.log); t = time.time(); g.put('Chase <bank@example.com>', '账单', '1 月 18 日还款'); s = m.until('卡片', lambda s: s['卡片']); took = time.time() - t
    same((s['卡片'], s['内容'], s['未读']), ('Chase', ['账单', '1 月 18 日还款'], 1)); assert took < 2.5, f'太慢了：{took:.1f} 秒'; m.do('fold', 0.6)
    for i in range(3): g.put(f'店{i} <{i}@example.com>', f'第{i}封'); time.sleep(0.15)
    s = m.until('合并', lambda s: '3' in s['卡片']); same((s['卡片'], s['内容']), ('来了 3 封新邮件', ['店2、店1、店0'])); m.do('fold', 0.5)
    g.settle(); n = len(g.log); time.sleep(2.5); same(g.log[n:], [], '空闲时不该再去问服务器'); m.quit()

@scene
def 断线会重连并补上():
    g = Gmail(); old = g.put(subject='早就有的'); m = linked(g); g.down = True; g.drop(); m.until('断线', lambda s: s['邮箱'] == 'offline'); g.put('Chase <bank@example.com>', '断线时来的'); g.down = False
    s = m.until('补上', lambda s: s['邮箱'] == 'live' and s['卡片'], 8); same((s['内容'][0], s['未读']), ('断线时来的', 2)); m.do('fold', 0.4)
    home = m.quit(); g.put('Uber <u@example.com>', '没开 Mio 时来的'); g.letters.remove(old); m = linked(g, home); s = m.until('重启后补上', lambda s: s['卡片']); same((s['卡片'], s['未读']), ('Uber', 2), '重启后只弹新的，归档的也去掉'); m.quit()

@scene
def 密码失效就停下来说明():
    g = Gmail(); g.put(); m = linked(g); g.password = 'changedchangedch'; g.drop(); m.until('失效', lambda s: s['邮箱'] == 'broken', 8); n = g.count('AUTHENTICATE'); time.sleep(3); same(g.count('AUTHENTICATE'), n, '不该一直重试')
    m.do('open', 0.7, 'tab mail', 0.6); assert '密码失效了' in m.text(); m.do('close', 0.3, 'window mail', 0.9); m.fill('应用专用密码', 'changedchangedch'); m.press('连接'); m.until('重新连上', lambda s: s['邮箱'] == 'live'); m.quit()

@scene
def 已读两边同步():
    g = Gmail(); a, b, c = g.put(subject='甲'), g.put(subject='乙'), g.put(subject='丙'); m = linked(g); same(m.state()['未读'], 3); g.read(a); m.until('手机上读了', lambda s: s['未读'] == 2); g.archive(b); m.until('手机上归档了', lambda s: s['未读'] == 1 and len(s['信']) == 2)
    m.do('open', 0.7, 'tab mail', 0.5); m.press('全部已读'); m.do(0.4); same(c.seen, True, '告诉了 Gmail'); m.press('撤销'); m.do(0.4); same(c.seen, False, '撤销'); m.press('丙'); same(m.state()['未读'], 0, '点开就算读了'); m.quit()

@scene
def 哪些邮件不弹():
    g = Gmail(); m = linked(g, muted=['shop@example.com']); g.put('商店 <Shop@example.com>', '又来了'); m.until('静音的也列出来', lambda s: s['未读'] == 1); g.put('论坛 <f@example.com>', '回复', category='forums'); time.sleep(1.5); s = m.state(); same((s['卡片'], s['未读']), ('', 1))
    m.do('open', 0.6, 'tab mail', 0.3); g.put(subject='正看着邮件页'); m.until('直接出现在列表里', lambda s: s['未读'] == 2); same(m.state()['卡片'], ''); m.do('close', 0.4, 'window mail', 0.8); m.press('只提醒主要分类'); m.until('全部分类', lambda s: s['未读'] == 3); same(m.state()['卡片'], '', '切换分类不弹'); m.quit()
    m = Mio(home=m.home, now='2026-12-24T23:40:00', gmail=g); m.until('连上', lambda s: s['邮箱'] == 'live'); g.put(subject='夜里来的'); m.until('夜里也收', lambda s: s['未读'] == 4); same(m.state()['卡片'], '', '夜里只亮小点'); m.quit()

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
    AX.parent.mkdir(exist_ok=True)
    if not AX.exists() or AX.stat().st_mtime < (ROOT / 'scripts/ax.swift').stat().st_mtime:
        subprocess.run(['swiftc', '-O', ROOT / 'scripts/ax.swift', '-o', AX], check=True)
    picked = [(n, f) for n, f in SCENES.items() if len(sys.argv) < 2 or any(a in n for a in sys.argv[1:])]
    with ThreadPoolExecutor(4) as pool: results = list(pool.map(run, picked))
    for name, error, t in results: print(f'{"✘" if error else "✓"} {name}  {t:.1f}s' + (f'\n    {error}' if error else ''))
    bad = sum(1 for r in results if r[1])
    print(f'{len(results) - bad} 个通过，{bad} 个失败'); sys.exit(bad > 0)
