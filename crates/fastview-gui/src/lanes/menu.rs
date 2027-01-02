//! The lanes' context menus: what opens them, their rows and submenus, and the commands they run.

use super::*;
use crate::app::{NamePart, Pane, PaneId};
use crate::widgets::panel::{self, Act as Press, Cell, Face, Mark, PanelRow, Picked, State};
use std::rc::Rc;

/// Which context menu the right-click opened (the button's release
/// chooses it by the click's region).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneMenuKind {
    /// Bottom time-axis band: `time_axis_menu`.
    TimeAxis,
    /// Stats panel: `channel_menu`, acting on the selected channels.
    Channels,
    /// The row of an added time axis, over its whole width: `axis_menu`.
    Axis(u32),
    /// A comment under the pointer in the plot: `comment_menu`.
    Comment(usize),
}

/// An open context menu. Its subject is fixed at the right-click; `serial`
/// gives each opening its own popup area so it is sized to its own items.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneMenu {
    pub serial: u64,
    /// The serial of the document whose view opened the menu: only that view shows it and runs its command
    /// (every tab group's view is drawn each frame).
    pub doc: u64,
    pub pos: Pos2,
    pub kind: LaneMenuKind,
}

/// A command chosen in one of the context menus.
#[derive(Clone)]
pub(crate) enum MenuCmd {
    Flag(ChanFlag),
    /// The selected channels on a copy of a diagram type, or off it (#426): in the copy's own choice.
    CopyFlag(PaneId),
    /// «На всіх» and «На жодній»: on every diagram of the type, or off them all.
    AllDiagrams(Pane, bool),
    Rename(ChanKey),
    Hide,
    Mode(ValueMode),
    ResetZoom,
    CopyMerge,
    PasteMerge,
    Combine,
    Split,
    Color,
    /// «Колір назви…»: the same dialog for the name's colour.
    NameColor,
    /// Ж / К / П: one part of the selected channels' name format (#453).
    NameFormat(NamePart),
    /// «Дублювати» (#591) and «Видалити» (#584).
    Duplicate,
    Delete,
    TimeUnit(TimeUnit),
    Grid,
    DiffBand,
    EditComment(usize),
    LockComment(usize),
    DeleteComment(usize),
    HideComment(usize),
    EditLevel(usize),
    /// A command on an added time axis, by its id.
    Axis(u32, AxisCmd),
}

/// A command of an added time axis' menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum AxisCmd {
    Unit(TimeUnit),
    Zero(crate::timeaxis::AxisZero),
    Rename,
    Hide,
    Delete,
}

impl App {
    /// Show the open context menu in its own popup area (sized to its items,
    /// like a Win32 popup menu) and run the chosen command.
    pub(super) fn lane_menu_ui(&mut self, ctx: &egui::Context, ai: usize) {
        let Some(menu) = self.lane_menu else { return };
        let Some(doc) = self.docs.get(ai) else {
            self.lane_menu = None;
            return;
        };
        // Another group's view leaves the menu to the view of its document.
        if menu.doc != doc.serial {
            return;
        }
        if let LaneMenuKind::Comment(i) = menu.kind {
            if i >= doc.comments.len() {
                self.lane_menu = None;
                return;
            }
        }
        if matches!(menu.kind, LaneMenuKind::Axis(id) if doc.axis(id).is_none()) {
            self.lane_menu = None;
            return;
        }
        let rows = self.lane_menu_rows(ai, menu.kind);
        // The keys, the scroll and the open submenu of this opening.
        let id = lane_menu_id(menu.serial);
        let mut open = ctx.data(|d| d.get_temp::<panel::Open>(id)).unwrap_or_else(|| panel::Open::new(menu.pos));
        let given = panel::show(ctx, id, &mut open, &rows, crate::popmenu::bounds(ctx, menu.pos));
        if given.close {
            ctx.data_mut(|d| d.remove::<panel::Open>(id));
            self.lane_menu = None;
        } else {
            ctx.data_mut(|d| d.insert_temp(id, open));
        }
        self.lane_menu_eat |= given.eat;
        for c in given.cmds {
            self.run_menu_cmd(ai, c);
        }
        // A command that leaves the menu open may have put up a box (a formula's error): the box has the keys then.
        if !self.dlg.alerts.is_empty() {
            self.lane_menu = None;
        }
    }

