//! The vault in both forms: locked, where it only knows the lock, and open, where it takes in what waits.
use crate::{R, get, lock, put};
use grafeo::{Config, DurabilityMode, EncryptionConfig, GrafeoDB, KeyChain, Value};
use std::{collections::HashMap, fs, io::Write, path::Path, sync::Arc, time::Instant};
use zeroize::Zeroizing;

pub const MOST: usize = 1000;

/// First next to it, then in its place: a crash leaves the old file or the new one, never half of one.
fn write(file: &Path, what: &[u8]) -> R<()> {
    let next = file.with_extension("new");
    let mut f = fs::File::create(&next)?;
    f.write_all(what)?;
    f.sync_all()?;
    drop(f);
    Ok(fs::rename(next, file)?)
}
fn hex(id: [u8; 16]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}
fn graph(folder: &Path, key: [u8; 32]) -> R<GrafeoDB> {
    let config =
        Config::persistent(folder.join("graph.grafeo")).with_wal_durability(DurabilityMode::Sync);
    Ok(GrafeoDB::with_config(config.with_encryption(
        EncryptionConfig::new(Arc::new(KeyChain::new(key))),
    ))?)
}

/// Messages: a thought. Answers: `+` it waits, `-` and why not.
pub fn locked(folder: &Path) -> R<()> {
    let (mut i, mut o) = crate::pipes();
    let lock = fs::read(folder.join("lock"))?;
    let waiting = folder.join("waiting");
    let mut n = fs::read_dir(&waiting)?.take(MOST).count();
    put(&mut o, b"ready")?;
    while let Ok(text) = get(&mut i).map(Zeroizing::new) {
        let said = if n >= MOST {
            "-full, open noeo first".to_string()
        } else {
            let mut id = [0; 16];
            getrandom::fill(&mut id).map_err(|e| e.to_string())?;
            // The file's name says nothing about what is in it
            let mut name = [0; 16];
            getrandom::fill(&mut name).map_err(|e| e.to_string())?;
            match lock::seal(&lock, id, &text) {
                Ok(sealed) => {
                    write(&waiting.join(hex(name)), &sealed)?;
                    n += 1;
                    "+".into()
                }
                Err(e) => format!("-{e}"),
            }
        };
        put(&mut o, said.as_bytes())?;
    }
    Ok(())
}

/// `stop` ends the program at once at that point, like a crash. Without a graph it makes one.
pub fn open(folder: &Path, stop: &str) -> R<()> {
    let (mut i, mut o) = crate::pipes();
    let given = Zeroizing::new(get(&mut i)?);
    let start = Instant::now();
    let db = graph(folder, given.as_slice().try_into()?)?;
    drop(given);
    let crash = |here: &str| {
        if here == stop {
            std::process::exit(9)
        }
    };
    let mut s = db.session();
    let rows = s.execute("MATCH (k:Lock) RETURN k.now, k.before")?;
    let key = |c: usize| {
        rows.rows()
            .first()
            .and_then(|r| r[c].as_bytes().map(|b| Zeroizing::new(b.to_vec())))
    };
    let (now, before) = (key(0), key(1));
    let (mut taken, mut again, mut strange, mut swapped, mut full) = (0, 0, 0, false, false);
    let waiting = folder.join("waiting");
    fs::create_dir_all(&waiting)?;
    let next = lock::pair();
    let bytes = |b: &[u8]| Value::Bytes(b.into());
    let mut done = Vec::new();
    s.begin_transaction()?;
    if let Some(now) = &now {
        let on_disk = fs::read(folder.join("lock")).unwrap_or_default();
        swapped = ![Some(now), before.as_ref()]
            .into_iter()
            .flatten()
            .any(|k| lock::lock_of(k).is_ok_and(|l| l == on_disk));
        for f in fs::read_dir(&waiting)? {
            let f = f?;
            if !lock::right_size(f.metadata()?.len()) {
                strange += 1;
                continue;
            }
            let sealed = fs::read(f.path())?;
            let Some((id, text)) = [Some(now), before.as_ref()]
                .into_iter()
                .flatten()
                .find_map(|k| lock::open(k, &sealed).ok())
            else {
                strange += 1;
                continue;
            };
            if taken == MOST {
                full = true;
                break;
            }
            done.push(f.path());
            let id = Value::from(hex(id));
            if s.execute_with_params(
                "MATCH (t:Thing {uid: $id}) RETURN t.uid",
                HashMap::from([("id".to_string(), id.clone())]),
            )?
            .rows()
            .is_empty()
            {
                s.execute_with_params(
                    "INSERT (:Thing {uid: $id, text: $text, waited: true})",
                    HashMap::from([
                        ("id".to_string(), id),
                        ("text".to_string(), Value::from(text.as_str())),
                    ]),
                )?;
                taken += 1;
            } else {
                again += 1;
            }
            if taken == 2 {
                crash("halfway");
            }
        }
        // Too many: somebody else has been filling it. The keys stay, so nothing gets lost while the owner looks
        if !full {
            s.execute_with_params(
                "MATCH (k:Lock) SET k.now = $now, k.before = $before",
                HashMap::from([
                    ("now".to_string(), bytes(&next.unlock)),
                    ("before".to_string(), bytes(now)),
                ]),
            )?;
        }
    } else {
        s.execute_with_params(
            "INSERT (:Lock {now: $now})",
            HashMap::from([("now".to_string(), bytes(&next.unlock))]),
        )?;
    }
    s.commit()?;
    crash("saved");
    if !full {
        write(&folder.join("lock"), &next.lock)?;
    }
    crash("new lock");
    for f in done {
        fs::remove_file(f)?;
    }
    crash("cleaned");
    // What can't be opened goes aside in one go, however much it is
    if strange > 0 && !full {
        let mut name = [0; 16];
        getrandom::fill(&mut name).map_err(|e| e.to_string())?;
        fs::rename(&waiting, folder.join(format!("aside-{}", hex(name))))?;
        fs::create_dir_all(&waiting)?;
    }
    // From here an old waiting thought can't be opened by anyone, so putting one back does nothing
    if !full {
        s.execute("MATCH (k:Lock) REMOVE k.before")?;
    }
    let ms = start.elapsed().as_millis();
    let texts = s.execute("MATCH (t:Thing) RETURN t.text ORDER BY t.text")?;
    let all: Vec<String> = texts
        .rows()
        .iter()
        .filter_map(|r| r[0].as_str().map(str::to_string))
        .collect();
    put(&mut o, format!("taken {taken}, again {again}, strange {strange}, lock swapped {swapped}, too many {full}, {ms} ms|{}", all.join("|")).as_bytes())?;
    get(&mut i)?;
    drop((all, texts, rows, now, before, next, s));
    db.close()?;
    drop(db);
    put(&mut o, b"locked in the same program")?;
    let _ = get(&mut i); // stays until the test has looked at its memory
    Ok(())
}
