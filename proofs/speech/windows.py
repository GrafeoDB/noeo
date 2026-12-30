"""Parakeet on the AI library that comes with Windows (System32), with nothing in between: what noeo's own helper would do."""
import ctypes as C, pathlib
import numpy as np

AT = {'GetErrorMessage': 2, 'CreateEnv': 3, 'CreateSession': 7, 'Run': 9, 'CreateSessionOptions': 10, 'SetIntraOpNumThreads': 24, 'CreateTensorWithDataAsOrtValue': 49, 'GetTensorMutableData': 51, 'GetTensorElementType': 60, 'GetDimensionsCount': 61, 'GetDimensions': 62, 'GetTensorTypeAndShape': 65, 'CreateCpuMemoryInfo': 69, 'ReleaseValue': 96, 'ReleaseTensorTypeAndShapeInfo': 99}  # places in the table of onnxruntime_c_api.h, version 17
KIND = {np.dtype(np.float32): 1, np.dtype(np.int32): 6, np.dtype(np.int64): 7}; BACK = {v: k for k, v in KIND.items()}
dll = C.WinDLL(r"C:\Windows\System32\onnxruntime.dll"); dll.OrtGetApiBase.restype = C.POINTER(C.c_void_p * 2); base = dll.OrtGetApiBase().contents
VERSION = C.CFUNCTYPE(C.c_char_p)(base[1])().decode(); table = C.cast(C.CFUNCTYPE(C.c_void_p, C.c_uint32)(base[0])(17), C.POINTER(C.c_void_p))
def call(name, *a):
    s = C.CFUNCTYPE(C.c_void_p, *[type(x) if isinstance(x, C._SimpleCData) else C.c_void_p for x in a])(table[AT[name]])(*a)
    if s and not name.startswith("Release"): raise RuntimeError(C.CFUNCTYPE(C.c_char_p, C.c_void_p)(table[AT["GetErrorMessage"]])(s).decode())
def new(name, *a): p = C.c_void_p(); call(name, *a, C.byref(p)); return p
ENV, OPTIONS, MEMORY = new("CreateEnv", C.c_int(3), C.c_char_p(b"noeo")), new("CreateSessionOptions"), new("CreateCpuMemoryInfo", C.c_int(0), C.c_int(0)); call("SetIntraOpNumThreads", OPTIONS, C.c_int(4))

class Session:
    def __init__(self, file): self.s = new("CreateSession", ENV, C.c_wchar_p(str(file)), OPTIONS)
    def run(self, outs, given):
        arrays = [np.ascontiguousarray(a) for a in given.values()]; n, m = len(arrays), len(outs)
        values = (C.c_void_p * n)(*[new("CreateTensorWithDataAsOrtValue", MEMORY, C.c_void_p(a.ctypes.data), C.c_size_t(a.nbytes), (C.c_int64 * a.ndim)(*a.shape), C.c_size_t(a.ndim), C.c_int(KIND[a.dtype])).value for a in arrays])
        out = (C.c_void_p * m)(); call("Run", self.s, None, (C.c_char_p * n)(*[k.encode() for k in given]), values, C.c_size_t(n), (C.c_char_p * m)(*[o.encode() for o in outs]), C.c_size_t(m), out); back = []
        for v in out:
            info = new("GetTensorTypeAndShape", C.c_void_p(v)); d, t, p = C.c_size_t(), C.c_int(), C.c_void_p(); call("GetDimensionsCount", info, C.byref(d)); shape = (C.c_int64 * d.value)(); call("GetDimensions", info, shape, d)
            call("GetTensorElementType", info, C.byref(t)); call("GetTensorMutableData", C.c_void_p(v), C.byref(p)); size = int(np.prod(shape[:]))
            back.append(np.frombuffer((C.c_char * (size * BACK[t.value].itemsize)).from_address(p.value), BACK[t.value]).reshape(shape[:]).copy()); call("ReleaseTensorTypeAndShapeInfo", info); call("ReleaseValue", C.c_void_p(v))
        for v in values: call("ReleaseValue", C.c_void_p(v))
        return back

class Parakeet:
    """Sound, then a picture of the sound, then the words, one piece at a time with how far to jump ahead."""
    def __init__(self, folder):
        folder = pathlib.Path(folder); self.picture, self.listen, self.write = (Session(folder / f) for f in ("nemo128.onnx", "encoder-model.int8.onnx", "decoder_joint-model.int8.onnx"))
        self.pieces = [l.rsplit(" ", 1)[0] for l in (folder / "vocab.txt").read_text("utf-8").splitlines()]
    def recognize(self, x):
        f, n = self.picture.run(["features", "features_lens"], {"waveforms": x[None].astype(np.float32), "waveforms_lens": np.array([len(x)], np.int64)})
        h, n = self.listen.run(["outputs", "encoded_lengths"], {"audio_signal": f, "length": n.astype(np.int64)}); nothing = len(self.pieces) - 1
        a = b = np.zeros((2, 1, 640), np.float32); said, t, here = [], 0, 0
        while t < n[0]:
            o, a2, b2 = self.write.run(["outputs", "output_states_1", "output_states_2"], {"encoder_outputs": h[:, :, t:t + 1], "targets": np.array([[said[-1] if said else nothing]], np.int32), "target_length": np.array([1], np.int32), "input_states_1": a, "input_states_2": b})
            o = o.ravel(); piece, jump = int(o[:nothing + 1].argmax()), int(o[nothing + 1:].argmax())
            if piece != nothing: said.append(piece); a, b = a2, b2; here += 1
            if jump or piece == nothing or here > 9: t += max(jump, 1); here = 0
        return "".join(self.pieces[i] for i in said).replace("\u2581", " ").strip()