    /// The rows of the menu `kind` of the record at `ai`.
    pub(super) fn lane_menu_rows(&self, ai: usize, kind: LaneMenuKind) -> Vec<PanelRow<MenuCmd>> {
        let doc = &self.docs[ai];
        match kind {
            LaneMenuKind::Channels => {
                // Paste: the clipboard format and no pending channel.
                let can_paste = self.clip.available() && !crate::merge_ui::has_pending_paste(doc);
                channel_menu(doc, can_paste, &self.channel_menu_diagrams(ai))
            }
            LaneMenuKind::TimeAxis => time_axis_menu(doc),
            LaneMenuKind::Axis(id) => axis_menu(doc, id),
            LaneMenuKind::Comment(i) => doc.comments.get(i).map_or(Vec::new(), |c| comment_menu(c, i)),
        }
    }

    /// The diagrams of the channel menu's buttons, type by type (frequency, vector, circle), each with how many of the
    /// selected channels of the record at `ai` it shows.
    fn channel_menu_diagrams(&self, ai: usize) -> [Vec<(PaneId, State)>; 3] {
        DIAGRAMS.map(|d| self.pane_ids(d.0).into_iter().map(|p| (p, self.diagram_share(ai, p))).collect())
    }

    pub(crate) fn run_menu_cmd(&mut self, ai: usize, cmd: MenuCmd) {
        // The picks whose handlers end in the refresh-all: the flags and value modes (the same
        // commands as the ribbon's, which `dispatch` refreshes), Split and DiffBand; Combine
        // too, once it has combined (below). «Колір графіка…» refreshes when its dialog is accepted.
        let refresh = matches!(cmd, MenuCmd::Flag(_) | MenuCmd::AllDiagrams(..) | MenuCmd::Mode(_) | MenuCmd::Split | MenuCmd::DiffBand);
        self.run_menu_cmd_inner(ai, cmd);
        if refresh {
            self.refresh_blocks();
        }
    }

