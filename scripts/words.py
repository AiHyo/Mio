#!/usr/bin/env python3
"""检查翻译：代码里每句 T("…") 都有四种语言，没有多余的，占位符对得上。有问题就返回非零。"""
import json, re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
used = {k for f in (ROOT / 'Sources').rglob('*.swift') for k in re.findall(r'\bT\("((?:[^"\\]|\\.)*)"', f.read_text())}
load = lambda name: json.loads((ROOT / f'Resources/Languages/{name}.json').read_text())
holes = lambda s: sorted(re.findall(r'%(?:\d\$)?([@d])', s))
bad = []
for lang in ('zh-Hant', 'en-US', 'ja'):
    table = load(lang); keys = {k.removesuffix('|1') for k in table}
    bad += [f'{lang} 没翻译：{k}' for k in used - keys] + [f'{lang} 多余：{k}' for k in keys - used]
    bad += [f'{lang} 占位符不对：{k} → {v}' for k, v in table.items() if holes(k) != holes(v)]
us = load('en-US')
bad += [f'en-GB 和 en-US 一样或没有对应：{k}' for k, v in load('en-GB').items() if us.get(k) in (None, v) or holes(k) != holes(v)]
# 繁体里不该混进简体字
bad += [f'zh-Hant 里有简体字“{c}”：{v}' for v in load('zh-Hant').values() for c in v if c in '订阅设显关开删读邮网录输写连断码验证导级项续钟样图标简单选这个时间后两讯账户钥动务应认']
print('\n'.join(bad) or f'翻译齐全，共 {len(used)} 句')
sys.exit(bool(bad))
