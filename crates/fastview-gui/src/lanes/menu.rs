//! The lanes' context menus: what opens them, their rows and submenus, and the commands they run.

use super::*;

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
    /// A mark under the pointer in the plot: `comment_menu`.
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
            if i >= doc.marks.len() {
                self.lane_menu = None;
                return;
            }
        }
        if matches!(menu.kind, LaneMenuKind::Axis(id) if doc.axis(id).is_none()) {
            self.lane_menu = None;
            return;
        }
        // Paste: the clipboard format and no pending channel.
        let can_paste = self.clip.available() && !crate::merge_ui::has_pending_paste(doc);
        let (time_unit, grid, band) = (doc.time_unit, doc.show_grid, doc.diff_band);
        let diags = self.channel_menu_diagrams(ai);
        let mut chosen: Option<MenuCmd> = None;
        // The keyboard state: reset for a new menu, rows counted afresh.
        ctx.data_mut(|d| {
            let k: &mut MenuKeys = d.get_temp_mut_or_default(menu_keys_id());
            if k.serial != menu.serial {
                *k = MenuKeys { serial: menu.serial, ..Default::default() };
            }
            k.count = 0;
            k.enabled.clear();
            k.subs.clear();
        });
        let menu_id = egui::Id::new("fv_lane_menu").with(menu.serial);
        let area = egui::Area::new(menu_id)
            .kind(egui::UiKind::Menu)
            .order(egui::Order::Foreground)
            .fixed_pos(crate::popmenu::menu_pos(ctx, menu_id, menu.pos, None))
            .constrain_to(crate::popmenu::bounds(ctx, menu.pos))
            .show(ctx, |ui| {
                crate::popmenu::menu_frame(ui, |ui| {
                    crate::popmenu::cut_to_screen(ui, menu_id, menu.pos, None, |ui| {
                        let mut pick = |c: MenuCmd| chosen = Some(c);
                        match menu.kind {
                            LaneMenuKind::Channels => channel_menu(ui, doc, can_paste, &diags, &mut pick),
                            LaneMenuKind::TimeAxis => time_axis_menu(ui, time_unit, grid, band, &mut pick),
                            LaneMenuKind::Axis(id) => axis_menu(ui, doc, id, &mut |c| pick(MenuCmd::Axis(id, c))),
                            LaneMenuKind::Comment(i) => comment_menu(ui, &doc.marks[i], i, &mut pick),
                        }
                    });
                });
            });
        let menu_rect = area.response.rect;
        ctx.data_mut(|d| d.insert_temp(menu_rect_id(), menu_rect));
        // The open submenu belongs to the menu: a press in it is not a press outside (only this menu's submenu: a
        // closed menu's rect is never read).
        let rect = sub_rect(ctx, menu.serial).map_or(menu_rect, |s| menu_rect.union(s));
        // ↑ / ↓ over the rows, the disabled ones too (wrapping; a
        // grey bar on a greyed row); Enter picks an enabled one on the
        // next pass. A submenu's keys are a Win32 popup's, as `popmenu`'s
        // (#426): → or Enter on its item goes in with its first row hot,
        // ↑ / ↓ move over its rows, Enter picks, ← goes back out and closes
        // it, Esc goes back out first.
        // Taken from the input, as a Win32 menu loop eats its keys.
        let (up, down, enter, right, left, esc_key) = ctx.input_mut(|i| {
            let mut k = |key| i.consume_key(egui::Modifiers::NONE, key);
            (k(egui::Key::ArrowUp), k(egui::Key::ArrowDown), k(egui::Key::Enter), k(egui::Key::ArrowRight), k(egui::Key::ArrowLeft), k(egui::Key::Escape))
        });
        let mut esc = esc_key;
        ctx.data_mut(|d| {
            let k: &mut MenuKeys = d.get_temp_mut_or_default(menu_keys_id());
            (k.activate, k.sub_activate) = (false, false);
            if k.in_sub {
                let n = k.sub_count;
                if (up || down) && n > 0 {
                    let i = k.sub_hot.unwrap_or(if down { n - 1 } else { 0 });
                    k.sub_hot = Some(if down { (i + 1) % n } else { (i + n - 1) % n });
                }
                if left || esc_key {
                    (k.in_sub, k.sub_hot) = (false, None);
                    esc = false;
                    if left {
                        d.remove::<(u64, usize)>(sub_state_id());
                    }
                } else if enter && k.sub_hot.is_some() {
                    k.sub_activate = true;
                }
                return;
            }
            let n = k.enabled.len();
            if (up || down) && n > 0 {
                let mut i = k.hot.unwrap_or(if down { n - 1 } else { 0 });
                i = if down { (i + 1) % n } else { (i + n - 1) % n };
                k.hot = Some(i);
            }
            let parent = k.hot.and_then(|h| k.subs.iter().find(|s| s.0 == h)).copied();
            match parent {
                Some((_, which, true)) if right || enter => {
                    (k.in_sub, k.sub_hot) = (true, Some(0));
                    let serial = k.serial;
                    d.insert_temp(sub_state_id(), (serial, which));
                }
                Some(_) => {}
                None if enter && k.hot.is_some() => k.activate = true,
                None => {}
            }
        });
        if up || down || enter || right || left || esc_key {
            ctx.request_repaint();
        }
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p)));
        if chosen.is_some() || esc || pressed_outside {
            ctx.data_mut(|d| d.remove::<(u64, Rect)>(sub_rect_id()));
        }
        if chosen.is_some() || esc {
            self.lane_menu = None;
        }
        if pressed_outside {
            self.lane_menu = None;
            self.lane_menu_eat = true;
        }
        if let Some(c) = chosen {
            self.run_menu_cmd(ai, c);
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
            MenuCmd::Limits => self.dlg.limits = self.docs.get(ai).and_then(|d| crate::limits_dlg::LimitsDlg::of(d)),
            MenuCmd::NameFormat(part) => self.toggle_name_part(ai, part),
            MenuCmd::Duplicate | MenuCmd::Delete => {
                let keys: Vec<ChanKey> = self.docs.get(ai).map(|d| d.selection.iter().copied().collect()).unwrap_or_default();
                if matches!(cmd, MenuCmd::Delete) { self.ask_delete(ai, &keys) } else { self.duplicate_channels(ai, &keys) }
            }
            MenuCmd::Cmd(c) => self.dispatch(c),
            MenuCmd::EditComment(i) => self.open_comment_editor(ai, i),
            MenuCmd::EditLevel(i) => {
                let level = |d: &Doc| if let MarkKind::Level { chan, mode, value, .. } = d.marks.get(i)?.kind { Some(d.shown_level(chan, mode, value)) } else { None };
                if let Some(value) = self.docs.get(ai).and_then(|d| level(d)) {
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
                    MenuCmd::LockComment(i) => d.mark_step(|all| all[i].locked = !all[i].locked),
                    MenuCmd::DeleteComment(i) => {
                        // The selection goes with it.
                        d.mark_step(|all| {
                            all.remove(i);
                        });
                        d.comment_hot = None;
                    }
                    MenuCmd::HideComment(i) => d.mark_step(|all| all[i].hidden = !all[i].hidden),
                    _ => {}
                }
            }
        }
    }
}

