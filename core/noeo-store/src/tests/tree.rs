//! The tree, the ontology and what connects two things.
use super::{Folder, at, fresh, key, kind, thing};
use crate::{Act, Error, Store, back::Tie, connect, new_id, row};
use grafeo::Value;
use noeo_model::{Branch, Id, Link, LinkType, Meaning, Share};

fn branch(name: &str, home: Option<Id>) -> Branch {
    Branch {
        id: new_id().unwrap(),
        name: name.into(),
        home,
        words: vec![],
        colour: None,
        share: Share::Inherit,
        meaning: Meaning::default(),
    }
}
fn way(name: &str) -> LinkType {
    LinkType {
        id: new_id().unwrap(),
        name: name.into(),
        back: String::new(),
        from: vec![],
        to: vec![],
        guards: false,
        meaning: Meaning::default(),
    }
}
fn link(way: Id, from: Id, to: Id, note: &str) -> Link {
    Link {
        id: new_id().unwrap(),
        way,
        from,
        to,
        note: note.into(),
    }
}

#[test]
fn what_the_owner_made_of_the_tree_and_the_ontology_is_all_there() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let mut sea = branch("Sea", None);
    let mut tides = branch("Tides", Some(sea.id));
    // Each names the other, and one of them has to be first
    sea.meaning.related = vec![tides.id];
    tides.words = vec!["ebb".into(), "flood".into()];
    tides.colour = Some(3);
    tides.share = Share::Shared;
    tides.meaning = Meaning {
        means: "Water that comes and goes".into(),
        not: "Waves".into(),
        also: vec!["Tide".into()],
        related: vec![sea.id],
    };
    let mut cares = way("cares about");
    cares.back = "matters to".into();
    cares.from = vec![thought];
    cares.to = vec![thought];
    cares.guards = true;
    let acts = [
        Act::Branch(sea.clone()),
        Act::Branch(tides.clone()),
        Act::LinkType(cares.clone()),
    ];
    store.act(at(1), &acts).unwrap();
    drop(store);
    let store = Store::open(&folder.file(), key()).unwrap();
    let words = |all: &[&str]| Value::List(all.iter().map(|w| Value::from(*w)).collect());
    let ids = |all: &[Id]| Value::List(all.iter().map(|i| row::id(*i)).collect());
    assert_eq!(
        store.columns(tides.id).unwrap(),
        [
            ("also".into(), words(&["Tide"])),
            ("colour".into(), Value::from(3_i64)),
            ("means".into(), Value::from("Water that comes and goes")),
            ("name".into(), Value::from("Tides")),
            ("not".into(), Value::from("Waves")),
            ("related".into(), ids(&[sea.id])),
            ("share".into(), Value::from("shared")),
            ("words".into(), words(&["ebb", "flood"])),
        ]
    );
    assert_eq!(store.home(tides.id).unwrap(), Some(sea.id));
    assert_eq!(store.home(sea.id).unwrap(), None);
    assert_eq!(
        store.columns(cares.id).unwrap(),
        [
            ("back".into(), Value::from("matters to")),
            ("from".into(), ids(&[thought])),
            ("guards".into(), Value::from(true)),
            ("name".into(), Value::from("cares about")),
            ("to".into(), ids(&[thought])),
        ]
    );
}

#[test]
fn something_has_one_home_and_remembers_the_last_one() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let (sea, work) = (branch("Sea", None), branch("Work", None));
    let mut it = thing(thought, "Ask about the harbour");
    it.home = Some(sea.id);
    let acts = [
        Act::Branch(sea.clone()),
        Act::Branch(work.clone()),
        Act::Thing(it.clone()),
    ];
    store.act(at(1), &acts).unwrap();
    assert!(store.thing(it.id).unwrap().unwrap().0 == it);
    it.home = Some(work.id);
    store.act(at(2), &[Act::Thing(it.clone())]).unwrap();
    assert!(store.thing(it.id).unwrap().unwrap().0 == it);
    it.home = None;
    store.act(at(3), &[Act::Thing(it.clone())]).unwrap();
    assert!(store.thing(it.id).unwrap().unwrap().0 == it);
    let was = store.earlier(it.id).unwrap();
    assert_eq!(
        was.iter().map(|w| w.home).collect::<Vec<_>>(),
        [Some(sea.id), Some(work.id)]
    );
    assert!(was.iter().all(|w| w.parts == ["home"]));
}

