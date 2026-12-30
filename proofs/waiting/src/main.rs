//! Proof: can a thought be added while noeo is locked, without anything becoming readable, and without someone filling it up?
//! `waiting <empty folder>` runs the vault as programs of its own, kills it at the worst moments, attacks it, and searches its memory and files.
mod lock;
mod vault;
use std::{
    ffi::c_void,
    fs,
    io::{Read, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
    path::Path,
    process::{Child, Command, Stdio},
    time::Instant,
};
use windows_sys::Win32::System::{
    Diagnostics::Debug::ReadProcessMemory,
    Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQueryEx},
};

pub type R<T> = Result<T, Box<dyn std::error::Error>>;
pub fn put(to: &mut impl Write, m: &[u8]) -> R<()> {
    to.write_all(&(m.len() as u32).to_le_bytes())?;
    Ok(to.write_all(m)?)
}
pub fn get(from: &mut impl Read) -> R<Vec<u8>> {
    let mut n = [0; 4];
    from.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > 1 << 20 {
        return Err("too large".into());
    }
    let mut m = vec![0; n];
    from.read_exact(&mut m)?;
    Ok(m)
}
/// Straight from the pipe: Rust's own stdin keeps the last 8 KB it read in memory, and with it the thought.
pub fn pipes() -> (fs::File, fs::File) {
    unsafe {
        (
            fs::File::from_raw_handle(std::io::stdin().as_raw_handle()),
            fs::File::from_raw_handle(std::io::stdout().as_raw_handle()),
        )
    }
}

/// Made up while running: what is written in the program itself would be found in its memory too.
fn key() -> [u8; 32] {
    static KEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    *KEY.get_or_init(|| {
        let mut k = [0; 32];
        getrandom::fill(&mut k).expect("random");
        k
    })
}
fn words() -> String {
    (0..40u32)
        .map(|i| char::from(b'a' + (i * i * 7 % 26) as u8))
        .collect()
}

struct Vault(Child);
impl Vault {
    fn start(folder: &Path, how: &str, stop: &str) -> R<Self> {
        Ok(Vault(
            Command::new(std::env::current_exe()?)
                .args([how, stop])
                .arg(folder)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        ))
    }
    fn locked(folder: &Path) -> R<Self> {
        let mut v = Self::start(folder, "locked", "")?;
        v.hear()?;
        Ok(v)
    }
    fn say(&mut self, m: &[u8]) -> R<()> {
        put(self.0.stdin.as_mut().ok_or("no pipe")?, m)
    }
    fn hear(&mut self) -> R<String> {
        Ok(String::from_utf8(get(self
            .0
            .stdout
            .as_mut()
            .ok_or("no pipe")?)?)?)
    }
    fn add(&mut self, text: &str) -> R<String> {
        self.say(text.as_bytes())?;
        self.hear()
    }
    fn end(mut self) -> R<()> {
        drop(self.0.stdin.take());
        self.0.wait()?;
        Ok(())
    }
    fn kill(mut self) -> R<()> {
        self.0.kill()?;
        self.0.wait()?;
        Ok(())
    }
    /// How often each of these is in the memory of the program, as text or as Windows text.
    fn remembers(&self, what: &[&[u8]]) -> Vec<usize> {
        let (h, mut at, mut found) = (self.0.as_raw_handle(), 0usize, vec![0; what.len()]);
        let wide: Vec<Vec<u8>> = what
            .iter()
            .map(|w| w.iter().flat_map(|b| [*b, 0]).collect())
            .collect();
        unsafe {
            let mut m: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            while VirtualQueryEx(h, at as *const c_void, &mut m, size_of_val(&m)) != 0 {
                if m.State == MEM_COMMIT && m.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0 {
                    let (mut b, mut n) = (vec![0u8; m.RegionSize], 0);
                    ReadProcessMemory(h, m.BaseAddress, b.as_mut_ptr().cast(), b.len(), &mut n);
                    for (f, (a, w)) in found.iter_mut().zip(what.iter().zip(&wide)) {
                        *f += count(&b[..n], a) + count(&b[..n], w);
                    }
                }
                at = m.BaseAddress as usize + m.RegionSize;
            }
        }
        found
    }
}
fn count(all: &[u8], one: &[u8]) -> usize {
    let (mut n, mut at) = (0, 0);
    while let Some(i) = all[at..].iter().position(|b| *b == one[0]) {
        at += i;
        if all[at..].starts_with(one) {
            n += 1;
        }
        at += 1;
    }
    n
}

