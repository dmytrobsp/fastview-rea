//! The lane commands the new ribbon calls (design `docs/design/2026-12-09-castor-layout.md` §2.1, §3.1, §3.2):
//! -A / -D / -C (hide or show the analog lanes, the discrete ones, the lanes that never change), the per-lane height
//! factors the vertical zoom buttons set on the selected lanes, the colour of a channel's name, and the one place the
//! discrete row's height comes from. No drawing here.

use crate::app::{App, ChanKey, Command, Doc, Pane, ValueMode, NAME_COLOR};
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
/// kind once something else (the channels dialog, «Скрыть», a formula) changed it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HideMemo {
    analog: Option<Remembered>,
    digital: Option<Remembered>,
    unchanged: Vec<ChanKey>,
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
        }
    }

    /// The channels dialog's visibility flag of a lane; a hidden lane leaves the selection.
    fn set_lane_visible(&mut self, k: ChanKey, on: bool) {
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
        }
        if !on {
            self.selection.remove(&k);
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

    /// Can the button act: -A / -D need a lane of their kind, -C any lane at all.
    pub fn hide_enabled(&self, kind: HideKind) -> bool {
        match kind {
            HideKind::Analog => !self.lanes_of(kind).is_empty(),
            HideKind::Digital => !self.osc.digital.is_empty(),
            HideKind::Unchanged => !self.lanes_of(kind).is_empty(),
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
        let hide = !self.hide_checked(kind);
        self.hide_set(kind, hide);
    }

    /// Hide (`true`) or show (`false`) the lanes of a button; the old «Показать / Скрыть дискретные» buttons call it
    /// with a fixed direction.
    pub fn hide_set(&mut self, kind: HideKind, hide: bool) {
        if kind == HideKind::Unchanged {
            return self.hide_unchanged_set(hide);
        }
        if hide {
            let hid: Vec<ChanKey> = self.lanes_of(kind).into_iter().filter(|&k| self.lane_visible(k)).collect();
            if hid.is_empty() {
                return;
            }
            for &k in &hid {
                self.set_lane_visible(k, false);
            }
            let after = self.visibility_of(kind);
            self.set_memo(kind, Some(Remembered { hid, after }));
        } else {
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
    }

    /// -C's lanes: the visible lanes whose displayed samples never change. A discrete lane as it is today; an analog
    /// lane when its displayed series ([`crate::lanes::mode_raw`], the mode's own) is unchanging; a group only when
    /// every visible member is, and then all of them go.
    pub fn unchanging_lanes(&self) -> Vec<ChanKey> {
        let n = self.osc.sample_count();
        let unchanging = |k: ChanKey| -> bool {
            match k {
                ChanKey::Analog(i) => series_unchanging((0..n).map(|s| crate::lanes::mode_raw(self, i, s))),
                ChanKey::Computed(j) => series_unchanging(self.computed[j].shown_series().iter().copied()),
                ChanKey::Digital(i) => {
                    let s = &self.osc.digital[i].samples;
                    s.iter().all(|&v| v == s.first().copied().unwrap_or(false))
                }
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
            ChanKey::Digital(_) => None,
        }
    }

    fn set_height_factor(&mut self, k: ChanKey, f: Option<f32>) {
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
            ChanKey::Digital(_) => {}
        }
    }

    /// The height an analog lane has before the stat rows' minimum is applied: the global `y_analog`, or the lane's
    /// own factor of it.
    pub fn lane_base_h(&self, owner: ChanKey, y_analog: f32) -> f32 {
        match self.height_factor(owner) {
            Some(f) => (y_analog * f).round(),
            None => y_analog,
        }
    }

    /// The selected analog lanes (visible, not pending): each as its members, the owner first.
    pub fn selected_lanes(&self) -> Vec<Vec<ChanKey>> {
        crate::lanes::lane_layout(self, 0.0)
            .into_iter()
            .filter(|r| matches!(r.key, ChanKey::Analog(_)) || matches!(r.key, ChanKey::Computed(j) if !self.pending_digital(j)))
            .filter(|r| r.members.iter().any(|m| self.selection.contains(m)))
            .map(|r| r.members)
            .collect()
    }

    /// 33 / 36 on the selected lanes: each lane's height ×1.3 / ÷1.3 within the limits the global height has. Returns
    /// whether a lane was selected (`false`: the caller changes the global height).
    pub fn zoom_selected_lanes(&mut self, grow: bool, y_analog: f32) -> bool {
        let lanes = self.selected_lanes();
        if lanes.is_empty() {
            return false;
        }
        for members in lanes {
            let h = self.lane_base_h(members[0], y_analog);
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

    /// Can a vertical zoom step act on the selected lanes? `None`: no lane is selected, the global height decides.
    pub fn zoom_selected_enabled(&self, y_analog: f32) -> Option<[bool; 2]> {
        let lanes = self.selected_lanes();
        if lanes.is_empty() {
            return None;
        }
        let hs: Vec<i32> = lanes.iter().map(|m| self.lane_base_h(m[0], y_analog).round() as i32).collect();
        Some([hs.iter().any(|&h| h < 500), hs.iter().any(|&h| h > 70)])
    }

    /// «Повернути до початкового розміру»'s share: the selected lanes (and their groups) follow the global height again.
    pub fn clear_selected_heights(&mut self) {
        let sel: Vec<ChanKey> = self.selection.iter().copied().filter(|k| !matches!(k, ChanKey::Digital(_))).collect();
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
        };
        own.unwrap_or(NAME_COLOR)
    }

    /// The name colour the dialog starts from: the first selected channel's (in the dialog's row order).
    pub fn first_selected_name_color(&self) -> Option<Color32> {
        crate::chandlg::rows(self).into_iter().find(|k| self.selection.contains(k)).map(|k| self.name_color_of(k))
    }

    /// The colour dialog's OK for the names: every selected channel, digital ones too.
    pub fn set_name_color_selected(&mut self, col: Color32) {
        for k in self.selection.clone() {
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
            }
        }
    }
}

/// The height of a discrete row at the current scale, and where its bar sits: the one place the hit tests, the
/// drawing and the print paging read them from (design §3.2). 47 at 100 % is the design's value; until the lanes are
/// redrawn (unit h) it returns today's 20.
pub fn digital_row_h() -> f32 {
    crate::oscgeom::DIGITAL_H_TODAY
}

/// The vertical middle of a discrete row whose top is `top`.
pub fn digital_mid(top: f32) -> f32 {
    top + digital_row_h() / 2.0
}

/// The bar's vertical span `(top, bottom)` in a discrete row whose top is `top`: 12 px around the middle.
pub fn digital_bar_span(top: f32) -> (f32, f32) {
    let mid = digital_mid(top);
    (mid - 6.0, mid + 6.0)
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
            Command::RectZoom => ItemState { enabled: true, checked: self.rect_zoom != crate::app::RectZoom::Off },
            Command::CommentMode(m) => ItemState { enabled: d.comments_allowed(), checked: d.comment_mode == *m },
            Command::ZoomX(grow) => {
                let [g, s] = d.zoom_x_enabled(self.client_width());
                ItemState { enabled: if *grow { g } else { s }, checked: false }
            }
            Command::ZoomY(grow) => {
                let [g, s, ..] = self.zoom_enabled();
                ItemState { enabled: if *grow { g } else { s }, checked: false }
            }
            Command::TogglePane(p) => ItemState { enabled: true, checked: self.pane_checked(*p) },
            Command::SetPrimaryValues(p) => ItemState { enabled: !d.osc.analog.is_empty(), checked: d.primary_shown() == Some(*p) },
            Command::QuickAnalysis => ItemState { enabled: !d.osc.analog.is_empty(), checked: false },
            Command::Copy => ItemState { enabled: d.can_copy(), checked: false },
            Command::Paste => ItemState { enabled: self.clip.available() && !crate::merge_ui::has_pending_paste(d), checked: false },
            Command::Undo => ItemState { enabled: !d.undo.is_empty(), checked: false },
            Command::Redo => ItemState { enabled: !d.redo.is_empty(), checked: false },
            _ => on,
        }
    }

    pub fn is_checked(&self, c: &Command) -> bool {
        self.command_state(c).checked
    }

    pub fn is_enabled(&self, c: &Command) -> bool {
        self.command_state(c).enabled
    }
}

#[allow(unused)]
fn _keep(_: Pane, _: ValueMode) {}
