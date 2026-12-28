//! The identity of one diagram pane (#156): its type and its number among the diagrams of that type. Everything kept
//! per pane — its docking, visibility, tab place, the rects and strips of a frame, its group's egui ids, an open menu
//! or dialog, its print page and the copy focus — is keyed by [`PaneId`], so that a second diagram of a type is one
//! more key; a close renumbers them all (`App::renumber_panes`, #426). A diagram's content keeps its egui state by its
//! own `DiagramInst::uid`. Where the code means a type (the ribbon's button, the type's options, the `.set` sections) it keeps the
//! [`Pane`] kind.

/// A diagram type: its panes are docking panes beside the
/// oscillogram, not views replacing it; one pane is a [`PaneId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Pane {
    /// The vector diagram.
    Vector,
    /// The circle diagram — tabbed with the vector pane.
    Circle,
    /// The differential diagram.
    Differential,
    /// The frequency diagram — docked below the tab group.
    Frequency,
}

/// One diagram pane: `kind` its type, `n` its number among that type's diagrams — 0 for №1 (the one a record's
/// settings and the workspace belong to), then 1, 2, … for №2, №3, …. The numbers of a type are always 0…N−1: a
/// diagram that closes renumbers the ones after it ([`PaneId::renumbered`], #426).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId {
    pub kind: Pane,
    pub n: u32,
}

impl PaneId {
    /// The first diagram of each type.
    pub const VECTOR: PaneId = PaneId::first(Pane::Vector);
    pub const CIRCLE: PaneId = PaneId::first(Pane::Circle);
    pub const DIFFERENTIAL: PaneId = PaneId::first(Pane::Differential);
    pub const FREQUENCY: PaneId = PaneId::first(Pane::Frequency);
    /// The four first diagrams, in the docking manager's order of creation.
    pub const FIRST: [PaneId; 4] = [PaneId::VECTOR, PaneId::CIRCLE, PaneId::DIFFERENTIAL, PaneId::FREQUENCY];

    /// The first diagram of type `kind`.
    pub const fn first(kind: Pane) -> PaneId {
        PaneId { kind, n: 0 }
    }

    /// Its name in the workspace (`Workspace/<key>/…`, the spots, `TabOrder`, `ActiveTab`): the type's name for the
    /// first diagram of a type, spelled out here so that the stored keys never follow a renamed type; none for a copy
    /// (copies are never stored).
    pub fn key(self) -> Option<&'static str> {
        (self.n == 0).then_some(match self.kind {
            Pane::Vector => "Vector",
            Pane::Circle => "Circle",
            Pane::Differential => "Differential",
            Pane::Frequency => "Frequency",
        })
    }

    /// This pane's identity once diagram `gone` has closed (#426): none for `gone` itself; a diagram of its type
    /// after it moves down one number (№3 becomes №2); every other pane keeps its own.
    pub fn renumbered(self, gone: PaneId) -> Option<PaneId> {
        match self {
            p if p == gone => None,
            PaneId { kind, n } if kind == gone.kind && n > gone.n => Some(PaneId { kind, n: n - 1 }),
            p => Some(p),
        }
    }

    /// The pane a workspace key names ([`PaneId::key`]).
    pub fn from_key(s: &str) -> Option<PaneId> {
        PaneId::FIRST.into_iter().find(|p| p.key() == Some(s))
    }
}

/// Values kept per pane: a small map in [`PaneId`] order (by type, then number — for the first diagrams the order of
/// [`PaneId::FIRST`]). Iteration follows that order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneMap<T>(Vec<(PaneId, T)>);

impl<T> Default for PaneMap<T> {
    fn default() -> Self {
        PaneMap(Vec::new())
    }
}

impl<T> PaneMap<T> {
    pub fn new() -> Self {
        Self::default()
    }

    fn find(&self, id: PaneId) -> Result<usize, usize> {
        self.0.binary_search_by(|(k, _)| k.cmp(&id))
    }

    pub fn get(&self, id: PaneId) -> Option<&T> {
        self.find(id).ok().map(|i| &self.0[i].1)
    }

    pub fn get_mut(&mut self, id: PaneId) -> Option<&mut T> {
        self.find(id).ok().map(|i| &mut self.0[i].1)
    }

    /// Sets `id`'s value; the old one back.
    pub fn insert(&mut self, id: PaneId, v: T) -> Option<T> {
        match self.find(id) {
            Ok(i) => Some(std::mem::replace(&mut self.0[i].1, v)),
            Err(i) => {
                self.0.insert(i, (id, v));
                None
            }
        }
    }

    /// Drops `id`'s value; the old one back.
    pub fn remove(&mut self, id: PaneId) -> Option<T> {
        self.find(id).ok().map(|i| self.0.remove(i).1)
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The panes that have a value.
    pub fn ids(&self) -> impl Iterator<Item = PaneId> + '_ {
        self.0.iter().map(|(k, _)| *k)
    }

