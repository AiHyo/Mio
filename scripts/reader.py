#!/usr/bin/env python3
"""假的认账单小进程，演练用：照 $MIO_HOME/reader.json 里的剧本，被叫一次就演一步，并在 reader.log 里记一笔。

一步可以是一串订阅（认出来的结果），也可以是 {"bills": [...], "after": 秒, "code": 退出码, "hang": true}，
或者 {"of": {"图里的字": 一步}}：递过来的是哪张图，就照哪一步演
"""
import json, os, sys, time
from pathlib import Path

home = Path(os.environ['MIO_HOME']); log = home / 'reader.log'; n = len(log.read_text().splitlines()) if log.exists() else 0
with log.open('a') as f: f.write(sys.argv[1] + '\n')
steps = json.loads((home / 'reader.json').read_text()); step = steps[min(n, len(steps) - 1)]
image = '' if sys.argv[1] == 'pick' else sys.stdin.buffer.read().decode(errors='ignore')
if 'of' in step: step = step['of'][image]
if isinstance(step, list): step = {'bills': step}
if step.get('hang'): time.sleep(60)
time.sleep(step.get('after', 0))
if step.get('code'): sys.exit(step['code'])
sys.stdout.write('一张图' if sys.argv[1] == 'pick' else json.dumps(step['bills'])); sys.stdout.flush()
