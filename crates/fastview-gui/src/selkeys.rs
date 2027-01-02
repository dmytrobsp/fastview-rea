//! Ctrl+A and Ctrl+Shift+A (#534): every visible channel of the kind selected now (analog, the formula channels with
//! them, or discrete), and the visible channels of the same quantity and the same sort, waves or values, as the
//! selected ones. A combined lane is selected whole. Delete (#644): the selected mark, else the selected channels.

use crate::app::{App, ChanKey, CopyFocus, Doc, ValueMode};
use crate::limits::Quantity;
use eframe::egui;
use fvb_core::wave::{self, Sort};
use std::collections::{BTreeSet, HashMap};

/// The sorts told from the channels' samples, each kept while its samples stay ([`Read`]).
#[derive(Debug, Default, Clone)]
pub struct Sorts(HashMap<ChanKey, (Read, Sort)>);

/// What a sort was read from: the samples' place and length, a hash of some of them (another series may take a freed
/// one's place), and the periods.
#[derive(Debug, Clone, PartialEq)]
struct Read {
    at: usize,
    len: usize,
    probes: u64,
    periods: Vec<(usize, usize)>,
}

/// Samples of a series that [`Read`] hashes, the last one aside.
const PROBES: usize = 1008;

impl Read {
    fn of(x: &[f64], periods: Vec<(usize, usize)>) -> Read {
        // All of a short series, else 1008 samples and the last one, at uneven places (the multiples of the golden
        // ratio): a regular step could be a whole number of periods, and so see one phase of them only.
        let n = x.len();
        let place = |k: usize| if n <= PROBES { k } else { ((u128::from((k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) * n as u128) >> 64) as usize };
        let probes = (0..n.min(PROBES)).map(place).filter_map(|i| x.get(i)).chain(x.last()).fold(0u64, |h, v| (h.rotate_left(5) ^ v.to_bits()).wrapping_mul(0x517c_c1b7_2722_0a95));
        Read { at: x.as_ptr() as usize, len: x.len(), probes, periods }
    }
}

impl Doc {
    /// Whether channel `k` is one of the discrete ones (an added time axis is no channel).
    fn discrete(&self, k: ChanKey) -> bool {
        match k {
            ChanKey::Digital(_) => true,
            ChanKey::Computed(j) => self.pending_digital(j),
            ChanKey::Analog(_) | ChanKey::Axis(_) => false,
        }
    }

    /// Whether channel `k` is a wave or a value: one shown as RMS or as the first harmonic is a value, so is a formula
    /// that says so ([`fvb_core::expr::says_value`]); the others' samples are asked, as they are stored. `None` for
    /// a discrete channel.
    pub fn sort_of(&mut self, k: ChanKey) -> Option<Sort> {
        if self.discrete(k) {
            return None;
        }
        let (mode, x, own_rate, gaps) = match k {
            ChanKey::Analog(i) => (self.chans.get(i)?.mode, &self.osc.analog.get(i)?.samples, self.osc.analog[i].own_rate, self.gaps.get(i)),
            ChanKey::Computed(j) => {
                let c = self.computed.get(j)?;
                if fvb_core::expr::says_value(&c.formula) {
                    return Some(Sort::Value);
                }
                (c.mode, &c.raw, c.own_rate, Some(&c.gaps.values))
            }
            ChanKey::Digital(_) | ChanKey::Axis(_) => return None,
        };
        if mode != ValueMode::Instant {
            return Some(Sort::Value);
        }
        let read = Read::of(x, wave::periods(&self.osc, own_rate));
        if let Some((_, sort)) = self.sorts.0.get(&k).filter(|(was, _)| *was == read) {
            return Some(*sort);
        }
        let sort = wave::of_channel(x, &read.periods, gaps.unwrap_or(fvb_core::gaps::Gaps::NONE));
        self.sorts.0.insert(k, (read, sort));
        Some(sort)
    }

