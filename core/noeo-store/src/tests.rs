//! What keeping promises, tried on real files.
#![expect(
    clippy::arithmetic_side_effects,
    reason = "small numbers, only in tests"
)]
use crate::{Act, Error, Key, Store, new_id};
use noeo_model::{Author, Exact, Id, Kind, Meaning, Moment, Place, Share, Stamp, Thing};
use std::path::{Path, PathBuf};

mod crash;
mod tree;

/// A folder of its own, gone when the test is over.
pub(crate) struct Folder(PathBuf);
impl Folder {
    pub(crate) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("noeo-store-{}", new_id().unwrap()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    pub(crate) fn file(&self) -> PathBuf {
        self.0.join("memory.grafeo")
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _gone = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) const fn key() -> Key {
    Key::new([19; 32])
}
pub(crate) const fn at(minute: i64) -> Stamp {
    let ms = 1_798_000_000_000 + minute * 60_000;
    Stamp {
        by: Author::Owner,
        at: Moment { ms, zone: 60 },
    }
}
pub(crate) fn kind(name: &str) -> Kind {
    Kind {
        id: new_id().unwrap(),
        name: name.into(),
        words: vec![],
        closed: false,
        named: false,
        holds: false,
        meaning: Meaning::default(),
    }
}
pub(crate) fn thing(kind: Id, text: &str) -> Thing {
    Thing {
        id: new_id().unwrap(),
        kind,
        text: text.into(),
        home: None,
        when: at(0).at,
        exact: Exact::Minute,
        place: None,
        url: None,
        second: None,
        share: Share::Inherit,
        waits: false,
    }
}
/// A new store with one kind in it.
pub(crate) fn fresh(folder: &Folder) -> (Store, Id) {
    let (mut store, thought) = (
        Store::create(&folder.file(), key()).unwrap(),
        kind("Thought"),
    );
    let id = thought.id;
    store.act(at(0), &[Act::Kind(thought)]).unwrap();
    (store, id)
}
/// How often these bytes are in any file of the folder.
#[expect(
    clippy::disallowed_methods,
    reason = "the test looks for words that may not be there"
)]
fn found(folder: &Path, what: &[u8]) -> usize {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|e| {
            let path = e.unwrap().path();
            if path.is_dir() {
                found(&path, what)
            } else {
                std::fs::read(path)
                    .unwrap()
                    .windows(what.len())
                    .filter(|w| *w == what)
                    .count()
            }
        })
        .sum()
}

#[test]
fn a_thought_comes_back_exactly_as_it_was_added() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let mut full = thing(
        thought,
        "  Tides:\r\n\tpredictable… and\u{a0}still ‘new’ 🌊 e\u{301} \n\n",
    );
    full.place = Some(Place {
        name: "Texel".into(),
        lat: 53.05,
        lon: 4.8,
    });
    full.url = Some("https://tides.example/a?b=1".into());
    full.second = Some(640);
    full.exact = Exact::Month;
    full.share = Share::Private;
    full.waits = true;
    let bare = thing(thought, "");
    store
        .act(at(1), &[Act::Thing(full.clone()), Act::Thing(bare.clone())])
        .unwrap();
    drop(store);
    let store = Store::open(&folder.file(), key()).unwrap();
    let (back, made) = store.thing(full.id).unwrap().unwrap();
    assert!(back == full);
    assert_eq!(made, at(1));
    assert!(store.thing(bare.id).unwrap().unwrap().0 == bare);
    assert!(store.thing(new_id().unwrap()).unwrap().is_none());
}

#[test]
fn the_files_show_nothing_and_another_key_is_refused() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    store
        .act(at(1), &[Act::Thing(thing(thought, "zanzibarquartz"))])
        .unwrap();
    drop(store);
    assert_eq!(found(&folder.0, b"zanzibarquartz"), 0, "after closing");
    assert_eq!(found(&folder.0, &[19; 32]), 0, "the key itself");
    assert_eq!(
        Store::open(&folder.file(), Key::new([20; 32])).err(),
        Some(Error::WrongKey)
    );
    assert!(Store::open(&folder.file(), key()).is_ok());
}

#[test]
fn a_store_is_made_once_and_opened_by_one() {
    let folder = Folder::new();
    assert_eq!(
        Store::open(&folder.file(), key()).err(),
        Some(Error::Missing)
    );
    let (store, _) = fresh(&folder);
    assert_eq!(Store::open(&folder.file(), key()).err(), Some(Error::InUse));
    drop(store);
    assert_eq!(
        Store::create(&folder.file(), key()).err(),
        Some(Error::Exists)
    );
}

