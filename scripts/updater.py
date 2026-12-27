#!/usr/bin/env python3
"""假的更新小进程，演练用：照 $MIO_HOME/update.json 里的剧本说话，每被叫一次在 update.log 里记一笔。数字是停几秒"""
import json, os, sys, time
from pathlib import Path
home = Path(os.environ['MIO_HOME'])
with (home / 'update.log').open('a') as f: f.write(sys.argv[1] + '\n')
for x in json.loads((home / 'update.json').read_text())[sys.argv[1]]:
    if isinstance(x, str): print(x, flush=True)
    else: time.sleep(x)
with (home / 'update.log').open('a') as f: f.write('说完\n')