/// The view menus' keyboard state (a Win32 popup's ↑ / ↓ / Enter): the
/// rows are counted as they are laid out each frame.
#[derive(Debug, Clone, Default)]
pub(super) struct MenuKeys {
    serial: u64,
    pub(super) hot: Option<usize>,
    activate: bool,
    count: usize,
    pub(super) enabled: Vec<bool>,
    /// The rows that open a submenu, as laid out: (row, which submenu, enabled).
    pub(super) subs: Vec<(usize, usize, bool)>,
    /// The keys are in the open submenu (#426): its hot row, an Enter to pick it on the next pass, its rows as last
    /// laid out. Its rows are counted apart from the menu's.
    pub(super) in_sub: bool,
    pub(super) sub_hot: Option<usize>,
    sub_activate: bool,
    sub_count: usize,
}

pub(super) fn menu_keys_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_keys")
}

/// One row: laid out, counted, highlighted / picked by the keyboard.
fn menu_row(ui: &mut egui::Ui, label: &str, enabled: bool, mark: Option<&str>) -> bool {
    menu_row_keys(ui, label, None, enabled, mark)
}

fn menu_row_keys(ui: &mut egui::Ui, label: &str, keys: Option<&str>, enabled: bool, mark: Option<&str>) -> bool {
    menu_row_icon(ui, label, keys, enabled, mark, None)
}

