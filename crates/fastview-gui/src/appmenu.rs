//! The application menu (button 1, «Файл»): the same items and pages as before, restyled flat with the design's tokens
//! (white panel, 1 pt `line` border, radius 6, `sunken` hover and right column); its texts are language keys.
//! Opened from the File button of the ribbon (`ribbon.rs`), by F10 + F, and on the recent documents' column.

use crate::app::{App, Command};
use crate::dpi::{img, s};
use crate::i18n::{self, tr};
use crate::icons::{self, Icon};
use crate::tips;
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

/// A row's hover ground.
fn hover_ground(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_filled(rect.shrink2(egui::vec2(s(2.0), 1.0)), crate::theme::RADIUS - 2.0, crate::theme::SUNKEN);
}

/// One item of the main panel's column: the icon at the left, the text from the icon's right, a chevron at the right
/// for one with sub-items.
fn main_entry(ui: &mut egui::Ui, icon: Option<Icon>, key: &str, enabled: bool, selected: bool, arrow: bool) -> egui::Response {
    let p = crate::theme::palette();
    let side = img(32.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(main_left_w(), side + s(12.0)), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    if selected || (enabled && resp.hovered()) {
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
fn plain_row(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let p = crate::theme::palette();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(main_right_w(), s(30.0)), egui::Sense::click());
    if resp.hovered() {
        hover_ground(ui.painter(), rect);
    }
    let room = rect.width() - s(16.0);
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let shown = if ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), p.text).size().x) <= room { text.to_owned() } else { crate::dialogs::ellipsize(ui, text, font.clone(), room) };
    let g = ui.fonts(|f| f.layout_no_wrap(shown, font, p.text));
    ui.painter().galley(egui::pos2(rect.left() + s(8.0), (rect.center().y - g.size().y / 2.0).round()), g, p.text);
    resp
}

/// A row of the «More» page: its label from the language file, in the row's width.
fn key_row(ui: &mut egui::Ui, key: &str) -> egui::Response {
    plain_row(ui, &tr(key))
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
}

