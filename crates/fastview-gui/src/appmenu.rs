//! The application menu (button 1, «Файл»): the same items and pages as before, restyled flat with the design's tokens
//! (white panel, 1 pt `line` border, radius 6, `sunken` hover and right column); its texts are language keys.
//! Opened from the File button of the ribbon (`ribbon.rs`), by F10 + F, and on the recent documents' column.

use crate::app::{App, Command};
use crate::dpi::{img, s};
use crate::i18n::{self, tr};
use crate::icons::{self, Icon};
use crate::keytips::Target;
use crate::tips;
use crate::widgets::panel::cut;
use crate::widgets::panel::keys::{Did, Keys, Stop, Way};
use eframe::egui::{self, Color32};

/// Where the application menu keeps what its right column shows, with the pass number it was last drawn in.
pub fn app_sub_id() -> egui::Id {
    egui::Id::new("fv_app_menu_sub")
}

/// The application menu's right column contents besides the recent files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppSub {
    Print,
    Extras,
}

/// A main panel item: its label key, enabled, its command, the sub-items it shows.
type MainItem = (&'static str, bool, Option<Command>, Option<AppSub>);

/// A row of the right column.
struct SideRow {
    face: SideFace,
    on: bool,
    cmd: Command,
    target: Option<Target>,
}

enum SideFace {
    /// A title, its description and an image, by their language keys.
    Large(&'static str, &'static str, Icon),
    /// A text, and a tooltip; none: "".
    Plain(String, String),
}

impl SideRow {
    fn key(&self) -> egui::Id {
        match &self.face {
            SideFace::Large(label, ..) => egui::Id::new(label),
            SideFace::Plain(text, tip) => egui::Id::new((text, tip)),
        }
    }
}

/// What the open menu keeps from pass to pass: the keys' place, how far its columns are scrolled and whose rows the right
/// one shows. Forgotten when a pass goes by without the menu.
#[derive(Clone, Default)]
struct Kept {
    keys: Keys,
    left: f32,
    right: f32,
    of: Option<AppSub>,
    pass: u64,
}

/// The menu panel's width and its item column's, in design points at 100 %.
fn main_w() -> f32 {
    s(552.0)
}

fn main_left_w() -> f32 {
    s(252.0)
}

fn main_right_w() -> f32 {
    main_w() - main_left_w() - s(18.0)
}

/// The panel's ground from its corner `o` down to `bottom`: a white rounded panel with a 1 pt `line` border, the right
/// column on `sunken`, the columns divided by a `line`.
fn panel_ground(ppp: f32, o: egui::Pos2, bottom: f32) -> egui::Shape {
    let p = crate::theme::palette();
    let whole = egui::Rect::from_min_max(o, egui::pos2(o.x + main_w(), bottom));
    let div = o.x + s(7.0) + main_left_w() + s(1.0);
    let right = egui::Rect::from_min_max(egui::pos2(div, whole.top() + 1.0), egui::pos2(whole.right() - 1.0, whole.bottom() - 1.0));
    let r = crate::theme::RADIUS;
    // The divider on the right column's first pixels, not across its edge.
    let line = crate::oscgeom::px_snap(ppp, div, 1.0);
    egui::Shape::Vec(vec![
        egui::Shape::rect_filled(whole, r, p.window),
        egui::Shape::rect_filled(right, egui::Rounding { nw: 0.0, ne: r - 1.0, se: r - 1.0, sw: 0.0 }, p.sunken),
        egui::Shape::line_segment([egui::pos2(line, whole.top() + 1.0), egui::pos2(line, whole.bottom() - 1.0)], egui::Stroke::new(1.0f32, p.line)),
        crate::outline::shape(ppp, whole, r, egui::Color32::TRANSPARENT, egui::Stroke::new(1.0f32, p.line)),
    ])
}

/// `key`'s text in the item slot: shrunk or cut to fit, the full text in a tooltip when cut.
fn slot_text(ui: &egui::Ui, key: &str, id: &str, at: egui::Pos2, ink: Color32, resp: &egui::Response) {
    let ctx = ui.ctx();
    let Some(f) = i18n::slot_fit(ctx, key, id) else { return };
    let font = egui::FontId::new(f.size, egui::FontFamily::Proportional);
    let g = ui.fonts(|fonts| fonts.layout_no_wrap(f.text.clone(), font, ink));
    let top = (at.y - g.size().y / 2.0).round();
    ui.painter().galley(egui::pos2(at.x, top), g, ink);
    if f.cut {
        tips::pointer_tip(ui, resp, "", &tr(key), false);
    }
}

/// The heights of the left column's rows with the lines between them: where row `k` begins, its height.
fn main_row(k: usize) -> (f32, f32) {
    let h = img(32.0) + s(12.0);
    // A line of 4 before the fourth row and every later one.
    (k as f32 * h + 4.0 * k.saturating_sub(2) as f32, h)
}

/// The header's height over the right column's rows, and a plain row's.
fn side_row_h() -> f32 {
    s(30.0)
}

/// A row's hover ground.
fn hover_ground(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_filled(rect.shrink2(egui::vec2(s(2.0), 1.0)), crate::theme::RADIUS - 2.0, crate::theme::SUNKEN);
}

/// One item of the main panel's column: the icon at the left, the text from the icon's right, a chevron at the right
/// for one with sub-items. `lit`: it is hot, or its sub-items show; and whether the pointer on it makes it so.
fn main_entry(ui: &mut egui::Ui, icon: Option<Icon>, key: &str, enabled: bool, lit: (bool, bool), arrow: bool) -> egui::Response {
    let p = crate::theme::palette();
    let side = img(32.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(main_left_w(), side + s(12.0)), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    if lit.0 || lit.1 && enabled && resp.hovered() {
        hover_ground(ui.painter(), rect);
    }
    let ink = if enabled { p.text } else { p.disabled() };
    if let Some(icon) = icon {
        let image = egui::Rect::from_min_size(egui::pos2(rect.left() + s(6.0), rect.center().y - side / 2.0), egui::vec2(side, side));
        icons::paint(ui.painter(), image.shrink(4.0 * side / 32.0), icon, if enabled { p.icon } else { p.disabled() });
    }
    slot_text(ui, key, "item", egui::pos2(rect.left() + side + s(12.0), rect.center().y), ink, &resp);
    if arrow {
        let c = egui::pos2(rect.right() - s(12.0), rect.center().y);
        let st = egui::Stroke::new(1.5f32, if enabled { p.muted } else { p.disabled() });
        ui.painter().line_segment([c + egui::vec2(-2.0, -4.0), c + egui::vec2(2.0, 0.0)], st);
        ui.painter().line_segment([c + egui::vec2(2.0, 0.0), c + egui::vec2(-2.0, 4.0)], st);
    }
    resp
}

/// The right column's header: its title in the bold face from the left, a `line` under it.
fn main_header(ui: &mut egui::Ui, key: &str) {
    let p = crate::theme::palette();
    let (r, _) = ui.allocate_exact_size(egui::vec2(main_right_w(), s(30.0)), egui::Sense::hover());
    let ctx = ui.ctx().clone();
    // The slot's own measure needs the bold face; a bare context (a test) has none and measures the regular one.
    let bold = ctx.fonts(|f| crate::lanes::bold_font(f, 12.0)).is_some();
    let face = if bold { i18n::Face::Bold } else { i18n::Face::Regular };
    let f = i18n::fit(&ctx, &tr(key), face, crate::dpi::font(12.0), main_right_w() - s(12.0));
    let font = crate::ribbon::bold_id(&ctx, f.size);
    let g = ui.fonts(|fonts| fonts.layout_no_wrap(f.text, font, p.text));
    ui.painter().galley(egui::pos2(r.left() + s(8.0), (r.center().y - g.size().y / 2.0).round()), g, p.text);
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0f32, p.line));
}