/// A row with its image in the menu's column (the channel menu's items carry the
/// toolbar's glyphs).
fn menu_row_icon(ui: &mut egui::Ui, label: &str, keys: Option<&str>, enabled: bool, mark: Option<&str>, icon: Option<crate::popmenu::RowIcon>) -> bool {
    menu_row_resp(ui, label, keys, enabled, mark, icon).0
}

/// [`menu_row_icon`] with the row's response too.
fn menu_row_resp(ui: &mut egui::Ui, label: &str, keys: Option<&str>, enabled: bool, mark: Option<&str>, icon: Option<crate::popmenu::RowIcon>) -> (bool, egui::Response) {
    let mut k: MenuKeys = ui.ctx().data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
    let idx = k.count;
    k.count += 1;
    k.enabled.push(enabled);
    let hot = k.hot == Some(idx);
    let picked = enabled && hot && k.activate;
    ui.ctx().data_mut(|d| d.insert_temp(menu_keys_id(), k));
    let resp = crate::popmenu::mark_item_icon(ui, label, keys, enabled, mark, hot, icon);
    (resp.clicked() || picked, resp)
}

fn menu_item(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    menu_row(ui, label, enabled, None)
}

fn menu_check(ui: &mut egui::Ui, label: &str, st: ItemState) -> bool {
    menu_row(ui, label, st.enabled, st.checked.then_some("✓"))
}

fn menu_check_icon(ui: &mut egui::Ui, label: &str, st: ItemState, icon: crate::popmenu::RowIcon) -> bool {
    menu_row_icon(ui, label, None, st.enabled, st.checked.then_some("✓"), Some(icon))
}

/// The column images of the channel menu's items (our glyphs for the toolbar's).
fn mini_icon(m: crate::icons::Mini) -> impl Fn(&egui::Painter, Rect, Color32) {
    move |p, r, c| crate::icons::paint_mini(p, r, m, c)
}

fn big_icon(i: crate::icons::Icon) -> impl Fn(&egui::Painter, Rect, Color32) {
    move |p, r, c| crate::icons::paint(p, r, i, c)
}

fn menu_radio(ui: &mut egui::Ui, label: &str, st: ItemState) -> bool {
    menu_row(ui, label, st.enabled, st.checked.then_some("•"))
}