    pub fn iter(&self) -> impl Iterator<Item = (PaneId, &T)> {
        self.0.iter().map(|(k, v)| (*k, v))
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.0.iter().map(|(_, v)| v)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (PaneId, &mut T)> {
        self.0.iter_mut().map(|(k, v)| (*k, v))
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut().map(|(_, v)| v)
    }

    /// Diagram `gone` has closed (#426): its value goes, the values of its type's later diagrams move down one
    /// number ([`PaneId::renumbered`]); the order stays.
    pub fn renumber(&mut self, gone: PaneId) {
        self.0.retain(|(k, _)| *k != gone);
        for (k, _) in self.0.iter_mut() {
            *k = k.renumbered(gone).unwrap_or(*k);
        }
    }

    /// `id`'s value as a copy, none when it has none (a per-frame rect not drawn this frame).
    pub fn at(&self, id: PaneId) -> Option<T>
    where
        T: Copy,
    {
        self.get(id).copied()
    }
}

impl<T> FromIterator<(PaneId, T)> for PaneMap<T> {
    fn from_iter<I: IntoIterator<Item = (PaneId, T)>>(it: I) -> Self {
        let mut m = PaneMap::new();
        for (k, v) in it {
            m.insert(k, v);
        }
        m
    }
}

/// A pane without a value is a bug of the caller: every pane that exists has its docking state and visibility.
impl<T> std::ops::Index<PaneId> for PaneMap<T> {
    type Output = T;
    fn index(&self, id: PaneId) -> &T {
        self.get(id).unwrap_or_else(|| panic!("no value for {id:?}"))
    }
}

impl<T> std::ops::IndexMut<PaneId> for PaneMap<T> {
    fn index_mut(&mut self, id: PaneId) -> &mut T {
        self.get_mut(id).unwrap_or_else(|| panic!("no value for {id:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The workspace's names of the first diagrams are the ones every stored workspace has (`Workspace/Vector/…`);
    /// a copy has none.
    #[test]
    fn workspace_keys_are_spelled_out() {
        let keys: Vec<_> = PaneId::FIRST.iter().map(|p| p.key()).collect();
        assert_eq!(keys, [Some("Vector"), Some("Circle"), Some("Differential"), Some("Frequency")]);
        assert_eq!(PaneId { kind: Pane::Circle, n: 1 }.key(), None, "a copy is never stored");
        for p in PaneId::FIRST {
            assert_eq!(PaneId::from_key(p.key().unwrap()), Some(p));
        }
        assert_eq!(PaneId::from_key("Group"), None);
    }

    /// #426: a closed diagram's later ones of its type move down one number; nothing else changes, and the map
    /// stays in order.
    #[test]
    fn a_close_renumbers_the_later_diagrams_of_its_type() {
        let v = |n| PaneId { kind: Pane::Vector, n };
        let c1 = PaneId { kind: Pane::Circle, n: 1 };
        assert_eq!(v(1).renumbered(v(1)), None);
        assert_eq!(v(2).renumbered(v(1)), Some(v(1)));
        assert_eq!(v(0).renumbered(v(1)), Some(v(0)));
        assert_eq!(c1.renumbered(v(0)), Some(c1), "another type keeps its number");
        let mut m: PaneMap<u32> = [(v(0), 0), (v(1), 1), (v(2), 2), (PaneId::CIRCLE, 7), (c1, 8)].into_iter().collect();
        m.renumber(v(0));
        assert_eq!(m.iter().map(|(k, x)| (k, *x)).collect::<Vec<_>>(), [(v(0), 1), (v(1), 2), (PaneId::CIRCLE, 7), (c1, 8)]);
        assert_eq!(m.get(v(1)), Some(&2), "found by its new number");
    }

    /// The first diagrams iterate in the order of creation; a copy comes after the first of its type.
    #[test]
    fn pane_map_keeps_the_order() {
        let mut m: PaneMap<u32> = PaneId::FIRST.into_iter().rev().zip(0..).collect();
        assert_eq!(m.ids().collect::<Vec<_>>(), PaneId::FIRST);
        let copy = PaneId { kind: Pane::Vector, n: 1 };
        assert_eq!(m.insert(copy, 9), None);
        assert_eq!(m.ids().take(3).collect::<Vec<_>>(), [PaneId::VECTOR, copy, PaneId::CIRCLE]);
        assert_eq!((m[copy], m.at(PaneId::FREQUENCY), m.len()), (9, Some(0), 5));
        assert_eq!(m.insert(copy, 4), Some(9));
        *m.get_mut(copy).unwrap() += 2;
        assert_eq!(m.at(copy), Some(6));
        m.clear();
        assert!(m.get(copy).is_none() && m.at(PaneId::VECTOR).is_none());
    }
}
