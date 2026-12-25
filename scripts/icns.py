#!/usr/bin/env python3
"""把图标文件里的图重新压紧，像素一个不变。系统自带的工具压得很松，能省下四分之一。用法：scripts/icns.py <文件.icns>"""
import struct, sys, zlib


def rows(raw, w, h):
    """去掉每一行的预测，还原成像素。每个像素四字节"""
    n, last, out = w * 4, bytes(w * 4), []
    for y in range(h):
        kind, line = raw[y * (n + 1)], bytearray(raw[y * (n + 1) + 1:(y + 1) * (n + 1)])
        for i in range(n):
            if kind == 0: break
            a, b, c = line[i - 4] if i > 3 else 0, last[i], last[i - 4] if i > 3 else 0
            if kind == 4: p = a + b - c; da, db, dc = abs(p - a), abs(p - b), abs(p - c); guess = a if da <= db and da <= dc else b if db <= dc else c
            else: guess = (0, a, b, a + b >> 1)[kind]
            line[i] = line[i] + guess & 255
        last = bytes(line); out.append(last)
    return out


def predict(kind, line, last):
    left = bytes(4) + line[:-4]; corner = bytes(4) + last[:-4]
    if kind == 0: return line
    if kind == 1: return bytes(x - a & 255 for x, a in zip(line, left))
    if kind == 2: return bytes(x - b & 255 for x, b in zip(line, last))
    if kind == 3: return bytes(x - (a + b >> 1) & 255 for x, a, b in zip(line, left, last))
    def one(x, a, b, c): da, db, dc = abs(b - c), abs(a - c), abs(a + b - c * 2); return x - (a if da <= db and da <= dc else b if db <= dc else c) & 255
    return bytes(map(one, line, left, last, corner))


def squeeze(png):
    """每一行挑一种最好压的预测，再用最紧的一档压"""
    w, h, bits, color, _, _, lace = struct.unpack('>IIBBBBB', png[16:29])
    if (bits, color, lace) != (8, 6, 0): return png
    k, keep, data = 8, [], b''
    while k < len(png):
        n, kind = struct.unpack('>I4s', png[k:k + 8]); body = png[k + 8:k + 8 + n]; k += 12 + n
        if kind == b'IDAT': data += body
        elif kind in (b'IHDR', b'sRGB'): keep.append((kind, body))
    pixels = rows(zlib.decompress(data), w, h); last, best = bytes(w * 4), []
    for line in pixels:
        kinds = [(k, predict(k, line, last)) for k in range(5)]; k, some = min(kinds, key=lambda x: sum(min(v, 256 - v) for v in x[1])); best.append(bytes([k]) + some); last = line
    tries = [zlib.compressobj(9, zlib.DEFLATED, 15, 9, s) for s in (zlib.Z_DEFAULT_STRATEGY, zlib.Z_FILTERED)]; packed = min((c.compress(b''.join(best)) + c.flush() for c in tries), key=len)
    assert rows(zlib.decompress(packed), w, h) == pixels, '像素变了'
    chunk = lambda kind, body: struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
    return png[:8] + b''.join(chunk(*c) for c in keep + [(b'IDAT', packed), (b'IEND', b'')])


def main(path):
    old, i, new = open(path, 'rb').read(), 8, b''
    while i < len(old):
        kind, n = struct.unpack('>4sI', old[i:i + 8]); body = old[i + 8:i + n]; i += n
        if body[:8] == b'\x89PNG\r\n\x1a\n': body = min(body, squeeze(body), key=len)
        new += struct.pack('>4sI', kind, len(body) + 8) + body
    open(path, 'wb').write(b'icns' + struct.pack('>I', len(new) + 8) + new)


if __name__ == '__main__': main(sys.argv[1])
