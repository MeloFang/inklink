#!/usr/bin/env python3
"""带 Range 的静态文件服务器：验证 inklink-voice fetch-model 的断点续传。

python -m http.server 不支持 Range（对 Range 请求照样回 200），
所以续传分支只能靠这个最小实现来测。

    python tools/range-server.py <根目录> [端口]
"""

import os
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Handler(BaseHTTPRequestHandler):
    root = "."

    def _resolve(self):
        path = self.path.split("?")[0].lstrip("/")
        full = os.path.join(self.root, path.replace("/", os.sep))
        return full if os.path.isfile(full) else None

    def do_GET(self):
        full = self._resolve()
        if full is None:
            self.send_error(404, "not found")
            return
        size = os.path.getsize(full)
        rng = self.headers.get("Range", "")
        start = 0
        if rng.startswith("bytes=") and rng.endswith("-"):
            try:
                start = int(rng[6:-1])
            except ValueError:
                start = 0
        if start >= size:
            self.send_error(416, "range not satisfiable")
            return
        with open(full, "rb") as f:
            f.seek(start)
            if start > 0:
                self.send_response(206)
                self.send_header("Content-Range", f"bytes {start}-{size - 1}/{size}")
            else:
                self.send_response(200)
            body_len = size - start
            self.send_header("Content-Length", str(body_len))
            self.send_header("Accept-Ranges", "bytes")
            self.end_headers()
            left = body_len
            while left > 0:
                chunk = f.read(min(262144, left))
                if not chunk:
                    break
                self.wfile.write(chunk)
                left -= len(chunk)
        sys.stderr.write(f"GET {self.path} start={start} size={size}\n")


def main():
    if len(sys.argv) < 2:
        raise SystemExit("用法: range-server.py <根目录> [端口]")
    Handler.root = sys.argv[1]
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 8765
    srv = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    sys.stderr.write(f"serving {Handler.root} on http://127.0.0.1:{port}\n")
    sys.stderr.flush()
    srv.serve_forever()


if __name__ == "__main__":
    main()
