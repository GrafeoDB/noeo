//! Writing, always inside one transaction.
use crate::{
    Error, GRAPH, find,
    row::{self, Needs, Row},
};
use grafeo::{Direction, EdgeId, NodeId, Session, Value, store::Node};
use noeo_model::{Id, Link, Stamp};
use std::collections::BTreeSet;

pub(crate) struct Write<'a> {
    session: &'a Session,
    stamp: Stamp,
    graph: NodeId,
    device: Value,
    /// Of the last change that was logged.
    number: i64,
    needs: Needs,
}

impl<'a> Write<'a> {
    pub(crate) fn start(session: &'a Session, stamp: Stamp) -> Result<Self, Error> {
        let graph = find(session, GRAPH)?.ok_or(Error::Damaged(GRAPH))?;
        let node = session.get_node(graph)?.ok_or(Error::Damaged(GRAPH))?;
        let device = node
            .get_property("device")
            .cloned()
            .ok_or(Error::Damaged(GRAPH))?;
        let number = node
            .get_property("changes")
            .and_then(Value::as_int64)
            .unwrap_or(0);
        Ok(Self {
            session,
            stamp,
            graph,
            device,
            number,
            needs: vec![],
        })
    }

    /// Checks at the end what has to be there, so two new things can name each other.
    pub(crate) fn end(self) -> Result<(), Error> {
        for (id, labels) in &self.needs {
            self.known(*id, labels)?;
        }
        Ok(self
            .session
            .set_node_property(self.graph, "changes", Value::from(self.number))?)
    }

    /// Adds it, or changes what is there under this id and keeps what it said before.
    pub(crate) fn put<T: Row>(&mut self, item: &T) -> Result<(), Error> {
        self.needs.extend(item.needs());
        let mut columns = item.columns();
        if let Some(at) = find(self.session, item.id())? {
            return self.change(at, item, &columns);
        }
        columns.extend(row::stamp(row::MADE, self.stamp));
        columns.push(("uid", row::id(item.id())));
        let at = self.session.create_node_with_props(&[T::LABEL], columns)?;
        if let Some(home) = item.home() {
            self.settle(at, home)?;
        }
        self.log(item.id(), &["new"])
    }