#[test]
fn only_a_branch_or_what_holds_others_can_be_a_home() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let mut project = kind("Project");
    project.holds = true;
    let quay = thing(project.id, "Quay");
    let plain = thing(thought, "Just a thought");
    let mut inside = thing(thought, "Order the planks");
    inside.home = Some(quay.id);
    let below = branch("Permits", Some(quay.id));
    let acts = [
        Act::Kind(project.clone()),
        Act::Thing(quay.clone()),
        Act::Thing(plain.clone()),
        Act::Thing(inside.clone()),
        Act::Branch(below.clone()),
    ];
    store.act(at(1), &acts).unwrap();
    assert_eq!(store.home(inside.id).unwrap(), Some(quay.id));
    assert_eq!(store.home(below.id).unwrap(), Some(quay.id));
    for wrong in [plain.id, thought, new_id().unwrap()] {
        let mut it = thing(thought, "Lost");
        it.home = Some(wrong);
        assert_eq!(
            store.act(at(2), &[Act::Thing(it)]),
            Err(Error::Unknown(wrong))
        );
    }
    // What lives there already can still be changed when the kind no longer holds others
    project.holds = false;
    inside.text = "Order the oak planks".into();
    store
        .act(at(3), &[Act::Kind(project), Act::Thing(inside)])
        .unwrap();
}

#[test]
fn nothing_ends_up_inside_itself() {
    let folder = Folder::new();
    let (mut store, _) = fresh(&folder);
    let mut top = branch("Top", None);
    let middle = branch("Middle", Some(top.id));
    let low = branch("Low", Some(middle.id));
    let acts = [
        Act::Branch(top.clone()),
        Act::Branch(middle.clone()),
        Act::Branch(low.clone()),
    ];
    store.act(at(1), &acts).unwrap();
    for inside in [top.id, middle.id, low.id] {
        top.home = Some(inside);
        assert_eq!(
            store.act(at(2), &[Act::Branch(top.clone())]),
            Err(Error::Circle(inside))
        );
    }
    assert_eq!(store.home(top.id).unwrap(), None);
    // Turned around in one action, the lowest first
    let (mut low, mut middle) = (low, middle);
    low.home = None;
    middle.home = Some(low.id);
    top.home = Some(middle.id);
    let acts = [
        Act::Branch(low.clone()),
        Act::Branch(middle.clone()),
        Act::Branch(top.clone()),
    ];
    store.act(at(3), &acts).unwrap();
    assert_eq!(store.home(top.id).unwrap(), Some(middle.id));
    assert_eq!(store.home(middle.id).unwrap(), Some(low.id));
    assert_eq!(store.home(low.id).unwrap(), None);
}

#[test]
fn a_connection_that_is_taken_away_is_still_known_with_its_end() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let (one, two, about) = (
        thing(thought, "Tides"),
        thing(thought, "The harbour"),
        way("is about"),
    );
    let first = link(about.id, one.id, two.id, "zanzibarquartz");
    let acts = [
        Act::Thing(one.clone()),
        Act::Thing(two.clone()),
        Act::LinkType(about.clone()),
        Act::Connect(first.clone()),
    ];
    store.act(at(1), &acts).unwrap();
    let ties = store.ties(one.id).unwrap();
    assert!(
        ties == [Tie {
            link: first.clone(),
            made: at(1),
            until: None
        }]
    );
    let away = Act::Disconnect {
        from: one.id,
        link: first.id,
    };
    store.act(at(2), core::slice::from_ref(&away)).unwrap();
    assert_eq!(store.act(at(3), &[away]), Err(Error::Unknown(first.id)));
    let again = link(about.id, one.id, two.id, "");
    store.act(at(4), &[Act::Connect(again.clone())]).unwrap();
    drop(store);
    let store = Store::open(&folder.file(), key()).unwrap();
    let ties = store.ties(one.id).unwrap();
    assert!(
        ties == [
            Tie {
                link: first.clone(),
                made: at(1),
                until: Some(at(2))
            },
            Tie {
                link: again.clone(),
                made: at(4),
                until: None
            },
        ]
    );
    let log = store.log().unwrap();
    let said: Vec<_> = log
        .iter()
        .rev()
        .take(3)
        .map(|c| (c.id, c.parts.join(" ")))
        .collect();
    assert_eq!(
        said,
        [
            (again.id, "new".into()),
            (first.id, "until".into()),
            (first.id, "new".into())
        ]
    );
    assert!(log.iter().all(|c| !c.everything.contains("zanzibar")));
}

