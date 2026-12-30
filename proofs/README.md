# Proofs

Throwaway tests for questions that could still change the plan. The code here never becomes part of the app.

- `memory`: how fast, large and unreadable the encrypted graph is. `memory engine <n> <file>` compares ways to search only what may be seen, on a copy; `memory forget 0 <file in an empty folder>` counts what stays in the files after forgetting.
- `shell`: the prototype in a Tauri window, with the encrypted graph in the same process.
- `locks`: what a hacked helper reaches, open and locked in by Windows. `locks <empty folder>`, and with `window` behind it the same for `window`.
- `window`: the prototype in a Tauri window that misbehaves on purpose. Started by `locks`.
- `meaning`: which small model finds a short thought by its meaning? `uv run measure.py [model ...]`. `locks <empty folder> meaning <model> <check> [onnxruntime.dll]` runs one locked in.
- `speech`: which small model writes down speech well? `uv run measure.py [model ...] [clips]`. `windows.py` runs Parakeet on Microsoft's library with nothing in between.
- `try`: a page to try both yourself. `uv run try.py`, then http://127.0.0.1:5191.
- `hello`: does Windows Hello keep a key and give it back each time? `hello check`, `make <folder>`, `open <folder>`, `remove`.
- `waiting`: can a thought be added while noeo is locked? `waiting <empty folder>` kills the vault while it opens, attacks it, and searches its memory and files.
- `rules`: do the layers, lints and library rules stop the build when somebody breaks them? `node prove.ts <empty folder>`.

The models and test clips are not in the repository. They go in `data/models/<name>` and `data/speech/<name>`, from Hugging Face:

| Folder | From | Licence |
| --- | --- | --- |
| `speech/parakeet-v3`, and `parakeet-v3-win` with the file version of two files set from 10 to 9 | `istupakov/parakeet-tdt-0.6b-v3-onnx`, int8 | CC BY 4.0 |
| `speech/whisper-small.en`, `whisper-base.en` | `onnx-community/whisper-small.en`, `whisper-base.en`, int8 | MIT, from OpenAI; the copy's page names none |
| `speech/moonshine-base` | `onnx-community/moonshine-base-ONNX`, int8 | MIT |
| `speech/fleurs` (first 60 clips of the English test part) | `google/fleurs` | CC BY 4.0 |
| `speech/libri` (saved as wav, with `said.tsv`) | `hf-internal-testing/librispeech_asr_dummy` | CC BY 4.0, from LibriSpeech; the copy's page names none |
