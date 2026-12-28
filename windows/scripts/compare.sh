#!/bin/zsh
# 核对规则：随机出题，Mac 版和 Windows 版各算一遍，逐行比。用法：scripts/compare.sh [每份几题] [几份] [种子] [bills：只考认账单]
set -e
cd "${0:a:h}/.."; . scripts/env.sh
count=${1:-50000}; parts=${2:-6}; seed=${3:-1}; only=${4:-all}; out=$(mktemp -d); sdk=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk
# 三个模块合在一起编译，互相引用的那几行就不要了
mkdir $out/src; for f in ../Sources/{MioCore,MioAsk,MioMail}/**/*.swift compare/*.swift; do sed -E '/^import Mio/d' $f > $out/src/${f:t}; done
swiftc -O -wmo -suppress-warnings -sdk $sdk -o $out/mac $out/src/*.swift & mac=$!
cargo build -q --release -p mio-core --example compare --target aarch64-apple-darwin; ours=$CARGO_TARGET_DIR/aarch64-apple-darwin/release/examples/compare
wait $mac; $out/mac zones > $out/zones
one() {
  $ours cases $out/zones $count $1 $only > $out/$1.in
  $out/mac ../Resources/brands.json < $out/$1.in > $out/$1.mac & $ours answer $out/zones < $out/$1.in > $out/$1.win; wait $!
}
jobs_=(); for k in {1..$parts}; do one $((seed * 1000 + k)) & jobs_+=$!; done; for j in $jobs_; do wait $j; done
python3 -I - $out <<'P'
import sys, glob, collections, subprocess
total, bad = collections.Counter(), collections.defaultdict(list)
for f in sorted(glob.glob(sys.argv[1] + '/*.in')):
    a, m, w = (open(f[:-2] + x, encoding='utf-8', newline='\n').read().split('\n') for x in ('in', 'mac', 'win'))
    assert len(a) == len(m) == len(w), (f, len(a), len(m), len(w))
    for q, x, y in zip(a, m, w):
        if not q: continue
        total[q[0]] += 1
        if x != y: bad[q[0]].append((q, x, y))
# 两个名字一样像时，Mac 版每次取的不一定是同一个。多问几遍，有一遍一样就行
if bad['A']:
    asked = '\n'.join(q for q, _, _ in bad['A']) + '\n'
    again = [subprocess.run([sys.argv[1] + '/mac', '../Resources/brands.json'], input=asked, capture_output=True, encoding='utf-8').stdout.split('\n') for _ in range(24)]
    bad['A'] = [r for i, r in enumerate(bad['A']) if all(a[i] != r[2] for a in again)]
names = dict(D='日期', I='读日期', Z='时区', M='金额', C='银行卡', Q='一句话', P='整理文字', S='订阅和提醒', B='数据文件', H='网页邮件', T='纯文本邮件', K='防追踪', R='服务器回复', N='信件头', E='摘要', F='哪家寄的', G='图画多大', A='认账单')
for k, n in sorted(total.items()): print(f'{names[k]}：{n} 题，{len(bad[k])} 题不一样')
for k, rows in bad.items():
    for q, x, y in sorted(rows, key=lambda r: len(r[0]))[:6]:
        print('\n题 ', q[:900])
        if k in 'SBHTR':
            for i, (p, r) in enumerate(zip(x.split('|'), y.split('|'))):
                if p != r: print(f'  第 {i} 项\n  Mac', p[:700], '\n  Win', r[:700]); break
        else: print('  Mac', x[:400], '\n  Win', y[:400])
sys.exit(bool(any(bad.values())))
P