/// Opens, takes in what waits, and says what happened and which thoughts there are now.
fn open(folder: &Path, stop: &str) -> R<Option<(Vault, String, Vec<String>)>> {
    let mut v = Vault::start(folder, "open", stop)?;
    v.say(&key())?;
    match v.hear() {
        Ok(s) => {
            let (said, all) = s.split_once('|').ok_or("no |")?;
            let all = all
                .split('|')
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect();
            Ok(Some((v, said.to_string(), all)))
        }
        Err(_) => {
            let code = v.0.wait()?.code();
            if code == Some(9) && !stop.is_empty() {
                Ok(None)
            } else {
                Err(format!("the vault stopped with {code:?}").into())
            }
        }
    }
}
fn look(folder: &Path) -> R<(String, Vec<String>)> {
    let (v, said, all) = open(folder, "")?.ok_or("stopped")?;
    v.kill()?;
    Ok((said, all))
}
fn on_disk(folder: &Path, what: &[u8]) -> R<usize> {
    let mut n = 0;
    for f in fs::read_dir(folder)? {
        let p = f?.path();
        n += if p.is_dir() {
            on_disk(&p, what)?
        } else {
            count(&fs::read(&p)?, what)
        };
    }
    Ok(n)
}
fn files(folder: &Path) -> R<Vec<std::path::PathBuf>> {
    Ok(fs::read_dir(folder.join("waiting"))?
        .flatten()
        .map(|f| f.path())
        .collect())
}
fn check(what: &str, ok: bool, detail: String) -> R<()> {
    println!("{} {what}: {detail}", if ok { "yes" } else { "NO " });
    if ok { Ok(()) } else { Err(what.into()) }
}

