//! Reading back what was kept, without asking who may see it. Only for the tests of this package.
use crate::{Error, Store, find, row};
use grafeo::{Direction, NodeId, Session, Value, store::Node};
use noeo_model::{Author, Exact, Id, Link, Moment, Place, Share, Stamp, Thing};

/// What something said before a change.
pub(crate) struct Earlier {
    pub(crate) until: Stamp,
    pub(crate) parts: Vec<String>,
    pub(crate) text: Option<String>,
    pub(crate) home: Option<Id>,
}
/// A connection, with its end if it was taken away.
#[derive(PartialEq)]
pub(crate) struct Tie {
    pub(crate) link: Link,
    pub(crate) made: Stamp,
    pub(crate) until: Option<Stamp>,
}
/// One line of the log.
pub(crate) struct Change {
    pub(crate) number: i64,
    pub(crate) device: Id,
    pub(crate) id: Id,
    pub(crate) stamp: Stamp,
    pub(crate) parts: Vec<String>,
    /// All of it, written out.
    pub(crate) everything: String,
}

impl Store {
    pub(crate) fn thing(&self, id: Id) -> Result<Option<(Thing, Stamp)>, Error> {
        let session = self.db.session();
        let Some(at) = find(&session, id)? else {
            return Ok(None);
        };
        let node = session.get_node(at)?.unwrap();
        Ok(Some((
            thing(&node, id, self.home(id)?).unwrap(),
            stamp(of(&node), row::MADE).unwrap(),
        )))
    }

    pub(crate) fn home(&self, id: Id) -> Result<Option<Id>, Error> {
        let session = self.db.session();
        let at = find(&session, id)?.unwrap();
        let homes = session.get_node_edges(at, Direction::Outgoing, &["HOME"])?;
        assert!(homes.len() < 2, "one home");
        homes
            .first()
            .map(|(home, _)| whose(&session, *home))
            .transpose()
    }

    /// Everything it says about itself, by name.
    pub(crate) fn columns(&self, id: Id) -> Result<Vec<(String, Value)>, Error> {
        let session = self.db.session();
        let node = session.get_node(find(&session, id)?.unwrap())?.unwrap();
        let mut all: Vec<_> = node
            .properties
            .iter()
            .map(|(name, value)| (name.as_str().to_owned(), value.clone()))
            .filter(|(name, _)| !row::KEPT.contains(&name.as_str()))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(all)
    }

    /// Where it starts, the oldest first.
    pub(crate) fn ties(&self, id: Id) -> Result<Vec<Tie>, Error> {
        let session = self.db.session();
        let at = find(&session, id)?.unwrap();
        let mut all = vec![];
        for (to, edge) in session.get_node_edges(at, Direction::Outgoing, &["LINK"])? {
            let edge = session.get_edge(edge)?.unwrap();
            let get = |name: &str| edge.get_property(name).cloned();
            all.push(Tie {
                link: Link {
                    id: row::uid(&get("uid").unwrap()).unwrap(),
                    way: row::uid(&get("way").unwrap()).unwrap(),
                    from: id,
                    to: whose(&session, to)?,
                    note: get("note").map_or_else(String::new, |n| n.as_str().unwrap().into()),
                },
                made: stamp(get, row::MADE).unwrap(),
                until: stamp(get, row::UNTIL),
            });
        }
        all.sort_by_key(|t| t.made.at.ms);
        Ok(all)
    }

    /// The oldest first.
    pub(crate) fn earlier(&self, id: Id) -> Result<Vec<Earlier>, Error> {
        let session = self.db.session();
        let at = find(&session, id)?.unwrap();
        let mut all = vec![];
        for (node, _) in session.get_node_edges(at, Direction::Outgoing, &["EARLIER"])? {
            let node = session.get_node(node)?.unwrap();
            all.push(Earlier {
                until: stamp(of(&node), row::UNTIL).unwrap(),
                parts: parts(&node),
                text: node
                    .get_property("text")
                    .and_then(Value::as_str)
                    .map(Into::into),
                home: node.get_property("home").and_then(row::uid),
            });
        }
        all.sort_by_key(|e| e.until.at.ms);
        Ok(all)
    }

    pub(crate) fn log(&self) -> Result<Vec<Change>, Error> {
        let mut all: Vec<Change> = self
            .db
            .iter_nodes()?
            .filter(|n| n.has_label("Change"))
            .map(|n| Change {
                number: n.get_property("number").and_then(Value::as_int64).unwrap(),
                device: row::uid(n.get_property("device").unwrap()).unwrap(),
                id: row::uid(n.get_property("of").unwrap()).unwrap(),
                stamp: stamp(of(&n), row::MADE).unwrap(),
                parts: parts(&n),
                everything: format!("{n:?}"),
            })
            .collect();
        all.sort_by_key(|c| c.number);
        Ok(all)
    }
}

fn whose(session: &Session, at: NodeId) -> Result<Id, Error> {
    Ok(row::uid(&session.get_node_property(at, "uid")?.unwrap()).unwrap())
}
fn of(node: &Node) -> impl Fn(&str) -> Option<Value> {
    |name| node.get_property(name).cloned()
}
fn parts(node: &Node) -> Vec<String> {
    let list = node.get_property("parts").and_then(Value::as_list).unwrap();
    list.iter().map(|p| p.as_str().unwrap().into()).collect()
}
fn moment(get: impl Fn(&str) -> Option<Value>, ms: &str, zone: &str) -> Option<Moment> {
    let number = |name| get(name).and_then(|v| v.as_int64());
    Some(Moment {
        ms: number(ms)?,
        zone: number(zone)?.try_into().ok()?,
    })
}
fn stamp(get: impl Fn(&str) -> Option<Value>, [by, at, zone]: [&str; 3]) -> Option<Stamp> {
    let by = get(by)?;
    let by = match by.as_str() {
        Some("owner") => Author::Owner,
        Some("noeo") => Author::Noeo,
        _ => Author::Agent(row::uid(&by)?),
    };
    Some(Stamp {
        by,
        at: moment(get, at, zone)?,
    })
}
fn thing(node: &Node, uid: Id, home: Option<Id>) -> Option<Thing> {
    let get = |name: &str| node.get_property(name);
    let word = |name: &str| get(name).and_then(Value::as_str);
    let number = |name: &str| get(name).and_then(Value::as_int64);
    Some(Thing {
        id: uid,
        kind: row::uid(get("kind")?)?,
        text: word("text")?.into(),
        home,
        when: moment(of(node), "when", "zone")?,
        exact: match word("exact")? {
            "minute" => Exact::Minute,
            "day" => Exact::Day,
            "month" => Exact::Month,
            "year" => Exact::Year,
            _ => return None,
        },
        place: match word("place") {
            Some(name) => Some(Place {
                name: name.into(),
                lat: get("lat")?.as_float64()?,
                lon: get("lon")?.as_float64()?,
            }),
            None => None,
        },
        url: word("url").map(Into::into),
        second: match number("second") {
            Some(s) => Some(s.try_into().ok()?),
            None => None,
        },
        share: match word("share") {
            None => Share::Inherit,
            Some("private") => Share::Private,
            Some("shared") => Share::Shared,
            Some(_) => return None,
        },
        waits: get("waits").is_some(),
    })
}
