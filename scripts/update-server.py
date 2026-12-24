#!/usr/bin/env python3
"""업데이트 시험용 가짜 릴리스 서버 (scripts/test-update.ps1, scripts/mac-test-update.sh).

    python3 update-server.py ZIP 버전 [--bad-sum] [--hold 파일]

GitHub 릴리스처럼 답한다: /releases/latest는 그 버전의 주소로, 압축 파일은 다른 주소로 넘겨준다.
--hold: 그 파일이 생길 때까지는 아직 새 버전이 나오지 않은 것으로 답한다 (v0.0.1).
첫 줄에 주소(http://127.0.0.1:포트)를 찍고 끝낼 때까지 돈다. 받은 요청은 표준 오류에 한 줄씩 찍는다.
"""
import hashlib
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

path, version = Path(sys.argv[1]), sys.argv[2]
data = path.read_bytes()
digest = "0" * 64 if "--bad-sum" in sys.argv[3:] else hashlib.sha256(data).hexdigest()
hold = Path(sys.argv[sys.argv.index("--hold") + 1]) if "--hold" in sys.argv[3:] else None
download = f"/releases/download/v{version}/{path.name}"


class Handler(BaseHTTPRequestHandler):
    def answer(self, code, body=b"", **headers):
        self.send_response(code)
        for k, v in headers.items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def do_GET(self):
        if self.path == "/releases/latest":
            latest = "0.0.1" if hold and not hold.exists() else version
            self.answer(302, Location=f"/releases/tag/v{latest}")
        elif self.path in ("/releases/tag/v0.0.1", f"/releases/tag/v{version}"):
            self.answer(200, b"<html></html>")
        elif self.path == download + ".sha256":
            self.answer(200, f"{digest}  {path.name}\n".encode())
        elif self.path == download:
            self.answer(302, Location="/blob")
        elif self.path == "/blob":
            self.answer(200, data)
        else:
            self.answer(404)

    do_HEAD = do_GET

    def log_message(self, fmt, *args):
        print(self.headers.get("User-Agent", "-"), fmt % args, file=sys.stderr, flush=True)


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
print(f"http://127.0.0.1:{server.server_address[1]}", flush=True)
server.serve_forever()
