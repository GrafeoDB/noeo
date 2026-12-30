# /// script
# requires-python = ">=3.11,<3.15"
# dependencies = ["numpy", "onnxruntime", "tokenizers", "psutil"]
# [tool.uv]
# exclude-newer = "2026-12-14T00:00:00Z"
# ///
"""Try finding by meaning and speech yourself: `uv run try.py`, then http://127.0.0.1:5191. Added thoughts and sound stay in memory only."""
import json, pathlib, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
HERE = pathlib.Path(__file__).parent; ROOT = HERE.parents[1]; sys.path[:0] = [str(HERE.parent / "meaning"), str(HERE.parent / "speech")]
import numpy as np, measure, windows

PORT = 5191; lock = threading.Lock(); model = measure.Model("bekko-a25m"); speech = windows.Parakeet(HERE.parent / "data" / "speech" / "parakeet-v3-win")
texts = list(measure.texts); table = [model.one(t) for t in texts]
FILES = {"/": (HERE / "try.html", "text/html; charset=utf-8"), "/tokens.css": (ROOT / "docs/assets/tokens/tokens.css", "text/css"), "/icon.svg": (ROOT / "docs/assets/favicon.svg", "image/svg+xml"),
         "/font.woff2": (ROOT / "prototype/node_modules/@fontsource-variable/instrument-sans/files/instrument-sans-latin-wght-normal.woff2", "font/woff2")}

def find(question):
    t = time.perf_counter(); meaning = np.stack(table) @ model.one(question); took = (time.perf_counter() - t) * 1000
    asked = set(measure.words(question)); word = np.array([len(asked & set(measure.words(x))) for x in texts])
    return {"meaning": [texts[i] for i in np.argsort(-meaning, kind="stable")[:5]], "word": [texts[i] for i in np.argsort(-word, kind="stable")[:5] if word[i]], "ms": round(took)}
def add(text): texts.append(text); table.append(model.one(text)); return {"count": len(texts)}
def write(sound):
    t = time.perf_counter(); said = speech.recognize(np.frombuffer(sound, dtype="<f4")); return {"text": said, "ms": round((time.perf_counter() - t) * 1000), "seconds": round(len(sound) / 64000, 1)}

class Page(BaseHTTPRequestHandler):
    def reply(self, body, kind="application/json", code=200): self.send_response(code); self.send_header("Content-Type", kind); self.send_header("Content-Length", str(len(body))); self.send_header("Cache-Control", "no-store"); self.end_headers(); self.wfile.write(body)
    def ours(self): return self.headers.get("Host") == f"127.0.0.1:{PORT}" and self.headers.get("Origin", f"http://127.0.0.1:{PORT}") == f"http://127.0.0.1:{PORT}"  # no other site may ask
    def do_GET(self):
        file, kind = FILES.get(self.path, (None, "")); self.reply(file.read_bytes(), kind) if file and self.ours() else self.reply(b"", code=404)
    def do_POST(self):
        size = int(self.headers.get("Content-Length") or 0)
        if not self.ours() or not 0 < size <= 64000 * 120: return self.reply(b"", code=400)  # at most two minutes of sound
        body = self.rfile.read(size)
        with lock:
            if self.path == "/speech" and size >= 6400: answer = write(body)
            elif self.path in ("/find", "/add") and (text := body.decode("utf-8", "replace").strip()[:2000]): answer = (find if self.path == "/find" else add)(text)
            else: return self.reply(b"", code=400)
        self.reply(json.dumps(answer).encode())
    def log_message(self, *_): pass
print(f"http://127.0.0.1:{PORT}", flush=True); ThreadingHTTPServer(("127.0.0.1", PORT), Page).serve_forever()
