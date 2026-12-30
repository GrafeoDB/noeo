# /// script
# requires-python = ">=3.11,<3.15"
# dependencies = ["numpy", "onnxruntime", "onnx-asr", "tokenizers", "psutil", "soundfile", "whisper-normalizer"]
# [tool.uv]
# exclude-newer = "2026-12-14T00:00:00Z"
# ///
"""Proof: which small model writes down speech well on an ordinary processor? `uv run measure.py [model ...] [clips]`, models and public test clips in ../data/speech."""
import pathlib, sys, time
import numpy as np, onnxruntime as ort, onnx_asr, psutil, soundfile as sf
from tokenizers import Tokenizer
from whisper_normalizer.english import EnglishTextNormalizer

HERE = pathlib.Path(__file__).parent; DATA = HERE.parent / "data" / "speech"; plain = EnglishTextNormalizer()
def clips(n):
    def read(name, texts, at): said = {c[at]: c[at + 1] for c in (l.split("\t") for l in (DATA / name / texts).read_text("utf-8").splitlines())}; return [(name, sf.read(f, dtype="float32")[0], said[f.name]) for f in sorted((DATA / name).glob("*.wav"))[:n]]
    return read("fleurs", "test.tsv", 1) + read("libri", "said.tsv", 0)
def noisy(x, rng, db=10):  # a hum with more low than high sound, like a fan or traffic
    f = np.fft.rfft(rng.standard_normal(len(x))); f /= np.sqrt(np.arange(len(f)) + 20); n = np.fft.irfft(f, len(x)); return (x + n * np.sqrt((x ** 2).mean() / (n ** 2).mean() / 10 ** (db / 10))).astype(np.float32)
def wrong(right, got):
    r, g = plain(right).split(), plain(got).split(); d = list(range(len(g) + 1))
    for i, w in enumerate(r, 1):
        last, d[0] = d[0], i
        for j, v in enumerate(g, 1): last, d[j] = d[j], min(d[j] + 1, d[j - 1] + 1, last + (w != v))
    return d[-1], len(r)

class Moonshine:
    def __init__(self, o):
        p = DATA / "moonshine-base"; s = lambda f: ort.InferenceSession(str(p / "onnx" / f), o, providers=["CPUExecutionProvider"])
        self.e, self.d, self.t = s("encoder_model_int8.onnx"), s("decoder_model_merged_int8.onnx"), Tokenizer.from_file(str(p / "tokenizer.json"))
        self.past = {i.name: [1, i.shape[1], 0, i.shape[3]] for i in self.d.get_inputs() if i.name.startswith("past")}; self.outs = [x.name for x in self.d.get_outputs()]
    def recognize(self, x, **_):
        h = self.e.run(None, {self.e.get_inputs()[0].name: x[None]})[0]; past = {k: np.zeros(v, np.float32) for k, v in self.past.items()}; ids = [1]
        for step in range(int(len(x) / 16000 * 6.5) + 4):
            r = dict(zip(self.outs, self.d.run(None, {"input_ids": np.array([[ids[-1]]], np.int64), "encoder_hidden_states": h, "use_cache_branch": np.array([step > 0]), **past}))); n = int(r["logits"][0, -1].argmax())
            if n == 2: break
            ids.append(n); past = {k: r[k.replace("past_key_values", "present")] if step == 0 or "decoder" in k else v for k, v in past.items()}
        return self.t.decode(ids)

if __name__ == "__main__":
    args = sys.argv[1:]; n = int(args.pop()) if args and args[-1].isdigit() else 30
    names = args or ["moonshine-base", "whisper-base.en", "whisper-small.en", "parakeet-v3"]; all_clips = clips(n); seconds = sum(len(c[1]) for c in all_clips) / 16000
    print(f"{len(all_clips)} clips, {seconds:.0f} seconds of speech; words wrong out of 100\n\n{'':<20}news   books  | with noise: news  books", flush=True)
    for name in names:
        o = ort.SessionOptions(); o.intra_op_num_threads = 4; before = psutil.Process().memory_info().rss; t = time.perf_counter()
        kind = "nemo-conformer-tdt" if name.startswith("parakeet") else "whisper"
        m = Moonshine(o) if name.startswith("moon") else __import__("windows").Parakeet(DATA / name) if name.endswith("win") else onnx_asr.load_model(kind, str(DATA / name), quantization="int8", sess_options=o, providers=["CPUExecutionProvider"])
        opened = time.perf_counter() - t; rng = np.random.default_rng(1); out, examples, spent = {}, [], 0
        for noise in (0, 1):
            for where, x, right in all_clips:
                if noise: x = noisy(x, rng)
                t = time.perf_counter(); got = m.recognize(x); spent += time.perf_counter() - t; e, w = wrong(right, got)
                a = out.setdefault((noise, where), [0, 0]); a[0] += e; a[1] += w
                if e and not noise: examples.append((e, right, got))
        rate = lambda *k: f"{out[k][0] / out[k][1] * 100:5.1f}"; ram = (psutil.Process().memory_info().rss - before) / 1e6
        print(f"{name:<20}{rate(0, 'fleurs')}  {rate(0, 'libri')}  |            {rate(1, 'fleurs')}  {rate(1, 'libri')}   {spent / seconds / 2 * 10:.2f} s to write down 10 s, opens in {opened:.1f} s, {ram:.0f} MB memory", flush=True)
        for e, r, g in sorted(examples, reverse=True)[:3]: print(f"     {e} wrong: {r[:150]}\n           got: {g[:150]}", flush=True)