/// A row of the right column (a recent document, a «More» entry): the text from the left, the hover ground.
fn plain_row(ui: &mut egui::Ui, text: &str, lit: (bool, bool)) -> egui::Response {
    let p = crate::theme::palette();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(main_right_w(), side_row_h()), egui::Sense::click());
    if lit.0 || lit.1 && resp.hovered() {
        hover_ground(ui.painter(), rect);
    }
    let room = rect.width() - s(16.0);
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let shown = if ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), p.text).size().x) <= room { text.to_owned() } else { crate::dialogs::ellipsize(ui, text, font.clone(), room) };
    let g = ui.fonts(|f| f.layout_no_wrap(shown, font, p.text));
    ui.painter().galley(egui::pos2(rect.left() + s(8.0), (rect.center().y - g.size().y / 2.0).round()), g, p.text);
    resp
}

/// The tooltip of the left column's item `label`, for the two whose difference their names do not tell.
fn main_tip(label: &str) -> Option<(&'static str, &'static str)> {
    match label {
        "menu-save" => Some(("tip-save-title", "tip-save-desc")),
        "menu-save-as" => Some(("tip-save-as-title", "tip-save-as-desc")),
        _ => None,
    }
}

impl App {
    /// The left column's ten items: (label key, enabled, command, sub-items). The one table a click and a keytip share.
    pub(crate) fn main_items(&self) -> [MainItem; 10] {
        let has_doc = self.active_doc().is_some();
        let close_cmd = self.active.map(Command::CloseDoc);
        [
            ("menu-open", true, Some(Command::Open), None),
            ("menu-save", self.can_save(), Some(Command::Save), None),
            ("menu-save-as", has_doc, Some(Command::SaveAs), None),
            ("menu-explorer", true, Some(Command::ToggleExplorer), None),
            ("menu-print", has_doc, Some(Command::Print), Some(AppSub::Print)),
            ("menu-file-params", has_doc, Some(Command::FileParams), None),
            ("menu-comments", self.hdr_comment_enabled(), Some(Command::HdrComment), None),
            ("menu-load-settings", has_doc, Some(Command::LoadSettings), None),
            ("menu-settings", true, Some(Command::Settings), None),
            ("menu-close", close_cmd.is_some(), close_cmd, None),
        ]
    }