    fn run_menu_cmd_inner(&mut self, ai: usize, cmd: MenuCmd) {
        match cmd {
            MenuCmd::CopyFlag(p) => self.toggle_copy_flag(ai, p),
            MenuCmd::AllDiagrams(kind, on) => {
                // (A press puts all the channels on a diagram, when it has them all takes them off.)
                for p in self.pane_ids(kind) {
                    if (self.diagram_share(ai, p) == State::All) != on {
                        self.run_menu_cmd_inner(ai, diagram_cmd(p));
                    }
                }
            }
            MenuCmd::Rename(k) => {
                self.open_rename(ai, k);
                self.drags.rename_scroll = true;
            }
            MenuCmd::CopyMerge => self.copy_channels_for_merge(),
            MenuCmd::PasteMerge => self.paste_channels_for_merge(),
            // The time units and the grid: every pick —
            // the ticked one too — writes `View/Sells` and `View/RulerState`
            // and marks the document modified.
            MenuCmd::TimeUnit(_) | MenuCmd::Grid => {
                if let Some(d) = self.docs.get_mut(ai) {
                    let (unit, grid) = match cmd {
                        MenuCmd::TimeUnit(u) => (u, d.show_grid),
                        _ => (d.time_unit, !d.show_grid),
                    };
                    d.set_ruler(unit, grid);
                }
            }
            // The difference band: a per-document toggle, no modified mark.
            MenuCmd::DiffBand => {
                if let Some(d) = self.docs.get_mut(ai) {
                    d.diff_band = !d.diff_band;
                }
            }
            // Always the dialog, from the first selected
            // channel's colour or black (OK then changes nothing).
            MenuCmd::Color => {
                self.slots.color_target = crate::app::ColorTarget::Curve;
                self.slots.color_dialog = self.docs.get(ai).map(|d| d.first_selected_color().unwrap_or(egui::Color32::BLACK));
            }
            MenuCmd::NameColor => {
                self.slots.color_target = crate::app::ColorTarget::Name;
                self.slots.color_dialog = self.docs.get(ai).map(|d| d.first_selected_name_color().unwrap_or(crate::app::NAME_COLOR));
            }
            MenuCmd::Axis(id, AxisCmd::Rename) => {
                self.dlg.axis_name = self.docs.get(ai).and_then(|d| Some(crate::axis_page::AxisNameDlg { doc: d.serial, id, text: d.axis(id)?.name.clone(), fresh: true }));
            }
            // Each is one undo step; the unit or the zero it has already is none.
            MenuCmd::Axis(id, c) => self.axis_step(ai, |d| match c {
                AxisCmd::Unit(u) => {
                    if let Some(a) = d.axis_mut(id) {
                        a.unit = u;
                    }
                }
                AxisCmd::Zero(z) => d.set_axis_zero(id, z),
                AxisCmd::Hide => d.show_axis(id, false),
                AxisCmd::Delete => d.delete_axis(id),
                AxisCmd::Rename => {}
            }),
            MenuCmd::NameFormat(part) => self.toggle_name_part(ai, part),
            MenuCmd::Duplicate | MenuCmd::Delete => {
                let keys: Vec<ChanKey> = self.docs.get(ai).map(|d| d.selection.iter().copied().collect()).unwrap_or_default();
                if matches!(cmd, MenuCmd::Delete) { self.ask_delete(ai, &keys) } else { self.duplicate_channels(ai, &keys) }
            }
            MenuCmd::EditComment(i) => self.open_comment_editor(ai, i),
            MenuCmd::EditLevel(i) => {
                if let Some(crate::comments::CommentKind::Level { value, .. }) = self.docs.get(ai).and_then(|d| d.comments.get(i)).map(|c| &c.kind) {
                    // An open edit is destroyed without its commit.
                    self.drags.rename_edit = None;
                    self.drags.level_doc = self.docs.get(ai).map(|d| d.serial);
                    self.drags.level_seen = u64::MAX;
                    self.drags.level_edit = Some((i, format!("{value:.2}")));
                }
            }
            cmd => {
                let Some(d) = self.docs.get_mut(ai) else { return };
                match cmd {
                    MenuCmd::Flag(f) => {
                        d.toggle_flag_selected(f);
                        self.after_flag_command(f);
                    }
                    MenuCmd::Hide => d.lane_step(Doc::hide_selected),
                    MenuCmd::Mode(m) => {
                        d.set_mode_selected(m);
                        self.run_definition_batch();
                    }
                    MenuCmd::ResetZoom => {
                        let serial = d.serial;
                        self.lane_step(serial, |d| d.reset_zoom_selected());
                    }
                    MenuCmd::Combine => {
                        let enabled = d.can_combine();
                        if d.combine_step() {
                            if enabled {
                                self.refresh_blocks();
                            }
                        } else {
                            self.dlg.push_alert_icon(tr(MSG_COMBINE_RATES), crate::dialogs::MsgIcon::Error);
                        }
                    }
                    MenuCmd::Split => d.lane_step(Doc::split_selected),
                    MenuCmd::LockComment(i) => d.comments[i].locked = !d.comments[i].locked,
                    MenuCmd::DeleteComment(i) => {
                        // The selection goes with it.
                        d.comments.remove(i);
                        d.comment_hot = None;
                    }
                    MenuCmd::HideComment(i) => d.comments[i].hidden = !d.comments[i].hidden,
                    _ => {}
                }
            }
        }
    }
}

/// The open menu's area, and what it keeps while it is open.
pub(crate) fn lane_menu_id(serial: u64) -> egui::Id {
    egui::Id::new("fv_lane_menu").with(serial)
}

type Rows = Vec<PanelRow<MenuCmd>>;

