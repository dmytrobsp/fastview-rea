//! Channel selection and the per-channel commands that act on it: clicks on
//! the stats panel select channels (left or right button, a per-channel
//! flag) and the channel context menu (`lanes::channel_menu`) and per-channel commands
//! apply to the selected channels.

use crate::app::{ChanKey, Doc, ValueMode};
use crate::widgets::panel::State;
use std::collections::BTreeSet;

/// How a stats-panel row was clicked (`nFlags` of the button-down message).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelClick {
    /// Left button: select only this channel.
    Plain,
    /// Left button + Ctrl: toggle this channel, keep the others.
    Ctrl,
    /// Left button + Shift: select the range anchor..this in row order (without an anchor among the rows, only this one).
    Shift,
    /// Left button + Ctrl + Shift: add that range, keeping the others
    /// (the deselect-all is skipped while Ctrl is held).
    CtrlShift,
    /// Right button: select this channel unless it is already selected.
    Right,
}

/// Apply a stats-panel click on row `hit`; `order` is the rows top to bottom.
pub fn select_click(
    sel: &mut BTreeSet<ChanKey>,
    anchor: &mut Option<ChanKey>,
    order: &[ChanKey],
    hit: ChanKey,
    how: SelClick,
) {
    // Without the right button or Ctrl every channel is deselected first.
    if !matches!(how, SelClick::Right | SelClick::Ctrl | SelClick::CtrlShift) {
        sel.clear();
    }
    let at = |k: ChanKey| order.iter().position(|o| *o == k);
    match how {
        SelClick::Right => {
            if !sel.contains(&hit) {
                sel.clear();
                sel.insert(hit);
            }
        }
        SelClick::Shift | SelClick::CtrlShift => {
            let Some(ih) = at(hit) else { return };
            match anchor.and_then(at) {
                Some(ia) => sel.extend(&order[ia.min(ih)..=ia.max(ih)]),
                // No row to range from: the clicked one alone, and the next range starts there.
                None => {
                    sel.insert(hit);
                    *anchor = Some(hit);
                }
            }
        }
        SelClick::Plain | SelClick::Ctrl => {
            if sel.remove(&hit) {
                return;
            }
            sel.insert(hit);
            *anchor = Some(hit);
        }
    }
}

/// Enable/check state of a menu item over the selection: disabled when the
/// target set is empty, checked when every member has the flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemState {
    pub enabled: bool,
    pub checked: bool,
}

fn state_of(flags: impl Iterator<Item = bool>) -> ItemState {
    let (mut n, mut all) = (0usize, true);
    for f in flags {
        n += 1;
        all &= f;
    }
    ItemState { enabled: n > 0, checked: n > 0 && all }
}

/// What a button says of the things its flag is asked of: all of them have it, some, none (none of none).
pub fn share(flags: impl IntoIterator<Item = bool>) -> State {
    let (mut n, mut with) = (0usize, 0usize);
    for f in flags {
        n += 1;
        with += usize::from(f);
    }
    match with {
        0 => State::None,
        _ if with == n => State::All,
        _ => State::Some,
    }
}

/// A per-channel flag the channel menu toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChanFlag {
    OnFreq,
    OnVector,
    OnCircle,
    Adc,
    Invert,
    RemoveDc,
}

impl Doc {
    /// Whether any channel is selected (an added time axis is none).
    pub fn channel_selected(&self) -> bool {
        self.selection.iter().any(|k| k.is_channel())
    }

    /// Row `k` leaves the selection, as it is hidden or gone; a range starts from it no more either.
    pub(crate) fn deselect(&mut self, k: ChanKey) {
        self.selection.remove(&k);
        self.sel_anchor = self.sel_anchor.filter(|a| *a != k);
    }

    /// Selected analog channels, in index order.
    pub fn selected_analog(&self) -> Vec<usize> {
        self.selection
            .iter()
            .filter_map(|k| match k {
                ChanKey::Analog(i) if *i < self.chans.len() => Some(*i),
                _ => None,
            })
            .collect()
    }

    /// Selected channels with a curve: the analog ones and the computed ones, but for the pasted discrete ones.
    pub fn selected_curves(&self) -> Vec<ChanKey> {
        let computed = self.selected_computed().into_iter().filter(|&j| !self.pending_digital(j));
        self.selected_analog().into_iter().map(ChanKey::Analog).chain(computed.map(ChanKey::Computed)).collect()
    }

    /// Selected digital channels, in index order.
    pub fn selected_digital(&self) -> Vec<usize> {
        self.selection
            .iter()
            .filter_map(|k| match k {
                ChanKey::Digital(i) if *i < self.osc.digital.len() => Some(*i),
                _ => None,
            })
            .collect()
    }

    /// Selected computed channels, in index order.
    pub fn selected_computed(&self) -> Vec<usize> {
        self.selection
            .iter()
            .filter_map(|k| match k {
                ChanKey::Computed(i) if *i < self.computed.len() => Some(*i),
                _ => None,
            })
            .collect()
    }

