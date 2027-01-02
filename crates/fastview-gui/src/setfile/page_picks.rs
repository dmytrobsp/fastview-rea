//! The channels picked on the pages of the quick analysis, which the settings keep by their names: they stay on the
//! channels when these get other names (#601).

use crate::app::{Computed, Doc};
use crate::quick_ui::PAGE_KEYS;
use fvb_core::recset::{SetNode, SetTree};

/// A channel whatever it is called, also in a record with other channels before it.
#[derive(Debug, Clone, PartialEq)]
enum Who {
    /// One of the record: its key in the settings, and how many before it have the same.
    Key(String, usize),
    /// The same of a document that has no keys yet: its place.
    At(usize),
    /// A formula channel, by its definition.
    Formula(String),
    Lane(u64),
}

impl Who {
    fn computed(c: &Computed) -> Who {
        if super::is_formula(c) { Who::Formula(c.def_name().to_string()) } else { Who::Lane(c.seq) }
    }
}

/// Where a pick is: the page's section, the node in it, the attribute.
pub(crate) type Spot = (&'static str, String, &'static str);

/// A pick on a page: the page's section, the node in it, the attribute, and the channel it names.
pub(crate) struct Pick {
    page: &'static str,
    node: String,
    attr: &'static str,
    who: Who,
}

/// The attributes of a page's node `name` that name channels: a combo's, or an arm's of the differential page.
pub(super) fn pick_attrs(name: &str) -> &'static [&'static str] {
    if name.starts_with("Leg_") { &["IA", "IB", "IC"] } else { &["channelName"] }
}

/// Every pick in the settings `t` with the name it has there.
fn in_pages(t: &SetTree) -> impl Iterator<Item = (&'static str, &String, &'static str, &String)> {
    let nodes = PAGE_KEYS.into_iter().filter_map(|p| Some((p, t.section(p)?))).flat_map(|(p, s)| s.children.iter().map(move |(name, n)| (p, name, n)));
    nodes.flat_map(|(p, name, n): (_, _, &SetNode)| pick_attrs(name).iter().filter_map(move |a| Some((p, name, *a, n.attrs.get(*a)?))))
}

impl Doc {
    /// The channels the pages list, by name, then the analog ones deleted from the document: a name means the first of it.
    fn who_is_called(&self) -> Vec<(String, Who)> {
        let analog = self.osc.analog.iter().enumerate().map(|(i, c)| {
            let who = match self.set.keys.get(i) {
                Some(key) => Who::Key(key.clone(), self.set.keys[..i].iter().filter(|k| *k == key).count()),
                None => Who::At(i),
            };
            (c.id.clone(), who)
        });
        let computed = self.computed.iter().map(|c| (c.name.clone(), Who::computed(c)));
        let gone = self.gone.iter().filter(|g| !g.digital).map(|g| (g.name().to_string(), Who::Key(g.key().clone(), 0)));
        analog.chain(computed).chain(gone).collect()
    }

    /// The channels picked on the pages, taken before the channels get other names, for [`Doc::follow_page_picks`]. But not
    /// those that the settings `own` say themselves.
    pub(crate) fn page_picks(&self, own: Option<&SetTree>) -> Vec<Pick> {
        let called = self.who_is_called();
        let says = |page: &str, node: &str, attr: &str| own.and_then(|t| t.section(page)?.child(node)?.attrs.get(attr)).is_some();
        in_pages(&self.set.tree)
            .filter(|(page, node, attr, _)| !says(page, node, attr))
            .filter_map(|(page, node, attr, name)| Some(Pick { page, node: node.clone(), attr, who: called.iter().find(|(n, _)| n == name)?.1.clone() }))
            .collect()
    }

    /// The picks that name no channel get the names `called` knows for them.
    pub(super) fn picks_called_now(&mut self, called: impl Fn(&Doc, &str) -> Option<String>) {
        let there = self.quick_names();
        let new: Vec<_> = in_pages(&self.set.tree).filter(|p| !there.contains(p.3)).filter_map(|(p, node, a, n)| Some((p, node.clone(), a, called(self, n)?))).collect();
        for (page, node, attr, name) in new {
            self.set.tree.section_mut(page).child_mut(&node).set_str(attr, &name);
        }
    }

    /// The picks that say `name`.
    pub(super) fn picks_of(&self, name: &str) -> Vec<Spot> {
        in_pages(&self.set.tree).filter(|p| p.3 == name).map(|(page, node, attr, _)| (page, node.clone(), attr)).collect()
    }

    /// Those of the picks `spots` that say `now` say `name`.
    pub(super) fn pick_again(&mut self, spots: &[Spot], now: &str, name: &str) {
        for (page, node, attr) in spots {
            let node = self.set.tree.sections.get_mut(*page).and_then(|s| s.children.get_mut(node));
            if let Some(v) = node.and_then(|n| n.attrs.get_mut(*attr)).filter(|v| *v == now) {
                *v = name.to_string();
            }
        }
    }

    /// The pages name the channels `picks` as these are called now. One that is not there any more, or whose name means
    /// another channel, is left as it is.
    pub(crate) fn follow_page_picks(&mut self, picks: Vec<Pick>) {
        let called = self.who_is_called();
        for p in picks {
            let Some((name, _)) = called.iter().find(|(_, w)| *w == p.who) else { continue };
            if called.iter().find(|(n, _)| n == name).is_none_or(|(_, w)| *w != p.who) {
                continue;
            }
            let node = self.set.tree.sections.get_mut(p.page).and_then(|s| s.children.get_mut(&p.node));
            if let Some(v) = node.and_then(|n| n.attrs.get_mut(p.attr)).filter(|v| *v != name) {
                v.clone_from(name);
            }
        }
    }
}