    /// The left column's rows: the ten items and «Додатково».
    fn main_rows(&self) -> impl Iterator<Item = MainItem> {
        self.main_items().into_iter().chain([("menu-extras", true, None, Some(AppSub::Extras))])
    }

    /// The right column's rows: the print commands, «Додатково», or the recent documents.
    fn side_rows(&self, sub: Option<AppSub>) -> Vec<SideRow> {
        let has_doc = self.active_doc().is_some();
        match sub {
            Some(AppSub::Print) => [
                ("menu-page-setup", "menu-page-setup-desc", true, Command::PageSetup, Icon::Pages),
                ("menu-preview", "menu-preview-desc", has_doc, Command::PrintPreview, Icon::ZoomIn),
                ("menu-print-doc", "menu-print-doc-desc", has_doc, Command::Print, Icon::Print),
                ("menu-save-pdf", "menu-save-pdf-desc", has_doc, Command::SavePdf, Icon::Save),
            ]
            .map(|(label, desc, on, cmd, icon)| SideRow { face: SideFace::Large(label, desc, icon), on, cmd, target: None })
            .into(),
            Some(AppSub::Extras) => [
                ("menu-demo", Command::Demo),
                ("menu-export-csv", Command::ExportCsv),
                ("menu-archive", Command::Archive),
                ("menu-open-fvb", Command::OpenFvb),
                ("menu-language-template", Command::LangTemplate),
                ("menu-channel-map", Command::ChannelMap),
                ("menu-export-image", Command::ExportImage),
                ("menu-about", Command::About),
            ]
            .map(|(key, cmd)| SideRow { face: SideFace::Plain(tr(key), String::new()), on: true, target: (cmd == Command::About).then_some(Target::About), cmd })
            .into(),
            None => {
                let cwd = std::env::current_dir().ok();
                let row = |(k, path): (usize, &std::path::PathBuf)| {
                    let name = mru_display(path, cwd.as_deref());
                    let text = if k < 10 { format!("{} {name}", k + 1) } else { name };
                    // The full path as a plain tip.
                    SideRow { face: SideFace::Plain(text, path.display().to_string()), on: true, cmd: Command::OpenPath(path.clone()), target: (k < 10).then_some(Target::Recent(k)) }
                };
                self.mru.iter().enumerate().map(row).collect()
            }
        }
    }