impl App {
    /// The application menu's anchor over the File button's `rect` and, while open, its panel under it. Returns the
    /// anchor's response, whether the menu is open, and the keytip rects of its rows. A command chosen goes to `cmds`.
    pub(crate) fn app_menu(&mut self, ui: &mut egui::Ui, rect: egui::Rect, cmds: &mut Vec<Command>) -> (egui::Response, bool, Vec<(crate::keytips::Target, egui::Rect, bool)>) {
        let p = crate::theme::palette();
        let has_doc = self.active_doc().is_some();
        let mru = self.mru.clone();
        let sub_id = app_sub_id();
        let mut menu_rects: Vec<(crate::keytips::Target, egui::Rect, bool)> = Vec::new();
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
            let app_button = egui::menu::menu_custom_button(ui, anchor, |ui| {
                // Hovering an item with sub-items shows them in the right column in place of the recent documents;
                // kept only while the menu stays open (stamped each pass).
                let frame = ui.ctx().cumulative_pass_nr();
                let mut sub = ui.data(|d| d.get_temp::<(Option<AppSub>, u64)>(sub_id)).filter(|s| s.1 + 1 == frame).and_then(|s| s.0);
                let o = ui.max_rect().min;
                let ground = ui.painter().add(egui::Shape::Noop);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                ui.allocate_exact_size(egui::vec2(main_w(), s(6.0)), egui::Sense::hover());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(s(7.0));
                    ui.vertical(|ui| {
                        ui.set_width(main_left_w());
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let items = self.main_items();
                        for (k, (label, enabled, cmd, opens)) in items.into_iter().chain([("menu-extras", true, None, Some(AppSub::Extras))]).enumerate() {
                            // A separator after «Save as» and after every later item.
                            if k >= 3 {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(main_left_w(), 4.0), egui::Sense::hover());
                                ui.painter().hline(egui::Rangef::new(r.left() + img(32.0) + s(12.0), r.right() - s(8.0)), r.top() + 1.5, egui::Stroke::new(1.0f32, p.line));
                            }
                            let icon = [Icon::Open, Icon::Save, Icon::Save, Icon::Explorer, Icon::Print, Icon::Params, Icon::Comments, Icon::LoadSettings, Icon::Settings, Icon::CloseDoc].get(k).copied();
                            let r = main_entry(ui, icon, label, enabled || opens.is_some(), opens.is_some() && sub == opens, opens.is_some());
                            if k == 4 {
                                menu_rects.extend([(crate::keytips::Target::PrintMain, r.rect, enabled), (crate::keytips::Target::PrintMenu, r.rect, true)]);
                            } else if k < 10 {
                                menu_rects.push((crate::keytips::Target::AppItem(k), r.rect, enabled));
                            } else {
                                menu_rects.push((crate::keytips::Target::Extras, r.rect, true));
                            }
                            if let Some((title, desc)) = main_tip(label) {
                                crate::tips::pointer_tip(ui, &r, &tr(title), &tr(desc), true);
                            }
                            if r.hovered() {
                                sub = opens;
                            }
                            if r.clicked() && enabled {
                                if let Some(cmd) = cmd {
                                    cmds.push(cmd);
                                    ui.close_menu();
                                }
                            }
                        }
                    });
                    ui.add_space(s(3.0));
                    ui.vertical(|ui| {
                        ui.set_width(main_right_w());
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        main_header(
                            ui,
                            match sub {
                                Some(AppSub::Print) => "menu-print-title",
                                Some(AppSub::Extras) => "menu-extras-title",
                                None => "menu-recent-title",
                            },
                        );
                        match sub {
                            Some(AppSub::Print) => {
                                for (label, desc, enabled, cmd, icon) in [
                                    ("menu-page-setup", "menu-page-setup-desc", true, Command::PageSetup, Icon::Pages),
                                    ("menu-preview", "menu-preview-desc", has_doc, Command::PrintPreview, Icon::ZoomIn),
                                    ("menu-print-doc", "menu-print-doc-desc", has_doc, Command::Print, Icon::Print),
                                    ("menu-save-pdf", "menu-save-pdf-desc", has_doc, Command::SavePdf, Icon::Save),
                                ] {
                                    let paint = move |p: &egui::Painter, r: egui::Rect, c: Color32| icons::paint(p, r, icon, c);
                                    if crate::popmenu::large_item(ui, &tr(label), &tr(desc), enabled, &paint).clicked() && enabled {
                                        cmds.push(cmd);
                                        ui.close_menu();
                                    }
                                }
                            }
                            Some(AppSub::Extras) => {
                                for (label, cmd) in [
                                    ("menu-demo", Command::Demo),
                                    ("menu-export-csv", Command::ExportCsv),
                                    ("menu-archive", Command::Archive),
                                    ("menu-open-fvb", Command::OpenFvb),
                                    ("menu-language-template", Command::LangTemplate),
                                    ("menu-channel-map", Command::ChannelMap),
                                    ("menu-export-image", Command::ExportImage),
                                    ("menu-about", Command::About),
                                ] {
                                    let row = key_row(ui, label);
                                    if cmd == Command::About {
                                        menu_rects.push((crate::keytips::Target::About, row.rect, true));
                                    }
                                    if row.clicked() {
                                        cmds.push(cmd);
                                        ui.close_menu();
                                    }
                                }
                            }
                            None => {
                                let cwd = std::env::current_dir().ok();
                                for (k, path) in mru.iter().enumerate() {
                                    let name = mru_display(path, cwd.as_deref());
                                    let text = if k < 10 { format!("{} {name}", k + 1) } else { name };
                                    let r = plain_row(ui, &text);
                                    if k < 10 {
                                        menu_rects.push((crate::keytips::Target::Recent(k), r.rect, true));
                                    }
                                    // The full path as a plain tip.
                                    tips::pointer_tip(ui, &r, "", &path.display().to_string(), false);
                                    if r.clicked() {
                                        cmds.push(Command::OpenPath(path.clone()));
                                        ui.close_menu();
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(s(9.0));
                });
                let bottom = ui.min_rect().bottom() + s(6.0);
                ui.painter().set(ground, panel_ground(ui.ctx().pixels_per_point(), o, bottom));
                ui.data_mut(|d| d.insert_temp(sub_id, (sub, frame)));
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