    /// Ctrl+A, or with `alike` Ctrl+Shift+A.
    pub fn select_like(&mut self, alike: bool) {
        // The visible channels, lane by lane.
        let lanes: Vec<Vec<ChanKey>> = crate::lanes::lane_layout(self).into_iter().filter(|r| r.key.is_channel()).map(|r| if r.members.is_empty() { vec![r.key] } else { r.members }).collect();
        // The kind selected; of two, the anchor's. A selected time axis is of none.
        let kinds: BTreeSet<bool> = self.selection.iter().filter(|k| k.is_channel()).map(|&k| self.discrete(k)).collect();
        let discrete = match kinds.len() {
            2 => self.sel_anchor.is_some_and(|a| self.discrete(a)),
            _ => kinds.contains(&true),
        };
        let chosen: Vec<&Vec<ChanKey>> = if alike && !discrete {
            // A selected lane is selected whole, so all the channels it shows are looked for.
            let selected: Vec<ChanKey> = lanes.iter().filter(|l| l.iter().any(|k| self.selection.contains(k))).flatten().copied().filter(|&k| !self.discrete(k)).collect();
            let mut wanted: Vec<(Quantity, Sort)> = Vec::new();
            for k in selected {
                if let Some(of) = self.likeness(k) {
                    if !wanted.contains(&of) {
                        wanted.push(of);
                    }
                }
            }
            lanes
                .iter()
                .filter(|lane| {
                    lane.iter().any(|&k| {
                        // The quantity first: the samples are asked of those only that may be chosen.
                        !self.discrete(k) && self.measured_of(k).is_some_and(|q| wanted.iter().any(|w| w.0 == q)) && self.likeness(k).is_some_and(|of| wanted.contains(&of))
                    })
                })
                .collect()
        } else {
            lanes.iter().filter(|lane| lane.iter().all(|&k| self.discrete(k) == discrete)).collect()
        };
        let keys: BTreeSet<ChanKey> = chosen.iter().flat_map(|l| l.iter().copied()).collect();
        if keys.is_empty() {
            return;
        }
        // A later Shift+click ranges from the anchor, which it looks for among the lanes' first channels: the lane of
        // the last one clicked while that is selected, else the first lane selected.
        let lane = self.sel_anchor.and_then(|a| chosen.iter().find(|l| l.contains(&a))).or(chosen.first());
        self.sel_anchor = lane.and_then(|l| l.first().copied());
        self.selection = keys;
    }

    fn likeness(&mut self, k: ChanKey) -> Option<(Quantity, Sort)> {
        Some((self.measured_of(k)?, self.sort_of(k)?))
    }
}

impl App {
    /// Whether the oscillogram's view has the keyboard: not a text field, a list, a menu or a diagram. (A dialog and the
    /// print preview are the caller's to leave out.)
    fn view_has_keys(&self, ctx: &egui::Context) -> bool {
        self.chrome.copy_focus == CopyFocus::View
            && self.mdi.view_in_front
            && !ctx.wants_keyboard_input()
            && !self.ribbon_menu_open(ctx)
            && self.lane_menu.is_none()
            && self.chrome.status_menu.is_none()
            && self.dock.pane_menu.is_none()
            && self.diag.menu.is_none()
            && self.drags.rename_edit.is_none()
            && self.drags.level_edit.is_none()
    }

    /// Delete, while the oscillogram's view has the keyboard: the selected mark goes, else the selected channels, with the
    /// question about those that depend on them, as by the menu. Not in the middle of a drag, nor again while the key is held.
    pub fn delete_key(&mut self, ctx: &egui::Context) {
        let pressed = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::Delete, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none());
        if !ctx.input(|i| i.events.iter().any(pressed) && !i.pointer.any_down()) || !self.view_has_keys(ctx) || self.drags.under_way() {
            return;
        }
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let d = &self.docs[ai];
        match d.comment_hot.filter(|&i| i < d.comments.len()) {
            Some(i) => self.run_menu_cmd(ai, crate::lanes::MenuCmd::DeleteComment(i)),
            None => self.run_menu_cmd(ai, crate::lanes::MenuCmd::Delete),
        }
    }

    /// Ctrl+A and Ctrl+Shift+A, while the oscillogram's view has the keyboard: in a text field, a list, a menu or a
    /// diagram they keep their meaning there.
    pub fn select_keys(&mut self, ctx: &egui::Context) {
        if !self.view_has_keys(ctx) {
            return;
        }
        // By the modifiers the key came with, as the other shortcuts.
        let presses: Vec<bool> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key: egui::Key::A, pressed: true, modifiers: m, .. } if (m.command || m.ctrl) && !m.alt => Some(m.shift),
                    _ => None,
                })
                .collect()
        });
        for alike in presses {
            if let Some(d) = self.active_doc_mut() {
                d.select_like(alike);
            }
        }
    }
}