/// The channel menu (stats panel), in its fixed order; every item acts on the
/// selected channels. Diagram flags are radio-styled (SetRadio), the rest
/// check-styled (SetCheck), as Win32 menus mark them.
fn channel_menu(ui: &mut egui::Ui, doc: &crate::app::Doc, can_paste: bool, diags: &[Vec<DiagRow>; 3], pick: &mut dyn FnMut(MenuCmd)) {
    // An item that would do nothing to what is selected is off (#628), as the ribbon's buttons are.
    let curves = doc.curve_selected();
    let curve_state = |st: ItemState| ItemState { enabled: st.enabled && curves, ..st };
    for (i, (label, f)) in [
        (tr("cmenu-on-freq"), ChanFlag::OnFreq),
        (tr("cmenu-on-vector"), ChanFlag::OnVector),
        (tr("cmenu-on-circle"), ChanFlag::OnCircle),
    ]
    .into_iter()
    .enumerate()
    {
        // With several diagrams of the type the item is a submenu listing each (#426).
        if diags[i].len() > 1 {
            let rows: Vec<(String, ItemState)> = diags[i].iter().map(|r| (r.name.clone(), r.st)).collect();
            submenu(ui, &label, i, curve_state(doc.flag_state(f)).enabled, &rows, &mut |row| pick(match diags[i][row].pane {
                p if p.n == 0 => MenuCmd::Flag(f),
                p => MenuCmd::CopyFlag(p),
            }));
        } else if menu_radio(ui, &label, curve_state(doc.flag_state(f))) {
            pick(MenuCmd::Flag(f));
        }
    }
    crate::popmenu::separator(ui);
    let adc = doc.flag_state(ChanFlag::Adc);
    if menu_check(ui, &tr("cmenu-adc"), ItemState { enabled: adc.enabled && doc.adc_selected(), ..adc }) {
        pick(MenuCmd::Flag(ChanFlag::Adc));
    }
    crate::popmenu::separator(ui);
    if menu_item(ui, &tr("cmenu-hide"), true) {
        pick(MenuCmd::Hide);
    }
    crate::popmenu::separator(ui);
    use crate::icons::Icon;
    use crate::icons::Mini;
    for (label, m, g) in [
        (tr("cmenu-instant"), ValueMode::Instant, Mini::Instant),
        (tr("cmenu-rms"), ValueMode::Rms, Mini::RmsMode),
        (tr("cmenu-h1"), ValueMode::H1, Mini::Harm1),
    ] {
        if menu_check_icon(ui, &label, curve_state(doc.mode_state(m)), &mini_icon(g)) {
            pick(MenuCmd::Mode(m));
        }
    }
    crate::popmenu::separator(ui);
    if menu_check_icon(ui, &tr("cmenu-invert"), doc.flag_state(ChanFlag::Invert), &big_icon(Icon::Invert)) {
        pick(MenuCmd::Flag(ChanFlag::Invert));
    }
    if menu_check_icon(ui, &tr("cmenu-remove-dc"), curve_state(doc.flag_state(ChanFlag::RemoveDc)), &big_icon(Icon::RemoveDc)) {
        pick(MenuCmd::Flag(ChanFlag::RemoveDc));
    }
    if menu_row_icon(ui, &tr("cmenu-reset-zoom"), None, curves, None, Some(&mini_icon(Mini::Reset))) {
        pick(MenuCmd::ResetZoom);
    }
    if menu_item(ui, &tr("cmenu-rect-zoom"), true) {
        pick(MenuCmd::Cmd(Command::RectZoom));
    }
    if menu_item(ui, &tr("cmenu-limits"), !doc.limit_targets().is_empty()) {
        pick(MenuCmd::Limits);
    }
    if doc.limits_selected() && menu_item(ui, &tr("cmenu-limits-reset"), true) {
        pick(MenuCmd::ResetLimits);
    }
    if menu_check(ui, &tr("cmenu-level-line"), ItemState { enabled: true, checked: doc.comment_mode == 2 }) {
        pick(MenuCmd::Cmd(Command::CommentMode(2)));
    }
    crate::popmenu::separator(ui);
    // The channel menu carries the accelerators' text after a tab.
    if menu_row_icon(ui, &tr("cmenu-copy-merge"), Some("Ctrl+C"), doc.can_copy(), None, Some(&big_icon(Icon::Copy))) {
        pick(MenuCmd::CopyMerge);
    }
    if menu_row_icon(ui, &tr("cmenu-paste-merge"), Some("Ctrl+V"), can_paste, None, Some(&big_icon(Icon::Paste))) {
        pick(MenuCmd::PasteMerge);
    }
    crate::popmenu::separator(ui);
    if menu_item(ui, &tr("cmenu-combine"), doc.can_combine()) {
        pick(MenuCmd::Combine);
    }
    if menu_item(ui, &tr("cmenu-split"), doc.can_split()) {
        pick(MenuCmd::Split);
    }
    crate::popmenu::separator(ui);
    // The name's format: three toggles over the selected channels (#453), beside its colour.
    let parts = crate::app::NamePart::ALL;
    let rows: Vec<(String, ItemState)> = parts.iter().map(|&p| (tr(name_part_key(p)), doc.name_part_state(p))).collect();
    submenu(ui, &tr("cmenu-name"), NAME_SUBMENU, doc.channel_selected(), &rows, &mut |row| pick(MenuCmd::NameFormat(parts[row])));
    if menu_item(ui, &tr("cmenu-name-color"), true) {
        pick(MenuCmd::NameColor);
    }
    if menu_item(ui, &tr("cmenu-plot-color"), true) {
        pick(MenuCmd::Color);
    }
    crate::popmenu::separator(ui);
    let keys: Vec<ChanKey> = doc.selection.iter().copied().collect();
    let count = doc.channels_of(&keys).len();
    if menu_item(ui, &count_label("cmenu-duplicate", count), doc.can_duplicate(&keys)) {
        pick(MenuCmd::Duplicate);
    }
    if menu_item(ui, &count_label("cmenu-delete", count), doc.can_delete(&keys)) {
        pick(MenuCmd::Delete);
    }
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

fn sub_state_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_sub")
}

/// Where the open channel menu's submenu is (its window) with the menu's serial, for the press-outside test of the
/// menu.
pub(crate) fn sub_rect_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_sub_rect")
}

