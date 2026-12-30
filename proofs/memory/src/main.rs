//! How much memory and disk an encrypted graph takes, and how fast it opens and finds.
//! `memory write <n> <file>` makes a graph, `memory read <n> <file>` opens it in a fresh process.
use grafeo::{Config, EncryptionConfig, GrafeoDB, KeyChain, Value};
use std::{collections::HashMap, sync::Arc, time::Instant};

type Res<T> = Result<T, Box<dyn std::error::Error>>;
const DIM: usize = 384;
const WORDS: &[&str] = &[
    "razor", "harbour", "stale", "cache", "question", "review", "meeting", "tide", "garden",
    "bread", "window", "loop", "memory", "place", "dream", "train", "coffee", "strategy", "graph",
    "pattern", "north", "letter", "paper", "bridge", "winter", "signal", "music", "stone",
];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn unit(&mut self) -> f32 {
        (self.next() % 20_001) as f32 / 10_000.0 - 1.0
    }
}
/// Vectors in 40 loose groups, since thoughts are about something.
fn vector(rng: &mut Rng, group: u64) -> Vec<f32> {
    let mut centre = Rng(group * 7_919 + 13);
    let v: Vec<f32> = (0..DIM).map(|_| centre.unit() + 0.6 * rng.unit()).collect();
    let len = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.into_iter().map(|x| x / len).collect()
}
fn mb() -> f64 {
    memory_stats::memory_stats().map_or(0.0, |m| m.physical_mem as f64 / 1_048_576.0)
}
fn open(file: &str, key: u8) -> grafeo::Result<GrafeoDB> {
    GrafeoDB::with_config(
        Config::persistent(file)
            .with_encryption(EncryptionConfig::new(Arc::new(KeyChain::new([key; 32])))),
    )
}

fn write(n: usize, file: &str) -> Res<()> {
    let (mut rng, start) = (Rng(42), Instant::now());
    let db = open(file, 19)?;
    let mut ids = Vec::with_capacity(n);
    for i in 0..n {
        let group = rng.next() % 40;
        let text: Vec<&str> = (0..18)
            .map(|_| WORDS[(rng.next() % WORDS.len() as u64) as usize])
            .collect();
        ids.push(db.create_node_with_props(
            &["Thing"],
            [
                (
                    "uid",
                    Value::from(format!("{:016x}{:016x}", rng.next(), rng.next())),
                ),
                ("text", Value::from(format!("{} canary{i}", text.join(" ")))),
                (
                    "kind",
                    Value::from(["thought", "idea", "source", "decision", "person"][i % 5]),
                ),
                ("home", Value::from(format!("area{}", group))),
                ("when", Value::from("2026-12-27T21:04")),
                ("lat", Value::from(51.9)),
                ("lon", Value::from(4.5)),
                ("shared", Value::from(group % 4 == 0)),
                ("meaning", Value::Vector(vector(&mut rng, group).into())),
            ],
        )?);
    }
    for i in 0..n * 2 {
        let (a, b) = (ids[i % n], ids[(rng.next() % n as u64) as usize]);
        db.create_edge(a, b, "ABOUT")?;
    }
    db.create_text_index("Thing", "text")?;
    db.create_vector_index(
        "Thing",
        "meaning",
        Some(DIM),
        Some("cosine"),
        None,
        None,
        None,
    )?;
    db.close()?;
    let clear = std::fs::read(file)?.windows(6).any(|w| w == b"canary");
    println!(
        "{{\"n\":{n},\"write_s\":{:.1},\"file_mb\":{:.1},\"text_readable_on_disk\":{clear}}}",
        start.elapsed().as_secs_f32(),
        std::fs::metadata(file)?.len() as f64 / 1_048_576.0
    );
    Ok(())
}