#[test]
fn every_action_goes_to_the_disk_and_an_id_is_found_at_once() {
    let folder = Folder::new();
    drop(fresh(&folder));
    let store = Store::open(&folder.file(), key()).unwrap();
    // Stopping the program doesn't show this one: only a power cut would
    assert!(matches!(
        store.db.config().wal_durability(),
        grafeo::DurabilityMode::Sync
    ));
    assert!(store.db.has_property_index("uid"));
}

#[test]
fn a_change_keeps_what_it_said_before() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let first = thing(thought, "The harbour app works offline");
    let mut second = first.clone();
    second.text = "The harbour app works offline first".into();
    second.url = Some("https://quay.example".into());
    let mut third = second.clone();
    third.url = None;
    store.act(at(1), &[Act::Thing(first.clone())]).unwrap();
    let agent = Stamp {
        by: Author::Agent(new_id().unwrap()),
        ..at(2)
    };
    store.act(agent, &[Act::Thing(second.clone())]).unwrap();
    store.act(at(3), &[Act::Thing(third.clone())]).unwrap();
    let (now, made) = store.thing(first.id).unwrap().unwrap();
    assert!(now == third);
    assert_eq!(made, at(1), "who added it, and when, never changes");
    let was = store.earlier(first.id).unwrap();
    assert_eq!(
        was.iter().map(|w| w.until).collect::<Vec<_>>(),
        [agent, at(3)]
    );
    assert_eq!(was[0].parts, ["text", "url"]);
    assert_eq!(
        was[0].text.as_deref(),
        Some("The harbour app works offline")
    );
    assert_eq!(was[1].parts, ["url"]);
    assert_eq!(
        was[1].text, None,
        "words that didn't change aren't kept twice"
    );
}

#[test]
fn the_same_again_changes_nothing() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let it = thing(thought, "Bread: fold it three times");
    store.act(at(1), &[Act::Thing(it.clone())]).unwrap();
    let before = store.log().unwrap().len();
    store.act(at(2), &[Act::Thing(it.clone())]).unwrap();
    assert!(store.earlier(it.id).unwrap().is_empty());
    assert_eq!(store.log().unwrap().len(), before);
}

#[test]
fn the_log_says_what_changed_in_order_and_holds_no_words() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let mut it = thing(thought, "zanzibarquartz");
    store.act(at(1), &[Act::Thing(it.clone())]).unwrap();
    it.text = "vermilionharp".into();
    store.act(at(2), &[Act::Thing(it.clone())]).unwrap();
    drop(store);
    let mut store = Store::open(&folder.file(), key()).unwrap();
    it.waits = true;
    store.act(at(3), &[Act::Thing(it.clone())]).unwrap();
    let log = store.log().unwrap();
    assert_eq!(
        log.iter().map(|c| c.number).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    assert_eq!(
        log.iter().map(|c| c.id).collect::<Vec<_>>(),
        [thought, it.id, it.id, it.id]
    );
    assert_eq!(
        log.iter().map(|c| c.stamp).collect::<Vec<_>>(),
        [at(0), at(1), at(2), at(3)]
    );
    assert_eq!(
        log.iter().map(|c| c.parts.join(" ")).collect::<Vec<_>>(),
        ["new", "new", "text", "waits"]
    );
    assert!(log.iter().all(|c| c.device == log[0].device));
    assert!(
        log.iter()
            .all(|c| !c.everything.contains("zanzibar") && !c.everything.contains("vermilion"))
    );
}

#[test]
fn an_action_happens_completely_or_not_at_all() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let good = thing(thought, "This one is fine");
    let nobody = new_id().unwrap();
    let before = store.log().unwrap().len();
    let done = store.act(
        at(1),
        &[
            Act::Thing(good.clone()),
            Act::Thing(thing(nobody, "Of no kind")),
        ],
    );
    assert_eq!(done, Err(Error::Unknown(nobody)));
    assert!(store.thing(good.id).unwrap().is_none());
    assert_eq!(store.log().unwrap().len(), before);
    store.act(at(2), &[Act::Thing(good.clone())]).unwrap();
    assert!(store.thing(good.id).unwrap().is_some());
}

#[test]
fn an_id_never_becomes_something_else() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let mut it = thing(thought, "Not a kind");
    it.id = thought;
    assert_eq!(
        store.act(at(1), &[Act::Thing(it)]),
        Err(Error::Taken(thought))
    );
}