    /// The keys of the pass in the open menu: what they ask for. The right column they have brought up is in `kept`.
    fn app_menu_keys(&self, ctx: &egui::Context, kept: &mut Kept) -> Did {
        let items: Vec<MainItem> = self.main_rows().collect();
        // → goes to the right column from every row.
        let way = |i: &MainItem| if i.2.is_none() && i.3.is_some() { Way::Open } else { Way::Both };
        let rows: Vec<Stop> = items.iter().map(|i| Stop::Item { key: egui::Id::new(i.0), on: i.1, way: way(i), letter: None }).collect();
        let opens = |at: egui::Id| items.iter().find(|i| egui::Id::new(i.0) == at).and_then(|i| i.3);
        let beside = |at: egui::Id| self.side_rows(opens(at)).iter().map(|r| Stop::Item { key: r.key(), on: r.on, way: Way::Press, letter: None }).collect();
        // The right column is no submenu to the pointer: Esc closes the menu from it.
        if kept.keys.pointer && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            kept.keys.close_sub();
        }
        let did = kept.keys.run(ctx, &rows, &beside);
        if let (Did::Moved, Some(at)) = (did, kept.keys.hot) {
            kept.show(opens(at));
        }
        did
    }
}

impl Kept {
    /// The right column shows `sub`, from its first row.
    fn show(&mut self, sub: Option<AppSub>) {
        if self.of != sub {
            (self.of, self.right) = (sub, 0.0);
        }
    }
}

/// A column of the menu in `room`, its rows `total` high, cut to it where it is higher ([`cut`]) and `scroll`ed: `add` lays
/// the rows out from the top of the ui it gets. `hot`: where the row to bring into view begins, and its height.
fn column(ui: &mut egui::Ui, id: egui::Id, room: egui::Rect, total: f32, scroll: &mut f32, hot: Option<(f32, f32)>, add: impl FnOnce(&mut egui::Ui)) {
    if let Some((top, h)) = hot {
        *scroll = cut::scroll_to_show(*scroll, top, h, room.height() - 2.0 * cut::arrow_band());
    }
    let c = cut::cut(room, total, scroll);
    let rows = egui::Rect::from_min_size(c.rows.min - egui::vec2(0.0, *scroll), egui::vec2(room.width(), total));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rows).layout(egui::Layout::top_down(egui::Align::LEFT)));
    // (Without a cut nothing reaches over the edges that did not before.)
    if c.up.is_some() || c.down.is_some() {
        child.set_clip_rect(c.rows.intersect(ui.clip_rect()));
    }
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    add(&mut child);
    cut::follow(ui, id, &c, room, scroll, side_row_h());
}