fn read(n: usize, file: &str) -> Res<()> {
    let (before, start) = (mb(), Instant::now());
    let db = open(file, 19)?;
    let (opened, after) = (start.elapsed(), mb());
    let shared = HashMap::from([("shared".to_string(), Value::from(true))]);
    let mut rng = Rng(7);
    let time = |f: &mut dyn FnMut() -> Res<usize>| -> Res<(f64, usize)> {
        let (mut all, mut found) = (vec![], 0);
        for _ in 0..50 {
            let t = Instant::now();
            found = f()?;
            all.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        all.sort_by(f64::total_cmp);
        Ok((all[47], found))
    };
    let meaning = time(&mut || {
        Ok(db
            .vector_search("Thing", "meaning", &vector(&mut Rng(3), 8), 20, None, None)?
            .len())
    })?;
    let allowed = time(&mut || {
        Ok(db
            .vector_search(
                "Thing",
                "meaning",
                &vector(&mut Rng(3), 8),
                20,
                None,
                Some(&shared),
            )?
            .len())
    })?;
    let word = time(&mut || {
        Ok(db
            .text_search("Thing", "text", "harbour razor", 20, None)?
            .len())
    })?;
    let one = time(&mut || {
        Ok(db
            .text_search(
                "Thing",
                "text",
                &format!("canary{}", rng.next() as usize % n),
                20,
                None,
            )?
            .len())
    })?;
    let peak = mb();
    db.close()?;
    println!(
        "{{\"n\":{n},\"open_ms\":{},\"memory_mb\":{:.0},\"after_searching_mb\":{:.0},\"meaning_ms\":{:.2},\"meaning_with_permission_ms\":{:.2},\"found_with_permission\":{},\"word_ms\":{:.2},\"one_thing_ms\":{:.2},\"one_found\":{}}}",
        opened.as_millis(),
        after - before,
        peak - before,
        meaning.0,
        allowed.0,
        allowed.1,
        word.0,
        one.0,
        one.1
    );
    Ok(())
}

/// Searching only what a reader may see, three ways, and what forgetting costs. Works on a copy.
fn engine(n: usize, file: &str) -> Res<()> {
    let copy = format!("{file}.copy");
    std::fs::copy(file, &copy)?;
    let mut db = open(&copy, 19)?;
    let ids = db.find_nodes_by_property("shared", &Value::from(true))?;
    let every = {
        let mut all = ids.clone();
        all.extend(db.find_nodes_by_property("shared", &Value::from(false))?);
        all
    };
    // Everything next to each other in memory, as an engine that searches by itself would keep it
    let (before, start) = (mb(), Instant::now());
    let (mut vectors, mut texts, mut uids) = (Vec::<f32>::with_capacity(n * DIM), vec![], vec![]);
    for id in &every {
        let node = db.get_node(*id)?.ok_or("gone")?;
        if let Some(Value::Vector(v)) = node.get_property("meaning") {
            vectors.extend_from_slice(v);
        }
        let text = node
            .get_property("text")
            .and_then(Value::as_str)
            .unwrap_or("");
        texts.push(text.split(' ').map(str::to_string).collect::<Vec<_>>());
        uids.push(node.get_property("uid").cloned().ok_or("no uid")?);
    }
    let (loaded, held) = (start.elapsed(), mb() - before);
    let half: Vec<usize> = (0..every.len()).step_by(2).collect();
    let query = vector(&mut Rng(3), 8);
    let median = |f: &mut dyn FnMut() -> Res<usize>, times: usize| -> Res<f64> {
        let mut all = vec![];
        for _ in 0..times {
            let t = Instant::now();
            f()?;
            all.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        all.sort_by(f64::total_cmp);
        Ok(all[times / 2])
    };
    let list = if n > 10_000 {
        f64::NAN // every thing against the whole list: n times n
    } else {
        median(
            &mut || {
                let allowed: Vec<Value> = half.iter().map(|i| uids[*i].clone()).collect();
                let only = Value::Map(Arc::new(
                    [("$in".into(), Value::List(allowed.into()))].into(),
                ));
                let filter = HashMap::from([("uid".to_string(), only)]);
                Ok(db
                    .vector_search("Thing", "meaning", &query, 20, None, Some(&filter))?
                    .len())
            },
            3,
        )?
    };
    let own = median(
        &mut || {
            let mut best: Vec<(f32, usize)> = half
                .iter()
                .map(|&i| {
                    let v = &vectors[i * DIM..(i + 1) * DIM];
                    let mut sums = [0f32; 16];
                    for (a, b) in v.as_chunks::<16>().0.iter().zip(query.as_chunks::<16>().0) {
                        for k in 0..16 {
                            sums[k] += a[k] * b[k];
                        }
                    }
                    (sums.iter().sum::<f32>(), i)
                })
                .collect();
            best.select_nth_unstable_by(20, |a, b| b.0.total_cmp(&a.0));
            Ok(std::hint::black_box(best).len())
        },
        30,
    )?;
    let words = median(
        &mut || {
            let found = half
                .iter()
                .filter(|&&i| {
                    texts[i]
                        .iter()
                        .any(|w| w.starts_with("harb") || w.starts_with("raz"))
                })
                .count();
            Ok(std::hint::black_box(found))
        },
        30,
    )?;
    let start = Instant::now();
    db.detach_delete_node(every[0])?;
    let deleted = start.elapsed();
    let start = Instant::now();
    db.compact()?;
    let compacted = start.elapsed();
    db.close()?;
    std::fs::remove_file(&copy)?;
    println!(
        "{{\"n\":{n},\"allowed\":{},\"list_filter_ms\":{list:.1},\"own_meaning_ms\":{own:.2},\"own_word_starts_ms\":{words:.2},\"load_ms\":{},\"held_mb\":{held:.0},\"delete_ms\":{:.1},\"compact_ms\":{}}}",
        half.len(),
        loaded.as_millis(),
        deleted.as_secs_f64() * 1000.0,
        compacted.as_millis()
    );
    Ok(())
}

/// Whether forgotten words are really gone from the files. Not encrypted, so that the files can be read.
fn forget(file: &str) -> Res<()> {
    let seen = |word: &str| -> Res<usize> {
        let (mut files, mut count) = (vec![], 0);
        let dir = std::path::Path::new(file).parent().ok_or("no folder")?;
        let mut open = vec![dir.to_path_buf()];
        while let Some(d) = open.pop() {
            for e in std::fs::read_dir(d)? {
                let p = e?.path();
                if p.is_dir() {
                    open.push(p)
                } else {
                    files.push(p)
                }
            }
        }
        for f in files {
            count += std::fs::read(f)?
                .windows(word.len())
                .filter(|w| *w == word.as_bytes())
                .count();
        }
        Ok(count)
    };
    let dir = std::path::Path::new(file).parent().ok_or("no folder")?;
    if std::fs::read_dir(dir)?.next().is_some() {
        return Err("the folder has to be empty".into());
    }
    for (name, history, feed) in [
        ("plain", false, false),
        ("with history", true, false),
        ("with the change feed", false, true),
    ] {
        std::fs::remove_dir_all(dir)?;
        std::fs::create_dir_all(dir)?;
        let config = || {
            let c = Config::persistent(file);
            if history {
                c.with_history_retention(grafeo::HistoryRetention::Forever)
            } else {
                c
            }
        };
        let word = "zanzibarquartz";
        let mut db = GrafeoDB::with_config(config())?;
        if feed {
            db.set_cdc(true)?;
        }
        let thing = |text: String, seed| {
            [
                ("text", Value::from(text)),
                ("meaning", Value::Vector(vector(&mut Rng(seed), 1).into())),
            ]
        };
        let a = db.create_node_with_props(&["Thing"], thing(format!("secret {word}"), 5))?;
        let b = db.create_node_with_props(&["Thing"], thing("stays".into(), 6))?;
        db.create_edge_with_props(b, a, "ABOUT", [("note", Value::from(word))])?;
        db.create_text_index("Thing", "text")?;
        db.create_vector_index(
            "Thing",
            "meaning",
            Some(DIM),
            Some("cosine"),
            None,
            None,
            None,
        )?;
        db.close()?;
        let there = seen(word)?;
        db = GrafeoDB::with_config(config())?;
        db.detach_delete_node(a)?;
        db.close()?;
        let deleted = seen(word)?;
        db = GrafeoDB::with_config(config())?;
        db.compact()?;
        db.close()?;
        println!(
            "{name}: written {there}, deleted and closed {deleted}, compacted {}",
            seen(word)?
        );
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().collect();
    let (n, file) = (a[2].parse()?, a[3].as_str());
    match a[1].as_str() {
        "write" => write(n, file),
        "read" => read(n, file),
        "engine" => engine(n, file),
        "forget" => forget(file),
        _ => {
            println!("wrong key refused: {}", open(file, 20).is_err());
            Ok(())
        }
    }
}