/// The command whose text is the language key `key`, by which the menu knows it.
fn cmd(key: &str, on: bool, cmd: MenuCmd) -> PanelRow<MenuCmd> {
    PanelRow::item(key, tr(key), on, cmd)
}

fn check(key: impl std::hash::Hash, label: &str, st: ItemState, cmd: MenuCmd) -> PanelRow<MenuCmd> {
    PanelRow::marked(key, label, st.enabled, Mark::Check(st.checked), cmd)
}

fn radio(key: impl std::hash::Hash, label: &str, st: ItemState, cmd: MenuCmd) -> PanelRow<MenuCmd> {
    PanelRow::marked(key, label, st.enabled, Mark::Radio(st.checked), cmd)
}

/// The three diagram types of the channel menu: the flag of the record's own diagram, the button's text and its tip.
const DIAGRAMS: [(Pane, ChanFlag, &str, &str, crate::icons::Mini); 3] = [
    (Pane::Frequency, ChanFlag::OnFreq, "cmenu-btn-freq", "cmenu-on-freq", crate::icons::Mini::Bars),
    (Pane::Vector, ChanFlag::OnVector, "cmenu-btn-vector", "cmenu-on-vector", crate::icons::Mini::Arrow),
    (Pane::Circle, ChanFlag::OnCircle, "cmenu-btn-circle", "cmenu-on-circle", crate::icons::Mini::Ring),
];

/// The press that puts the selected channels on diagram `p`, or takes them off it: №1 follows the record's own flag.
fn diagram_cmd(p: PaneId) -> MenuCmd {
    match crate::diaginst::menu_flag(p.kind) {
        Some(f) if p.n == 0 => MenuCmd::Flag(f),
        _ => MenuCmd::CopyFlag(p),
    }
}

/// A button that leaves the menu open, its text and its tip.
fn button(key: &str, tip: &str, state: State, cmd: MenuCmd) -> Cell<MenuCmd> {
    Cell { state, tip: tr(tip), ..Cell::new(key, tr(key), Press::Pick(Picked::Keep(cmd))) }
}

/// The button of a diagram type; with several diagrams of it open their list, each with its tick (#426).
fn diagram_button(doc: &crate::app::Doc, kind: usize, diagrams: &[(PaneId, State)]) -> Cell<MenuCmd> {
    let (pane, flag, key, tip, glyph) = DIAGRAMS[kind];
    // On all the diagrams are all the channels: on each.
    let on = |s: State| diagrams.iter().all(|d| d.1 == s);
    let state = if on(State::All) { State::All } else if on(State::None) { State::None } else { State::Some };
    let mut b = button(key, tip, state, MenuCmd::Flag(flag));
    b.on = doc.flag_state(flag).enabled;
    b.icon = Some(Rc::new(move |p: &egui::Painter, r: Rect, c: Color32| crate::icons::paint_mini(p, r, glyph, c)));
    if diagrams.len() > 1 {
        let mut rows: Rows = diagrams
            .iter()
            .map(|&(p, s)| PanelRow::new(p, crate::views::pane_name(p), true, Press::Pick(Picked::Keep(diagram_cmd(p)))).mark(Mark::Check(s == State::All)))
            .collect();
        let all = state != State::All;
        rows.push(PanelRow::Sep);
        rows.push(PanelRow::new("cmenu-on-all", tr(if all { "cmenu-on-all" } else { "cmenu-on-none" }), true, Press::Pick(Picked::Keep(MenuCmd::AllDiagrams(pane, all)))));
        b.act = Press::Open(rows);
    }
    b
}