/// The open submenu's window of menu `serial` (none of another menu: one closed with its submenu open).
fn sub_rect(ctx: &egui::Context, serial: u64) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<(u64, Rect)>(sub_rect_id())).filter(|s| s.0 == serial).map(|s| s.1)
}

/// The menu's own window as last drawn, where its submenu opens.
pub(crate) fn menu_rect_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_rect")
}

/// The channel menu's submenu «Назва» among its submenus (0–2 are the diagram types').
const NAME_SUBMENU: usize = 3;

/// The submenu of an added time axis' menu, the choice of its zero.
const ZERO_SUBMENU: usize = 4;

/// A toggle's text in «Назва».
pub(crate) fn name_part_key(p: crate::app::NamePart) -> &'static str {
    match p {
        crate::app::NamePart::Bold => "cmenu-name-bold",
        crate::app::NamePart::Italic => "cmenu-name-italic",
        crate::app::NamePart::Underline => "cmenu-name-underline",
    }
}

/// An item with a submenu arrow and its rows, each a check item: the diagrams of one type (diagram №1 is the record's
/// own flag), or the name's format toggles. It opens under the pointer, a click, or → / Enter on it (its first row
/// hot, [`MenuKeys::in_sub`]) and stays while the pointer is on it or on the submenu or the keys are in it; a row
/// picked calls `on_pick` with its index.
fn submenu(ui: &mut egui::Ui, label: &str, which: usize, enabled: bool, rows: &[(String, ItemState)], on_pick: &mut dyn FnMut(usize)) {
    let ctx = ui.ctx().clone();
    let k0: MenuKeys = ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
    let serial = k0.serial;
    let open = ctx.data(|d| d.get_temp::<(u64, usize)>(sub_state_id())).is_some_and(|s| s == (serial, which));
    let (opened, resp) = menu_row_resp(ui, label, Some("▸"), enabled, None, None);
    let at_row = k0.count;
    let sub_rect = sub_rect(&ctx, serial);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let on_it = pointer.is_some_and(|p| resp.rect.union(egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), resp.rect.y_range())).contains(p) || sub_rect.is_some_and(|r| r.contains(p)));
    let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    let now_open = enabled && (opened || resp.hovered() || (open && !(moved && !on_it)));
    ctx.data_mut(|d| {
        let k: &mut MenuKeys = d.get_temp_mut_or_default(menu_keys_id());
        k.subs.push((at_row, which, enabled));
        if !now_open && open {
            // The pointer took it away: the keys are back in the menu.
            (k.in_sub, k.sub_hot) = (false, None);
        }
        if now_open {
            d.insert_temp(sub_state_id(), (serial, which));
        } else if open {
            d.remove::<(u64, usize)>(sub_state_id());
        }
    });
    if !now_open {
        if sub_rect.is_some() && open {
            ctx.data_mut(|d| d.remove::<(u64, Rect)>(sub_rect_id()));
        }
        return;
    }
    let menu = ctx.data(|d| d.get_temp::<egui::Rect>(menu_rect_id()));
    let at = egui::pos2(menu.map_or(resp.rect.right() + 8.0, |m| m.right() - 2.0), resp.rect.top() - crate::dpi::s(3.0));
    let id = egui::Id::new("fv_lane_menu_sub_area").with(serial);
    let k: MenuKeys = ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
    let area = egui::Area::new(id)
        .kind(egui::UiKind::Menu)
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .constrain_to(crate::popmenu::bounds(&ctx, at))
        .show(&ctx, |ui| {
            crate::popmenu::menu_frame(ui, |ui| {
                for (i, (name, st)) in rows.iter().enumerate() {
                    // The submenu's rows: hot and picked by its own keys, not counted among the menu's.
                    let hot = k.in_sub && k.sub_hot == Some(i);
                    let resp = crate::popmenu::mark_item_icon(ui, name, None, st.enabled, st.checked.then_some("✓"), hot, None);
                    if resp.clicked() || (hot && k.sub_activate && st.enabled) {
                        on_pick(i);
                    }
                }
            });
        });
    ctx.data_mut(|d| {
        d.insert_temp(sub_rect_id(), (serial, area.response.rect));
        d.get_temp_mut_or_default::<MenuKeys>(menu_keys_id()).sub_count = rows.len();
    });
}