impl App {
    /// The application menu's anchor over the File button's `rect` and, while open, its panel under it. Returns the
    /// anchor's response, whether the menu is open, and the keytip rects of its rows. A command chosen goes to `cmds`.
    pub(crate) fn app_menu(&mut self, ui: &mut egui::Ui, rect: egui::Rect, cmds: &mut Vec<Command>) -> (egui::Response, bool, Vec<(Target, egui::Rect, bool)>) {
        let p = crate::theme::palette();
        let sub_id = app_sub_id();
        let mut menu_rects: Vec<(Target, egui::Rect, bool)> = Vec::new();
        let mut out = None;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
            // Keytip «F» opens the menu from the keyboard.
            let bar_id = ui.id();
            if let Some(b) = &mut self.chrome.kt_bar {
                b.0 = bar_id;
            }
            if std::mem::take(&mut self.chrome.kt_open_menu) {
                self.kt_menu(ui.ctx(), true);
            }
            let anchor = egui::Button::new("").frame(false).min_size(rect.size());
            // The panel is flat and paints its own ground (`panel_ground`): egui's menu frame is set aside for this
            // popup.
            let saved_style = ui.ctx().style();
            ui.ctx().style_mut(|s| {
                s.visuals.window_fill = Color32::TRANSPARENT;
                s.visuals.window_stroke = egui::Stroke::NONE;
                s.visuals.menu_rounding = egui::Rounding::ZERO;
                s.visuals.popup_shadow = egui::epaint::Shadow::NONE;
                s.spacing.menu_margin = egui::Margin::ZERO;
            });
            let open = {
                let state = egui::menu::BarState::load(ui.ctx(), bar_id);
                let root: &Option<egui::menu::MenuRoot> = &state;
                if let Some(root) = root {
                    root.menu_state.write().rect.min = rect.left_bottom() + egui::vec2(0.0, s(2.0));
                }
                root.is_some()
            };
            // The keys are the menu's while it is open.
            let (ctx, frame) = (ui.ctx().clone(), ui.ctx().cumulative_pass_nr());
            let mut kept = ui.data(|d| d.get_temp::<Kept>(sub_id)).filter(|k| k.pass + 1 == frame).unwrap_or_default();
            // (A keytip has changed the page between the passes.)
            let shown = ui.data(|d| d.get_temp::<(Option<AppSub>, u64)>(sub_id)).filter(|s| s.1 + 1 == frame).and_then(|s| s.0);
            if shown != kept.of {
                kept.keys = Keys::default();
                kept.show(shown);
            }
            let did = if open { self.app_menu_keys(&ctx, &mut kept) } else { Did::Nothing };
            let app_button = egui::menu::menu_custom_button(ui, anchor, |ui| {
                // Hovering an item with sub-items shows them in the right column in place of the recent documents;
                // kept only while the menu stays open (stamped each pass).
                let o = ui.max_rect().min;
                let ground = ui.painter().add(egui::Shape::Noop);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let items: Vec<MainItem> = self.main_rows().collect();
                let side = self.side_rows(kept.of);
                let side_h = |r: &SideRow| match &r.face {
                    SideFace::Large(_, desc, _) => crate::popmenu::large_item_h(&ctx, &tr(desc), main_right_w()),
                    SideFace::Plain(..) => side_row_h(),
                };
                let left_h = { let (top, h) = main_row(items.len() - 1); top + h };
                let right_h: f32 = side.iter().map(&side_h).sum();
                // As high as its longer column, and no higher than the window leaves under the button: then each column
                // scrolls by itself.
                let most = crate::popmenu::bounds(&ctx, o).bottom() - o.y;
                let high = (left_h.max(side_row_h() + right_h) + 2.0 * s(6.0)).min(most);
                let (whole, _) = ui.allocate_exact_size(egui::vec2(main_w(), high), egui::Sense::hover());
                ui.painter().set(ground, panel_ground(ui.ctx().pixels_per_point(), o, whole.bottom()));
                let rows = egui::Rect::from_min_max(whole.min + egui::vec2(s(7.0), s(6.0)), whole.max - egui::vec2(0.0, s(6.0)));
                let moved = did == Did::Moved;
                let mut chosen = match did {
                    Did::Press { sub: false, at } => items.iter().find(|i| egui::Id::new(i.0) == at).and_then(|i| i.2.clone()),
                    Did::Press { sub: true, at } => side.iter().find(|r| r.key() == at).map(|r| r.cmd.clone()),
                    _ => None,
                };
                // One row is hot: the pointer's, when it moved after the last key.
                let pointing = kept.keys.pointer || kept.keys.hot.is_none() || ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
                // A keytip stands on a row that shows.
                let tip_at = |ui: &egui::Ui, r: egui::Rect| if ui.clip_rect().expand(0.5).contains_rect(r) { r } else { egui::Rect::NOTHING };
                let (now, mut left) = (kept.clone(), kept.left);
                let hot = now.keys.hot.and_then(|h| items.iter().position(|i| egui::Id::new(i.0) == h));
                // What the right column is beside, for the keys to come back to: its item, or the row they were on.
                let beside = items.iter().find(|i| i.3.is_some() && i.3 == now.of).map(|i| egui::Id::new(i.0)).or(now.keys.hot).unwrap_or(egui::Id::new(items[0].0));
                column(ui, sub_id.with("left"), rows.with_max_x(rows.left() + main_left_w()), left_h, &mut left, hot.filter(|_| moved && !now.keys.in_sub).map(main_row), |ui| {
                    for (k, (label, enabled, cmd, opens)) in items.into_iter().enumerate() {
                        // A separator after «Save as» and after every later item.
                        if k >= 3 {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(main_left_w(), 4.0), egui::Sense::hover());
                            ui.painter().hline(egui::Rangef::new(r.left() + img(32.0) + s(12.0), r.right() - s(8.0)), r.top() + 1.5, egui::Stroke::new(1.0f32, p.line));
                        }
                        let icon = [Icon::Open, Icon::Save, Icon::Save, Icon::Explorer, Icon::Print, Icon::Params, Icon::Comments, Icon::LoadSettings, Icon::Settings, Icon::CloseDoc].get(k).copied();
                        let r = main_entry(ui, icon, label, enabled || opens.is_some(), (hot == Some(k) && !pointing && !now.keys.in_sub || opens.is_some() && now.of == opens, pointing), opens.is_some());
                        let at = tip_at(ui, r.rect);
                        if k == 4 {
                            menu_rects.extend([(Target::PrintMain, at, enabled), (Target::PrintMenu, at, true)]);
                        } else if k < 10 {
                            menu_rects.push((Target::AppItem(k), at, enabled));
                        } else {
                            menu_rects.push((Target::Extras, at, true));
                        }
                        if let Some((title, desc)) = main_tip(label) {
                            crate::tips::pointer_tip(ui, &r, &tr(title), &tr(desc), true);
                        }
                        if r.hovered() && pointing {
                            kept.keys.close_sub();
                            kept.keys.point(false, Some(egui::Id::new(label)));
                            kept.show(opens);
                        }
                        if r.clicked() && enabled {
                            chosen = cmd.or(chosen.take());
                        }
                    }
                });
                kept.left = left;
                let right = egui::Rect::from_min_size(rows.min + egui::vec2(main_left_w() + s(3.0), 0.0), egui::vec2(main_right_w(), rows.height()));
                let title = match now.of {
                    Some(AppSub::Print) => "menu-print-title",
                    Some(AppSub::Extras) => "menu-extras-title",
                    None => "menu-recent-title",
                };
                main_header(&mut ui.new_child(egui::UiBuilder::new().max_rect(right)), title);
                let in_side = now.keys.sub_hot.filter(|_| now.keys.in_sub).and_then(|h| side.iter().position(|r| r.key() == h));
                let reveal = in_side.filter(|_| moved).map(|h| (side[..h].iter().map(&side_h).sum(), side_h(&side[h])));
                let mut scroll = kept.right;
                column(ui, sub_id.with("right"), right.with_min_y(right.top() + side_row_h()), right_h, &mut scroll, reveal, |ui| {
                    for (k, row) in side.into_iter().enumerate() {
                        let r = match &row.face {
                            SideFace::Large(label, desc, icon) => {
                                let icon = *icon;
                                let paint = move |p: &egui::Painter, r: egui::Rect, c: Color32| icons::paint(p, r, icon, c);
                                crate::popmenu::large_item(ui, &tr(label), &tr(desc), row.on, (in_side == Some(k) && !pointing, pointing), &paint)
                            }
                            SideFace::Plain(text, tip) => {
                                let r = plain_row(ui, text, (in_side == Some(k) && !pointing, pointing));
                                if !tip.is_empty() {
                                    tips::pointer_tip(ui, &r, "", tip, false);
                                }
                                r
                            }
                        };
                        if let Some(t) = row.target {
                            menu_rects.push((t, tip_at(ui, r.rect), true));
                        }
                        if r.hovered() && pointing {
                            kept.keys.open_sub(beside);
                            kept.keys.point(true, Some(row.key()));
                        }
                        if r.clicked() && row.on {
                            chosen = Some(row.cmd);
                        }
                    }
                });
                // (Another page begins at its top.)
                if kept.of == now.of {
                    kept.right = scroll;
                }
                if let Some(cmd) = chosen {
                    cmds.push(cmd);
                    ui.close_menu();
                }
                if did == Did::Close {
                    ui.close_menu();
                }
                kept.pass = frame;
                ui.data_mut(|d| {
                    d.insert_temp(sub_id, (kept.of, frame));
                    d.insert_temp(sub_id, kept);
                });
            });
            ui.ctx().set_style(saved_style);
            out = Some((app_button.response, open, bar_id));
        });
        let (resp, open, bar_id) = out.expect("the menu anchor is drawn");
        self.chrome.kt_bar = Some((bar_id, resp.rect, resp.id));
        (resp, open, menu_rects)
    }
}

