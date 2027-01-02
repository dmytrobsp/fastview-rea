//! The lane commands the new ribbon calls (design `docs/design/2026-12-09-castor-layout.md` §2.1, §3.1, §3.2):
//! -A / -D / -C (hide or show the analog lanes, the discrete ones, the lanes that never change), the per-lane height
//! factors the vertical zoom buttons set on the selected lanes, the colour and the format of a channel's name, and the
//! one place the discrete row's height comes from. No drawing here.

use crate::app::{App, ChanKey, Command, Doc, NamePart, NameStyle, BAR_COLOR, NAME_COLOR};
use crate::chansel::ItemState;
use eframe::egui::Color32;

/// What a hide button works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideKind {
    /// -A: every analog lane (record, computed and group channels; not pending pasted lanes).
    Analog,
    /// -D: every discrete lane.
    Digital,
    /// -C: every lane whose displayed samples never change.
    Unchanged,
}

/// The lanes a hide button hid and, for -A / -D, the visibility of its lanes right after the press: the next press
/// shows exactly the remembered lanes while the visibility is still as the press left it, and every lane of the
/// kind once something else (the channels dialog, «Приховати», a formula) changed it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HideMemo {
    analog: Option<Remembered>,
    digital: Option<Remembered>,
    pub(crate) unchanged: Vec<ChanKey>,
}

