#!/bin/zsh
# 重新生成程序图标 app/mio.ico 和系统通知里用的 app/mio.png。画法在 app/src/art/icon.rs。
set -e
cd "${0:a:h}/.."; . scripts/env.sh
work=$(mktemp -d)
MIO_ICON=$work cargo test -q -p mio --target aarch64-apple-darwin art::icon -- --ignored >/dev/null
python3 - $work app/mio.ico app/mio.png <<'P'
import struct, sys, zlib
folder, ico, png = sys.argv[1:]
def pack(n):
    b = open(f'{folder}/{n}', 'rb').read(); rows = bytearray()
    for y in range(n):
        rows.append(0)
        for x in range(n):
            blue, green, red, a = b[(y * n + x) * 4:][:4]
            # 画布里的颜色已经乘过透明度，PNG 要没乘过的
            rows += bytes([min(255, round(v * 255 / a)) if a else 0 for v in (red, green, blue)] + [a])
    part = lambda kind, data: struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', n, n, 8, 6, 0, 0, 0)) + part(b'IDAT', zlib.compress(bytes(rows), 9)) + part(b'IEND', b'')
sizes = [16, 20, 24, 32, 40, 48, 64, 256]; all = [pack(n) for n in sizes]; at = 6 + 16 * len(sizes); head = struct.pack('<HHH', 0, 1, len(sizes))
for n, p in zip(sizes, all): head += struct.pack('<BBBBHHII', n % 256, n % 256, 0, 0, 1, 32, len(p), at); at += len(p)
open(ico, 'wb').write(head + b''.join(all)); open(png, 'wb').write(all[6]); print(ico, at, '字节；', png, len(all[6]), '字节')
for n, p in zip(sizes, all): open(f'{folder}/{n}.png', 'wb').write(p)
P
print $work