/// A recent file's label: just its name when it lies in the current folder,
/// else its path shortened by [`abbreviate_name`] to 30 characters.
pub(crate) fn mru_display(path: &std::path::Path, cwd: Option<&std::path::Path>) -> String {
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if path.parent().is_some_and(|p| cwd.is_some_and(|c| p == c)) {
        return name;
    }
    let full = path.to_string_lossy();
    let full = if cfg!(windows) { full.replace('/', "\\") } else { full.into_owned() };
    abbreviate_name(&full, 30)
}

/// A path shortened to `max` characters: the whole path when it fits; else the root and its first folder,
/// «\...», and the shortest tail of folders and the name that fits; the bare name when not even
/// «root\first\...\name» does.
fn abbreviate_name(full: &str, max: usize) -> String {
    let sep = if full.contains('\\') { '\\' } else { '/' };
    let chars: Vec<char> = full.chars().collect();
    let n = chars.len();
    if n <= max {
        return full.to_string();
    }
    let name_start = chars.iter().rposition(|&c| c == sep).map_or(0, |i| i + 1);
    let name: String = chars[name_start..].iter().collect();
    let name_len = n - name_start;
    if max < name_len {
        return name;
    }
    // Past "C:" (or a leading separator), then one more folder.
    let mut cur = 2.min(n);
    while cur < n && chars[cur] != sep {
        cur += 1;
    }
    if n - name_len > 3 {
        cur += 1;
        while cur < n && chars[cur] != sep {
            cur += 1;
        }
    }
    let vol = cur;
    if max < vol + 5 + name_len || cur >= n {
        return name;
    }
    while vol + 4 + (n - cur) > max {
        cur += 1;
        while cur < n && chars[cur] != sep {
            cur += 1;
        }
    }
    let head: String = chars[..vol].iter().collect();
    let tail: String = chars[cur..].iter().collect();
    format!("{head}{sep}...{tail}")
}