impl HideMemo {
    /// With the lanes where `to` says they are; those that are nowhere are forgotten.
    pub(crate) fn moved(&self, to: &dyn Fn(ChanKey) -> Option<ChanKey>) -> HideMemo {
        let lanes = |v: &[ChanKey]| v.iter().filter_map(|&k| to(k)).collect::<Vec<_>>();
        let kind = |r: &Option<Remembered>| r.as_ref().map(|r| Remembered { hid: lanes(&r.hid), after: r.after.clone() });
        HideMemo { analog: kind(&self.analog), digital: kind(&self.digital), unchanged: lanes(&self.unchanged) }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Remembered {
    hid: Vec<ChanKey>,
    after: Vec<bool>,
}

/// Does a series never change? Finite samples only: every one equals the first finite one (NaN and the infinities
/// are ignored; a series without a finite sample counts as unchanging).
pub fn series_unchanging(values: impl Iterator<Item = f64>) -> bool {
    let mut first: Option<f64> = None;
    for v in values.filter(|v| v.is_finite()) {
        match first {
            None => first = Some(v),
            Some(f) if f != v => return false,
            Some(_) => {}
        }
    }
    true
}

impl Doc {
    /// The lanes of a kind, visible or not: -A takes the record's analog channels and the computed ones (not the
    /// pending pasted lanes), -D the discrete channels. -C has no fixed set (see [`Doc::unchanging_lanes`]).
    pub fn lanes_of(&self, kind: HideKind) -> Vec<ChanKey> {
        match kind {
            HideKind::Analog => (0..self.chans.len())
                .map(ChanKey::Analog)
                .chain((0..self.computed.len()).filter(|&j| self.computed[j].formula != crate::merge_ui::PENDING).map(ChanKey::Computed))
                .collect(),
            HideKind::Digital => (0..self.osc.digital.len()).map(ChanKey::Digital).collect(),
            HideKind::Unchanged => {
                let mut v = self.lanes_of(HideKind::Analog);
                v.extend(self.lanes_of(HideKind::Digital));
                v
            }
        }
    }

    pub fn lane_visible(&self, k: ChanKey) -> bool {
        match k {
            ChanKey::Analog(i) => self.chans.get(i).is_some_and(|c| c.visible),
            ChanKey::Computed(j) => self.computed.get(j).is_some_and(|c| c.visible),
            ChanKey::Digital(i) => self.digital_visible.get(i).copied().unwrap_or(true),
            ChanKey::Axis(id) => self.axis(id).is_some_and(|a| a.visible),
        }
    }

    /// The channels dialog's visibility flag of a lane; a hidden lane leaves the selection.
    pub(crate) fn set_lane_visible(&mut self, k: ChanKey, on: bool) {
        match k {
            ChanKey::Analog(i) => {
                if let Some(c) = self.chans.get_mut(i) {
                    c.visible = on;
                }
            }
            ChanKey::Computed(j) => {
                if let Some(c) = self.computed.get_mut(j) {
                    c.visible = on;
                }
            }
            ChanKey::Digital(i) => {
                if let Some(v) = self.digital_visible.get_mut(i) {
                    *v = on;
                }
            }
            // The buttons' lanes are channels.
            ChanKey::Axis(_) => return,
        }
        if !on {
            self.deselect(k);
        }
    }

    fn visibility_of(&self, kind: HideKind) -> Vec<bool> {
        self.lanes_of(kind).into_iter().map(|k| self.lane_visible(k)).collect()
    }

    fn memo_of(&self, kind: HideKind) -> Option<&Remembered> {
        match kind {
            HideKind::Analog => self.hide_memo.analog.as_ref(),
            HideKind::Digital => self.hide_memo.digital.as_ref(),
            HideKind::Unchanged => None,
        }
    }

    fn set_memo(&mut self, kind: HideKind, m: Option<Remembered>) {
        match kind {
            HideKind::Analog => self.hide_memo.analog = m,
            HideKind::Digital => self.hide_memo.digital = m,
            HideKind::Unchanged => {}
        }
    }

    /// Can the button act: each needs a lane of its kind (-C: an analog lane, design §2).
    pub fn hide_enabled(&self, kind: HideKind) -> bool {
        match kind {
            HideKind::Analog => !self.lanes_of(kind).is_empty(),
            HideKind::Digital => !self.osc.digital.is_empty(),
            HideKind::Unchanged => !self.lanes_of(HideKind::Analog).is_empty(),
        }
    }

    /// -A / -D: checked while every lane of the kind is hidden (and there is one). -C: checked while the lanes it hid
    /// are remembered and still hidden.
    pub fn hide_checked(&self, kind: HideKind) -> bool {
        match kind {
            HideKind::Unchanged => !self.hide_memo.unchanged.is_empty() && self.hide_memo.unchanged.iter().all(|&k| !self.lane_visible(k)),
            _ => {
                let lanes = self.lanes_of(kind);
                !lanes.is_empty() && lanes.iter().all(|&k| !self.lane_visible(k))
            }
        }
    }

    /// The press of a hide button: show what it hid when it is checked, else hide.
    pub fn hide_toggle(&mut self, kind: HideKind) {
        if self.hide_checked(kind) {
            self.hide_restore(kind);
        } else {
            self.hide_set(kind, true);
        }
    }

    /// The unpress of a checked button: what it hid comes back, a lane hidden by other means stays hidden (when the
    /// visibility changed meanwhile the memory is stale and every lane of the kind is shown).
    fn hide_restore(&mut self, kind: HideKind) {
        if kind == HideKind::Unchanged {
            return self.hide_unchanged_set(false);
        }
        let now = self.visibility_of(kind);
        let back: Vec<ChanKey> = match self.memo_of(kind) {
            Some(m) if m.after == now => m.hid.clone(),
            _ => self.lanes_of(kind),
        };
        for k in back {
            self.set_lane_visible(k, true);
        }
        self.set_memo(kind, None);
    }

    /// Hide (`true`) or show every lane (`false`) of a button's kind; the old show / hide discrete buttons call
    /// it with a fixed direction (as before: show shows all, however they were hidden).
    pub fn hide_set(&mut self, kind: HideKind, hide: bool) {
        if kind == HideKind::Unchanged {
            return self.hide_unchanged_set(hide);
        }
        if hide {
            let hid: Vec<ChanKey> = self.lanes_of(kind).into_iter().filter(|&k| self.lane_visible(k)).collect();
            if hid.is_empty() {
                return;
            }
            for k in self.lanes_of(kind) {
                self.set_lane_visible(k, false);
            }
            let after = self.visibility_of(kind);
            self.set_memo(kind, Some(Remembered { hid, after }));
        } else {
            // Show: every lane of the kind, whatever hid it.
            for k in self.lanes_of(kind) {
                self.set_lane_visible(k, true);
            }
            self.set_memo(kind, None);
        }
    }

    /// -C's lanes: the visible lanes whose displayed samples never change. A discrete lane as it is today; an analog
    /// lane when its displayed series ([`crate::lanes::mode_raw`], the mode's own) is unchanging; a group only when
    /// every visible member is, and then all of them go.
    pub fn unchanging_lanes(&self) -> Vec<ChanKey> {
        let n = self.osc.sample_count();
        let unchanging = |k: ChanKey| -> bool {
            // (What it lacks is no change: the number that stands for the first samples is 0.)
            let (values, none) = (self.values_of(k), self.no_values_of(k));
            let there = |s: &usize| !none.at(*s);
            match k {
                // (Of one that is being worked out nothing is known yet.)
                _ if values.working() => false,
                ChanKey::Analog(_) => series_unchanging((0..n).filter(there).map(|s| values.at(s))),
                ChanKey::Computed(j) => series_unchanging((0..self.computed[j].samples.len()).filter(there).map(|s| values.at(s))),
                ChanKey::Digital(i) => {
                    let s = &self.osc.digital[i].samples;
                    s.iter().all(|&v| v == s.first().copied().unwrap_or(false))
                }
                ChanKey::Axis(_) => false,
            }
        };
        let visible: Vec<ChanKey> = self.lanes_of(HideKind::Unchanged).into_iter().filter(|&k| self.lane_visible(k)).collect();
        let mut groups: std::collections::BTreeMap<u32, bool> = std::collections::BTreeMap::new();
        let mut single = Vec::new();
        for &k in &visible {
            let u = unchanging(k);
            match self.group_of(k) {
                Some(g) => {
                    let e = groups.entry(g).or_insert(true);
                    *e &= u;
                }
                None if u => single.push(k),
                None => {}
            }
        }
        let mut out = single;
        out.extend(visible.into_iter().filter(|&k| self.group_of(k).is_some_and(|g| groups.get(&g) == Some(&true))));
        out.sort();
        out
    }

    fn hide_unchanged_set(&mut self, hide: bool) {
        if hide {
            let found = self.unchanging_lanes();
            for &k in &found {
                self.set_lane_visible(k, false);
            }
            self.hide_memo.unchanged = found;
        } else {
            for k in std::mem::take(&mut self.hide_memo.unchanged) {
                self.set_lane_visible(k, true);
            }
        }
    }

    // ---- per-lane height (design §2.1, 33 / 36) ----

    pub fn height_factor(&self, k: ChanKey) -> Option<f32> {
        match k {
            ChanKey::Analog(i) => self.chans.get(i)?.height,
            ChanKey::Computed(j) => self.computed.get(j)?.height,
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
    }

    pub(crate) fn set_height_factor(&mut self, k: ChanKey, f: Option<f32>) {
        match k {
            ChanKey::Analog(i) => {
                if let Some(c) = self.chans.get_mut(i) {
                    c.height = f;
                }
            }
            ChanKey::Computed(j) => {
                if let Some(c) = self.computed.get_mut(j) {
                    c.height = f;
                }
            }
            ChanKey::Digital(_) | ChanKey::Axis(_) => {}
        }
    }

    /// The height an analog lane has before the stat rows' minimum is applied: the document's height (`y_analog`,
    /// `View/YAnalogSize`), or the lane's own factor of it.
    pub fn lane_base_h(&self, owner: ChanKey) -> f32 {
        let y_analog = self.y_analog;
        match self.height_factor(owner) {
            Some(f) => (y_analog * f).round().clamp(LANE_H_MIN, LANE_H_MAX),
            None => y_analog,
        }
    }

    /// The selected analog lanes (visible, not pending): each as its members, the owner first.
    pub fn selected_lanes(&self) -> Vec<Vec<ChanKey>> {
        crate::lanes::lane_layout(self)
            .into_iter()
            .filter(|r| matches!(r.key, ChanKey::Analog(_)) || matches!(r.key, ChanKey::Computed(j) if !self.pending_digital(j)))
            .filter(|r| r.members.iter().any(|m| self.selection.contains(m)))
            .map(|r| r.members)
            .collect()
    }

    /// 33 / 36 on the selected lanes: each lane's height ×1.3 / ÷1.3 within the limits the document's height has.
    /// Returns whether a lane was selected (`false`: the caller changes the document's height).
    pub fn zoom_selected_lanes(&mut self, grow: bool) -> bool {
        let lanes = self.selected_lanes();
        if lanes.is_empty() {
            return false;
        }
        let y_analog = self.y_analog;
        for members in lanes {
            let h = self.lane_base_h(members[0]);
            let new = crate::oscgeom::lane_zoom(h, grow);
            if new != h {
                let f = (y_analog > 0.0).then(|| new / y_analog).filter(|f| (f - 1.0).abs() > 1e-6);
                for m in members {
                    self.set_height_factor(m, f);
                }
            }
        }
        true
    }

    /// Can a vertical zoom step act on the selected lanes? `None`: no lane is selected, the document's height decides.
    pub fn zoom_selected_enabled(&self) -> Option<[bool; 2]> {
        let lanes = self.selected_lanes();
        if lanes.is_empty() {
            return None;
        }
        let hs: Vec<i32> = lanes.iter().map(|m| self.lane_base_h(m[0]).round() as i32).collect();
        Some([hs.iter().any(|&h| h < 500), hs.iter().any(|&h| h > 70)])
    }

    /// «Повернути до початкового розміру»'s share: the selected lanes (and their groups) follow the document's height (`YAnalogSize`) again.
    pub fn clear_selected_heights(&mut self) {
        let sel: Vec<ChanKey> = self.selection.iter().copied().filter(|k| matches!(k, ChanKey::Analog(_) | ChanKey::Computed(_))).collect();
        for k in self.with_groups(&sel) {
            self.set_height_factor(k, None);
        }
    }

    // ---- the colour of a name (§3.1) ----

    /// The colour a channel's name is drawn in: its own, else [`NAME_COLOR`].
    pub fn name_color_of(&self, k: ChanKey) -> Color32 {
        let own = match k {
            ChanKey::Analog(i) => self.chans.get(i).and_then(|c| c.name_color),
            ChanKey::Computed(j) => self.computed.get(j).and_then(|c| c.name_color),
            ChanKey::Digital(i) => self.dig(i).name_color,
            ChanKey::Axis(_) => None,
        };
        own.unwrap_or(NAME_COLOR)
    }

    /// The colour of a discrete channel's bar (#409): the colour the curve-colour command gave it, else [`BAR_COLOR`]
    /// (grey). A pasted discrete channel (a computed one) has its own custom colour the same way.
    pub fn bar_color_of(&self, k: ChanKey) -> Color32 {
        match k {
            ChanKey::Digital(i) => self.dig(i).color,
            ChanKey::Computed(j) => self.computed.get(j).filter(|c| c.custom_color).map(|c| c.color),
            ChanKey::Analog(_) | ChanKey::Axis(_) => None,
        }
        .unwrap_or(BAR_COLOR)
    }

    /// The name colour the dialog starts from: the first selected channel's (in the dialog's row order).
    pub fn first_selected_name_color(&self) -> Option<Color32> {
        crate::chandlg::rows(self).into_iter().find(|k| self.selection.contains(k)).map(|k| self.name_color_of(k))
    }

    /// The colour dialog's OK for the names: every selected channel, digital ones too.
    pub fn set_name_color_selected(&mut self, col: Color32) {
        for k in self.selection.clone() {
            self.set_name_color_of(k, col);
        }
    }

    /// One channel's name colour (the «Канали» dialog's name-colour cell; the menu's OK for each selected channel). A
    /// name in the default colour that is given that same colour keeps having none of its own (no change).
    pub fn set_name_color_of(&mut self, k: ChanKey, col: Color32) {
        if self.name_color_of(k) == col {
            return;
        }
        match k {
            ChanKey::Analog(i) => {
                if let Some(c) = self.chans.get_mut(i) {
                    c.name_color = Some(col);
                }
            }
            ChanKey::Computed(j) => {
                if let Some(c) = self.computed.get_mut(j) {
                    c.name_color = Some(col);
                }
            }
            ChanKey::Digital(i) => {
                if i < self.osc.digital.len() {
                    self.dig_mut(i).name_color = Some(col);
                }
            }
            ChanKey::Axis(_) => {}
        }
    }

    /// Every colour the colour dialog can change, as shown: each channel's curve colour (a discrete one's bar too) and its
    /// name colour.
    #[cfg(test)]
    pub fn colour_state(&self) -> Vec<(Color32, Color32, Color32)> {
        crate::chandlg::rows(self).into_iter().map(|k| (self.color_of(k), self.bar_color_of(k), self.name_color_of(k))).collect()
    }
}

impl Doc {
    // ---- the format of a name (#453) ----

    /// The format a channel's name is drawn in (plain unless set).
    pub fn name_style_of(&self, k: ChanKey) -> NameStyle {
        match k {
            ChanKey::Analog(i) => self.chans.get(i).map(|c| c.name_style),
            ChanKey::Computed(j) => self.computed.get(j).map(|c| c.name_style),
            ChanKey::Digital(i) => (i < self.osc.digital.len()).then(|| self.dig(i).name_style),
            // An axis' name is always bold.
            ChanKey::Axis(_) => Some(NameStyle { bold: true, ..NameStyle::default() }),
        }
        .unwrap_or_default()
    }

    /// Set one part of a channel's name format; whether it changed.
    pub fn set_name_part(&mut self, k: ChanKey, part: NamePart, on: bool) -> bool {
        let style = match k {
            ChanKey::Analog(i) => self.chans.get_mut(i).map(|c| &mut c.name_style),
            ChanKey::Computed(j) => self.computed.get_mut(j).map(|c| &mut c.name_style),
            ChanKey::Digital(i) => (i < self.osc.digital.len()).then(|| &mut self.dig_mut(i).name_style),
            ChanKey::Axis(_) => None,
        };
        match style {
            Some(s) if s.get(part) != on => {
                s.set(part, on);
                true
            }
            _ => false,
        }
    }

    /// A toggle of the «Назва» submenu over the selection: enabled with a channel selected, checked when every
    /// selected channel's name has the part.
    pub fn name_part_state(&self, part: NamePart) -> ItemState {
        let any = self.channel_selected();
        ItemState { enabled: any, checked: any && self.selection.iter().filter(|k| k.is_channel()).all(|&k| self.name_style_of(k).get(part)) }
    }

    /// The toggle's click: the part goes off on every selected channel when all of them have it, else on on all of
    /// them. Whether anything changed.
    pub fn toggle_name_part_selected(&mut self, part: NamePart) -> bool {
        let on = !self.name_part_state(part).checked;
        let mut changed = false;
        for k in self.selection.clone() {
            changed |= self.set_name_part(k, part, on);
        }
        changed
    }
}

impl App {
    /// «Назва» → bold / italic / underline on record `ai`'s selected channels: one undo step when something changes
    /// (a format change can be undone and redone; the `.set` change marks the record modified).
    pub fn toggle_name_part(&mut self, ai: usize, part: NamePart) {
        let Some(d) = self.docs.get_mut(ai) else { return };
        d.lane_step(|d| {
            d.toggle_name_part_selected(part);
        });
    }
}

/// The height of a discrete row at the current scale, and where its bar sits: the one place the hit tests, the
/// drawing and the print paging read them from (design §3.2): 24 at 100 %, scaled with the display and the channel-area scale.
pub fn digital_row_h() -> f32 {
    crate::dpi::zs(crate::oscgeom::DIGITAL_H)
}

/// The vertical middle of a discrete row whose top is `top`.
pub fn digital_mid(top: f32) -> f32 {
    top + (digital_row_h() / 2.0).floor()
}

/// The bar's vertical span `(top, bottom)` in a discrete row whose top is `top`: 12 px (at 100 %) around the middle.
pub fn digital_bar_span(top: f32) -> (f32, f32) {
    let (mid, half) = (digital_mid(top), crate::dpi::zs(6.0));
    (mid - half, mid + half)
}

impl App {
    /// The state of a command's button for the ribbon: checked and enabled (design §2: a button of a real function
    /// is disabled when it cannot act — no record, -A / -C without analog lanes, -D without discrete ones, the value
    /// modes and the per-channel flags without an analog selection).
    pub fn command_state(&self, c: &Command) -> ItemState {
        let Some(d) = self.active_doc() else { return ItemState { enabled: matches!(c, Command::Open | Command::Demo), checked: false } };
        let on = ItemState { enabled: true, checked: false };
        let analog_sel = !d.selected_analog().is_empty() || !d.selected_computed().is_empty();
        match c {
            Command::HideLanes(k) => ItemState { enabled: d.hide_enabled(*k), checked: d.hide_checked(*k) },
            Command::SetHidden(k, _) => ItemState { enabled: d.hide_enabled(*k), checked: false },
            Command::SetValueMode(m) => ItemState { enabled: analog_sel, checked: d.mode_state(*m).checked },
            Command::ToggleFlag(f) => ItemState { enabled: analog_sel, checked: d.flag_state(*f).checked },
            Command::StatsRow(k) => d.stats_row_state(*k),
            Command::ToggleVizir(k) => ItemState { enabled: true, checked: if *k < 3 { d.v_shown[*k] } else { d.hviz[*k - 3].shown } },
            Command::BindVisors => ItemState { enabled: true, checked: self.bind_visors },
            Command::RectZoom => ItemState { enabled: true, checked: self.drags.rect_zoom != crate::app::RectZoom::Off },
            Command::CommentMode(m) => ItemState { enabled: d.comments_allowed(), checked: d.comment_mode == *m },
            Command::ZoomX(grow) => {
                let [g, s] = d.zoom_x_enabled(self.client_width());
                ItemState { enabled: if *grow { g } else { s }, checked: false }
            }
            Command::ZoomY(grow) => {
                let [g, s, ..] = self.zoom_enabled();
                ItemState { enabled: if *grow { g } else { s }, checked: false }
            }
            Command::TogglePane(p) | Command::DiagramButton(p) => ItemState { enabled: true, checked: self.pane_checked(*p) },
            Command::SetPrimaryValues(p) => ItemState { enabled: !d.osc.analog.is_empty(), checked: d.primary_shown() == Some(*p) },
            // Without analog channels the sheet still adds a time axis (#357).
            Command::QuickAnalysis => ItemState { enabled: !d.osc.analog.is_empty() || !d.osc.digital.is_empty(), checked: false },
            Command::Copy => ItemState { enabled: d.can_copy(), checked: false },
            Command::Paste => ItemState { enabled: self.clip.available() && !crate::merge_ui::has_pending_paste(d), checked: false },
            Command::Undo => ItemState { enabled: !d.undo.is_empty(), checked: false },
            Command::Redo => ItemState { enabled: !d.redo.is_empty(), checked: false },
            _ => on,
        }
    }

    #[allow(dead_code)]
    pub fn is_checked(&self, c: &Command) -> bool {
        self.command_state(c).checked
    }

    #[allow(dead_code)]
    pub fn is_enabled(&self, c: &Command) -> bool {
        self.command_state(c).enabled
    }
}

/// The range the vertical zoom steps can reach from the document's height (`YAnalogSize`; 55 after ÷1.3 from 71, 650 after ×1.3 from
/// 499): a lane's own height stays inside it whatever factor and document height meet.
pub const LANE_H_MIN: f32 = 55.0;
pub const LANE_H_MAX: f32 = 650.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ChanKey, Command};
    use crate::testkit::{demo_app, key_input};
    use eframe::egui::{self, Color32};

    fn doc(app: &App) -> &Doc {
        app.active_doc().unwrap()
    }

    fn visible(app: &App, kind: HideKind) -> Vec<bool> {
        let d = doc(app);
        d.lanes_of(kind).into_iter().map(|k| d.lane_visible(k)).collect()
    }

    #[test]
    fn minus_a_hides_every_analog_lane_and_shows_exactly_them_again() {
        let mut app = demo_app();
        let na = doc(&app).osc.analog.len();
        assert!(na > 2);
        app.active_doc_mut().unwrap().chans[1].visible = false;
        app.active_doc_mut().unwrap().selection.extend([ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(0)]);
        let cmd = Command::HideLanes(HideKind::Analog);
        assert!(app.is_enabled(&cmd) && !app.is_checked(&cmd));
        app.dispatch(cmd.clone());
        assert!(visible(&app, HideKind::Analog).iter().all(|v| !v));
        assert!(app.is_checked(&cmd), "checked while every analog lane is hidden");
        assert_eq!(doc(&app).selection.iter().copied().collect::<Vec<_>>(), vec![ChanKey::Digital(0)], "hidden lanes leave the selection");
        assert!(doc(&app).digital_visible.iter().all(|&v| v), "discrete lanes are not touched");
        app.dispatch(cmd.clone());
        let v = visible(&app, HideKind::Analog);
        assert!(!v[1] && v.iter().enumerate().all(|(i, &x)| i == 1 || x), "exactly the lanes it hid");
        assert!(!app.is_checked(&cmd));
    }

    #[test]
    fn minus_a_forgets_its_memory_when_visibility_changed_by_other_means() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().chans[1].visible = false;
        app.dispatch(Command::HideLanes(HideKind::Analog));
        // A formula channel made by other means (hidden, so the button stays checked) changes the lanes.
        app.append_computed(&[("X".into(), "Ua+Ub".into())]).unwrap();
        app.active_doc_mut().unwrap().computed[0].visible = false;
        assert!(app.is_checked(&Command::HideLanes(HideKind::Analog)));
        app.dispatch(Command::HideLanes(HideKind::Analog));
        assert!(visible(&app, HideKind::Analog).iter().all(|&v| v), "then it shows all analog lanes, the one hidden before too");
    }