    /// The group of a lane's channel (file analog or computed).
    pub fn group_of(&self, k: ChanKey) -> Option<u32> {
        match k {
            ChanKey::Analog(i) => self.chans.get(i)?.group,
            ChanKey::Computed(j) => self.computed.get(j)?.group,
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
    }

    fn set_group(&mut self, k: ChanKey, g: Option<u32>) {
        match k {
            ChanKey::Analog(i) => self.chans[i].group = g,
            ChanKey::Computed(j) => self.computed[j].group = g,
            ChanKey::Digital(_) | ChanKey::Axis(_) => {}
        }
    }

    /// The analog-kind channels, file ones then computed.
    fn kind0_keys(&self) -> impl Iterator<Item = ChanKey> {
        (0..self.chans.len()).map(ChanKey::Analog).chain((0..self.computed.len()).map(ChanKey::Computed))
    }

    /// Dissolve the groups of `keys`: a horizontal visor on a
    /// member goes back to "never placed" (hidden, value 0, no channel),
    /// then the members are ungrouped.
    pub fn dissolve_groups(&mut self, keys: &[ChanKey]) {
        let members: Vec<ChanKey> = self.with_groups(keys).into_iter().filter(|&k| self.group_of(k).is_some()).collect();
        for h in &mut self.hviz {
            if h.chan.is_some_and(|c| members.contains(&c)) {
                *h = crate::app::HVizir::default();
            }
        }
        for k in members {
            if let Some(g) = self.group_of(k) {
                self.group_names.remove(&g);
            }
            self.set_group(k, None);
        }
    }

    /// `keys` plus every member of the groups they belong to.
    pub fn with_groups(&self, keys: &[ChanKey]) -> Vec<ChanKey> {
        let groups: BTreeSet<u32> = keys.iter().filter_map(|&k| self.group_of(k)).collect();
        let mut out: BTreeSet<ChanKey> = keys.iter().copied().collect();
        out.extend(self.kind0_keys().filter(|&k| self.group_of(k).is_some_and(|g| groups.contains(&g))));
        out.into_iter().collect()
    }

    /// The order a group's curves are drawn in:
    /// the member set's, by the members' file names' ANSI bytes (case-sensitive),
    /// the first one drawing the zero line.
    pub fn group_paint_order(&self, members: &[ChanKey]) -> Vec<ChanKey> {
        let mut v = members.to_vec();
        v.sort_by_cached_key(|&k| self.member_name(k));
        v
    }

    /// After a formula evaluation, and once channels have gone: every group with a member
    /// name that no longer resolves (exact, else ignoring case)
    /// is dissolved whole.
    pub fn prune_groups(&mut self) {
        let names: Vec<Vec<u8>> = self.kind0_keys().map(|k| self.member_name(k)).collect();
        let resolves = |n: &Vec<u8>| names.iter().any(|m| crate::setfile::ansi_fold(m) == crate::setfile::ansi_fold(n));
        let dead: Vec<u32> = self.group_names.iter().filter(|(_, ns)| !ns.iter().all(resolves)).map(|(&g, _)| g).collect();
        for g in dead {
            let members: Vec<ChanKey> = self.kind0_keys().filter(|&k| self.group_of(k) == Some(g)).collect();
            self.group_names.remove(&g);
            self.dissolve_groups(&members);
        }
    }

    fn flag(&self, i: usize, f: ChanFlag) -> bool {
        let c = &self.chans[i];
        match f {
            ChanFlag::OnFreq => c.on_freq,
            ChanFlag::OnVector => c.on_vector,
            ChanFlag::OnCircle => c.on_circle,
            ChanFlag::Adc => c.adc_counts,
            ChanFlag::Invert => c.invert,
            ChanFlag::RemoveDc => c.remove_dc,
        }
    }

    fn set_flag(&mut self, i: usize, f: ChanFlag, v: bool) {
        let c = &mut self.chans[i];
        match f {
            ChanFlag::OnFreq => c.on_freq = v,
            ChanFlag::OnVector => c.on_vector = v,
            ChanFlag::OnCircle => c.on_circle = v,
            ChanFlag::Adc => c.adc_counts = v,
            ChanFlag::Invert => c.invert = v,
            ChanFlag::RemoveDc => c.remove_dc = v,
        }
    }

    /// Selected computed channels a flag also applies to (computed channels
    /// count as analog channels with bit 13; ADC counts skip them).
    fn computed_flag_targets(&self, f: ChanFlag) -> Vec<usize> {
        match f {
            ChanFlag::OnFreq | ChanFlag::OnVector | ChanFlag::OnCircle => self.selected_computed(),
            ChanFlag::Invert | ChanFlag::RemoveDc => self.selected_computed(),
            _ => Vec::new(),
        }
    }


    /// [`ChanFlag::Adc`]'s targets: the selected analog-kind
    /// records — file, formula (bit 13, counted but never set) and pasted
    /// analog lanes (bit 14, which take the mode). Returns (file indices,
    /// pending lanes, formula channels).
    fn adc_targets(&self) -> (Vec<usize>, Vec<usize>, usize) {
        let comp = self.selected_computed();
        let pend: Vec<usize> = comp.iter().copied().filter(|&j| self.computed[j].formula == crate::merge_ui::PENDING && !self.pending_digital(j)).collect();
        let formulas = comp.iter().filter(|&&j| self.computed[j].formula != crate::merge_ui::PENDING).count();
        (self.selected_analog(), pend, formulas)
    }

    /// Flag `f` of each selected channel that it is something to: a discrete one has but the inversion, unless no other is
    /// selected, a formula one no ADC counts.
    fn flags_of(&self, f: ChanFlag) -> Vec<bool> {
        if f == ChanFlag::Adc {
            let (a, p, _) = self.adc_targets();
            return a.into_iter().map(|i| self.chans[i].adc_counts).chain(p.into_iter().map(|j| self.computed[j].adc_counts)).collect();
        }
        let of_computed = |j: usize| {
            let c = &self.computed[j];
            match f {
                ChanFlag::OnFreq => c.on_freq,
                ChanFlag::OnVector => c.on_vector,
                ChanFlag::Invert => c.invert,
                ChanFlag::RemoveDc => c.remove_dc,
                _ => c.on_circle,
            }
        };
        let all = f == ChanFlag::Invert || !self.curve_selected();
        let computed = self.computed_flag_targets(f).into_iter().filter(|&j| all || !self.pending_digital(j)).map(of_computed);
        let digital = self.selected_digital().into_iter().filter(|_| all).filter_map(|i| match f {
            ChanFlag::Invert => Some(self.dig(i).invert),
            ChanFlag::RemoveDc => Some(self.dig(i).remove_dc),
            _ => None,
        });
        self.selected_analog().into_iter().map(|i| self.flag(i, f)).chain(computed).chain(digital).collect()
    }

    /// How many of the selected channels have flag `f`, as its button in the channel menu shows it.
    pub fn flag_share(&self, f: ChanFlag) -> State {
        share(self.flags_of(f))
    }

    pub fn flag_state(&self, f: ChanFlag) -> ItemState {
        let mut st = state_of(self.flags_of(f).into_iter());
        if f == ChanFlag::Adc {
            // Enabled while the record has any analog channel.
            return ItemState { enabled: !self.chans.is_empty(), ..st };
        }
        // The diagram flags' enable rule: enabled while the record has an
        // analog channel and no selected channel is ineligible by unit
        // (vector A / V / «ном» / none, circle Ohm / W / VA / var).
        let unit_ok = |u: &str| match f {
            ChanFlag::OnVector => crate::diagram::vector_unit_ok(u),
            ChanFlag::OnCircle => crate::diagram::circle_flag_unit_ok(u),
            _ => true,
        };
        if matches!(f, ChanFlag::OnFreq | ChanFlag::OnVector | ChanFlag::OnCircle) {
            // Our computed channels carry a unit only when the generator
            // sets one (S0 = VA); an empty unit is not held against them.
            // The canonical unit, none in ADC mode.
            let bad = self.selected_analog().into_iter().any(|i| !unit_ok(if self.chans[i].adc_counts { "" } else { &self.osc.analog[i].unit }))
                || self.selected_computed().into_iter().any(|j| {
                    let u = self.computed[j].canon_unit();
                    !u.is_empty() && !unit_ok(u)
                });
            st.enabled = !self.chans.is_empty() && !bad;
        }
        st
    }

    /// Toggle-all over the selection: when every target has the flag it is
    /// cleared on all of them, otherwise it is set on all of them.
    pub fn toggle_flag_selected(&mut self, f: ChanFlag) {
        let st = self.flag_state(f);
        if !st.enabled || self.selection.is_empty() {
            return;
        }
        let v = !st.checked;
        if f == ChanFlag::Adc {
            // Formula channels are skipped (with only those selected
            // nothing changes); pasted lanes take the bit and recompute.
            let (a, p, _) = self.adc_targets();
            for i in a {
                self.set_flag(i, f, v);
            }
            for j in p {
                self.computed[j].adc_counts = v;
                self.reflag_computed(j);
            }
            return;
        }
        for i in self.selected_analog() {
            self.set_flag(i, f, v);
        }
        for i in self.selected_digital() {
            match f {
                ChanFlag::Invert => self.dig_mut(i).invert = v,
                ChanFlag::RemoveDc => self.dig_mut(i).remove_dc = v,
                _ => {}
            }
        }
        for j in self.computed_flag_targets(f) {
            match f {
                ChanFlag::OnFreq => self.computed[j].on_freq = v,
                ChanFlag::OnVector => self.computed[j].on_vector = v,
                ChanFlag::Invert => self.computed[j].invert = v,
                ChanFlag::RemoveDc => self.computed[j].remove_dc = v,
                _ => self.computed[j].on_circle = v,
            }
            self.reflag_computed(j);
        }
    }

    /// Whether each selected channel is in value mode `m`, no group expansion; digital ones, which carry the bits (0x80 by
    /// default, set by the value modes and read by nothing else; the bits alone, whatever the harmonic), count when no channel with a curve is selected.
    fn in_mode(&self, m: ValueMode) -> Vec<bool> {
        let curves = self.curve_selected();
        self.selected_analog()
            .into_iter()
            .map(|i| self.chans[i].mode == m)
            .chain(self.selected_computed().into_iter().filter(|&j| !curves || !self.pending_digital(j)).map(|j| self.computed[j].mode == m))
            .chain(self.selected_digital().into_iter().filter(|_| !curves).map(|i| crate::setfile::mode_bits(self.dig(i).mode) == crate::setfile::mode_bits(m)))
            .collect()
    }

    /// The value modes' state: enabled with any selection, checked when every selected channel is in the mode.
    pub fn mode_state(&self, m: ValueMode) -> ItemState {
        ItemState { enabled: self.channel_selected(), checked: state_of(self.in_mode(m).into_iter()).checked }
    }

    /// How many of the selected channels are in value mode `m`.
    pub fn mode_share(&self, m: ValueMode) -> State {
        share(self.in_mode(m))
    }

    pub fn set_mode_selected(&mut self, m: ValueMode) {
        let sel: Vec<ChanKey> = self.selected_analog().into_iter().map(ChanKey::Analog).chain(self.selected_computed().into_iter().map(ChanKey::Computed)).collect();
        for k in self.with_groups(&sel) {
            let m = self.fitted_mode(k, m);
            match k {
                ChanKey::Analog(i) => self.chans[i].mode = m,
                ChanKey::Computed(j) => {
                    self.computed[j].mode = m;
                    self.reflag_computed(j);
                }
                ChanKey::Digital(_) | ChanKey::Axis(_) => {}
            }
        }
        for i in self.selected_digital() {
            self.dig_mut(i).mode = m;
        }
    }

    /// «Приховати» (`cmenu-hide`): hide the selected channels of every kind and their groups, dissolve
    /// those groups and deselect them.
    pub fn hide_selected(&mut self) {
        let sel: Vec<ChanKey> = self.selection.iter().copied().filter(|k| k.is_channel()).collect();
        let members = self.with_groups(&sel);
        self.dissolve_groups(&members);
        for k in members {
            self.set_lane_visible(k, false);
        }
    }

    /// Whether a channel with a curve is selected, an analog or a computed one: the value modes, the diagrams, the DC part
    /// and a lane's own size are nothing to a discrete channel, so the menu's items for them are off without one.
    pub fn curve_selected(&self) -> bool {
        !self.selected_curves().is_empty()
    }

    /// Whether a channel that has ADC counts is selected; a formula channel has none.
    pub fn adc_selected(&self) -> bool {
        let (file, pasted, _) = self.adc_targets();
        !file.is_empty() || !pasted.is_empty()
    }

    /// Whether «Повернути до початкового стану» has something to do: a selected lane has a height or limits of its own.
    pub fn can_reset_zoom(&self) -> bool {
        self.limits_selected() || self.with_groups(&self.selected_curves()).into_iter().any(|k| self.height_factor(k).is_some())
    }

    /// «Повернути до початкового стану»: the selected lanes' own heights and display limits go.
    pub fn reset_zoom_selected(&mut self) {
        self.clear_selected_heights();
        self.reset_limits_selected();
    }

    /// Selected visible analog-kind channels (file and computed; the
    /// combine / split target set).
    fn selected_visible_kind0(&self) -> Vec<ChanKey> {
        self.selection
            .iter()
            .copied()
            .filter(|&k| match k {
                ChanKey::Analog(i) => self.chans.get(i).is_some_and(|c| c.visible),
                ChanKey::Computed(j) => self.computed.get(j).is_some_and(|c| c.visible),
                ChanKey::Digital(_) | ChanKey::Axis(_) => false,
            })
            .collect()
    }

    fn unit_of(&self, k: ChanKey) -> &str {
        match k {
            ChanKey::Analog(i) => self.osc.analog[i].unit.trim(),
            ChanKey::Computed(j) => self.computed[j].unit.trim(),
            ChanKey::Digital(_) | ChanKey::Axis(_) => "",
        }
    }

    /// The enable rule of «Сумістити канали»: over the selected visible channels — a
    /// digital one, an empty unit or a pasted one refuses — at least two,
    /// all with the first one's unit; formula channels take part.
    pub fn can_combine(&self) -> bool {
        let mut unit: Option<&str> = None;
        let mut ok = false;
        for &k in &self.selection {
            let visible = match k {
                ChanKey::Analog(i) => self.chans.get(i).is_some_and(|c| c.visible),
                ChanKey::Computed(j) => self.computed.get(j).is_some_and(|c| c.visible),
                ChanKey::Digital(d) => self.digital_visible.get(d).copied().unwrap_or(true),
                // A selected time axis takes no part.
                ChanKey::Axis(_) => false,
            };
            if !visible {
                continue;
            }
            let u = self.unit_of(k);
            if matches!(k, ChanKey::Digital(_)) || u.is_empty() || matches!(k, ChanKey::Computed(j) if self.computed[j].formula == crate::merge_ui::PENDING) {
                return false;
            }
            match unit {
                None => unit = Some(u),
                Some(f) if f == u => ok = true,
                Some(_) => return false,
            }
        }
        ok
    }

    /// A channel's rate as the combine compares it: its own rate when
    /// non-zero, else the record's integer rate.
    fn rate_of(&self, k: ChanKey) -> f64 {
        let own = match k {
            ChanKey::Analog(i) => self.osc.analog[i].own_rate,
            ChanKey::Computed(j) => self.computed[j].own_rate,
            ChanKey::Digital(_) | ChanKey::Axis(_) => 0.0,
        };
        if own != 0.0 {
            own
        } else {
            self.osc.int_rate_hz()
        }
    }

    /// The scale the lane painters apply to a channel with an own rate:
    /// the record's integer rate ÷ the channel's
    /// own, 1 without one. A pasted lane has its own model.
    pub fn lane_ratio(&self, k: ChanKey) -> f64 {
        let own = match k {
            ChanKey::Analog(i) => self.osc.analog.get(i).map_or(0.0, |c| c.own_rate),
            ChanKey::Computed(j) => self.computed.get(j).map_or(0.0, |c| c.own_rate),
            ChanKey::Digital(i) => self.osc.digital.get(i).map_or(0.0, |c| c.own_rate),
            ChanKey::Axis(_) => 0.0,
        };
        crate::oscgeom::lane_ratio(self.osc.int_rate_hz(), own)
    }

    /// The combine's rate test: the directly selected visible analog channels
    /// (formula channels too) have exactly the same rate.
    pub fn combine_rates_match(&self) -> bool {
        let mut rates = self.selected_visible_kind0().into_iter().map(|k| self.rate_of(k));
        rates.next().is_none_or(|first| rates.all(|r| r == first))
    }

    /// «Сумістити канали»: one new group of the selection (and the
    /// groups it touches); members lose their vertical zoom and switch to
    /// instantaneous values. `false` when the rates differ (`msg-combine-rates`:
    /// nothing changed, no group dissolved).
    pub fn combine_selected(&mut self) -> bool {
        if !self.can_combine() {
            return true;
        }
        if !self.combine_rates_match() {
            return false;
        }
        let members = self.with_groups(&self.selected_visible_kind0());
        let whole = self.group_of(members[0]).filter(|&g| members.iter().all(|&k| self.group_of(k) == Some(g)));
        // The old groups are dissolved first. (The channels of one combined lane are that lane already.)
        if whole.is_none() {
            self.dissolve_groups(&members);
            self.make_group(&members);
        }
        for &k in &members {
            self.set_window_of(k, None);
        }
        self.set_mode_selected(ValueMode::Instant);
        true
    }

    /// [`Doc::combine_selected`] as one step of the history, with all it changes (#556).
    pub(crate) fn combine_step(&mut self) -> bool {
        let mut done = true;
        self.lane_step(|d| done = d.combine_selected());
        done
    }

    /// The channels `members`, in no group, become one.
    pub(crate) fn make_group(&mut self, members: &[ChanKey]) {
        let g = self.next_group;
        self.next_group += 1;
        for &k in members {
            self.set_group(k, Some(g));
        }
        let names = members.iter().map(|&k| self.member_name(k)).collect();
        self.group_names.insert(g, names);
    }

    /// The combined lanes once an undo or a redo has put channels into them: each has two channels or more and the names of
    /// them all; `broken` are none any more.
    pub(crate) fn settle_groups(&mut self, broken: &BTreeSet<u32>) {
        let mut of: std::collections::BTreeMap<u32, Vec<ChanKey>> = Default::default();
        for k in self.kind0_keys().collect::<Vec<_>>() {
            if let Some(g) = self.group_of(k) {
                of.entry(g).or_default().push(k);
            }
        }
        self.group_names.retain(|g, _| of.contains_key(g));
        for (g, members) in of {
            if members.len() < 2 || broken.contains(&g) {
                self.group_names.remove(&g);
                members.into_iter().for_each(|k| self.set_group(k, None));
                continue;
            }
            // (A name more is a formula deleted since the last evaluation, by which the next one tells.)
            let names: Vec<Vec<u8>> = members.iter().map(|&k| self.member_name(k)).collect();
            if !self.group_names.get(&g).is_some_and(|had| names.iter().all(|n| had.contains(n))) {
                self.group_names.insert(g, names);
            }
        }
    }

    /// The enable rule of «Роз’єднати канали»: some selected visible channel is in a group.
    pub fn can_split(&self) -> bool {
        self.selected_visible_kind0().iter().any(|&k| self.group_of(k).is_some())
    }

    /// Whether «Роз’єднати канали» stands in the menu, not «Сумістити канали»: the selected channels cannot be combined, or are
    /// one combined lane already.
    pub fn split_offered(&self) -> bool {
        let groups: BTreeSet<Option<u32>> = self.selected_visible_kind0().into_iter().map(|k| self.group_of(k)).collect();
        self.can_split() && (groups.len() == 1 || !self.can_combine())
    }

    /// The channel «Перейменувати…» is for: the one selected, of a combined lane the first. `None` with more of them.
    pub fn rename_target(&self) -> Option<ChanKey> {
        let selected: Vec<ChanKey> = self.selection.iter().copied().filter(|k| k.is_channel()).collect();
        match selected[..] {
            [] => None,
            [k] => Some(k),
            _ => crate::lanes::lane_layout(self).into_iter().find(|r| selected.iter().all(|&k| r.has(k))).map(|r| r.key),
        }
    }

    /// «Роз’єднати канали»: dissolve every group a selected visible
    /// channel belongs to.
    pub fn split_selected(&mut self) {
        let sel = self.selected_visible_kind0();
        self.dissolve_groups(&sel);
    }

    /// The colour «Колір графіка…» starts from: the first selected
    /// record in vector order, a digital one too. A discrete channel starts from the colour its bar shows (#409:
    /// grey unless it has a curve colour), not from the colour table's entry for its place.
    pub fn first_selected_color(&self) -> Option<eframe::egui::Color32> {
        crate::chandlg::rows(self).into_iter().find(|k| self.selection.contains(k)).map(|k| self.curve_color_of(k))
    }

    /// The colour a channel's curve is drawn in, its automatic colour included: a discrete channel's bar colour
    /// ([`Doc::bar_color_of`]), any other channel's own colour ([`Doc::color_of`]). The «Канали» dialog's curve-colour
    /// cell shows it and the colour dialog starts from it.
    pub fn curve_color_of(&self, k: ChanKey) -> eframe::egui::Color32 {
        if crate::chandlg::digital_row(self, k) { self.bar_color_of(k) } else { self.color_of(k) }
    }

    /// The plot-colour dialog's OK: every selected record, digital ones too, gets
    /// the colour as its own (its custom-colour mark set).
    pub fn set_color_selected(&mut self, col: eframe::egui::Color32) {
        for k in self.selection.clone() {
            self.set_color_of(k, col);
        }
    }

    /// One channel's curve colour as its own (its custom-colour mark set); a discrete channel's is its bar colour.
    /// The menu's OK does this for each selected channel, the «Канали» dialog's curve-colour cell for its own one. The
    /// colour the channel already shows changes nothing: an automatic colour stays automatic (it keeps following the
    /// channel's place), and nothing new goes into the `.set` (#469).
    pub fn set_color_of(&mut self, k: ChanKey, col: eframe::egui::Color32) {
        let exists = match k {
            ChanKey::Analog(i) => i < self.chans.len(),
            ChanKey::Computed(j) => j < self.computed.len(),
            ChanKey::Digital(i) => i < self.osc.digital.len(),
            ChanKey::Axis(_) => false,
        };
        if !exists || self.curve_color_of(k) == col {
            return;
        }
        match k {
            ChanKey::Analog(i) => (self.chans[i].color, self.chans[i].custom_color) = (col, true),
            ChanKey::Computed(j) => (self.computed[j].color, self.computed[j].custom_color) = (col, true),
            ChanKey::Digital(i) => self.dig_mut(i).color = Some(col),
            ChanKey::Axis(_) => {}
        }
    }

    /// A record's colour.
    pub fn color_of(&self, k: ChanKey) -> eframe::egui::Color32 {
        match k {
            ChanKey::Analog(i) => self.chans[i].color,
            ChanKey::Computed(j) => self.computed[j].color,
            ChanKey::Digital(i) => self.dig(i).color.unwrap_or_else(|| {
                let place = self.colour_rows().position(|r| r == k);
                place.map_or(eframe::egui::Color32::BLACK, crate::app::table_color)
            }),
            ChanKey::Axis(_) => crate::app::NAME_COLOR,
        }
    }

    /// The channels whose places give the colours: a copy has its original's and changes no others'.
    pub(crate) fn colour_rows(&self) -> impl Iterator<Item = ChanKey> + '_ {
        crate::chandlg::rows(self).into_iter().filter(|&k| !matches!(k, ChanKey::Computed(j) if self.computed[j].is_copy()) && !self.copied(k))
    }