#[test]
fn a_connection_that_makes_no_sense_is_refused() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let (one, two, about, other) = (
        thing(thought, "Tides"),
        thing(thought, "The harbour"),
        way("is about"),
        way("comes from"),
    );
    let there = link(about.id, one.id, two.id, "");
    let acts = [
        Act::Thing(one.clone()),
        Act::Thing(two.clone()),
        Act::LinkType(about.clone()),
        Act::LinkType(other.clone()),
        Act::Connect(there.clone()),
    ];
    store.act(at(1), &acts).unwrap();
    let nobody = new_id().unwrap();
    let mut same_id = link(other.id, one.id, two.id, "");
    same_id.id = there.id;
    let mut a_thing = link(other.id, one.id, two.id, "");
    a_thing.id = two.id;
    for (wrong, why) in [
        (
            link(about.id, one.id, two.id, "again"),
            Error::Connected(there.id),
        ),
        (link(about.id, one.id, one.id, ""), Error::Circle(one.id)),
        (link(about.id, nobody, two.id, ""), Error::Unknown(nobody)),
        (link(about.id, one.id, nobody, ""), Error::Unknown(nobody)),
        (link(about.id, one.id, thought, ""), Error::Unknown(thought)),
        (link(thought, one.id, two.id, ""), Error::Unknown(thought)),
        (same_id, Error::Taken(there.id)),
        (a_thing, Error::Taken(two.id)),
    ] {
        assert_eq!(store.act(at(2), &[Act::Connect(wrong)]), Err(why));
    }
    // Another way, or the other direction, says something else
    let fine = [
        Act::Connect(link(other.id, one.id, two.id, "")),
        Act::Connect(link(about.id, two.id, one.id, "")),
    ];
    store.act(at(3), &fine).unwrap();
}

#[test]
fn an_action_that_fails_takes_back_changes_moves_and_connections_too() {
    let folder = Folder::new();
    let (mut store, thought) = fresh(&folder);
    let (sea, work, about) = (branch("Sea", None), branch("Work", None), way("is about"));
    let mut one = thing(thought, "Tides");
    one.home = Some(sea.id);
    let two = thing(thought, "The harbour");
    let first = link(about.id, one.id, two.id, "");
    let acts = [
        Act::Branch(sea),
        Act::Branch(work.clone()),
        Act::LinkType(about.clone()),
        Act::Thing(one.clone()),
        Act::Thing(two.clone()),
        Act::Connect(first.clone()),
    ];
    store.act(at(1), &acts).unwrap();
    let before = store.log().unwrap().len();
    let mut other = one.clone();
    other.text = "Something else".into();
    other.url = Some("https://quay.example".into());
    other.home = Some(work.id);
    let nobody = new_id().unwrap();
    let acts = [
        Act::Thing(other),
        Act::Connect(link(about.id, two.id, one.id, "")),
        Act::Disconnect {
            from: one.id,
            link: first.id,
        },
        Act::Thing(thing(nobody, "Of no kind")),
    ];
    assert_eq!(store.act(at(2), &acts), Err(Error::Unknown(nobody)));
    let same = |store: &Store| {
        assert!(store.thing(one.id).unwrap().unwrap().0 == one);
        assert!(store.earlier(one.id).unwrap().is_empty());
        let ties = store.ties(one.id).unwrap();
        assert!(ties.len() == 1 && ties[0].until.is_none());
        assert!(store.ties(two.id).unwrap().is_empty());
        assert_eq!(store.log().unwrap().len(), before);
    };
    same(&store);
    drop(store);
    same(&Store::open(&folder.file(), key()).unwrap());
}

#[test]
fn a_store_that_was_stopped_while_it_was_made_can_be_finished() {
    let folder = Folder::new();
    drop(connect(&folder.file(), key()).unwrap());
    assert_eq!(
        Store::open(&folder.file(), key()).err(),
        Some(Error::Missing)
    );
    drop(Store::create(&folder.file(), key()).unwrap());
    assert!(Store::open(&folder.file(), key()).is_ok());
}
