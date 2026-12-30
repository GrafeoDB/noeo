//! Stopped at any moment, an action is there completely or not at all.
//!
//! This stops the program, not the computer: what a disk loses when the power goes can't be tried here.
use super::{Folder, at, found, key, kind, thing};
use crate::{Act, Error, Store, new_id};
use noeo_model::{Branch, Id, Link, LinkType, Meaning, Share, Thing};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const FILE: &str = "NOEO_STORE_CRASH_FILE";
const WORD: &str = "zanzibarquartz";

/// Always the same id for the same number, so both programs know it.
fn nth(sort: u8, n: i64) -> Id {
    let mut id = [sort; 16];
    id[8..].copy_from_slice(&n.to_be_bytes());
    Id(id)
}
fn tie(n: i64) -> Link {
    Link {
        id: nth(4, n),
        way: nth(3, 0),
        from: nth(2, 0),
        to: nth(2, n),
        note: format!("{WORD} {n}"),
    }
}
fn note(n: i64, text: i64) -> Thing {
    let mut it = thing(nth(1, 0), &format!("{WORD} {text}"));
    it.id = nth(2, n);
    it.home = Some(nth(5, text % 2));
    it
}
/// Action 0 makes the tree. Every other one adds, changes, moves, connects and disconnects.
fn action(n: i64) -> Vec<Act> {
    if n == 0 {
        let mut thought = kind("Thought");
        thought.id = nth(1, 0);
        let branch = |i| Branch {
            id: nth(5, i),
            name: WORD.into(),
            home: None,
            words: vec![],
            colour: None,
            share: Share::Inherit,
            meaning: Meaning::default(),
        };
        let way = LinkType {
            id: nth(3, 0),
            name: WORD.into(),
            back: String::new(),
            from: vec![],
            to: vec![],
            guards: false,
            meaning: Meaning::default(),
        };
        return vec![
            Act::Kind(thought),
            Act::Branch(branch(0)),
            Act::Branch(branch(1)),
            Act::LinkType(way),
            Act::Thing(note(0, 0)),
        ];
    }
    let mut acts = vec![
        Act::Thing(note(n, n)),
        Act::Thing(note(0, n)),
        Act::Connect(tie(n)),
    ];
    if n > 1 {
        acts.push(Act::Disconnect {
            from: nth(2, 0),
            link: nth(4, n - 1),
        });
    }
    acts
}
/// How many actions are there. Fails if one of them is there in part.
fn whole(store: &Store) -> i64 {
    let log = store.log().unwrap();
    assert!(
        log.iter().zip(1..).all(|(c, n)| c.number == n),
        "a gap in the log"
    );
    let Some((hub, _)) = store.thing(nth(2, 0)).unwrap() else {
        assert!(log.is_empty(), "the first action is there in part");
        return 0;
    };
    let last: i64 = hub.text.rsplit(' ').next().unwrap().parse().unwrap();
    assert!(hub == note(0, last), "the hub at {last}");
    let ties = store.ties(nth(2, 0)).unwrap();
    assert_eq!(ties.len(), usize::try_from(last).unwrap());
    for (n, tied) in (1..).zip(&ties) {
        assert!(tied.link == tie(n) && tied.made == at(n), "connection {n}");
        assert_eq!(tied.until, (n < last).then(|| at(n + 1)), "its end, {n}");
        let (it, made) = store.thing(nth(2, n)).unwrap().unwrap();
        assert!(it == note(n, n) && made == at(n), "thing {n}");
    }
    let was = store.earlier(nth(2, 0)).unwrap();
    let said: Vec<_> = was.iter().map(|w| w.text.clone().unwrap()).collect();
    let should: Vec<_> = (0..last).map(|n| format!("{WORD} {n}")).collect();
    assert_eq!(said, should, "what the hub said before");
    let lines: usize = (0..=last).map(|n| action(n).len()).sum();
    assert_eq!(log.len(), lines, "the log at {last}");
    assert!(store.thing(nth(2, last + 1)).unwrap().is_none());
    last + 1
}

/// The second program: only does something when the test below starts it.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the only way to tell the second program which file"
)]
fn the_one_that_is_stopped() {
    let Some(file) = std::env::var_os(FILE) else {
        return;
    };
    let file = Path::new(&file);
    let say = |line: String| {
        let mut out = std::io::stdout().lock();
        out.write_all(line.as_bytes()).unwrap();
        out.flush().unwrap();
    };
    say("\nstart\n".into());
    loop {
        let mut store = match Store::open(file, key()) {
            Err(Error::Missing) => Store::create(file, key()).unwrap(),
            store => store.unwrap(),
        };
        let next = whole(&store);
        for n in next..next + 4 {
            store.act(at(n), &action(n)).unwrap();
            say(format!("done {n}\n"));
        }
    }
}

/// Starts the second program on this file, stops it after a while, and says how many actions it called done.
#[expect(
    clippy::disallowed_methods,
    reason = "only a program of its own can be stopped halfway"
)]
fn stop_after(file: &Path, wait: Duration) -> Option<i64> {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "tests::crash::the_one_that_is_stopped",
            "--nocapture",
        ])
        .env(FILE, file)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    lines
        .find(|l| l.as_ref().unwrap() == "start")
        .unwrap()
        .unwrap();
    let begin = Instant::now();
    // Sleeping is too rough for the short ones
    while begin.elapsed() < wait {
        std::hint::spin_loop();
    }
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success(), "it stopped by itself");
    lines
        .map_while(Result::ok)
        .filter_map(|l| l.strip_prefix("done ")?.parse().ok())
        .last()
}
/// Somewhere below this.
fn random(most: Duration) -> Duration {
    let [a, b, ..] = new_id().unwrap().0;
    most * u32::from(u16::from_be_bytes([a, b])) / u32::from(u16::MAX)
}
fn check(folder: &Folder, done: Option<i64>, before: i64) -> i64 {
    assert_eq!(found(&folder.0, WORD.as_bytes()), 0, "words in the files");
    let store = match Store::open(&folder.file(), key()) {
        Err(Error::Missing) => Store::create(&folder.file(), key()).unwrap(),
        store => store.unwrap(),
    };
    let there = whole(&store);
    let said = done.map_or(before, |n| n + 1);
    // The last one can be on the disk before it was called done
    assert!(
        (said..=said + 1).contains(&there),
        "{said} done, {there} there"
    );
    there
}

#[test]
fn stopped_at_any_moment_an_action_is_there_completely_or_not_at_all() {
    let folder = Folder::new();
    let mut there = 0;
    for _ in 0..25 {
        let done = stop_after(&folder.file(), random(Duration::from_millis(150)));
        there = check(&folder, done, there);
    }
    assert!(there > 25, "too few actions to say anything: {there}");
}

#[test]
fn stopped_while_it_is_made_a_store_can_still_be_used() {
    for _ in 0..25 {
        let folder = Folder::new();
        let done = stop_after(&folder.file(), random(Duration::from_millis(30)));
        check(&folder, done, 0);
    }
}