/// The channel menu (stats panel): buttons above, which show how the selected channels are and leave the menu open, and
/// what is done with the channels below. What is nothing to any of the selected channels is not there (#644).
fn channel_menu(doc: &crate::app::Doc, can_paste: bool, diagrams: &[Vec<(PaneId, State)>; 3]) -> Rows {
    let curves = doc.curve_selected();
    let row = |caption: &str, cells: Vec<Cell<MenuCmd>>| PanelRow::Buttons { caption: tr(caption), cells };
    let flag = |key: &str, tip: &str, f: ChanFlag| button(key, tip, doc.flag_share(f), MenuCmd::Flag(f));
    let mut values = Vec::new();
    if curves {
        for (key, tip, m) in [("cmenu-btn-instant", "cmenu-instant", ValueMode::Instant), ("cmenu-btn-rms", "cmenu-rms", ValueMode::Rms), ("cmenu-btn-dft", "cmenu-h1", ValueMode::FirstHarmonic)] {
            values.push(button(key, tip, doc.mode_share(m), MenuCmd::Mode(m)));
        }
        values.push(flag("cmenu-btn-dc", "cmenu-remove-dc", ChanFlag::RemoveDc));
    }
    values.push(flag("cmenu-btn-invert", "cmenu-invert", ChanFlag::Invert));
    if doc.adc_selected() {
        values.push(flag("cmenu-btn-adc", "cmenu-adc", ChanFlag::Adc));
    }
    // The name's format and the two colours. The colours' dialog closes the menu.
    let mut name: Vec<Cell<MenuCmd>> = NamePart::ALL
        .map(|p| {
            let (key, face) = match p {
                NamePart::Bold => ("cmenu-btn-bold", Face::Bold),
                NamePart::Italic => ("cmenu-btn-italic", Face::Italic),
                NamePart::Underline => ("cmenu-btn-underline", Face::Underline),
            };
            Cell { face, ..button(key, name_part_key(p), doc.name_part_share(p), MenuCmd::NameFormat(p)) }
        })
        .into();
    for (key, tip, colour, cmd) in [
        ("cmenu-btn-name-color", "cmenu-name-color", doc.first_selected_name_color(), MenuCmd::NameColor),
        ("cmenu-btn-plot-color", "cmenu-plot-color", doc.first_selected_color(), MenuCmd::Color),
    ] {
        name.push(Cell { swatch: colour, tip: tr(tip), ..Cell::new(key, tr(key), Press::Pick(Picked::Close(cmd))) });
    }
    let (values, name) = (row("cmenu-group-values", values), row("cmenu-group-name", name));
    let paste = cmd("cmenu-paste-merge", can_paste, MenuCmd::PasteMerge).note("Ctrl+V");
    if !doc.channel_selected() {
        return vec![paste];
    }
    let mut rows = match curves {
        true => vec![values, row("cmenu-group-diagrams", (0..3).map(|k| diagram_button(doc, k, &diagrams[k])).collect()), name],
        false => vec![name, values],
    };
    let keys: Vec<ChanKey> = doc.selection.iter().copied().collect();
    let count = doc.channels_of(&keys).len();
    rows.push(PanelRow::Sep);
    rows.extend(doc.rename_target().map(|k| cmd("cmenu-rename", true, MenuCmd::Rename(k))));
    if curves {
        rows.push(if doc.split_offered() { cmd("cmenu-split", true, MenuCmd::Split) } else { cmd("cmenu-combine", doc.can_combine(), MenuCmd::Combine) });
    }
    rows.push(PanelRow::item("cmenu-duplicate", count_label("cmenu-duplicate", count), doc.can_duplicate(&keys), MenuCmd::Duplicate));
    if doc.can_copy() {
        rows.push(cmd("cmenu-copy-merge", true, MenuCmd::CopyMerge).note("Ctrl+C"));
    }
    rows.extend([paste, PanelRow::Sep]);
    if curves {
        rows.extend([cmd("cmenu-reset-zoom", doc.can_reset_zoom(), MenuCmd::ResetZoom), PanelRow::Sep]);
    }
    rows.extend([
        cmd("cmenu-hide", true, MenuCmd::Hide),
        PanelRow::item("cmenu-delete", count_label("cmenu-delete", count), doc.can_delete(&keys), MenuCmd::Delete).note(tr("key-delete")),
    ]);
    rows
}

/// «Видалити» or «Дублювати» (`key`); of several channels, with how many they are.
pub(crate) fn count_label(key: &str, count: usize) -> String {
    crate::i18n::tr_args(key, &[("count", count.into())])
}

