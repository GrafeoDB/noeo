# /// script
# requires-python = ">=3.11,<3.15"
# dependencies = ["numpy", "onnxruntime", "tokenizers", "psutil"]
# [tool.uv]
# exclude-newer = "2026-12-14T00:00:00Z"
# ///
"""Proof: which small model finds a short thought by its meaning? `uv run measure.py [model ...]`, models in ../data/models.
The thoughts and questions are made up, and were written before any model was tried."""
import collections, json, math, os, pathlib, re, sys, time
import numpy as np, onnxruntime as ort, psutil
from tokenizers import Tokenizer

HERE = pathlib.Path(__file__).parent
MODELS = HERE.parent / "data" / "models"
SETUP = {  # file, how to make one vector out of the words, text before a question, text before a thought
    "bekko-static": ("model.onnx", "mean", "", ""), "bekko-a8m": ("model.onnx", "mean", "", ""), "bekko-a25m": ("model.onnx", "mean", "", ""),
    "granite-97m": ("model.onnx", "first", "", ""), "e5-small": ("model.onnx", "mean", "query: ", "passage: "),
    "gemma-300m": ("model_q4.onnx", "mean", "task: search result | query: ", "title: none | text: "),
    "gemma-2": ("model_q4.onnx", "mean", "task: search result | query: ", "title: none | text: "),
    "gemma-2 int8": ("model_quantized.onnx", "mean", "task: search result | query: ", "title: none | text: "),
    "gemma-2 full": ("model.onnx", "mean", "task: search result | query: ", "title: none | text: "),
    "gemma-300m int8": ("model_quantized.onnx", "mean", "task: search result | query: ", "title: none | text: "),
    "harrier-270m": ("model_q4.onnx", "last", "Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery: ", ""),
}
thoughts = [l.split("|", 1) for l in (HERE / "thoughts.txt").read_text("utf-8").splitlines()]
ids, texts = [t[0] for t in thoughts], [t[1] for t in thoughts]
english = [("en", *l.rsplit("|", 1)) for l in (HERE / "questions.txt").read_text("utf-8").splitlines()]
others = [(l.split("|")[0], l.split("|")[1], l.split("|")[2]) for l in (HERE / "other-languages.txt").read_text("utf-8").splitlines()]
questions = english + others

SMALL = set("a an the i my me we our you your he she it its they them of in on at to for from with and or but is are was were be been do did does not no so too than then that this these those who what when where why how which when as by up out if had has have can could will would s t".split())
def words(s): return [w[:-1] if len(w) > 3 and w.endswith("s") else w for w in re.findall(r"\w+", s.lower()) if w not in SMALL]
def by_word():
    docs = [collections.Counter(words(t)) for t in texts]; n = len(docs); mean = sum(sum(d.values()) for d in docs) / n
    df = collections.Counter(w for d in docs for w in d)
    def score(q, d): return sum(math.log(1 + (n - df[w] + .5) / (df[w] + .5)) * d[w] * 2.2 / (d[w] + 1.2 * (.25 + .75 * sum(d.values()) / mean)) for w in words(q) if w in d)
    return np.array([[score(q, d) for d in docs] for _, q, _ in questions])

class Model:
    def __init__(self, name, threads=2):
        file, self.how, self.q, self.t = SETUP[name]; o = ort.SessionOptions(); o.intra_op_num_threads = threads
        before = psutil.Process().memory_info().rss; t = time.perf_counter()
        self.tok = Tokenizer.from_file(str(MODELS / name.split()[0] / "tokenizer.json")); self.tok.no_padding(); self.tok.enable_truncation(512)
        self.s = ort.InferenceSession(str(MODELS / name.split()[0] / file), o, providers=["CPUExecutionProvider"])
        self.names = [i.name for i in self.s.get_inputs()]; self.outs = [x.name for x in self.s.get_outputs()]
        self.load, self.ram = time.perf_counter() - t, (psutil.Process().memory_info().rss - before) / 1e6
    def one(self, text):
        e = self.tok.encode(text); given = {"input_ids": e.ids, "attention_mask": e.attention_mask, "token_type_ids": [0] * len(e.ids)}
        out = self.s.run(None, {n: np.array([given[n]], dtype=np.int64) if n in given else np.zeros((0, 512), np.float32) for n in self.names})
        v = next((o for n, o in zip(self.outs, out) if "sentence" in n), None)
        if v is None: v = out[0]
        v = np.asarray(v, dtype=np.float32); v = v[0]
        if v.ndim == 2: v = v[0] if self.how == "first" else v[-1] if self.how == "last" else v.mean(0)
        return v / np.linalg.norm(v)

def ranks(scores):
    r = []
    for row, (_, _, right) in zip(scores, questions):
        order = np.argsort(-row, kind="stable"); found = [int(np.where(order == ids.index(i))[0][0]) + 1 for i in right.split(",")]
        r.append(min(found) if row.max() > 0 else 999)
    return np.array(r)
def line(name, scores, extra=""):
    r = ranks(scores); en = np.array([q[0] == "en" for q in questions])
    def part(m): x = r[m]; return f"{np.mean(x == 1) * 100:4.0f} {np.mean(x <= 3) * 100:4.0f} {np.mean(x <= 10) * 100:4.0f}"
    print(f"{name:<24}{part(en)}   |{part(~en)}   {extra}", flush=True); return r
def together(a, b, weight=.3):  # the meaning leads; how much of the question is found word for word adds to it
    best = np.array([sum(math.log(1 + (len(texts) + .5) / (sum(w in words(t) for t in texts) + .5)) * 2.2 for w in words(q)) or 1 for _, q, _ in questions])
    return b + weight * np.minimum(a / best[:, None], 1)

if __name__ == "__main__":
    print(f"{len(texts)} thoughts, {len(english)} English questions, {len(others)} in nl, fr, de, es\n\n{'found in the first':<24}   1    3   10   |   1    3   10   (other languages)")
    w = by_word(); line("by word", w); all_ranks = {}
    for name in sys.argv[1:] or SETUP:
        m = Model(name); m.one("warm up"); t = time.perf_counter()
        T = np.stack([m.one(m.t + x) for x in texts]); each = (time.perf_counter() - t) / len(texts) * 1000
        S = np.stack([m.one(m.q + q) for _, q, _ in questions]) @ T.T
        all_ranks[name] = line(name, S, f"{T.shape[1]} numbers, {each:.1f} ms a thought, opens in {m.load * 1000:.0f} ms, {m.ram:.0f} MB memory")
        line("  + by word", together(w, S))
        if "gemma" in name:
            for n in (256, 128):
                cut = lambda M: M[:, :n] / np.linalg.norm(M[:, :n], axis=1, keepdims=True)
                line(f"  first {n} numbers", cut(np.stack([m.one(m.q + q) for _, q, _ in questions])) @ cut(T).T)
    (HERE.parent / "data" / "meaning-ranks.json").write_text(json.dumps({k: v.tolist() for k, v in all_ranks.items()}))