    /// The colours without a custom one follow the records' current names (#609) and places
    /// (the place is read at every call): the phase /
    /// name class for an analog-kind record, else the table by place mod
    /// 10 — a pasted digital lane is kind 1, never classed.
    /// The list of the channels to correct by, which has the computed ones' names, follows them too.
    pub fn recolor(&mut self) {
        for e in &mut self.osc.extra_freq {
            if let Some(c) = self.computed.get(e.id).filter(|c| c.name != e.name) {
                e.name.clone_from(&c.name);
            }
        }
        for (place, k) in self.colour_rows().enumerate().collect::<Vec<_>>() {
            match k {
                ChanKey::Analog(i) if !self.chans[i].custom_color => {
                    let a = &self.osc.analog[i];
                    self.chans[i].color = crate::app::channel_color(&a.id, &a.phase, place);
                }
                ChanKey::Computed(j) if !self.computed[j].custom_color => {
                    let color = match self.pending_of(j).map(|p| &p.pasted.channel) {
                        Some(Err(_)) => crate::app::table_color(place),
                        Some(Ok(a)) => crate::app::channel_color(&self.computed[j].name, &a.phase, place),
                        None => crate::app::channel_color(&self.computed[j].name, "", place),
                    };
                    // (Reached mutably only for a change, which forgets its range, #665.)
                    if self.computed[j].color != color {
                        self.computed[j].color = color;
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::demo_app;
    use crate::app::ChanKey::{Analog, Digital};

    const ROWS: [ChanKey; 4] = [Analog(0), Analog(1), Analog(2), Digital(0)];

    fn click(sel: &mut BTreeSet<ChanKey>, anchor: &mut Option<ChanKey>, hit: ChanKey, how: SelClick) {
        select_click(sel, anchor, &ROWS, hit, how);
    }

    #[test]
    fn plain_click_selects_only_that_row() {
        let (mut sel, mut anchor) = (BTreeSet::from([Analog(0), Analog(2)]), None);
        click(&mut sel, &mut anchor, Analog(1), SelClick::Plain);
        assert_eq!(sel, BTreeSet::from([Analog(1)]));
        assert_eq!(anchor, Some(Analog(1)));
    }

    #[test]
    fn ctrl_click_toggles_and_shift_click_selects_the_range() {
        let (mut sel, mut anchor) = (BTreeSet::new(), None);
        click(&mut sel, &mut anchor, Analog(0), SelClick::Plain);
        click(&mut sel, &mut anchor, Analog(2), SelClick::Ctrl);
        assert_eq!(sel, BTreeSet::from([Analog(0), Analog(2)]));
        click(&mut sel, &mut anchor, Analog(2), SelClick::Ctrl);
        assert_eq!(sel, BTreeSet::from([Analog(0)]));
        // Deselecting does not move the anchor (it is set only when a row
        // becomes selected), so the range starts at Analog(2).
        click(&mut sel, &mut anchor, Digital(0), SelClick::Shift);
        assert_eq!(sel, BTreeSet::from([Analog(2), Digital(0)]));
        click(&mut sel, &mut anchor, Analog(0), SelClick::Plain);
        click(&mut sel, &mut anchor, Digital(0), SelClick::Shift);
        assert_eq!(sel, BTreeSet::from(ROWS));
    }

    /// Without a row to range from (none clicked yet, the anchor hidden since, or no longer a lane's first channel) Shift
    /// selects the row clicked, as a plain click, and the next range starts there; Ctrl+Shift adds it. A time axis' row too.
    #[test]
    fn shift_click_without_an_anchor_selects_the_row_and_starts_the_range() {
        let x = ChanKey::Axis(1);
        let order = [Analog(0), Analog(1), x, Digital(0)];
        let mut failed = Vec::new();
        for none in [None, Some(Analog(2))] {
            for hit in [Analog(1), x] {
                let (mut sel, mut anchor) = (BTreeSet::from([Analog(0)]), none);
                select_click(&mut sel, &mut anchor, &order, hit, SelClick::Shift);
                if (&sel, anchor) != (&BTreeSet::from([hit]), Some(hit)) {
                    failed.push((SelClick::Shift, none, hit, sel.clone(), anchor));
                }
                let (mut sel, mut anchor) = (BTreeSet::from([Analog(0)]), none);
                select_click(&mut sel, &mut anchor, &order, hit, SelClick::CtrlShift);
                if (&sel, anchor) != (&BTreeSet::from([Analog(0), hit]), Some(hit)) {
                    failed.push((SelClick::CtrlShift, none, hit, sel.clone(), anchor));
                }
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
        let (mut sel, mut anchor) = (BTreeSet::new(), None);
        select_click(&mut sel, &mut anchor, &order, Analog(1), SelClick::Shift);
        select_click(&mut sel, &mut anchor, &order, Digital(0), SelClick::Shift);
        assert_eq!(sel, BTreeSet::from([Analog(1), x, Digital(0)]));
        assert_eq!(anchor, Some(Analog(1)));
    }

    #[test]
    fn right_click_selects_first_but_keeps_a_selection_it_lands_in() {
        let (mut sel, mut anchor) = (BTreeSet::from([Analog(0), Analog(1)]), None);
        click(&mut sel, &mut anchor, Analog(1), SelClick::Right);
        assert_eq!(sel, BTreeSet::from([Analog(0), Analog(1)]), "inside the selection: kept");
        click(&mut sel, &mut anchor, Analog(2), SelClick::Right);
        assert_eq!(sel, BTreeSet::from([Analog(2)]), "outside: only the clicked row");
    }

    /// The combine with a formula channel: it joins the group of a
    /// file channel of the same unit; the curves are drawn in the member
    /// names' byte order; a member name that no longer
    /// resolves dissolves the whole group at the next evaluation.
    /// With only formula channels selected «Відображати у відліках АЦП»
    /// is enabled and unchecked, and a click changes nothing.
    #[test]
    fn the_adc_item_with_only_formula_channels() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.computed.push(crate::app::Computed::new("A0".into(), "1".into(), vec![0.0; d.osc.time.len()].into(), eframe::egui::Color32::RED));
        let j = d.computed.len() - 1;
        d.selection = BTreeSet::from([ChanKey::Computed(j)]);
        assert_eq!(d.flag_state(ChanFlag::Adc), ItemState { enabled: true, checked: false });
        let before = d.chans.iter().map(|c| c.adc_counts).collect::<Vec<_>>();
        d.toggle_flag_selected(ChanFlag::Adc);
        assert_eq!(d.chans.iter().map(|c| c.adc_counts).collect::<Vec<_>>(), before);
        assert_eq!(d.flag_state(ChanFlag::Adc), ItemState { enabled: true, checked: false });
    }

    #[test]
    fn formula_channels_join_groups() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let unit = d.osc.analog[0].unit.clone();
        let mut c = crate::app::Computed::new("A0".into(), "1".into(), vec![0.0; d.osc.time.len()].into(), eframe::egui::Color32::RED);
        c.unit = unit.clone();
        d.computed.push(c);
        let j = d.computed.len() - 1;
        d.selection = BTreeSet::from([Analog(0), ChanKey::Computed(j)]);
        assert!(d.can_combine());
        d.computed[j].unit = String::new();
        assert!(!d.can_combine(), "an empty unit refuses");
        d.computed[j].unit = unit;
        d.selection.insert(Digital(0));
        assert!(!d.can_combine(), "a visible digital one refuses");
        d.selection.remove(&Digital(0));
        d.combine_selected();
        assert!(d.group_of(Analog(0)).is_some() && d.group_of(Analog(0)) == d.group_of(ChanKey::Computed(j)));
        let rows = crate::lanes::lane_layout(d);
        let row = rows.iter().find(|r| r.key == Analog(0)).unwrap();
        assert_eq!(row.members, [Analog(0), ChanKey::Computed(j)], "one lane, the stats in channel order");
        assert!(!rows.iter().any(|r| r.key == ChanKey::Computed(j)));
        // "A0" sorts before the file name when that starts with a later byte.
        let file = d.member_name(Analog(0));
        let want = if file.as_slice() < b"A0".as_slice() { [Analog(0), ChanKey::Computed(j)] } else { [ChanKey::Computed(j), Analog(0)] };
        assert_eq!(d.group_paint_order(&row.members), want);
        // Renaming the formula member: the group survives until a formula
        // evaluation, then goes whole.
        d.computed[j].name = "B0".into();
        assert!(d.group_of(Analog(0)).is_some());
        d.prune_groups();
        assert_eq!((d.group_of(Analog(0)), d.group_of(ChanKey::Computed(j))), (None, None));
        assert!(d.group_names.is_empty());
    }

    /// A colour without a custom one follows the record's place;
    /// The plot-colour dialog sets custom colours on every selected record, digital too.
    #[test]
    fn colours_follow_the_place_until_set() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let n = d.osc.time.len();
        for name in ["P", "Q"] {
            d.computed.push(crate::app::Computed::new(name.into(), "1".into(), vec![0.0; n].into(), eframe::egui::Color32::RED));
        }
        d.channels_changed();
        let place = |d: &Doc, k| crate::chandlg::rows(d).iter().position(|&r| r == k).unwrap();
        let (p, q) = (d.computed.len() - 2, d.computed.len() - 1);
        assert_eq!(d.computed[q].color, crate::app::table_color(place(d, ChanKey::Computed(q))));
        assert_ne!(d.computed[p].color, d.computed[q].color, "two places, two colours");
        let dig = d.color_of(Digital(0));
        assert_eq!(dig, crate::app::table_color(place(d, Digital(0))));
        // A custom colour sticks when the places move.
        let blue = eframe::egui::Color32::from_rgb(1, 2, 3);
        d.selection = BTreeSet::from([ChanKey::Computed(q), Digital(0)]);
        assert_eq!(d.first_selected_color(), Some(d.computed[q].color), "the first in vector order");
        d.set_color_selected(blue);
        assert!(d.removing_channels(|d| { d.computed.remove(p); }));
        let q = q - 1;
        assert_eq!((d.computed[q].color, d.color_of(Digital(0))), (blue, blue));
    }

    /// The circle flag ends in the refresh-all, whose circle
    /// sweep keeps only Ohm / VA channels: a W one ticked leaves at once.
    #[test]
    fn the_circle_flag_is_swept_by_the_refresh() {
        let mut app = demo_app();
        for (unit, kept) in [("W", false), ("Ohm", true)] {
            let d = app.active_doc_mut().unwrap();
            d.osc.analog[0].unit = unit.into();
            d.chans[0].on_circle = false;
            d.selection = BTreeSet::from([Analog(0)]);
            app.dispatch(crate::app::Command::ToggleFlag(ChanFlag::OnCircle));
            assert_eq!(app.active_doc().unwrap().chans[0].on_circle, kept, "{unit}");
        }
    }

    #[test]
    fn ansi_case_fold() {
        let b = |t: &str| fvb_core::comtrade::encode_text(t, fvb_core::comtrade::Encoding::Cp1251);
        assert_eq!(crate::setfile::ansi_fold(&b("UaЁЖ")), b("uaёж"));
        assert_eq!(crate::setfile::ansi_fold(&b("ЄІЇҐЎЈЅЂЃЉЊЌЋЏ")), b("єіїґўјѕђѓљњќћџ"), "every 1251 pair");
    }

    /// The vector / circle flags' enable rule: a selected channel of the wrong
    /// unit disables the diagram flag.
    #[test]
    fn diagram_flags_follow_the_unit_rules() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.selection = BTreeSet::from([Analog(0)]);
        for (unit, vector, circle) in [("A", true, false), ("Hz", false, false), ("Ohm", false, true), ("var", false, true), ("", true, false)] {
            d.osc.analog[0].unit = unit.into();
            assert_eq!(d.flag_state(ChanFlag::OnVector).enabled, vector, "vector, unit {unit:?}");
            assert_eq!(d.flag_state(ChanFlag::OnCircle).enabled, circle, "circle, unit {unit:?}");
            assert!(d.flag_state(ChanFlag::OnFreq).enabled);
        }
        d.osc.analog[0].unit = "Hz".into();
        let before = d.chans[0].on_vector;
        d.toggle_flag_selected(ChanFlag::OnVector);
        assert_eq!(d.chans[0].on_vector, before, "a disabled item does nothing");
    }

    #[test]
    fn ctrl_shift_click_adds_the_range() {
        let (mut sel, mut anchor) = (BTreeSet::new(), None);
        click(&mut sel, &mut anchor, Analog(0), SelClick::Plain);
        click(&mut sel, &mut anchor, Digital(0), SelClick::Ctrl);
        anchor = Some(Analog(0));
        click(&mut sel, &mut anchor, Analog(2), SelClick::CtrlShift);
        assert_eq!(sel, BTreeSet::from([Analog(0), Analog(1), Analog(2), Digital(0)]), "the range added, Digital(0) kept");
    }
}