    fn change<T: Row>(
        &mut self,
        at: NodeId,
        item: &T,
        columns: &row::Columns,
    ) -> Result<(), Error> {
        let node = self.node(at, item.id())?;
        if !node.has_label(T::LABEL) {
            return Err(Error::Taken(item.id()));
        }
        let gone = node
            .properties
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| !row::KEPT.contains(name) && columns.iter().all(|(n, _)| n != name));
        let other = columns
            .iter()
            .filter(|(name, value)| node.get_property(name) != Some(value))
            .map(|(name, _)| *name);
        let mut parts: BTreeSet<&str> = gone.chain(other).collect();
        let mut was: Vec<(String, Value)> = parts
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), node.get_property(name)?.clone())))
            .collect();
        for name in &parts {
            match columns.iter().find(|(n, _)| n == name) {
                Some((_, value)) => self.session.set_node_property(at, name, value.clone())?,
                None => drop(self.session.remove_node_property(at, name)?),
            }
        }
        let home = self.home(at)?;
        if home.map(|(_, _, id)| id) != item.home() {
            parts.insert("home");
            if let Some((edge, _, id)) = home {
                was.push(("home".to_owned(), row::id(id)));
                self.session.delete_edge(edge)?;
            }
            if let Some(home) = item.home() {
                self.settle(at, home)?;
            }
        }
        if parts.is_empty() {
            return Ok(());
        }
        let parts: Vec<&str> = parts.into_iter().collect();
        was.push(("parts".to_owned(), row::names(&parts)));
        was.extend(
            row::stamp(row::UNTIL, self.stamp)
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value)),
        );
        let earlier = self.session.create_node_with_props(&["Earlier"], was)?;
        self.session.create_edge(at, earlier, "EARLIER")?;
        self.log(item.id(), &parts)
    }

    /// Gives it a home, unless that is somewhere inside itself.
    fn settle(&self, at: NodeId, home: Id) -> Result<(), Error> {
        let to = self.known(home, &["Branch", "Thing"])?;
        let node = self.node(to, home)?;
        if node.has_label("Thing") {
            let kind = node
                .get_property("kind")
                .and_then(row::uid)
                .ok_or(Error::Damaged(home))?;
            let kind = self.node(self.known(kind, &["Kind"])?, kind)?;
            if kind.get_property("holds").is_none() {
                return Err(Error::Unknown(home));
            }
        }
        let mut above = Some(to);
        while let Some(node) = above {
            if node == at {
                return Err(Error::Circle(home));
            }
            above = self.home(node)?.map(|(_, node, _)| node);
        }
        self.session.create_edge(at, to, "HOME")?;
        Ok(())
    }

    fn home(&self, at: NodeId) -> Result<Option<(EdgeId, NodeId, Id)>, Error> {
        let homes = self
            .session
            .get_node_edges(at, Direction::Outgoing, &["HOME"])?;
        let Some((node, edge)) = homes.first().copied() else {
            return Ok(None);
        };
        let id = self
            .session
            .get_node_property(node, "uid")?
            .as_ref()
            .and_then(row::uid)
            .ok_or(Error::Damaged(GRAPH))?;
        Ok(Some((edge, node, id)))
    }

    pub(crate) fn connect(&mut self, link: &Link) -> Result<(), Error> {
        if link.from == link.to {
            return Err(Error::Circle(link.from));
        }
        let from = self.known(link.from, &["Thing"])?;
        let to = self.known(link.to, &["Thing"])?;
        self.known(link.way, &["LinkType"])?;
        if find(self.session, link.id)?.is_some() {
            return Err(Error::Taken(link.id));
        }
        for tie in self.ties(from)? {
            // shortcut: only sees an id that is used twice from the same start, look further once ids come from other devices
            if tie.id == link.id {
                return Err(Error::Taken(link.id));
            }
            if tie.to == to && tie.way == link.way && !tie.ended {
                return Err(Error::Connected(tie.id));
            }
        }
        let mut columns = row::link(link);
        columns.extend(row::stamp(row::MADE, self.stamp));
        self.session
            .create_edge_with_props(from, to, "LINK", columns)?;
        self.log(link.id, &["new"])
    }

    pub(crate) fn disconnect(&mut self, from: Id, link: Id) -> Result<(), Error> {
        let from = self.known(from, &["Thing"])?;
        let tie = self
            .ties(from)?
            .into_iter()
            .find(|tie| tie.id == link && !tie.ended)
            .ok_or(Error::Unknown(link))?;
        for (name, value) in row::stamp(row::UNTIL, self.stamp) {
            self.session.set_edge_property(tie.edge, name, value)?;
        }
        self.log(link, &["until"])
    }

    /// Every connection that starts here, also the ones that were taken away.
    // shortcut: reads all of them each time, look one up by its id when a thing gets many thousands
    fn ties(&self, from: NodeId) -> Result<Vec<Tie>, Error> {
        let mut ties = vec![];
        for (to, edge) in self
            .session
            .get_node_edges(from, Direction::Outgoing, &["LINK"])?
        {
            let it = self.session.get_edge(edge)?.ok_or(Error::Damaged(GRAPH))?;
            let id = |name| {
                it.get_property(name)
                    .and_then(row::uid)
                    .ok_or(Error::Damaged(GRAPH))
            };
            ties.push(Tie {
                edge,
                to,
                id: id("uid")?,
                way: id("way")?,
                ended: it.get_property("until").is_some(),
            });
        }
        Ok(ties)
    }

    /// The node with this id, if it is one of these.
    fn known(&self, id: Id, labels: &[&str]) -> Result<NodeId, Error> {
        let at = find(self.session, id)?.ok_or(Error::Unknown(id))?;
        let node = self.node(at, id)?;
        if labels.iter().any(|l| node.has_label(l)) {
            Ok(at)
        } else {
            Err(Error::Unknown(id))
        }
    }

    fn node(&self, at: NodeId, id: Id) -> Result<Node, Error> {
        self.session.get_node(at)?.ok_or(Error::Damaged(id))
    }

    /// Which part of what changed, and never what it says: so there is nothing to forget in the log.
    fn log(&mut self, id: Id, parts: &[&str]) -> Result<(), Error> {
        self.number = self.number.saturating_add(1);
        let mut change = row::stamp(row::MADE, self.stamp);
        change.extend([
            ("number", Value::from(self.number)),
            ("device", self.device.clone()),
            ("of", row::id(id)),
            ("parts", row::names(parts)),
        ]);
        self.session.create_node_with_props(&["Change"], change)?;
        Ok(())
    }
}

struct Tie {
    edge: EdgeId,
    to: NodeId,
    id: Id,
    way: Id,
    ended: bool,
}
