"""只在本机跑的假图片网站，给 rehearse.py 用。Mio 演练时来这里取图，网址里写着本来要去哪个网站。"""
import os, struct, threading, time, zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def png(w, h, *colors, clear=False, heavy=0):
    """横着几条颜色拼成的图。clear 是四边透明，只有中间有颜色；heavy 是往里塞这么多没用的字节，充当大文件"""
    colors = colors or ((60, 120, 220),); rows = []
    for y in range(h):
        c = bytes(colors[y * len(colors) // h])
        if not clear: rows.append(b'\0' + c * w); continue
        side = w // 4; mid = c + b'\xff' if h // 4 <= y < h - h // 4 else b'\0\0\0\0'; rows.append(b'\0' + b'\0\0\0\0' * side + mid * (w - side * 2) + b'\0\0\0\0' * side)
    chunk = lambda kind, data: struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6 if clear else 2, 0, 0, 0)) + (chunk(b'juNk', os.urandom(heavy)) if heavy else b'') + chunk(b'IDAT', zlib.compress(b''.join(rows))) + chunk(b'IEND', b'')


def blank(w, h):
    """一位色的白图。像素再多也只有几 KB"""
    chunk = lambda kind, data: struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 1, 0, 0, 0, 0)) + chunk(b'IDAT', zlib.compress((b'\0' + b'\xff' * ((w + 7) // 8)) * h)) + chunk(b'IEND', b'')


class Pictures:
    def __init__(self):
        # 网址（不带 https://）对应的图；来过哪些；这几张先给开头，过几秒再给后面的，没有的也过几秒才说没有
        self.files, self.log, self.slow, self.heads = {}, [], {}, []
        site = self

        class Desk(BaseHTTPRequestHandler):
            protocol_version = 'HTTP/1.1'
            def handle(self):
                try: super().handle()
                except OSError: pass  # 对方关掉了
            def log_message(self, *_): pass
            def do_GET(self):
                name = self.path[1:]; site.log.append(name); site.heads.append(str(self.headers)); data = site.files.get(name)
                try:
                    if isinstance(data, str): self.send_response(302); self.send_header('Location', data); self.send_header('Content-Length', '0'); self.end_headers(); return
                    if not data: time.sleep(site.slow.get(name, 0))
                    self.send_response(200 if data else 404); self.send_header('Content-Length', str(len(data or b''))); self.end_headers()
                    if data and name in site.slow: self.wfile.write(data[:64]); self.wfile.flush(); time.sleep(site.slow[name]); data = data[64:]
                    self.wfile.write(data or b'')
                except OSError: pass

        self.server = ThreadingHTTPServer(('127.0.0.1', 0), Desk); self.server.daemon_threads = True; self.port = self.server.server_port
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def put(self, name, *a, **k): self.files[name] = a[0] if a and isinstance(a[0], (bytes, str)) else png(*a, **k); return name