    #[test]
    fn minus_a_does_not_touch_pending_pasted_lanes() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let mut c = crate::app::Computed::new("p".into(), crate::merge_ui::PENDING.into(), vec![0.0; 4].into(), Color32::RED);
        c.visible = true;
        d.computed.push(c);
        let j = d.computed.len() - 1;
        assert!(!d.lanes_of(HideKind::Analog).contains(&ChanKey::Computed(j)));
        app.dispatch(Command::HideLanes(HideKind::Analog));
        assert!(doc(&app).computed[j].visible);
    }

    #[test]
    fn minus_a_takes_computed_channels_too() {
        let mut app = demo_app();
        app.append_computed(&[("X".into(), "Ua+Ub".into())]).unwrap();
        assert!(doc(&app).computed.iter().any(|c| c.visible));
        app.dispatch(Command::HideLanes(HideKind::Analog));
        assert!(doc(&app).computed.iter().all(|c| !c.visible));
        app.dispatch(Command::HideLanes(HideKind::Analog));
        assert!(doc(&app).computed.iter().all(|c| c.visible));
    }

    #[test]
    fn minus_d_toggles_the_discrete_lanes() {
        let mut app = demo_app();
        let cmd = Command::HideLanes(HideKind::Digital);
        assert!(app.is_enabled(&cmd));
        {
            let d = app.active_doc_mut().unwrap();
            while d.osc.digital.len() < 3 {
                let c = d.osc.digital[0].clone();
                d.osc.digital.push(c);
                d.digital_visible.push(true);
            }
        }
        app.active_doc_mut().unwrap().digital_visible[0] = false;
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Digital(1));
        app.dispatch(cmd.clone());
        assert!(visible(&app, HideKind::Digital).iter().all(|v| !v) && app.is_checked(&cmd));
        assert!(doc(&app).selection.is_empty());
        app.dispatch(cmd.clone());
        let v = visible(&app, HideKind::Digital);
        assert!(!v[0] && v[1..].iter().all(|&x| x));
    }

    #[test]
    fn buttons_are_disabled_when_they_cannot_act() {
        let app = App::new();
        for k in [HideKind::Analog, HideKind::Digital, HideKind::Unchanged] {
            assert!(!app.is_enabled(&Command::HideLanes(k)), "no record open");
        }
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.osc.digital.clear();
        d.digital_visible.clear();
        assert!(!app.is_enabled(&Command::HideLanes(HideKind::Digital)), "no discrete lanes");
        assert!(app.is_enabled(&Command::HideLanes(HideKind::Analog)));
        assert!(!app.is_enabled(&Command::SetValueMode(crate::app::ValueMode::Rms)), "no analog selection");
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        assert!(app.is_enabled(&Command::SetValueMode(crate::app::ValueMode::Rms)));
    }

    #[test]
    fn unchanging_series_cases() {
        assert!(series_unchanging([2.0, 2.0, 2.0].into_iter()));
        assert!(!series_unchanging([2.0, 2.0, 2.5].into_iter()));
        assert!(series_unchanging([f64::NAN, 2.0, f64::NAN, 2.0].into_iter()), "NaN ignored");
        assert!(series_unchanging([f64::NAN, f64::NAN].into_iter()), "all-NaN is unchanging");
        assert!(series_unchanging(std::iter::empty()));
        assert!(!series_unchanging([f64::NAN, 1.0, 1.5].into_iter()));
        assert!(series_unchanging([f64::INFINITY, 3.0].into_iter()), "infinite samples are not finite");
    }

    fn flatten(app: &mut App, i: usize) {
        let d = app.active_doc_mut().unwrap();
        let n = d.osc.analog[i].samples.len();
        d.osc.analog[i].samples = vec![1.25; n].into();
        d.recompute(false);
    }

    #[test]
    fn minus_c_hides_flat_analog_and_discrete_lanes_and_shows_them_again() {
        let mut app = demo_app();
        flatten(&mut app, 2);
        let cmd = Command::HideLanes(HideKind::Unchanged);
        let flat_digital: Vec<usize> = {
            let d = doc(&app);
            (0..d.osc.digital.len()).filter(|&i| d.osc.digital[i].samples.iter().all(|&v| v == d.osc.digital[i].samples[0])).collect()
        };
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(2));
        assert!(!app.is_checked(&cmd));
        app.dispatch(cmd.clone());
        let d = doc(&app);
        assert!(!d.chans[2].visible && d.chans[0].visible, "only the flat analog lane goes");
        for i in 0..d.osc.digital.len() {
            assert_eq!(!d.digital_visible[i], flat_digital.contains(&i));
        }
        assert!(d.selection.is_empty());
        assert!(app.is_checked(&cmd));
        app.dispatch(cmd.clone());
        let d = doc(&app);
        assert!(d.chans[2].visible && d.digital_visible.iter().all(|&v| v));
        assert!(!app.is_checked(&cmd));
    }

    #[test]
    fn minus_c_is_unchecked_once_a_hidden_lane_is_shown_by_other_means() {
        let mut app = demo_app();
        flatten(&mut app, 2);
        let cmd = Command::HideLanes(HideKind::Unchanged);
        app.dispatch(cmd.clone());
        assert!(app.is_checked(&cmd));
        app.active_doc_mut().unwrap().chans[2].visible = true;
        assert!(!app.is_checked(&cmd));
    }

    /// Removing a formula channel moves the computed indices behind it: the lanes -C remembers are forgotten
    /// instead of pointing at other lanes (final review, minor 6).
    #[test]
    fn minus_c_memory_is_dropped_when_channels_are_removed() {
        let mut app = demo_app();
        let cmd = Command::HideLanes(HideKind::Unchanged);
        {
            let d = app.active_doc_mut().unwrap();
            let n = d.osc.time.len();
            let wave: Vec<f64> = (0..n).map(|i| (i % 7) as f64).collect();
            d.computed.push(crate::app::Computed::new("P".into(), "1".into(), wave.into(), Color32::RED));
            d.computed.push(crate::app::Computed::new("Q".into(), "1".into(), vec![0.0; n].into(), Color32::BLUE));
            d.channels_changed();
        }
        app.dispatch(cmd.clone());
        assert!(doc(&app).hide_memo.unchanged.contains(&ChanKey::Computed(1)), "the constant formula lane is remembered");
        assert!(app.active_doc_mut().unwrap().removing_channels(|d| {
            d.computed.remove(0);
        }));
        assert!(doc(&app).hide_memo.unchanged.is_empty(), "the remembered indices moved: forgotten");
        assert!(!app.is_checked(&cmd));
    }

    #[test]
    fn minus_c_takes_a_group_only_when_every_member_is_flat() {
        let mut app = demo_app();
        flatten(&mut app, 2);
        {
            let d = app.active_doc_mut().unwrap();
            d.chans[2].group = Some(7);
            d.chans[3].group = Some(7);
        }
        assert!(!doc(&app).unchanging_lanes().contains(&ChanKey::Analog(2)), "a member changes: the group stays");
        flatten(&mut app, 3);
        let found = doc(&app).unchanging_lanes();
        assert!(found.contains(&ChanKey::Analog(2)) && found.contains(&ChanKey::Analog(3)));
    }

    fn lane_h(app: &App, i: usize) -> f32 {
        let rows = crate::lanes::lane_layout(doc(app));
        rows.iter().find(|r| r.key == ChanKey::Analog(i)).unwrap().h
    }

    #[test]
    fn zoom_y_with_a_selection_scales_only_the_selected_lanes() {
        let mut app = demo_app();
        let y = doc(&app).y_analog;
        let before: Vec<f32> = (0..4).map(|i| lane_h(&app, i)).collect();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(1));
        app.dispatch(Command::ZoomY(true));
        assert_eq!(doc(&app).y_analog, y, "the document's height stays");
        assert_eq!(lane_h(&app, 1), crate::oscgeom::lane_zoom(y, true));
        for i in [0, 2, 3] {
            assert_eq!(lane_h(&app, i), before[i]);
        }
        app.dispatch(Command::ZoomY(false));
        assert_eq!(lane_h(&app, 1), before[1], "back to the document's height");
        assert_eq!(doc(&app).height_factor(ChanKey::Analog(1)), None, "a factor of 1 is dropped");
    }

    #[test]
    fn zoom_y_without_a_selection_changes_the_documents_height_and_keeps_factors() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(1));
        app.dispatch(Command::ZoomY(true));
        let f = doc(&app).height_factor(ChanKey::Analog(1)).unwrap();
        app.active_doc_mut().unwrap().selection.clear();
        let y = doc(&app).y_analog;
        app.dispatch(Command::ZoomY(true));
        assert_eq!(doc(&app).y_analog, crate::oscgeom::lane_zoom(y, true));
        assert_eq!(doc(&app).height_factor(ChanKey::Analog(1)), Some(f));
    }

    #[test]
    fn a_selected_digital_lane_alone_leaves_the_documents_height_rule() {
        let mut app = demo_app();
        let y = doc(&app).y_analog;
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Digital(0));
        app.dispatch(Command::ZoomY(true));
        assert_eq!(doc(&app).y_analog, crate::oscgeom::lane_zoom(y, true));
    }

    #[test]
    fn lane_height_steps_stop_at_todays_limits() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(1));
        for _ in 0..30 {
            app.dispatch(Command::ZoomY(true));
        }
        assert!(lane_h(&app, 1) >= 500.0 && lane_h(&app, 1) <= 650.0, "{}", lane_h(&app, 1));
        let top = lane_h(&app, 1);
        app.dispatch(Command::ZoomY(true));
        assert_eq!(lane_h(&app, 1), top, "no step above 500");
        assert!(!app.is_enabled(&Command::ZoomY(true)));
        for _ in 0..30 {
            app.dispatch(Command::ZoomY(false));
        }
        let low = doc(&app).lane_base_h(ChanKey::Analog(1));
        assert!((55.0..=70.0).contains(&low), "{low}");
        assert!(!app.is_enabled(&Command::ZoomY(false)));
    }

    #[test]
    fn reset_clears_the_selected_lanes_factors_only() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.extend([ChanKey::Analog(0), ChanKey::Analog(1)]);
        app.dispatch(Command::ZoomY(true));
        app.active_doc_mut().unwrap().selection.clear();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(1));
        app.dispatch(Command::ResetZoom);
        assert_eq!(doc(&app).height_factor(ChanKey::Analog(1)), None);
        assert!(doc(&app).height_factor(ChanKey::Analog(0)).is_some());
    }

    #[test]
    fn a_group_lane_shares_one_factor() {
        let mut app = demo_app();
        {
            let d = app.active_doc_mut().unwrap();
            d.chans[1].group = Some(3);
            d.chans[2].group = Some(3);
            d.selection.insert(ChanKey::Analog(2));
        }
        app.dispatch(Command::ZoomY(true));
        let d = doc(&app);
        assert_eq!(d.height_factor(ChanKey::Analog(1)), d.height_factor(ChanKey::Analog(2)));
        assert!(d.height_factor(ChanKey::Analog(1)).is_some());
    }

    #[test]
    fn alt_wheel_follows_the_same_rule() {
        // The Alt+wheel handler emits `Command::ZoomY(up)` (lanes_ui), so the rule above is the wheel's too.
        let src = include_str!("lanes/input.rs");
        assert!(src.contains("Act::Cmd(Command::ZoomY(up))"));
    }

    #[test]
    fn name_colour_defaults_and_is_set_on_the_selection() {
        let mut app = demo_app();
        assert_eq!(doc(&app).name_color_of(ChanKey::Analog(0)), NAME_COLOR);
        assert_eq!(NAME_COLOR, Color32::from_rgb(0x1B, 0x1F, 0x24));
        let d = app.active_doc_mut().unwrap();
        d.selection.extend([ChanKey::Analog(0), ChanKey::Digital(0)]);
        d.set_name_color_selected(Color32::from_rgb(9, 8, 7));
        assert_eq!(d.name_color_of(ChanKey::Analog(0)), Color32::from_rgb(9, 8, 7));
        assert_eq!(d.name_color_of(ChanKey::Digital(0)), Color32::from_rgb(9, 8, 7));
        assert_eq!(d.name_color_of(ChanKey::Analog(1)), NAME_COLOR);
        assert_eq!(d.chans[0].color, crate::app::default_channel_color(&d.osc.analog[0], 0), "the curve colour is untouched");
    }

    /// #453: a name is plain by default; a toggle of «Назва» acts on every selected channel (digital and formula ones
    /// too): on for all of them while one lacks it, off once all have it; the others keep theirs.
    #[test]
    fn name_format_defaults_plain_and_toggles_on_every_selected_channel() {
        let mut app = demo_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        let d = app.active_doc_mut().unwrap();
        let keys = [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Computed(0), ChanKey::Digital(0)];
        assert!(keys.iter().all(|&k| d.name_style_of(k) == NameStyle::default()), "plain by default");
        assert!(!d.name_part_state(NamePart::Bold).enabled, "nothing selected: the toggles are off");
        d.selection.clear();
        d.selection.insert(ChanKey::Analog(1));
        assert!(d.toggle_name_part_selected(NamePart::Bold));
        d.selection.extend([ChanKey::Analog(0), ChanKey::Computed(0), ChanKey::Digital(0)]);
        assert_eq!(d.name_part_state(NamePart::Bold), ItemState { enabled: true, checked: false }, "mixed: not checked");
        assert!(d.toggle_name_part_selected(NamePart::Bold), "mixed: on for all");
        assert!(keys.iter().all(|&k| d.name_style_of(k).bold));
        assert!(d.name_part_state(NamePart::Bold).checked);
        assert!(d.toggle_name_part_selected(NamePart::Italic) && d.toggle_name_part_selected(NamePart::Underline));
        assert!(keys.iter().all(|&k| d.name_style_of(k) == NameStyle { bold: true, italic: true, underline: true }));
        assert!(d.toggle_name_part_selected(NamePart::Bold), "all have it: off for all");
        assert!(keys.iter().all(|&k| d.name_style_of(k) == NameStyle { bold: false, italic: true, underline: true }));
        assert_eq!(d.name_style_of(ChanKey::Analog(2)), NameStyle::default(), "an unselected channel keeps its own");
        assert_eq!(d.name_color_of(ChanKey::Analog(0)), NAME_COLOR, "the colour is untouched");
        assert_eq!(NameStyle::from_bits(NameStyle { bold: true, italic: false, underline: true }.bits()), NameStyle { bold: true, italic: false, underline: true });
        assert_eq!((NameStyle::default().bits(), NameStyle { bold: true, italic: true, underline: true }.bits()), (0, 7));
    }

    /// #453: the menu's toggle is one undo step over all the selected channels; undo and redo take it back and again;
    /// a click that changes nothing is no step; the record is marked modified (the `.set` changed).
    #[test]
    fn the_name_format_menu_toggle_is_undoable() {
        let mut app = demo_app();
        app.docs[0].set.modified = false;
        app.track_settings();
        let d = app.active_doc_mut().unwrap();
        d.selection.extend([ChanKey::Analog(0), ChanKey::Digital(0)]);
        let undo0 = d.undo.len();
        app.run_menu_cmd(0, crate::lanes::MenuCmd::NameFormat(NamePart::Italic));
        let d = doc(&app);
        assert!(d.name_style_of(ChanKey::Analog(0)).italic && d.name_style_of(ChanKey::Digital(0)).italic);
        assert_eq!(d.undo.len(), undo0 + 1, "one step for both channels");
        app.track_settings();
        assert!(doc(&app).set.modified, "the format change marks the record modified");
        app.dispatch(Command::Undo);
        let d = doc(&app);
        assert!(!d.name_style_of(ChanKey::Analog(0)).italic && !d.name_style_of(ChanKey::Digital(0)).italic, "undone");
        app.dispatch(Command::Redo);
        let d = doc(&app);
        assert!(d.name_style_of(ChanKey::Analog(0)).italic && d.name_style_of(ChanKey::Digital(0)).italic, "redone");
        // No selection: nothing changes, no step.
        app.active_doc_mut().unwrap().selection.clear();
        let n = doc(&app).undo.len();
        app.run_menu_cmd(0, crate::lanes::MenuCmd::NameFormat(NamePart::Bold));
        assert_eq!(doc(&app).undo.len(), n);
    }

    /// Two selected channels with different name and curve colours; the dialog starts from the first one's.
    fn two_selected() -> (App, [Color32; 2], [Color32; 2]) {
        let mut app = demo_app();
        let names = [Color32::from_rgb(9, 8, 7), Color32::from_rgb(70, 80, 90)];
        let curves = [Color32::from_rgb(200, 100, 50), Color32::from_rgb(10, 120, 230)];
        {
            let d = app.active_doc_mut().unwrap();
            for i in 0..2 {
                (d.chans[i].color, d.chans[i].custom_color) = (curves[i], true);
                d.chans[i].name_color = Some(names[i]);
                d.selection.insert(ChanKey::Analog(i));
            }
        }
        (app, names, curves)
    }

    /// #464: the time-axis menu's unit and grid are its document's own: a pick writes `View/RulerState` and
    /// `View/Sells` into that document's settings and marks it (a pick of the ticked unit too); the other document keeps
    /// its own values, settings and clean state.
    #[test]
    fn the_time_axis_menu_sets_its_own_documents_unit_and_grid() {
        use crate::app::TimeUnit;
        use crate::lanes::MenuCmd;
        let mut app = demo_app();
        app.dispatch(Command::Demo);
        assert_eq!(app.docs.len(), 2);
        let view = |app: &App, i: usize| {
            let (d, v) = (&app.docs[i], fvb_core::recset::read_view(app.docs[i].set.tree.section("View")));
            (d.time_unit, d.show_grid, v.ruler_state, v.sells, d.set.modified)
        };
        assert_eq!((view(&app, 0), view(&app, 1)), ((TimeUnit::Milli, true, 1, true, false), (TimeUnit::Milli, true, 1, true, false)));
        app.run_menu_cmd(0, MenuCmd::TimeUnit(TimeUnit::Samples));
        app.run_menu_cmd(0, MenuCmd::Grid);
        assert_eq!(view(&app, 0), (TimeUnit::Samples, false, 4, false, true));
        assert_eq!(view(&app, 1), (TimeUnit::Milli, true, 1, true, false), "the other document keeps its own");
        app.run_menu_cmd(1, MenuCmd::TimeUnit(TimeUnit::Milli));
        assert_eq!(view(&app, 1), (TimeUnit::Milli, true, 1, true, true), "the ticked unit writes and marks too");
        assert_eq!(view(&app, 0), (TimeUnit::Samples, false, 4, false, true));
    }

    #[test]
    fn the_name_colour_menu_entry_recolours_the_name_and_not_the_curve() {
        let (mut app, names, curves) = two_selected();
        app.run_menu_cmd(0, crate::lanes::MenuCmd::NameColor);
        assert_eq!(app.slots.color_target, crate::app::ColorTarget::Name);
        assert_eq!(app.slots.color_dialog, Some(names[0]), "the dialog starts from the first channel's name colour");
        let ctx = egui::Context::default();
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
        assert!(app.slots.color_dialog.is_none(), "Enter accepted the dialog");
        let d = doc(&app);
        assert_eq!(d.name_color_of(ChanKey::Analog(1)), names[0], "OK applied the dialog's colour to the second channel");
        assert_eq!(d.name_color_of(ChanKey::Analog(0)), names[0]);
        assert_eq!((d.chans[0].color, d.chans[1].color), (curves[0], curves[1]), "the curves are untouched");
    }

    /// Round 2 (the maintainer): a colour change is one undo step — the name colour and the curve colour, both from the
    /// menu's dialog; undo and redo take it back and again; an OK that changes nothing is no step.
    #[test]
    fn colour_changes_are_one_undo_step_each() {
        use crate::lanes::MenuCmd;
        let (mut app, names, curves) = two_selected();
        let new = Color32::from_rgb(1, 200, 3);
        for name in [true, false] {
            let cmd = || if name { MenuCmd::NameColor } else { MenuCmd::Color };
            let both = |d: &Doc| if name { [d.name_color_of(ChanKey::Analog(0)), d.name_color_of(ChanKey::Analog(1))] } else { [d.chans[0].color, d.chans[1].color] };
            let n = doc(&app).undo.len();
            app.run_menu_cmd(0, cmd());
            app.slots.color_dialog = Some(new);
            let ctx = egui::Context::default();
            let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
            assert_eq!(both(doc(&app)), [new, new], "applied (name {name})");
            assert_eq!(doc(&app).undo.len(), n + 1, "one step for both channels (name {name})");
            app.dispatch(Command::Undo);
            assert_eq!(both(doc(&app)), if name { names } else { curves }, "undone (name {name})");
            app.dispatch(Command::Redo);
            assert_eq!(both(doc(&app)), [new, new], "redone (name {name})");
            // The same colour again: nothing changes, no step.
            let n = doc(&app).undo.len();
            app.run_menu_cmd(0, cmd());
            assert_eq!(app.slots.color_dialog, Some(new));
            let ctx = egui::Context::default();
            let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
            assert_eq!(doc(&app).undo.len(), n, "no change, no step (name {name})");
        }
    }

    #[test]
    fn the_curve_colour_menu_entry_recolours_the_curve_and_not_the_name() {
        let (mut app, names, curves) = two_selected();
        app.run_menu_cmd(0, crate::lanes::MenuCmd::Color);
        assert_eq!(app.slots.color_target, crate::app::ColorTarget::Curve);
        assert_eq!(app.slots.color_dialog, Some(curves[0]), "the dialog starts from the first channel's curve colour");
        let ctx = egui::Context::default();
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
        assert!(app.slots.color_dialog.is_none(), "Enter accepted the dialog");
        let d = doc(&app);
        assert_eq!(d.chans[1].color, curves[0], "OK applied the dialog's colour to the second channel");
        assert_eq!(d.chans[0].color, curves[0]);
        assert_eq!((d.name_color_of(ChanKey::Analog(0)), d.name_color_of(ChanKey::Analog(1))), (names[0], names[1]), "the names are untouched");
        // A name target left over does not leak into the curve entry.
        app.slots.color_target = crate::app::ColorTarget::Name;
        app.run_menu_cmd(0, crate::lanes::MenuCmd::Color);
        assert_eq!(app.slots.color_target, crate::app::ColorTarget::Curve);
    }

    /// #409: the curve-colour dialog for a discrete channel starts from the colour its bar shows (grey unless it has
    /// a curve colour), and an OK without a change leaves the bar grey and stores no colour. Its name is black all the same,
    /// and a bar given black is black (#630).
    #[test]
    fn the_curve_colour_dialog_starts_from_the_bar_colour_of_a_discrete_channel() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
        assert_ne!(doc(&app).color_of(ChanKey::Digital(0)), BAR_COLOR, "the colour table's entry differs from the bar's grey");
        assert_eq!((BAR_COLOR, doc(&app).name_color_of(ChanKey::Digital(0))), (Color32::from_rgb(0x7C, 0x85, 0x92), NAME_COLOR));
        app.run_menu_cmd(0, crate::lanes::MenuCmd::Color);
        assert_eq!(app.slots.color_dialog, Some(BAR_COLOR), "the dialog opens on the bar's grey");
        let ctx = egui::Context::default();
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
        assert!(app.slots.color_dialog.is_none());
        assert_eq!(doc(&app).dig(0).color, None, "no colour is stored");
        assert_eq!(doc(&app).bar_color_of(ChanKey::Digital(0)), BAR_COLOR, "the bar stays grey");
        let d = app.active_doc_mut().unwrap();
        d.set_color_of(ChanKey::Digital(0), NAME_COLOR);
        assert_eq!((d.dig(0).color, d.bar_color_of(ChanKey::Digital(0))), (Some(NAME_COLOR), NAME_COLOR), "black is a colour of its own now");
        // A coloured one opens on its colour.
        let red = Color32::from_rgb(200, 30, 20);
        app.active_doc_mut().unwrap().dig_mut(0).color = Some(red);
        app.run_menu_cmd(0, crate::lanes::MenuCmd::Color);
        assert_eq!(app.slots.color_dialog, Some(red));
        app.slots.color_dialog = None;
        // A pasted discrete channel too.
        let d = app.active_doc_mut().unwrap();
        d.dig_mut(0).color = None;
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = (0..d.computed.len()).find(|&j| d.pending_digital(j)).expect("a pasted digital lane");
        d.selection = [ChanKey::Computed(j)].into_iter().collect();
        app.run_menu_cmd(0, crate::lanes::MenuCmd::Color);
        assert_eq!(app.slots.color_dialog, Some(BAR_COLOR), "the pasted one opens on grey");
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
        assert!(!doc(&app).computed[j].custom_color, "no colour is stored for it either");
        assert_eq!(doc(&app).bar_color_of(ChanKey::Computed(j)), BAR_COLOR);
    }

    #[test]
    fn discrete_row_height_comes_from_one_function() {
        crate::dpi::set(96);
        assert_eq!(digital_row_h(), 24.0, "the design's height at 100 % (#630)");
        assert_eq!(digital_mid(100.0), 112.0);
        assert_eq!(digital_bar_span(100.0), (106.0, 118.0));
        crate::dpi::set(144);
        assert_eq!(digital_row_h(), 36.0, "scaled with the chrome (150 %)");
        assert_eq!(digital_bar_span(100.0), (109.0, 127.0));
        crate::dpi::set(96);
        let app = demo_app();
        let rows = crate::lanes::lane_layout(doc(&app));
        assert!(rows.iter().filter(|r| matches!(r.key, ChanKey::Digital(_))).all(|r| r.h == digital_row_h()));
        // No other user reads the constants.
        for (name, src) in [("lanes.rs", include_str!("lanes.rs")), ("lanes/menu.rs", include_str!("lanes/menu.rs")), ("lanes/input.rs", include_str!("lanes/input.rs")), ("lanes/paint.rs", include_str!("lanes/paint.rs")), ("lanes/ruler.rs", include_str!("lanes/ruler.rs")), ("printout.rs", include_str!("printout.rs")), ("main.rs", include_str!("main.rs")), ("merge_ui.rs", include_str!("merge_ui.rs")), ("app.rs", include_str!("app.rs"))] {
            let code = crate::testkit::strip_tests(src);
            assert!(!code.contains("DIGITAL_H"), "{name} reads the constant");
            assert!(!code.contains("top + 10.0"), "{name} has a literal middle");
        }
    }

    #[test]
    fn the_menu_entries_run_their_commands() {
        let mut app = demo_app();
        assert_eq!(app.drags.rect_zoom, crate::app::RectZoom::Off);
        app.run_menu_cmd(0, crate::lanes::MenuCmd::Cmd(Command::RectZoom));
        assert_eq!(app.drags.rect_zoom, crate::app::RectZoom::Armed, "«Прямокутне збільшення»");
        app.run_menu_cmd(0, crate::lanes::MenuCmd::Cmd(Command::CommentMode(2)));
        assert_eq!(doc(&app).comment_mode, 2, "«Лінія рівня»");
        assert_eq!(app.drags.rect_zoom, crate::app::RectZoom::Off);
    }

    #[test]
    fn a_lane_never_grows_past_the_zoom_steps_range() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.chans[1].height = Some(10.8);
        d.y_analog = 592.0;
        assert_eq!(d.lane_base_h(ChanKey::Analog(1)), LANE_H_MAX, "factor times a large document height");
        assert_eq!(d.lane_base_h(ChanKey::Analog(0)), 592.0, "a lane without a factor follows the document's height");
        d.chans[1].height = Some(0.01);
        d.y_analog = 100.0;
        assert_eq!(d.lane_base_h(ChanKey::Analog(1)), LANE_H_MIN);
    }

    #[test]
    fn minus_c_is_disabled_without_analog_lanes() {
        let mut app = demo_app();
        assert!(app.is_enabled(&Command::HideLanes(HideKind::Unchanged)));
        let d = app.active_doc_mut().unwrap();
        d.chans.clear();
        d.computed.clear();
        assert!(!d.hide_enabled(HideKind::Unchanged));
        assert!(!d.hide_enabled(HideKind::Analog));
    }

    #[test]
    fn show_discrete_shows_all_even_after_a_hide_and_a_dialog_hide() {
        let mut app = demo_app();
        let kind = HideKind::Digital;
        {
            let d = app.active_doc_mut().unwrap();
            while d.osc.digital.len() < 3 {
                let c = d.osc.digital[0].clone();
                d.osc.digital.push(c);
                d.digital_visible.push(true);
            }
        }
        app.active_doc_mut().unwrap().set_lane_visible(ChanKey::Digital(0), false);
        app.dispatch(Command::SetHidden(kind, true));
        app.dispatch(Command::SetHidden(kind, false));
        assert!(visible(&app, kind).iter().all(|&v| v), "the old button shows every discrete lane");
        // The toggle (-D) still restores exactly what it hid.
        app.active_doc_mut().unwrap().set_lane_visible(ChanKey::Digital(0), false);
        app.dispatch(Command::HideLanes(kind));
        app.dispatch(Command::HideLanes(kind));
        let v = visible(&app, kind);
        assert!(!v[0] && v[1..].iter().all(|&x| x), "{v:?}");
    }
}