/// The units of a time axis, the one it has marked.
fn unit_radios(ui: &mut egui::Ui, unit: TimeUnit, pick: &mut dyn FnMut(TimeUnit)) {
    for (u, key) in crate::timeaxis::UNITS {
        if menu_radio(ui, &tr(key), ItemState { enabled: true, checked: unit == u }) {
            pick(u);
        }
    }
}

/// The menu of the added time axis `id`: its unit, its zero (a submenu, off with absolute time, which has none), and what
/// is done with the axis.
fn axis_menu(ui: &mut egui::Ui, doc: &crate::app::Doc, id: u32, pick: &mut dyn FnMut(AxisCmd)) {
    use crate::timeaxis::AxisZero;
    let Some(a) = doc.axis(id) else { return };
    unit_radios(ui, a.unit, &mut |u| pick(AxisCmd::Unit(u)));
    crate::popmenu::separator(ui);
    let rows: Vec<(String, ItemState)> = AxisZero::ALL.iter().map(|&z| (z.name(), ItemState { enabled: doc.zero_known(z), checked: a.zero == z })).collect();
    submenu(ui, &tr("axis-zero"), ZERO_SUBMENU, a.unit != TimeUnit::Absolute, &rows, &mut |row| pick(AxisCmd::Zero(AxisZero::ALL[row])));
    crate::popmenu::separator(ui);
    for (key, c) in [("axis-rename", AxisCmd::Rename), ("cmenu-hide", AxisCmd::Hide), ("axis-delete", AxisCmd::Delete)] {
        if menu_item(ui, &tr(key), true) {
            pick(c);
        }
    }
}

/// The time-axis band's menu: the RulerState radios, «Сітка» and
/// «Різниця між візирами» (checked while the band is shown);
/// all always enabled.
fn time_axis_menu(ui: &mut egui::Ui, unit: TimeUnit, grid: bool, band: bool, pick: &mut dyn FnMut(MenuCmd)) {
    unit_radios(ui, unit, &mut |u| pick(MenuCmd::TimeUnit(u)));
    crate::popmenu::separator(ui);
    if menu_check(ui, &tr("rmenu-grid"), ItemState { enabled: true, checked: grid }) {
        pick(MenuCmd::Grid);
    }
    crate::popmenu::separator(ui);
    if menu_check(ui, &tr("rmenu-diff-band"), ItemState { enabled: true, checked: band }) {
        pick(MenuCmd::DiffBand);
    }
}

/// The menu of the mark under the pointer, relabelled by its kind:
/// a moment (a visor) or a level line (the `kind` argument of the `kmenu-*` keys);
/// «Змінити рівень» exists only for a level line.
fn comment_menu(ui: &mut egui::Ui, c: &Mark, i: usize, pick: &mut dyn FnMut(MenuCmd)) {
    let level = matches!(c.kind, MarkKind::Level { .. });
    let kind: &str = match c.kind {
        MarkKind::Time { .. } | MarkKind::Text { .. } => "visor",
        MarkKind::Level { .. } => "level",
        MarkKind::Interval { .. } | MarkKind::Kept(_) => "area",
    };
    if menu_item(ui, &tr("kmenu-edit"), true) {
        pick(MenuCmd::EditComment(i));
    }
    let lock = tr_args(if c.locked { "kmenu-unlock" } else { "kmenu-lock" }, &[("kind", kind.into())]);
    if menu_check(ui, &lock, ItemState { enabled: true, checked: c.locked }) {
        pick(MenuCmd::LockComment(i));
    }
    if menu_item(ui, &tr_args("kmenu-delete", &[("kind", kind.into())]), true) {
        pick(MenuCmd::DeleteComment(i));
    }
    // Checked while the comment is shown, «Приховати коментар»
    // (`kmenu-hide`) then, «Відображати коментар» (`kmenu-show`) when hidden.
    let hide = tr(if c.hidden { "kmenu-show" } else { "kmenu-hide" });
    if menu_check(ui, &hide, ItemState { enabled: true, checked: !c.hidden }) {
        pick(MenuCmd::HideComment(i));
    }
    if level && menu_item(ui, &tr("kmenu-edit-level"), true) {
        pick(MenuCmd::EditLevel(i));
    }
}
