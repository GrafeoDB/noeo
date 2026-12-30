// Breaks every rule once, each in its own copy, and checks that the build stops for the right reason.
import { spawn } from "node:child_process";
import { appendFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const LINT = "clippy --offline --workspace --exclude noeo-store -- -D warnings", DENY = "deny --offline check bans sources";
interface Break { name: string; run: string; says: RegExp; change: (copy: string) => void }

const add = (file: string, text: string) => (copy: string) => appendFileSync(join(copy, file), `\n${text}\n`);
const swap = (file: string, from: string, to: string) => (copy: string) => {
  const path = join(copy, file), was = readFileSync(path, "utf8");
  if (!was.includes(from)) throw new Error(`${file} has no ${from}`);
  writeFileSync(path, was.replace(from, to));
};
const broken = (body: string, gives: string) => add("noeo-rules/src/lib.rs", `/// Breaks a rule.\n#[must_use]\npub fn broken() -> ${gives} { ${body} }`);
/** A package that isn't there yet, with everything the others have. */
const stranger = (name: string, uses: string, code = "") => (copy: string) => {
  const put = (file: string, text: string) => { const to = join(copy, name, file); mkdirSync(dirname(to), { recursive: true }); writeFileSync(to, text); };
  put("Cargo.toml", `[package]\nname = "${name}"\nversion = "0.0.0"\nedition = "2024"\nlicense = "Apache-2.0"\npublish = false\n\n[lints]\nworkspace = true\n\n[dependencies]\n${uses}\n`);
  put("src/lib.rs", `//! Made for one test.\n${code}\n`);
};

const BREAKS: Break[] = [
  { name: "the rules open the graph themselves", run: DENY, says: /error\[banned\].*grafeo = /s, change: add("noeo-rules/Cargo.toml", "grafeo.workspace = true") },
  { name: "the messages reach for the store", run: DENY, says: /error\[banned\].*noeo-store = /s, change: stranger("noeo-wire", 'noeo-store = { path = "../noeo-store", version = "0.0.0" }') },
  { name: "a library talks to Windows", run: DENY, says: /error\[banned\].*noeo-windows = /s, change: (copy) => {
    stranger("noeo-windows", "")(copy); add("noeo-rules/Cargo.toml", 'noeo-windows = { path = "../noeo-windows", version = "0.0.0" }')(copy);
  } },
  { name: "a new library runs code while building", run: DENY, says: /error\[build-script-not-allowed\].*zmij/s, change: swap("deny.toml", ', "zmij"', "") },
  { name: "a library from a loose address", run: DENY, says: /error\[source-not-allowed\]/, change: swap("deny.toml", "[sources]", '[sources]\nallow-registry = ["https://example.org/only-this"]') },
  { name: "unsafe code", run: LINT, says: /usage of an `unsafe` block/, change: broken("unsafe { core::hint::unreachable_unchecked() }", "u8") },
  { name: "unsafe code, switched back on", run: LINT, says: /allow\(unsafe_code\) incompatible with previous forbid/, change: add("noeo-model/src/lib.rs", "/// Breaks a rule.\n#[allow(unsafe_code)]\npub mod loose {}") },
  { name: "reading a file", run: LINT, says: /disallowed method `std::fs::read`/, change: broken('std::fs::read("x").unwrap_or_default()', "Vec<u8>") },
  { name: "opening a port", run: LINT, says: /disallowed type `std::net::TcpListener`/, change: broken('std::net::TcpListener::bind("127.0.0.1:0").is_ok()', "bool") },
  { name: "starting a program", run: LINT, says: /disallowed method `std::process::Command::new`/, change: broken('std::process::Command::new("cmd").spawn().is_ok()', "bool") },
  { name: "code that can crash on bad input", run: LINT, says: /used `unwrap\(\)`/, change: broken('"x".parse::<u8>().unwrap()', "u8") },
  { name: "sending a thought nobody checked", run: LINT, says: /mismatched types/, change: stranger("noeo-wire", "noeo-model.workspace = true",
    "use noeo_model::{Sealed, Visible};\n/// Puts an answer into bytes.\n#[must_use]\npub fn answer(said: &Visible) -> Vec<u8> { said.text().as_bytes().to_vec() }\n/// Breaks a rule.\n#[must_use]\npub fn broken(raw: &Sealed) -> Vec<u8> { answer(raw) }") },
  { name: "a thought nobody checked in a log", run: LINT, says: /`noeo_model::Sealed` doesn't implement `std::fmt::Debug`/, change: broken('format!("{:?}", Sealed::new(String::new(), false))', "String") },
];

const cargo = (folder: string, line: string) => new Promise<{ ok: boolean; text: string }>((done) => {
  let text = "";
  const p = spawn("cargo", line.split(" "), { cwd: folder, env: { ...process.env, CARGO_TERM_COLOR: "never", CARGO_BUILD_JOBS: "2" } });
  for (const s of [p.stdout, p.stderr]) s.on("data", (d) => { text += String(d); });
  p.on("error", (e) => done({ ok: false, text: e.message }));
  p.on("close", (code) => done({ ok: code === 0, text }));
});

const base = mkdtempSync(join(tmpdir(), "noeo-prove-")), here = import.meta.dirname;
let wrong = 0, copies = 0;
const copy = () => { const to = join(base, String(copies++)); cpSync(here, to, { recursive: true, filter: (f) => !/[\\/](target|node_modules)$/.test(f) }); return to; };
const say = (good: boolean, name: string, text: string) => { if (!good) wrong++; console.log(`${good ? "ok   " : "WRONG"} ${name}${good ? "" : `\n${text.slice(-1500)}`}`); };
try {
  const clean = copy();
  for (const run of [LINT, DENY]) { const r = await cargo(clean, run); say(r.ok, `nobody breaks a rule: cargo ${run.split(" ")[0]} passes`, r.text); }
  const queue = [...BREAKS];
  await Promise.all(Array.from({ length: 4 }, async () => {
    for (let b = queue.shift(); b; b = queue.shift()) {
      const to = copy();
      b.change(to);
      const r = await cargo(to, b.run);
      say(!r.ok && b.says.test(r.text), `stopped: ${b.name}`, r.text);
    }
  }));
} finally { rmSync(base, { recursive: true, force: true }); }
console.log(wrong ? `${wrong} wrong` : `all ${BREAKS.length} stopped`);
process.exitCode = wrong ? 1 : 0;