/// The tip of a name-format button, and of a format column of «Канали».
pub(crate) fn name_part_key(p: NamePart) -> &'static str {
    match p {
        NamePart::Bold => "cmenu-name-bold",
        NamePart::Italic => "cmenu-name-italic",
        NamePart::Underline => "cmenu-name-underline",
    }
}

/// The units of a time axis, the one it has marked.
fn unit_radios(unit: TimeUnit, pick: impl Fn(TimeUnit) -> MenuCmd) -> Rows {
    crate::timeaxis::UNITS.iter().map(|&(u, key)| radio(key, &tr(key), ItemState { enabled: true, checked: unit == u }, pick(u))).collect()
}

/// The menu of the added time axis `id`: its unit, its zero (a submenu, off with absolute time, which has none), and what
/// is done with the axis.
fn axis_menu(doc: &crate::app::Doc, id: u32) -> Rows {
    use crate::timeaxis::AxisZero;
    let Some(a) = doc.axis(id) else { return Vec::new() };
    let zeros = AxisZero::ALL.map(|z| radio(z.code(), &z.name(), ItemState { enabled: doc.zero_known(z), checked: a.zero == z }, MenuCmd::Axis(id, AxisCmd::Zero(z))));
    let mut rows = unit_radios(a.unit, |u| MenuCmd::Axis(id, AxisCmd::Unit(u)));
    rows.extend([PanelRow::Sep, PanelRow::sub("axis-zero", tr("axis-zero"), a.unit != TimeUnit::Absolute, zeros.into()), PanelRow::Sep]);
    for (key, c) in [("axis-rename", AxisCmd::Rename), ("cmenu-hide", AxisCmd::Hide), ("axis-delete", AxisCmd::Delete)] {
        rows.push(cmd(key, true, MenuCmd::Axis(id, c)));
    }
    rows
}

/// The time-axis band's menu: the units, «Сітка» and «Різниця між візирами» (checked while the band is shown); all always
/// enabled.
fn time_axis_menu(doc: &crate::app::Doc) -> Rows {
    let on = |checked| ItemState { enabled: true, checked };
    let mut rows = unit_radios(doc.time_unit, MenuCmd::TimeUnit);
    rows.extend([PanelRow::Sep, check("rmenu-grid", &tr("rmenu-grid"), on(doc.show_grid), MenuCmd::Grid), PanelRow::Sep, check("rmenu-diff-band", &tr("rmenu-diff-band"), on(doc.diff_band), MenuCmd::DiffBand)]);
    rows
}

/// The comment menu (a comment under the pointer), relabelled by the comment's kind:
/// a moment (a visor) or a level line (the `kind` argument of the `kmenu-*` keys);
/// «Змінити рівень» exists only for a level line.
fn comment_menu(c: &crate::app::Comment, i: usize) -> Rows {
    let kind: &str = match c.kind_no() {
        1 => "visor",
        2 => "level",
        _ => "area",
    };
    let on = |checked| ItemState { enabled: true, checked };
    let mut rows = vec![
        cmd("kmenu-edit", true, MenuCmd::EditComment(i)),
        check("lock", &tr_args(if c.locked { "kmenu-unlock" } else { "kmenu-lock" }, &[("kind", kind.into())]), on(c.locked), MenuCmd::LockComment(i)),
        PanelRow::item("kmenu-delete", tr_args("kmenu-delete", &[("kind", kind.into())]), true, MenuCmd::DeleteComment(i)),
        // Checked while the comment is shown, «Приховати коментар» (`kmenu-hide`) then, «Відображати коментар»
        // (`kmenu-show`) when hidden.
        check("hide", &tr(if c.hidden { "kmenu-show" } else { "kmenu-hide" }), on(!c.hidden), MenuCmd::HideComment(i)),
    ];
    if c.kind_no() == 2 {
        rows.push(cmd("kmenu-edit-level", true, MenuCmd::EditLevel(i)));
    }
    rows
}
