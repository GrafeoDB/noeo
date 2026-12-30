// Breaks every rule once, each in its own copy, and checks that the build stops for the right reason.
// node prove.ts <empty folder>
import { spawn } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const base = process.argv[2];
if (!base) throw new Error("Give an empty folder for the copies");
const LINT = "clippy --offline -p noeo-model -p noeo-wire -p noeo-rules -p noeo-windows -- -D warnings", DENY = "deny --offline check bans sources";
interface Break { name: string; file: string; change: (s: string) => string; run: string; says: RegExp }
const add = (code: string) => (s: string) => `${s}\n${code}\n`, dep = (line: string) => (s: string) => `${s.trimEnd()}\n${line}\n`, fn = (body: string, gives = "") => add(`/// Breaks a rule.\n#[must_use]\npub fn broken()${gives} { ${body} }`);
const BREAKS: Break[] = [
  { name: "the rules open the graph themselves", file: "rules/Cargo.toml", change: dep("grafeo.workspace = true"), run: DENY, says: /'grafeo = [\d.]+' is explicitly banned|unmatched wrapper|banned.*grafeo/s },
  { name: "the messages reach for the store", file: "wire/Cargo.toml", change: dep("noeo-store.workspace = true"), run: DENY, says: /noeo-store.*banned/s },
  { name: "a library talks to Windows", file: "rules/Cargo.toml", change: dep("noeo-windows.workspace = true"), run: DENY, says: /noeo-windows.*banned/s },
  { name: "a new library runs code while building", file: "deny.toml", change: (s) => s.replace('"zmij",', ""), run: DENY, says: /build script.*not allowed|zmij/s },
  { name: "a library from a loose address", file: "deny.toml", change: (s) => s.replace("[sources]", '[sources]\nallow-registry = ["https://example.org/only-this"]'), run: DENY, says: /source-not-allowed|not explicitly allowed/ },
  { name: "unsafe outside the Windows part", file: "model/src/lib.rs", change: fn("unsafe { core::hint::unreachable_unchecked() }", " -> u8"), run: LINT, says: /usage of an `unsafe` block/ },
  { name: "unsafe, switched back on", file: "model/src/lib.rs", change: (s) => s.replace("use super", "use super") + "\n/// Breaks a rule.\n#[allow(unsafe_code)]\npub mod loose {}\n", run: LINT, says: /allow\(unsafe_code\) incompatible with previous forbid/ },
  { name: "reading a file", file: "model/src/lib.rs", change: fn('std::fs::read("x").unwrap_or_default()', " -> Vec<u8>"), run: LINT, says: /disallowed method `std::fs::read`/ },
  { name: "opening a port", file: "wire/src/lib.rs", change: fn('std::net::TcpListener::bind("127.0.0.1:0").is_ok()', " -> bool"), run: LINT, says: /disallowed type `std::net::TcpListener`/ },
  { name: "starting a program", file: "rules/src/lib.rs", change: fn('std::process::Command::new("cmd").spawn().is_ok()', " -> bool"), run: LINT, says: /disallowed method `std::process::Command::new`/ },
  { name: "code that can crash on bad input", file: "rules/src/lib.rs", change: fn('"x".parse::<u8>().unwrap()', " -> u8"), run: LINT, says: /used `unwrap\(\)`/ },
  { name: "sending a thought nobody checked", file: "wire/src/lib.rs", change: add('/// Breaks a rule.\n#[must_use]\npub fn broken(raw: &noeo_model::Sealed) -> Vec<u8> { answer(raw) }'), run: LINT, says: /mismatched types/ },
  { name: "a key in a log", file: "model/src/lib.rs", change: fn('format!("{:?}", Key::new([0; 32]))', " -> String"), run: LINT, says: /`Key` doesn't implement `(std::fmt::)?Debug`/ },
];
const cargo = (folder: string, line: string) => new Promise<{ ok: boolean; text: string }>((done) => {
  let text = ""; const p = spawn("cargo", line.split(" "), { cwd: folder, env: { ...process.env, CARGO_TERM_COLOR: "never", CARGO_BUILD_JOBS: "2" } });
  for (const s of [p.stdout, p.stderr]) s.on("data", (d) => { text += String(d); });
  p.on("error", (e) => done({ ok: false, text: e.message })); p.on("close", (code) => done({ ok: code === 0, text }));
});
const copy = (name: string) => { const to = join(base, name.replaceAll(/\W+/g, "-")); mkdirSync(to, { recursive: true }); cpSync(".", to, { recursive: true, filter: (f) => !/[\\/]target$|^target/.test(f) }); return to; };

let wrong = 0;
const say = (good: boolean, name: string, text = "") => { if (!good) wrong++; console.log(`${good ? "ok   " : "WRONG"} ${name}${good ? "" : `\n${text.slice(-1500)}`}`); };
const clean = copy("clean"), [lint, deny] = await Promise.all([cargo(clean, LINT), cargo(clean, DENY)]);
say(lint.ok, "nobody breaks a rule: the checks on the code pass", lint.text); say(deny.ok, "nobody breaks a rule: the layers pass", deny.text);
const queue = [...BREAKS];
await Promise.all(Array.from({ length: 4 }, async () => { for (let b = queue.shift(); b; b = queue.shift()) {
  const to = copy(b.name), file = join(to, b.file), was = readFileSync(file, "utf8"), now = b.change(was);
  if (was === now) { say(false, b.name, "the change changed nothing"); continue; }
  writeFileSync(file, now); const r = await cargo(to, b.run); say(!r.ok && b.says.test(r.text), `stopped: ${b.name}`, r.text);
} }));
console.log(wrong ? `${wrong} wrong` : `all ${BREAKS.length} stopped`); process.exitCode = wrong ? 1 : 0;
