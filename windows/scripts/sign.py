#!/usr/bin/env python3
"""写一份签好名的更新清单。用法：scripts/sign.py <安装包> <版本号> <下载网址> <私钥文件> <清单存到哪>"""
import hashlib, json, subprocess, sys
from pathlib import Path

SSL = '/usr/bin/openssl'

def raw(der):
    """openssl 给的签名外面包了一层，Windows 只要里面的两个数，各 32 个字节"""
    at, out = 2, b''
    for _ in range(2): n = der[at + 1]; out += der[at + 2:at + 2 + n].lstrip(b'\0').rjust(32, b'\0'); at += 2 + n
    return out

def sign(exe, version, url, key, to):
    data = Path(exe).read_bytes(); words = json.dumps({'version': version, 'url': url, 'size': len(data), 'sha256': hashlib.sha256(data).hexdigest()})
    der = subprocess.run([SSL, 'dgst', '-sha256', '-sign', key], input=words.encode(), capture_output=True, check=True).stdout
    Path(to).write_text(json.dumps({'release': words, 'signature': raw(der).hex()}, indent=1) + '\n')

if __name__ == '__main__': sign(*sys.argv[1:])