#[cfg(test)]
mod tests {
    use super::abbreviate_name;

    /// Paths shortened to 30 characters (the recent list shows «C:\Users\...\name.cfg» for a deep path).
    #[test]
    fn recent_names_abbreviate_to_30_characters() {
        assert_eq!(abbreviate_name("C:\\Users\\devuser\\fv-test\\records\\QRS_7316.cfg", 30), "C:\\Users\\...\\QRS_7316.cfg");
        assert_eq!(abbreviate_name("C:\\data\\a.cfg", 30), "C:\\data\\a.cfg");
        assert_eq!(abbreviate_name("C:\\Users\\devuser\\records\\x.cfg", 30), "C:\\Users\\devuser\\records\\x.cfg", "30: fits whole");
        assert_eq!(abbreviate_name("C:\\Users\\devuser1\\records\\x.cfg", 30), "C:\\Users\\...\\records\\x.cfg");
        assert_eq!(abbreviate_name("C:\\Users\\a_very_long_record_name_indeed_x.cfg", 30), "a_very_long_record_name_indeed_x.cfg");
        // A Unix path (ours only): the same steps, «/home/user» as the root.
        assert_eq!(abbreviate_name("/home/user/osc/2024/records/rec.cfg", 30), "/home/user/.../records/rec.cfg");
    }
}
