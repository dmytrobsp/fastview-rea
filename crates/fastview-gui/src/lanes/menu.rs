//! The lanes' context menus: what opens them, their rows and submenus, and the commands they run.

use super::*;
use crate::ruler::Step;
use crate::widgets::numfield::Told;
use crate::widgets::panel::{self, Mark, Num, PanelRow, Picked};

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
    /// «Відображати на … діаграмі» for a copy of a diagram type (#426): the selected channels in the copy's own choice.
    CopyFlag(crate::app::PaneId),
    Hide,
    Mode(ValueMode),
    ResetZoom,
    /// «Змінити границі відображення…» and «Скинути границі відображення» (#533).
    Limits,
    ResetLimits,
    CopyMerge,
    PasteMerge,
    Combine,
    Split,
    Color,
    /// «Колір назви…»: the same dialog for the name's colour.
    NameColor,
    /// «Назва» → «Жирний» / «Курсив» / «Підкреслений»: one part of the selected channels' name format (#453).
    NameFormat(crate::app::NamePart),
    /// «Дублювати канал» (#591) and «Видалити канал» (#584).
    Duplicate,
    Delete,
    /// «Прямокутне збільшення» and «Лінія рівня»: the commands of the same names.
    Cmd(Command),
    TimeUnit(TimeUnit),
    /// «Крок шкали» (#645).
    RulerStep(Step),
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
    /// None: as the main scale's.
    Step(Option<Step>),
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

    /// The three diagram types' lists for the channel menu's «Відображати на … діаграмі» items (frequency, vector,
    /// circle): every diagram of the type with the check of the selected channels of the record at `ai` on it. The
    /// menu shows a submenu where there are several, one item where there is one (#426).
    fn channel_menu_diagrams(&self, ai: usize) -> [Vec<DiagRow>; 3] {
        use crate::app::Pane;
        let rows = |kind: Pane| -> Vec<DiagRow> {
            let ids = self.pane_ids(kind);
            if ids.len() < 2 {
                return Vec::new();
            }
            let f = crate::diaginst::menu_flag(kind);
            ids.into_iter()
                .map(|p| DiagRow {
                    pane: p,
                    name: crate::views::pane_name(p),
                    st: match (p.n, f, self.docs.get(ai)) {
                        (0, Some(f), Some(d)) => d.flag_state(f),
                        _ => self.copy_flag_state(ai, p).0,
                    },
                })
                .collect()
        };
        [rows(Pane::Frequency), rows(Pane::Vector), rows(Pane::Circle)]
    }

    pub(crate) fn run_menu_cmd(&mut self, ai: usize, cmd: MenuCmd) {
        // The picks whose handlers end in the refresh-all: the flags and value modes (the same
        // commands as the ribbon's, which `dispatch` refreshes), Split and DiffBand; Combine
        // too, once it has combined (below). «Колір графіка…» refreshes when its dialog is accepted.
        let refresh = matches!(cmd, MenuCmd::Flag(_) | MenuCmd::Mode(_) | MenuCmd::Split | MenuCmd::DiffBand);
        self.run_menu_cmd_inner(ai, cmd);
        if refresh {
            self.refresh_blocks();
        }
    }

    fn run_menu_cmd_inner(&mut self, ai: usize, cmd: MenuCmd) {
        match cmd {
            MenuCmd::CopyFlag(p) => self.toggle_copy_flag(ai, p),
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
            MenuCmd::RulerStep(s) => {
                if let Some(d) = self.docs.get_mut(ai) {
                    d.set_ruler_step(s);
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
            // Each is one undo step; the unit, the zero or the step it has already is none.
            MenuCmd::Axis(id, c) => self.axis_step(ai, |d| match c {
                AxisCmd::Unit(u) => d.set_axis_unit(id, u),
                AxisCmd::Step(s) => {
                    if let Some(a) = d.axis_mut(id) {
                        a.step = s;
                    }
                }
                AxisCmd::Zero(z) => d.set_axis_zero(id, z),
                AxisCmd::Hide => d.show_axis(id, false),
                AxisCmd::Delete => d.delete_axis(id),
                AxisCmd::Rename => {}
            }),
            MenuCmd::Limits => self.dlg.limits = self.docs.get(ai).and_then(|d| crate::limits_dlg::LimitsDlg::of(d)),
            MenuCmd::NameFormat(part) => self.toggle_name_part(ai, part),
            MenuCmd::Duplicate | MenuCmd::Delete => {
                let keys: Vec<ChanKey> = self.docs.get(ai).map(|d| d.selection.iter().copied().collect()).unwrap_or_default();
                if matches!(cmd, MenuCmd::Delete) { self.ask_delete(ai, &keys) } else { self.duplicate_channels(ai, &keys) }
            }
            MenuCmd::Cmd(c) => self.dispatch(c),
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
                    MenuCmd::ResetLimits => {
                        let serial = d.serial;
                        self.lane_step(serial, |d| d.reset_limits_selected());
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

/// The images of the channel menu's items (our glyphs for the toolbar's).
fn mini_icon(m: crate::icons::Mini) -> impl Fn(&egui::Painter, Rect, Color32) {
    move |p, r, c| crate::icons::paint_mini(p, r, m, c)
}

fn big_icon(i: crate::icons::Icon) -> impl Fn(&egui::Painter, Rect, Color32) {
    move |p, r, c| crate::icons::paint(p, r, i, c)
}

/// The channel menu (stats panel), in its fixed order; every item acts on the selected channels.
fn channel_menu(doc: &crate::app::Doc, can_paste: bool, diags: &[Vec<DiagRow>; 3]) -> Rows {
    use crate::icons::{Icon, Mini};
    // An item that would do nothing to what is selected is off (#628), as the ribbon's buttons are.
    let curves = doc.curve_selected();
    let curve_state = |st: ItemState| ItemState { enabled: st.enabled && curves, ..st };
    let mut rows = Vec::new();
    for ((key, f), diags) in [("cmenu-on-freq", ChanFlag::OnFreq), ("cmenu-on-vector", ChanFlag::OnVector), ("cmenu-on-circle", ChanFlag::OnCircle)].into_iter().zip(diags) {
        let st = curve_state(doc.flag_state(f));
        // With several diagrams of the type the item is a submenu listing each (#426); №1 is the record's own flag.
        rows.push(if diags.len() > 1 {
            let each = |d: &DiagRow| check(d.pane, &d.name, d.st, if d.pane.n == 0 { MenuCmd::Flag(f) } else { MenuCmd::CopyFlag(d.pane) });
            PanelRow::sub(key, tr(key), st.enabled, diags.iter().map(each).collect())
        } else {
            radio(key, &tr(key), st, MenuCmd::Flag(f))
        });
    }
    let adc = doc.flag_state(ChanFlag::Adc);
    rows.extend([
        PanelRow::Sep,
        check("cmenu-adc", &tr("cmenu-adc"), ItemState { enabled: adc.enabled && doc.adc_selected(), ..adc }, MenuCmd::Flag(ChanFlag::Adc)),
        PanelRow::Sep,
        cmd("cmenu-hide", true, MenuCmd::Hide),
        PanelRow::Sep,
    ]);
    for (key, m, g) in [("cmenu-instant", ValueMode::Instant, Mini::Instant), ("cmenu-rms", ValueMode::Rms, Mini::RmsMode), ("cmenu-h1", ValueMode::FirstHarmonic, Mini::Harm1)] {
        rows.push(check(key, &tr(key), curve_state(doc.mode_state(m)), MenuCmd::Mode(m)).icon(mini_icon(g)));
    }
    rows.extend([
        PanelRow::Sep,
        check("cmenu-invert", &tr("cmenu-invert"), doc.flag_state(ChanFlag::Invert), MenuCmd::Flag(ChanFlag::Invert)).icon(big_icon(Icon::Invert)),
        check("cmenu-remove-dc", &tr("cmenu-remove-dc"), curve_state(doc.flag_state(ChanFlag::RemoveDc)), MenuCmd::Flag(ChanFlag::RemoveDc)).icon(big_icon(Icon::RemoveDc)),
        cmd("cmenu-reset-zoom", curves, MenuCmd::ResetZoom).icon(mini_icon(Mini::Reset)),
        cmd("cmenu-rect-zoom", true, MenuCmd::Cmd(Command::RectZoom)),
        cmd("cmenu-limits", !doc.limit_targets().is_empty(), MenuCmd::Limits),
    ]);
    if doc.limits_selected() {
        rows.push(cmd("cmenu-limits-reset", true, MenuCmd::ResetLimits));
    }
    // The name's format: three toggles over the selected channels (#453), beside its colour.
    let parts = crate::app::NamePart::ALL.map(|p| check(name_part_key(p), &tr(name_part_key(p)), doc.name_part_state(p), MenuCmd::NameFormat(p)));
    let keys: Vec<ChanKey> = doc.selection.iter().copied().collect();
    let count = doc.channels_of(&keys).len();
    rows.extend([
        check("cmenu-level-line", &tr("cmenu-level-line"), ItemState { enabled: doc.comments_allowed(), checked: doc.comment_mode == 2 }, MenuCmd::Cmd(Command::CommentMode(2))),
        PanelRow::Sep,
        cmd("cmenu-copy-merge", doc.can_copy(), MenuCmd::CopyMerge).note("Ctrl+C").icon(big_icon(Icon::Copy)),
        cmd("cmenu-paste-merge", can_paste, MenuCmd::PasteMerge).note("Ctrl+V").icon(big_icon(Icon::Paste)),
        PanelRow::Sep,
        cmd("cmenu-combine", doc.can_combine(), MenuCmd::Combine),
        cmd("cmenu-split", doc.can_split(), MenuCmd::Split),
        PanelRow::Sep,
        PanelRow::sub("cmenu-name", tr("cmenu-name"), doc.channel_selected(), parts.into()),
        cmd("cmenu-name-color", true, MenuCmd::NameColor),
        cmd("cmenu-plot-color", true, MenuCmd::Color),
        PanelRow::Sep,
        PanelRow::item("cmenu-duplicate", count_label("cmenu-duplicate", count), doc.can_duplicate(&keys), MenuCmd::Duplicate),
        PanelRow::item("cmenu-delete", count_label("cmenu-delete", count), doc.can_delete(&keys), MenuCmd::Delete),
    ]);
    rows
}

/// «Видалити канал» or «Дублювати канал» (`key`); of several channels, with how many they are.
pub(crate) fn count_label(key: &str, count: usize) -> String {
    crate::i18n::tr_args(key, &[("count", count.into())])
}

/// One diagram of a type in the channel menu's submenu: its name and the check of the selected channels on it.
pub(crate) struct DiagRow {
    pub pane: crate::app::PaneId,
    pub name: String,
    pub st: ItemState,
}

/// A toggle's text in «Назва».
pub(crate) fn name_part_key(p: crate::app::NamePart) -> &'static str {
    match p {
        crate::app::NamePart::Bold => "cmenu-name-bold",
        crate::app::NamePart::Italic => "cmenu-name-italic",
        crate::app::NamePart::Underline => "cmenu-name-underline",
    }
}

/// The units of a time axis, the one it has marked.
fn unit_radios(unit: TimeUnit, pick: impl Fn(TimeUnit) -> MenuCmd) -> Rows {
    crate::timeaxis::UNITS.iter().map(|&(u, key)| radio(key, &tr(key), ItemState { enabled: true, checked: unit == u }, pick(u))).collect()
}

/// A unit in short, after a number and grey beside an item.
pub(crate) fn unit_short(unit: TimeUnit) -> String {
    tr(match unit {
        TimeUnit::Micro => "unit-us",
        TimeUnit::Milli => "unit-ms",
        // Absolute time takes a step in seconds.
        TimeUnit::Sec | TimeUnit::Absolute => "unit-s",
        TimeUnit::Samples => "unit-samples",
    })
}

/// «Крок шкали» of a scale in `unit` whose step is `step` (`None`: as the main one's, which only an added axis, `added`, can
/// have), in a record with the network frequency `freq`.
fn step_item(unit: TimeUnit, freq: f64, step: Option<Step>, added: bool, pick: impl Fn(Option<Step>) -> MenuCmd + 'static) -> PanelRow<MenuCmd> {
    // Without a frequency there are no periods: the scale is automatic then.
    let periods = freq > 0.0;
    let step = step.map(|s| if s == Step::Periods && !periods { Step::Auto } else { s });
    let row = |key: &str, on, s| radio(key, &tr(key), ItemState { enabled: on, checked: step == s }, pick(s));
    let mut rows: Rows = added.then(|| row("step-main", true, None)).into_iter().collect();
    rows.extend([row("step-auto", true, Some(Step::Auto)), row("step-periods", periods, Some(Step::Periods))]);
    let own = step.and_then(|s| Some((s.number(unit)?, s.digits(unit)?)));
    let (least, most) = Step::limits(unit);
    let note = match (&own, step) {
        (Some((_, t)), _) => format!("{t} {}", unit_short(unit)),
        (None, None) => tr("step-main-note"),
        (None, Some(Step::Periods)) => tr("step-periods-note"),
        (None, Some(_)) => tr("step-auto-note"),
    };
    rows.push(PanelRow::Field(Num {
        key: egui::Id::new("step-own"),
        label: tr("step-own"),
        mark: Mark::Radio(own.is_some()),
        value: own.map(|o| o.0).or_else(|| Step::first_own(unit).number(unit)),
        least,
        most,
        decimals: Step::decimals(unit),
        unit: String::new(),
        arrows: false,
        on: true,
        after: (unit_short(unit), crate::theme::TEXT),
        set: std::rc::Rc::new(move |t| {
            let cmd = pick(Some(Step::own(unit, t.value())));
            if matches!(t, Told::Entered(_)) { Picked::Close(cmd) } else { Picked::Keep(cmd) }
        }),
    }));
    PanelRow::sub("step-scale", tr("step-scale"), true, rows).note(note)
}

/// The menu of the added time axis `id`: its unit, its zero (off with absolute time, which has none) and its step, a submenu
/// each, and what is done with the axis.
fn axis_menu(doc: &crate::app::Doc, id: u32) -> Rows {
    use crate::timeaxis::AxisZero;
    let Some(a) = doc.axis(id) else { return Vec::new() };
    let zeros = AxisZero::ALL.map(|z| radio(z.code(), &z.name(), ItemState { enabled: doc.zero_known(z), checked: a.zero == z }, MenuCmd::Axis(id, AxisCmd::Zero(z))));
    let units = unit_radios(a.unit, |u| MenuCmd::Axis(id, AxisCmd::Unit(u)));
    let unit_note = match a.unit {
        TimeUnit::Absolute => tr("axis-unit-absolute-note"),
        TimeUnit::Samples => tr("axis-unit-samples-note"),
        u => unit_short(u),
    };
    let zero_note = match a.zero {
        _ if a.unit == TimeUnit::Absolute => String::new(),
        AxisZero::Start => tr("axis-zero-start-note"),
        AxisZero::Trigger => tr("axis-zero-trigger-note"),
        AxisZero::Visor(k) => tr(["visor-v1", "visor-v2", "visor-v3"][k.min(2)]),
    };
    let mut rows = vec![
        PanelRow::sub("axis-unit", tr("axis-unit"), true, units).note(unit_note),
        PanelRow::sub("axis-zero", tr("axis-zero"), a.unit != TimeUnit::Absolute, zeros.into()).note(zero_note),
        step_item(a.unit, doc.osc.line_freq, a.step, true, move |s| MenuCmd::Axis(id, AxisCmd::Step(s))),
        PanelRow::Sep,
    ];
    for (key, c) in [("axis-rename", AxisCmd::Rename), ("cmenu-hide", AxisCmd::Hide), ("axis-delete", AxisCmd::Delete)] {
        rows.push(cmd(key, true, MenuCmd::Axis(id, c)));
    }
    rows
}

/// The time-axis band's menu: the units, «Крок шкали», «Сітка» and «Різниця між візирами» (checked while the band is
/// shown); all always enabled.
fn time_axis_menu(doc: &crate::app::Doc) -> Rows {
    let on = |checked| ItemState { enabled: true, checked };
    let mut rows = unit_radios(doc.time_unit, MenuCmd::TimeUnit);
    let step = step_item(doc.time_unit, doc.osc.line_freq, Some(doc.ruler_step), false, |s| MenuCmd::RulerStep(s.unwrap_or_default()));
    rows.extend([PanelRow::Sep, step, PanelRow::Sep, check("rmenu-grid", &tr("rmenu-grid"), on(doc.show_grid), MenuCmd::Grid), check("rmenu-diff-band", &tr("rmenu-diff-band"), on(doc.diff_band), MenuCmd::DiffBand)]);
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