fn main() -> R<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["locked", _, folder] => return vault::locked(Path::new(folder)),
        ["open", stop, folder] => return vault::open(Path::new(folder), stop),
        _ => {}
    }
    let root = std::path::absolute(args.first().ok_or("give an empty folder")?)?;
    if fs::read_dir(&root)?.next().is_some() {
        return Err("the folder isn't empty".into());
    }
    let new = |name: &str| -> R<std::path::PathBuf> {
        let f = root.join(name);
        fs::create_dir(&f)?;
        look(&f)?;
        Ok(f)
    };
    let (secret, key) = (words(), key());
    let (secret, needle) = (secret.as_str(), &secret.as_bytes()[4..]);

    let f = new("memory")?;
    let mut v = Vault::locked(&f)?;
    v.add(secret)?;
    v.add(&format!("{secret}, {}", "and much longer ".repeat(600)))?;
    let seen = v.remembers(&[needle, &key]);
    check(
        "a locked noeo forgets a thought right after adding",
        seen == [0, 0],
        format!(
            "words {} times, key {} times in its memory",
            seen[0], seen[1]
        ),
    )?;
    check(
        "the files show nothing",
        on_disk(&f, needle)? == 0,
        format!("{} files wait", files(&f)?.len()),
    )?;
    v.kill()?;
    let (mut v, said, all) = open(&f, "")?.ok_or("stopped")?;
    check(
        "opening takes them in",
        all.len() == 2 && all.iter().all(|t| t.starts_with(secret)),
        said,
    )?;
    let seen = v.remembers(&[needle, &key]);
    check(
        "the search through memory works: an open noeo does show them",
        seen[0] > 0,
        format!("words {} times, key {} times", seen[0], seen[1]),
    )?;
    v.say(b"lock")?;
    v.hear()?;
    let seen = v.remembers(&[needle, &key]);
    println!(
        "    after closing the graph in the same program: words {} times, key {} times",
        seen[0], seen[1]
    );
    v.end()?;
    let v = Vault::locked(&f)?;
    check(
        "locking by starting a new program leaves nothing",
        v.remembers(&[needle, &key]) == [0, 0],
        "words and key 0 times".into(),
    )?;
    check(
        "the files still show nothing",
        on_disk(&f, needle)? + on_disk(&f, &key)? == 0,
        "words and key 0 times".into(),
    )?;
    v.end()?;

    for stop in ["halfway", "saved", "new lock", "cleaned"] {
        let f = new(stop)?;
        let mut v = Vault::locked(&f)?;
        for t in ["one", "two", "three"] {
            v.add(t)?;
        }
        v.kill()?;
        if open(&f, stop)?.is_some() {
            return Err(format!("didn't stop at {stop}").into());
        }
        let mut v = Vault::locked(&f)?;
        v.add("four")?;
        v.kill()?;
        let (said, all) = look(&f)?;
        check(
            &format!("killed while opening ({stop}), everything is there once"),
            all == ["four", "one", "three", "two"],
            said,
        )?;
        let (said, all) = look(&f)?;
        check(
            "  and opening again changes nothing",
            all.len() == 4 && said.starts_with("taken 0, again 0, strange 0, lock swapped false"),
            said,
        )?;
    }

    let f = new("full")?;
    let mut v = Vault::locked(&f)?;
    let mut each = Vec::new();
    let last = loop {
        let t = Instant::now();
        let a = v.add("the same thought")?;
        if a != "+" {
            break a;
        }
        each.push(t.elapsed().as_secs_f64() * 1000.0);
    };
    each.sort_by(f64::total_cmp);
    check(
        "a locked noeo stops at its limit and says so",
        each.len() == vault::MOST,
        format!(
            "{last}; adding takes {:.1} ms, 95 of 100 within {:.1} ms",
            each[each.len() / 2],
            each[each.len() * 95 / 100]
        ),
    )?;
    check(
        "  what is too long is refused",
        v.add(&"x".repeat(lock::LONGEST + 1))?.starts_with('-'),
        format!("the longest is {} characters", lock::LONGEST),
    )?;
    v.kill()?;
    let (said, all) = look(&f)?;
    check(
        "  and all of it is taken in",
        all.len() == vault::MOST,
        said,
    )?;

    let f = new("junk")?;
    let mut v = Vault::locked(&f)?;
    for t in ["one", "two", "three"] {
        v.add(t)?;
    }
    v.kill()?;
    let real = fs::read(&files(&f)?[0])?;
    let mut broken = real.clone();
    broken[60] ^= 1;
    for i in 0..5000 {
        fs::write(
            f.join("waiting").join(format!("junk{i}")),
            if i % 2 == 0 { &broken[..] } else { b"junk" },
        )?;
    }
    let (said, all) = look(&f)?;
    check(
        "5,000 files of junk don't hide the owner's thoughts",
        all == ["one", "three", "two"],
        said,
    )?;
    check(
        "  and are out of the way after",
        files(&f)?.is_empty() && look(&f)?.0.contains("strange 0"),
        "set aside in one go".into(),
    )?;
    fs::write(f.join("waiting").join("back"), &real)?;
    let (said, all) = look(&f)?;
    check(
        "an old waiting thought put back does nothing",
        all.len() == 3 && said.starts_with("taken 0, again 0, strange 1"),
        said,
    )?;

    let f = new("outsider")?;
    let mut v = Vault::locked(&f)?;
    v.add("one")?;
    v.kill()?;
    let known = fs::read(f.join("lock"))?;
    for i in 0..1500u32 {
        let mut id = [1; 16];
        id[..4].copy_from_slice(&i.to_le_bytes());
        fs::write(
            f.join("waiting").join(format!("outsider{i}")),
            lock::seal(&known, id, b"not from the owner")?,
        )?;
    }
    let (said, _) = look(&f)?;
    let (then, all) = look(&f)?;
    check(
        "another program can add junk that looks real; nothing of the owner gets lost",
        said.contains("too many true") && all.contains(&"one".to_string()) && all.len() == 1501,
        format!("first {said}; then {then}"),
    )?;

    let f = new("swapped")?;
    let thief = lock::pair();
    fs::write(f.join("lock"), &thief.lock)?;
    let mut v = Vault::locked(&f)?;
    v.add(secret)?;
    v.kill()?;
    let stolen = lock::open(&thief.unlock, &fs::read(&files(&f)?[0])?).is_ok();
    println!(
        "    LIMIT: a program that replaces the lock file reads what is added after: {stolen}"
    );
    let (said, _) = look(&f)?;
    check(
        "  noeo notices at the next opening, and has a new lock",
        said.contains("lock swapped true") && fs::read(f.join("lock"))? != thief.lock,
        said,
    )?;
    Ok(())
}
