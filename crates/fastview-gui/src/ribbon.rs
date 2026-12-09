//! The Office-2007-style ribbon: quick-access toolbar, tab strip and command
//! groups. Layout mirrors the original (QAT: open/save/print/undo/redo; the
//! one tab Главная; groups Объединение · Диаграммы · Видимость · Вычисления ·
//! Осциллограмма). See `docs/original/specs/ui.md`.

use crate::app::{App, Command, Pane, ValueMode};
use crate::icons::{self, Icon};
use crate::oscgeom::PixelLines;
use crate::tips::{self, TipImage};
use crate::dpi::{img, s};
use eframe::egui::{self, Color32, RichText};

thread_local! {
    /// Whether the window is a normal (restored) one, not a maximised one: the frame sets it each frame
    /// (`set_normal_window`). The original's ribbon sits 2 px lower in a normal window than in a maximised one (the
    /// frame's top border is not hidden; the stack above the MDI area is 2 px taller too) and its caption and tab rows
    /// split that differently.
    static NORMAL_WINDOW: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

pub(crate) fn set_normal_window(normal: bool) {
    NORMAL_WINDOW.with(|n| n.set(normal));
}

fn normal_window() -> bool {
    NORMAL_WINDOW.with(|n| n.get())
}

/// The ribbon's rows at the system DPI, 100 / 125 / 150 / 175 / 200 % (clone, the original: its first row of the
/// tab strip, the body's top line, its bottom line, from the window's top; #12, #224): maximised the caption
/// row 30 / 36 / 43 / 57 / 72 px (the body's top line at 53 / 66 / 78 / 97 / 116, its bottom line at 143 / 178 / 210
/// / 250 / 288), in a normal window 32 / 39 / 47 / 61 / 77 (the body's lines 2 px lower: 55 / 68 / 80 / 99 / 118
/// and 145 / 180 / 212 / 252 / 290).
pub(crate) fn caption_h() -> f32 {
    if normal_window() {
        crate::dpi::measured5([32.0, 39.0, 47.0, 61.0, 77.0])
    } else {
        crate::dpi::measured5([30.0, 36.0, 43.0, 57.0, 72.0])
    }
}

/// A maximised window's caption row, the height the caption row's content (the quick-access toolbar, the title) is laid
/// out in: in a normal window the original's frame adds the rest on top (2 / 3 / 4 / 4 / 5 px) and the content keeps
/// its distance from the row's end (clone, #224: the title and the toolbar's rows 2 / 3 px lower than maximised at
/// 100 / 125 %).
fn caption_content_h() -> f32 {
    crate::dpi::measured5([30.0, 36.0, 43.0, 57.0, 72.0])
}

/// What a normal window's caption row has above the content's row.
fn caption_pad() -> f32 {
    caption_h() - caption_content_h()
}

/// The content's centre lies this many px above the row's: the original's toolbar and title at 125 % are one row
/// higher than the row's middle gives (clone, both kinds of window).
fn caption_nudge() -> f32 {
    crate::dpi::measured5([0.0, 1.0, 0.0, 0.0, 0.0])
}

/// The application button's rows against the caption row's top, 100 - 200 % (clone, the original's rim, maximised):
/// -1 / -3 / -4 / -4 / -6 px from where its 2 px margin and 45 px size put it; a normal window's extra rows add to it.
fn orb_dy() -> f32 {
    crate::dpi::measured5([-1.0, -3.0, -4.0, -4.0, -6.0]) + caption_pad()
}


/// The tab row: from the caption's end to the body's top line (23 / 30 / 35 / 40 / 44 maximised, 23 / 29 / 33 / 38 /
/// 41 in a normal window).
fn tab_row_h() -> f32 {
    if normal_window() {
        crate::dpi::measured5([23.0, 29.0, 33.0, 38.0, 41.0])
    } else {
        crate::dpi::measured5([23.0, 30.0, 35.0, 40.0, 44.0])
    }
}

/// A panel's caption band, 16 / 22 / 26 / 31 / 34 px: the body's bottom line lies 90 / 112 / 132 / 153 / 172 px
/// under its top line in both kinds of window.
fn band_h() -> f32 {
    crate::dpi::measured5([16.0, 22.0, 26.0, 31.0, 34.0])
}

/// The large buttons' text line (our stand-in font's).
fn line_h() -> f32 {
    s(LINE_H)
}

/// A large button's height ([`LARGE_H`] at 100 %): the large image + 1 +
/// max(two text lines, image + 1) (`0x10101ab9`) — 82 / 98 at 125 / 150 %.
fn large_h() -> f32 {
    if crate::dpi::unscaled() {
        return LARGE_H;
    }
    let i = img(32.0);
    i + 1.0 + (2.0 * line_h()).max(i + 1.0)
}

/// The category body's height inside its frame: a large button, the
/// panel margins and its caption band (86 at 100 %).
fn body_inner() -> f32 {
    large_h() + 2.0 + band_h() + 2.0
}

/// The body's bottom line from the ribbon's top (143 at 100 %; VM: 178
/// and 210 at 125 / 150 %).
fn ribbon_bottom() -> f32 {
    caption_h() + tab_row_h() + body_inner() + 4.0
}

/// A small button's side: its image + 6 (22 at 100 %).
fn small_h() -> f32 {
    img(16.0) + 6.0
}

impl App {
    pub fn ribbon_ui(&mut self, ui: &mut egui::Ui) {
        let p = crate::theme::palette();
        let mut cmds: Vec<Command> = Vec::new();
        self.kt_rects.clear();

        // The quick-access toolbar's row is the caption, white; the tab strip below it and the body are `window`.
        let full = ui.max_rect();
        // The body's bottom line: the tooltips open under it.
        crate::tips::set_ribbon_bottom(ui.ctx(), full.min.y + ribbon_bottom());
        ui.painter().rect_filled(egui::Rect::from_min_size(full.min, egui::vec2(full.width(), caption_h() + tab_row_h())), 0.0, p.window);

        // The application button, flat, 45 px over both rows at the top left (unit f removes it).
        let orb_d = s(45.0);
        let dy = orb_dy();
        let orb = Some((egui::Rect::from_center_size(full.min + egui::vec2(s(3.0) + s(45.0) / 2.0, s(2.0) + s(45.0) / 2.0 + dy), egui::vec2(orb_d, orb_d)), [p.window, p.sunken, p.pressed]));
        // The rows touch: the caption 30 px, the tab strip 23 px, then the
        // body's frame (VM: rows 0–29, 30–52, the line at 53).
        let row_gap = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        // ---- Row 1: quick-access toolbar + title + style/help ----
        ui.add_space(caption_pad());
        ui.horizontal(|ui| {
            ui.set_height(caption_content_h() - 2.0 * caption_nudge());
            ui.add_space(s(4.0));
            if orb.is_none() {
                draw_logo(ui, s(18.0), p.accent);
                ui.add_space(s(2.0));
            }
            // Application menu (0x472f30): the original's ten items, the
            // «Последние документы» list, and our own extras in a labelled
            // submenu.
            let has_doc = self.active_doc().is_some();
            let mru = self.mru.clone();
            let sub_id = app_sub_id();
            // Keytip «F» opens the menu from the keyboard (L9.90).
            let bar_id = ui.id();
            if let Some(b) = &mut self.kt_bar {
                b.0 = bar_id;
            }
            if std::mem::take(&mut self.kt_open_menu) {
                self.kt_menu(ui.ctx(), true);
            }
            let mut menu_rects: Vec<(crate::keytips::Target, egui::Rect, bool)> = Vec::new();
            let anchor = match orb {
                // The orb's upper part anchors the menu (its lower part is
                // in the tab row, below).
                // (narrower than the orb: the QAT starts at x 49)
                Some((r, _)) => egui::Button::new("").frame(false).min_size(egui::vec2(r.width() - s(10.0), s(20.0))),
                None => egui::Button::new(RichText::new(APP_MENU_TITLE).color(p.text).strong()),
            };
            // The main panel is MFC's Office 2007 one (VM, Blue): opened
            // under the tab row with its corner at (0, 26); egui's own menu
            // frame is set aside for this popup and the panel painted
            // under its rows (`main_panel_ground`).
            let saved_style = ui.ctx().style();
            ui.ctx().style_mut(|s| {
                s.visuals.window_fill = Color32::TRANSPARENT;
                s.visuals.window_stroke = egui::Stroke::NONE;
                s.visuals.menu_rounding = egui::Rounding::ZERO;
                s.visuals.popup_shadow = egui::epaint::Shadow::NONE;
                s.spacing.menu_margin = egui::Margin::ZERO;
            });
            {
                let state = egui::menu::BarState::load(ui.ctx(), bar_id);
                let root: &Option<egui::menu::MenuRoot> = &state;
                if let Some(root) = root {
                    root.menu_state.write().rect.min = full.min + egui::vec2(0.0, s(26.0));
                }
            }
            let app_button = egui::menu::menu_custom_button(ui, anchor, |ui| {
                // Hovering an item with sub-items shows them in the right
                // column in place of the recent documents; kept only while
                // the menu stays open (stamped each pass; egui returns no
                // inner result while a menu stays open).
                let frame = ui.ctx().cumulative_pass_nr();
                let mut sub = ui.data(|d| d.get_temp::<(Option<AppSub>, u64)>(sub_id)).filter(|s| s.1 + 1 == frame).and_then(|s| s.0);
                let o = ui.max_rect().min;
                let ground = ui.painter().add(egui::Shape::Noop);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                // The top band: the outer line, white, the gradient, white,
                // the inner line (25 rows).
                ui.allocate_exact_size(egui::vec2(main_w(), s(25.0)), egui::Sense::hover());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(7.0);
                    ui.vertical(|ui| {
                        ui.set_width(main_left_w());
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let close_cmd = self.active.map(Command::CloseDoc);
                        // (label, its underlined letter, enabled, command, sub-items)
                        let items: [MainItem; 10] = [
                            ("Открыть...", Some(0), true, Some(Command::Open), None),
                            ("Сохранить", Some(0), self.can_save(), Some(Command::Save), None),
                            ("Сохранить как...", Some(10), has_doc, Some(Command::SaveAs), None),
                            ("Проводник", None, true, Some(Command::ToggleExplorer), None),
                            // The main part prints (57607).
                            ("Печать", None, has_doc, Some(Command::Print), Some(AppSub::Print)),
                            ("Параметры файла...", Some(0), has_doc, Some(Command::FileParams), None),
                            ("Комментарии", None, self.hdr_comment_enabled(), Some(Command::HdrComment), None),
                            ("Загрузка настроек...", Some(9), has_doc, Some(Command::LoadSettings), None),
                            ("Настройки", Some(1), true, Some(Command::Settings), None),
                            ("Закрыть", Some(0), close_cmd.is_some(), close_cmd, None),
                        ];
                        for (k, (label, ul, enabled, cmd, opens)) in items.into_iter().chain([("Дополнительно", None, true, None, Some(AppSub::Extras))]).enumerate() {
                            // A separator after «Сохранить как...» and after
                            // every later item (VM): its line from after the
                            // image column, 4 rows in all.
                            if k >= 3 {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(main_left_w(), 4.0), egui::Sense::hover());
                                let line = egui::Rect::from_min_max(egui::pos2(r.left() + img(32.0) + 3.0, r.top()), egui::pos2(r.right(), r.top() + 1.0));
                                ui.painter().rect_filled(line, 0.0, MAIN_RULE);
                                ui.painter().rect_filled(line.translate(egui::vec2(0.0, 1.0)), 0.0, MAIN_RULE_LIGHT);
                            }
                            // Every item is a large-image button with its text
                            // on the right (the main panel's Repos); the
                            // drawings are ours.
                            let icon = [Icon::Open, Icon::Save, Icon::Save, Icon::Explorer, Icon::Print, Icon::Params, Icon::Comments, Icon::LoadSettings, Icon::Settings, Icon::CloseDoc].get(k).copied();
                            let r = main_entry(ui, p, icon, label, ul, enabled || opens.is_some(), opens.is_some() && sub == opens, opens.is_some());
                            if k == 4 {
                                menu_rects.extend([(crate::keytips::Target::PrintMain, r.rect, enabled), (crate::keytips::Target::PrintMenu, r.rect, true)]);
                            } else if k < 10 {
                                menu_rects.push((crate::keytips::Target::AppItem(k), r.rect, enabled));
                            } else {
                                menu_rects.push((crate::keytips::Target::Extras, r.rect, true));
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
                    // The divider: a (197) and a (245) column.
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.set_width(main_right_w());
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let title = match sub {
                            Some(AppSub::Print) => "Предварительный просмотр и печать документа",
                            Some(AppSub::Extras) => "Дополнительно (CASTOR)",
                            None => "Последние документы",
                        };
                        main_header(ui, title);
                        match sub {
                            Some(AppSub::Print) => {
                                for (label, desc, enabled, cmd, icon) in [
                                    ("Параметры страницы", "Изменение параметров страницы", true, Command::PageSetup, Icon::Pages),
                                    ("Предварительный просмотр", "Просмотр документа в полностраничном режиме", has_doc, Command::PrintPreview, Icon::ZoomIn),
                                    ("Печать", "Печать активного документа", has_doc, Command::Print, Icon::Print),
                                    ("Сохранить в PDF…", "Сохранение активного документа в файл PDF", has_doc, Command::SavePdf, Icon::Save),
                                ] {
                                    let paint = move |p: &egui::Painter, r: egui::Rect, c: Color32| icons::paint(p, r, icon, c);
                                    if crate::popmenu::large_item(ui, label, desc, enabled, &paint).clicked() && enabled {
                                        cmds.push(cmd);
                                        ui.close_menu();
                                    }
                                }
                            }
                            Some(AppSub::Extras) => {
                                for (label, cmd) in [
                                    ("Демо-осциллограмма", Command::Demo),
                                    ("Экспорт каналов в CSV…", Command::ExportCsv),
                                    ("Архив осциллограммы (.zip)…", Command::Archive),
                                    ("Библиотека характеристик .fvb…", Command::OpenFvb),
                                    ("Роли каналов Ua…Ic…", Command::ChannelMap),
                                    ("Экспорт изображения окна (PNG)…", Command::ExportImage),
                                    ("О программе...", Command::About),
                                ] {
                                    let row = recent_row(ui, label, None);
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
                                    // «&1 name» … «1&0 name», then the plain name.
                                    let (text, ul) = if k < 9 { (format!("{} {name}", k + 1), Some(0)) } else if k == 9 { (format!("10 {name}"), Some(1)) } else { (name, None) };
                                    let r = recent_row(ui, &text, ul);
                                    if k < 10 {
                                        menu_rects.push((crate::keytips::Target::Recent(k), r.rect, true));
                                    }
                                    // The full path as a plain tip (VM).
                                    tips::pointer_tip(ui, &r, TipImage::None, "", &path.display().to_string(), false);
                                    if r.clicked() {
                                        cmds.push(Command::OpenPath(path.clone()));
                                        ui.close_menu();
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(9.0);
                });
                // The frame's lower lines end 1 px below the last item,
                // over its last two rows (VM).
                let bottom = ui.min_rect().bottom() + 1.0;
                ui.painter().set(ground, main_panel_ground(o, bottom));
                ui.data_mut(|d| d.insert_temp(sub_id, (sub, frame)));
            });
            ui.ctx().set_style(saved_style);
            let button = app_button.response.rect;
            self.kt_bar = Some((bar_id, button, app_button.response.id));
            self.kt_rects.push((crate::keytips::Target::AppButton, button, true));
            self.kt_rects.extend(menu_rects);
            // Quick-access toolbar: Open, Save, Print only; Печать is a
            // split button whose arrow opens the application menu's print
            // list (VM), then the customise arrow. Its buttons 22 px apart
            // from x 49, the print arrow after the print button, the
            // customise arrow outside the glass (VM).
            let qat_spacing = ui.spacing().item_spacing.x;
            ui.spacing_mut().item_spacing.x = 0.0;
            if orb.is_some() {
                let to = full.min.x + s(49.0) - ui.cursor().min.x;
                ui.add_space(to.max(0.0));
            } else {
                ui.add_space(4.0);
            }
            for (n, (icon, cmd)) in [(Icon::Open, Command::Open), (Icon::Save, Command::Save), (Icon::Print, Command::Print)]
            .into_iter()
            .enumerate()
            {
                // Сохранить / Печать have no handler without a document
                // (MFC disables them); Сохранить is greyed for a .sto record
                // (`0x475750`).
                let enabled = match n {
                    0 => true,
                    1 => self.can_save(),
                    _ => has_doc,
                };
                let r = ui.add_enabled_ui(enabled, |ui| qat_button(ui, p, icon)).inner;
                if let Some((title, desc)) = tips::cmd_tip(&cmd) {
                    tips::qat_tip(ui, &r, TipImage::Small(icon), title, desc);
                }
                self.kt_rects.push((crate::keytips::Target::Qat(n), r.rect, enabled));
                if r.clicked() {
                    cmds.push(cmd);
                }
                if r.secondary_clicked() {
                    open_min_menu(ui, r.rect.left_bottom());
                }
                if n == 2 {
                    let arrow = ui.add_enabled_ui(enabled, |ui| qat_arrow(ui, p, false)).inner;
                    // The arrow's tip is the print button's (VM).
                    if let Some((title, desc)) = tips::cmd_tip(&Command::Print) {
                        tips::qat_tip(ui, &arrow, TipImage::Small(Icon::Print), title, desc);
                    }
                    if arrow.clicked() {
                        open_qat_menu(ui, QatMenu::Print, r.rect.left_bottom());
                    }
                }
            }
            ui.add_space(s(14.5));
            // The customise arrow: one item, «Свернуть ленту».
            let custom = qat_arrow(ui, p, true);
            // A plain one-line tip (mfc120rus 17096).
            tips::qat_tip(ui, &custom, TipImage::None, "", "Настройка панели быстрого доступа");
            ui.spacing_mut().item_spacing.x = qat_spacing;
            // Its menu right under the button's own 20 px (VM: the border at
            // y 24, under the pressed look's 18–23).
            if custom.clicked() || custom.secondary_clicked() {
                open_min_menu(ui, custom.rect.left_bottom() - egui::vec2(0.0, s(2.0)));
            }

            // The caption row (the ribbon's own, `bReplaceFrameCaption`,
            // over DWM's frame — L9.150): the title centred in the free
            // space between the quick-access toolbar and the system
            // buttons; the free space drags the window, a double-click
            // maximises / restores.
            if self.own_caption {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // The window's buttons are the frame's, not the ribbon's:
                    // beside a side strip they stay at the window's edge
                    // (VM), under a top strip on its row.
                    // Drawn by the frame, unclipped, in `caption_buttons_area`.
                    if self.strip_inset[1] > 0.0 || self.strip_inset[2] > 0.0 {
                        // The ribbon's panel is narrower than the window by the right strip: the buttons
                        // lie that much inside it already.
                        ui.add_space((3.0 * caption_button_w() - self.strip_inset[1]).max(0.0));
                    } else {
                        caption_buttons(ui);
                    }
                    let free = ui.available_rect_before_wrap();
                    let hit = ui.interact(free, ui.id().with("fv_caption_drag"), egui::Sense::click_and_drag());
                    if hit.double_clicked() {
                        let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                    } else if hit.drag_started() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    // Windows 11's caption font, Segoe UI 9 pt (12 px).
                    let font = egui::FontId::proportional(crate::dpi::font(12.0));
                    let g = ui.painter().layout_no_wrap(self.window_title.clone(), font, Color32::BLACK);
                    let w = g.size().x.min(free.width());
                    // The style's TextCenter: off for Aqua (left-aligned);
                    // else 25 px right of the window's centre, maximised or
                    // not (VM: 1305.5 of 2560, 1193 of a 216–2120 window),
                    // rows 11–22 maximised, 2 / 3 px lower (the frame's top border) in a normal window.
                    let mid = ui.ctx().screen_rect().center().x + s(25.0);
                    let x = (mid - w / 2.0).min(free.right() - w).max(free.left());
                    let y = free.center().y - g.size().y / 2.0 + 1.0;
                    ui.painter().with_clip_rect(free).galley(egui::pos2(x, y), g, Color32::BLACK);
                });
            }
        });
        ui.add_space(2.0 * caption_nudge());

        // ---- Row 2: tab strip ----
        // Print preview: MFC's own category is the only one shown
        // (`CMFCRibbonBar::SetPrintPreviewMode`; labels from mfc120rus).
        if self.print.preview.is_some() {
            // The application button and the QAT stay (VM).
            ui.horizontal(|ui| {
                ui.set_height(tab_row_h() + 1.0);
                ui.add_space(s(6.0));
                self.orb_ui(ui, orb, p);
                let r = ribbon_tab(ui, "Просмотр для печати", p);
                self.kt_rects.push((crate::keytips::Target::PreviewTab, r.rect, true));
            });
            if !self.ribbon_minimized {
                egui::Frame::none()
                    .fill(p.window)
                    .stroke(egui::Stroke::new(1.0f32, p.line))
                    .inner_margin(egui::Margin { left: 4.0, right: 6.0, top: 2.0, bottom: 2.0 })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = row_gap;
                        ui.set_min_height(body_inner());
                        ui.set_min_width(ui.available_width());
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            self.ribbon_preview(ui)
                        });
                    });
            }
            self.keytips_paint(ui.ctx());
            for c in cmds {
                self.dispatch(c);
            }
            return;
        }
        ui.horizontal(|ui| {
            // 23 px, and the body frame's stroke straddles its edge: 24.
            ui.set_height(tab_row_h() + 1.0);
            ui.add_space(s(6.0));
            self.orb_ui(ui, orb, p);
            // «Главная»'s frame from x 48, four pixels between the tabs'
            // frames (VM, 1280 × 800).
            ui.add_space(-1.0);
            ui.spacing_mut().item_spacing.x -= 2.0;
            let r = ribbon_tab(ui, "Главная", p);
            self.kt_rects.push((crate::keytips::Target::Tab(0), r.rect, true));
            if r.double_clicked() {
                cmds.push(Command::ToggleRibbonMin);
            }
            if r.secondary_clicked() {
                open_min_menu(ui, r.rect.left_bottom());
            }
        });

        // ---- Row 3: ribbon body (fixed height; hidden when minimised) ----
        if !self.ribbon_minimized {
            // The category body: flat, one line round it.
            let body = egui::Frame::none()
                .fill(p.window)
                .stroke(egui::Stroke::new(1.0f32, p.line))
                .inner_margin(egui::Margin { left: 4.0, right: 6.0, top: 2.0, bottom: 2.0 })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = row_gap;
                    // A constant height: expanded panels (a large button,
                    // the panel margins and its 15 px caption), across the
                    // whole window — 86 px inside, as on the VM.
                    ui.set_min_height(body_inner());
                    ui.set_min_width(ui.available_width());
                    // Never wrap a label: a group that does not fit is
                    // collapsed (below), not squeezed.
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    // MFC's reduction (L9.91): every panel's layouts measured
                    // in an invisible pass, then the category plan.
                    let groups: &[(&str, usize)] = &HOME_GROUPS;
                    let avail = ui.available_width();
                    let most = groups.iter().map(|g| g.1).max().unwrap_or(1);
                    // Once per tab: the layouts' widths do not change.
                    let measured = groups.iter().all(|&(t, n)| (0..n).all(|k| ui.data(|d| d.get_temp::<f32>(group_width_id(t, k)).is_some())));
                    for step in (0..most).filter(|_| !measured) {
                        ui.data_mut(|d| d.insert_temp(measure_id(), step));
                        let far = egui::Rect::from_min_size(egui::pos2(-30000.0, 0.0), egui::vec2(10000.0, 200.0));
                        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("fv_ribbon_measure", step)).max_rect(far).layout(egui::Layout::left_to_right(egui::Align::TOP)).invisible());
                        child.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        child.spacing_mut().item_spacing.x = 0.0;
                        let mut sink = Vec::new();
                        self.ribbon_home(&mut child, &mut sink);
                    }
                    ui.data_mut(|d| d.remove::<usize>(measure_id()));
                    let widths: Vec<Vec<f32>> = groups
                        .iter()
                        .map(|&(t, n)| {
                            let mut v: Vec<f32> = (0..n).map(|k| ui.data(|d| d.get_temp::<f32>(group_width_id(t, k))).unwrap_or(0.0)).collect();
                            let cw = collapsed_width(ui, t);
                            // No collapse step when the panel is no wider
                            // than its button (`RecalcWidths` `0x10125189`;
                            // its 1.5 × rule for a single element was only
                            // the removed blank panel's, #319).
                            if v[0] > cw {
                                v.push(cw);
                            }
                            v
                        })
                        .collect();
                    let plan = reduction_plan(&widths, avail);
                    ui.data_mut(|d| {
                        for ((t, n), (step, w)) in groups.iter().zip(plan.iter().zip(&widths)) {
                            // The collapsed layout is index n.
                            d.insert_temp(group_step_id(t), if *step >= *n && w.len() > *n { *n } else { (*step).min(n - 1) });
                        }
                    });
                    // The panels set their own gaps (`ribbon_group`).
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        self.ribbon_home(ui, &mut cmds);
                    });
                });
            // A right-click anywhere on the body, its buttons included.
            let at = ui.input(|i| i.pointer.secondary_clicked().then_some(i.pointer.interact_pos()).flatten());
            if let Some(q) = at.filter(|q| body.response.rect.contains(*q)) {
                open_min_menu(ui, q);
            }
        }
        self.qat_menu(ui.ctx(), &mut cmds);

        for c in cmds {
            self.dispatch_from_menu(ui.ctx(), c);
        }
        self.keytips_paint(ui.ctx());
    }

    fn ribbon_home(&mut self, ui: &mut egui::Ui, cmds: &mut Vec<Command>) {
        let p = crate::theme::palette();
        // Объединение
        // Steps (`Repos` `0x101227d5`): the small column goes icon-only.
        ribbon_group(ui, p, "Объединение", 1, |ui, step| {
            // 57637 needs the clipboard and no pending paste; 57634 a selected
            // file channel; 57643 / 57644 the undo / redo counts.
            let can_paste = self.active_doc().is_some_and(|d| self.clip.available() && !crate::merge_ui::has_pending_paste(d));
            let can_copy = self.active_doc().is_some_and(|d| d.can_copy());
            let (undo, redo) = self.active_doc().map_or((false, false), |d| (!d.undo.is_empty(), !d.redo.is_empty()));
            let r = ui.add_enabled_ui(can_paste, |ui| big_button(ui, p, Icon::Paste, "Вставить")).inner;
            tips::ribbon_tip(ui, &r, TipImage::Large(Icon::Paste), &Command::Paste);
            if r.clicked() {
                cmds.push(Command::Paste);
            }
            ui.vertical(|ui| {
                for (icon, label, on, cmd) in [
                    (Icon::Copy, "Копировать", can_copy, Command::Copy),
                    (Icon::Undo, "Отмена", undo, Command::Undo),
                    (Icon::Redo, "Возврат", redo, Command::Redo),
                ] {
                    let r = ui.add_enabled_ui(on, |ui| small_button_mode(ui, p, icon, label, false, step >= 1)).inner;
                    tips::ribbon_tip(ui, &r, TipImage::Small(icon), &cmd);
                    if r.clicked() {
                        cmds.push(cmd);
                    }
                }
            });
        });
        // Диаграммы
        // Steps: the three right large buttons become small with text,
        // then icon-only.
        ribbon_group(ui, p, "Диаграммы", 3, |ui, step| {
            // 32811 / 32809 / 32808 / 140 toggle the panes; checked while shown.
            let buttons = [
                (Icon::Freq, "Частотная", Pane::Frequency),
                (Icon::Vector, "Векторная", Pane::Vector),
                (Icon::Circle, "Круговая", Pane::Circle),
                (Icon::Diff, "Дифферен циальная", Pane::Differential),
            ];
            for (k, (icon, label, pane)) in buttons.into_iter().enumerate() {
                if k > 0 && step > 0 {
                    continue;
                }
                let r = big_button_sel(ui, p, icon, label, self.pane_checked(pane));
                tips::ribbon_tip(ui, &r, TipImage::Large(icon), &Command::TogglePane(pane));
                if r.clicked() {
                    cmds.push(Command::TogglePane(pane));
                }
            }
            if step > 0 {
                ui.vertical(|ui| {
                    for (icon, label, pane) in buttons.into_iter().skip(1) {
                        let label = label.replace("-\n", "");
                        let r = small_button_mode(ui, p, icon, &label, self.pane_checked(pane), step >= 2);
                        tips::ribbon_tip(ui, &r, TipImage::Small(icon), &Command::TogglePane(pane));
                        if r.clicked() {
                            cmds.push(Command::TogglePane(pane));
                        }
                    }
                });
            }
        });
        // Видимость
        ribbon_group(ui, p, "Видимость", 1, |ui, _| {
            // Every command here is the view's or the document's: greyed
            // with no document (MFC's auto-disable).
            let has_doc = self.active_doc().is_some();
            // 32862: DIALOG 463 «Отображение каналов».
            if ui.add_enabled_ui(has_doc, |ui| big_button(ui, p, Icon::Channels, "Каналы")).inner.clicked() {
                cmds.push(Command::ChannelsDialog);
            }
            // Small icon-only buttons (the label is the tooltip), three to a
            // column as the original: [32845/46/47] | [32802/03/138]
            // [32800/01/141] [32813/14/139] [32815/16] | [155/157/156].
            let armed = self.rect_zoom != crate::app::RectZoom::Off;
            let shown = |k: usize| self.active_doc().is_some_and(|d| if k < 3 { d.v_shown[k] } else { d.hviz[k - 3].shown });
            let comments_ok = self.active_doc().is_some_and(|d| d.comments_allowed());
            let mode = |k: u8| self.active_doc().is_some_and(|d| d.comment_mode == k);
            let [grow_y, shrink_y, grow_x, shrink_x] = self.zoom_enabled();
            let columns: [&[MiniCmd]; 6] = [
                &[
                    (Mini::ShowDigital, "Показать дискретные", has_doc, false, Command::Discrete(0)),
                    (Mini::HideDigital, "Скрыть дискретные", has_doc, false, Command::Discrete(1)),
                    (Mini::HideUnchanged, "Скрыть неизменяющиеся", has_doc, false, Command::Discrete(2)),
                ],
                &[
                    (Mini::ZoomH(true), "Увел. по гор.", grow_x, false, Command::ZoomX(true)),
                    (Mini::ZoomH(false), "Уменьш. по гор.", shrink_x, false, Command::ZoomX(false)),
                    (Mini::RectZoom, "Приблизить по вертикали", has_doc, armed, Command::RectZoom),
                ],
                &[
                    (Mini::ZoomV(true), "Увел. по верт.", grow_y, false, Command::ZoomY(true)),
                    (Mini::ZoomV(false), "Уменьш. по верт.", shrink_y, false, Command::ZoomY(false)),
                    (Mini::Reset, "Вернуть к исходному размеру", has_doc, false, Command::ResetZoom),
                ],
                &[
                    (Mini::Vizir(0), "Верт. визир 1", has_doc, shown(0), Command::ToggleVizir(0)),
                    (Mini::Vizir(1), "Верт. визир 2", has_doc, shown(1), Command::ToggleVizir(1)),
                    (Mini::Vizir(2), "Верт. визир 3", has_doc, shown(2), Command::ToggleVizir(2)),
                ],
                &[
                    (Mini::Vizir(3), "Гор. визир 1", has_doc, shown(3), Command::ToggleVizir(3)),
                    (Mini::Vizir(4), "Гор. визир 2", has_doc, shown(4), Command::ToggleVizir(4)),
                ],
                // 155 / 157 / 156: one-shot comment tools (a radio group with
                // toggle-off), enabled for records from .cfg files.
                &[
                    (Mini::Moment, "Момент времени", comments_ok, mode(1), Command::CommentMode(1)),
                    (Mini::Area, "Область", comments_ok, mode(3), Command::CommentMode(3)),
                    (Mini::Level, "Линия уровня", comments_ok, mode(2), Command::CommentMode(2)),
                ],
            ];
            for (k, column) in columns.into_iter().enumerate() {
                if k == 1 || k == 5 {
                    group_separator(ui, p);
                }
                ui.vertical(|ui| {
                    for (glyph, _label, enabled, on, cmd) in column {
                        let r = mini_button(ui, p, *glyph, *enabled, *on);
                        tips::ribbon_tip(ui, &r, TipImage::Mini(*glyph), cmd);
                        if r.clicked() {
                            cmds.push(cmd.clone());
                        }
                    }
                });
            }
        });
        // Вычисления
        // Steps: the right small column icon-only, then every small one.
        ribbon_group(ui, p, "Вычисления", 3, |ui, step| {
            // 32817 / 32818 / 32819 (CMDUI `0x42fc60`): stats rows on every
            // analog channel — computed and pasted ones too —, disabled with
            // none, checked when all of them show the row; 32820..32822 act
            // on the selected channels, disabled with no selection, checked
            // only when every selected channel is in that mode. Icon-only,
            // as in the original.
            let off = crate::chansel::ItemState { enabled: false, checked: false };
            let stat = |k: usize| self.active_doc().map_or(off, |d| d.stats_row_state(k));
            let mode = |m| self.active_doc().map_or(off, |d| d.mode_state(m));
            let columns: [[(Mini, &str, crate::chansel::ItemState, Command); 3]; 2] = [
                [
                    (Mini::MinMax, "Мин/макс", stat(0), Command::StatsRow(0)),
                    (Mini::Rms, "СКЗ", stat(1), Command::StatsRow(1)),
                    (Mini::A1, "Оценка 1-й гарм.", stat(2), Command::StatsRow(2)),
                ],
                [
                    (Mini::Instant, "Мгновенные", mode(ValueMode::Instant), Command::SetValueMode(ValueMode::Instant)),
                    (Mini::RmsMode, "Среднеквадр.", mode(ValueMode::Rms), Command::SetValueMode(ValueMode::Rms)),
                    (Mini::Harm1, "1-я гармоника", mode(ValueMode::FirstHarmonic), Command::SetValueMode(ValueMode::FirstHarmonic)),
                ],
            ];
            for column in columns {
                ui.vertical(|ui| {
                    for (glyph, _label, st, cmd) in column {
                        let r = mini_button(ui, p, glyph, st.enabled, st.checked);
                        tips::ribbon_tip(ui, &r, TipImage::Mini(glyph), &cmd);
                        if r.clicked() {
                            cmds.push(cmd);
                        }
                    }
                });
            }
            group_separator(ui, p);
            ui.vertical(|ui| {
                // 32823 / 32824: toggle-all over the selection, checked when
                // every selected channel has the flag.
                use crate::chansel::ChanFlag;
                let st = |f| self.active_doc().map(|d| d.flag_state(f)).unwrap_or(crate::chansel::ItemState { enabled: false, checked: false });
                for (icon, label, f) in [(Icon::Invert, "Инвертировать", ChanFlag::Invert), (Icon::RemoveDc, "Удал. постоянную", ChanFlag::RemoveDc)] {
                    let s = st(f);
                    let r = ui.add_enabled_ui(s.enabled, |ui| small_button_mode(ui, p, icon, label, s.checked, step >= 2)).inner;
                    tips::ribbon_tip(ui, &r, TipImage::Small(icon), &Command::ToggleFlag(f));
                    if r.clicked() {
                        cmds.push(Command::ToggleFlag(f));
                    }
                }
            });
            ui.vertical(|ui| {
                // 32866 «Коэффициенты»; 32867 / 32868 a radio pair checked
                // from channel 0 (CMDUI `0x42ffb0`; neither with no analog
                // channel); all three the view's — greyed with no document.
                let has_doc = self.active_doc().is_some();
                let prim = self.active_doc().and_then(|d| d.primary_shown());
                for (icon, label, on, cmd) in [
                    (Icon::Params, "Коэффициенты", false, Command::Coefficients),
                    (Icon::Primary, "Первичные знач.", prim == Some(true), Command::SetPrimaryValues(true)),
                    (Icon::Primary, "Вторичные знач.", prim == Some(false), Command::SetPrimaryValues(false)),
                ] {
                    let r = ui.add_enabled_ui(has_doc, |ui| small_button_mode(ui, p, icon, label, on, step >= 1)).inner;
                    tips::ribbon_tip(ui, &r, TipImage::Small(icon), &cmd);
                    if r.clicked() {
                        cmds.push(cmd);
                    }
                }
            });
            let analog = self.active_doc().is_some_and(|d| !d.osc.analog.is_empty());
            let r = ui.add_enabled_ui(analog, |ui| big_button(ui, p, Icon::Analysis, "Быстрый анализ")).inner;
            tips::ribbon_tip(ui, &r, TipImage::Large(Icon::Analysis), &Command::QuickAnalysis);
            if r.clicked() {
                cmds.push(Command::QuickAnalysis);
            }
        });
    }


}

impl App {
    /// MFC's print-preview category (`mfc120u` `0x100fcfc2`): «Печать»
    /// {0xE304 Печать}, «Масштаб» {0xE305 Увеличить, 0xE306 Уменьшить,
    /// 0xE301 Одна / Две страницы}, «Просмотр» {0xE302 Следующая страница,
    /// 0xE303 Предыдущая страница, ─, 0xE300 Закрыть}.
    fn ribbon_preview(&mut self, ui: &mut egui::Ui) {
        use crate::print_ui::PreviewCmd as P;
        let p = crate::theme::palette();
        let Some(pv) = self.print.preview.as_ref() else { return };
        let numpage = pv.numpage_label();
        let state: Vec<(P, bool)> = [P::Print, P::ZoomIn, P::ZoomOut, P::NumPage, P::Next, P::Prev, P::Close].into_iter().map(|c| (c, pv.enabled(c))).collect();
        let on = |c: P| state.iter().any(|&(k, e)| k == c && e);
        let fire = std::cell::Cell::new(None);
        let kt = std::cell::RefCell::new(Vec::new());
        let button = |ui: &mut egui::Ui, icon: Icon, label: &str, c: P| {
            let r = ui.add_enabled_ui(on(c), |ui| big_button(ui, p, icon, label)).inner;
            kt.borrow_mut().push((crate::keytips::Target::Preview(c), r.rect, on(c)));
            if r.clicked() {
                fire.set(Some(c));
            }
        };
        ribbon_group(ui, p, "Печать", 1, |ui, _| button(ui, Icon::Print, "Печать", P::Print));
        ribbon_group(ui, p, "Масштаб", 1, |ui, _| {
            button(ui, Icon::ZoomIn, "Увеличить", P::ZoomIn);
            button(ui, Icon::ZoomOut, "Уменьшить", P::ZoomOut);
            button(ui, Icon::Pages, numpage, P::NumPage);
        });
        // «Следующая» / «Предыдущая» have no large image (mfc120u
        // `0x100fd3ad`, `0x100fd437`): small buttons with their text,
        // stacked in one column, before the separator and «Закрыть».
        ribbon_group(ui, p, "Просмотр", 1, |ui, _| {
            ui.vertical(|ui| {
                for (icon, label, c) in [(Icon::NextPage, "Следующая страница", P::Next), (Icon::PrevPage, "Предыдущая страница", P::Prev)] {
                    let r = ui.add_enabled_ui(on(c), |ui| small_button_mode(ui, p, icon, label, false, false)).inner;
                    kt.borrow_mut().push((crate::keytips::Target::Preview(c), r.rect, on(c)));
                    if r.clicked() {
                        fire.set(Some(c));
                    }
                }
            });
            group_separator(ui, p);
            button(ui, Icon::ClosePreview, "Закрыть", P::Close);
        });
        if let (Some(c), Some(pv)) = (fire.get(), self.print.preview.as_mut()) {
            pv.cmd = Some(c);
        }
        self.kt_rects.extend(kt.into_inner());
    }
}

// ---------------- drawing helpers ----------------


/// A button's face in each state (flat, design §4): at rest only the pale `border` outline; under the pointer the
/// `sunken` fill with the same outline; checked the `checked` fill with a 1 pt `accent` outline; pressed `pressed`.
/// `fade` is the disabled state's 40 %.
pub(crate) fn button_face(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette, state: FaceState, fade: bool) {
    let (fill, outline) = face_colors(p, state, fade);
    painter.rect(rect.shrink(0.5), crate::theme::RADIUS, fill, egui::Stroke::new(1.0f32, outline));
}

/// The fill and the outline of [`button_face`].
pub(crate) fn face_colors(p: &crate::theme::Palette, state: FaceState, fade: bool) -> (Color32, Color32) {
    let k = if fade { 0.4 } else { 1.0 };
    let (fill, outline) = match state {
        FaceState::Rest => (Color32::TRANSPARENT, p.border),
        FaceState::Hot => (p.sunken, p.border),
        FaceState::Checked => (p.checked, p.accent),
    };
    (fill.gamma_multiply(k), outline.gamma_multiply(k))
}

/// What [`button_face`] draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FaceState {
    Rest,
    Hot,
    Checked,
}

/// A checked button's ground: the `checked` fill and the `accent` outline (`fade`: disabled, at 40 %).
pub(crate) fn checked_bg(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette, fade: bool) {
    button_face(painter, rect, p, FaceState::Checked, fade);
}

/// A checked toolbar button (the same ground as the ribbon's).
pub(crate) fn toolbar_checked(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette) {
    button_face(painter, rect, p, FaceState::Checked, false);
}

/// A small or icon-only button under the pointer.
pub(crate) fn hot_small(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette) {
    button_face(painter, rect, p, FaceState::Hot, false);
}

/// A large button under the pointer.
fn hot_large(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette) {
    button_face(painter, rect, p, FaceState::Hot, false);
}

/// The application button (flat: the state's fill, a 1 pt `line` outline), our logo inside.
fn paint_orb(painter: &egui::Painter, r: egui::Rect, colors: [Color32; 3], state: usize, line: Color32) {
    let c = colors[state.min(2)];
    let rad = r.width() / 2.0;
    painter.circle(r.center(), rad - 0.5, c, egui::Stroke::new(1.0f32, line));
    // The logo (two chevrons), as `draw_logo`.
    let h = rad * 0.9;
    let lr = egui::Rect::from_center_size(r.center(), egui::vec2(h * 1.2, h));
    let green = Color32::from_rgb(0x4C, 0xAF, 0x50);
    for (yoff, col) in [(0.0_f32, Color32::from_rgb(0x2E, 0x5B, 0x9E)), (h * 0.36, green)] {
        let a = egui::pos2(lr.left(), lr.bottom() - yoff - h * 0.1);
        let b = egui::pos2(lr.center().x, lr.top() + yoff + h * 0.05);
        let cc = egui::pos2(lr.right(), lr.bottom() - yoff - h * 0.1);
        painter.line_segment([a, b], egui::Stroke::new(3.0f32, col));
        painter.line_segment([b, cc], egui::Stroke::new(3.0f32, col));
    }
}

fn draw_logo(ui: &mut egui::Ui, h: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(h * 1.2, h), egui::Sense::hover());
    paint_logo(ui.painter(), rect, color, 2.2);
}

/// Our emblem (the original's logo bitmaps are its artwork): two chevrons,
/// `color` over green, across `rect`.
pub(crate) fn paint_logo(painter: &egui::Painter, rect: egui::Rect, color: Color32, width: f32) {
    let h = rect.height();
    let green = Color32::from_rgb(0x4C, 0xAF, 0x50);
    for (yoff, col) in [(0.0_f32, color), (h * 0.36, green)] {
        let a = egui::pos2(rect.left(), rect.bottom() - yoff - h * 0.1);
        let b = egui::pos2(rect.center().x, rect.top() + yoff + h * 0.05);
        let c = egui::pos2(rect.right(), rect.bottom() - yoff - h * 0.1);
        painter.line_segment([a, b], egui::Stroke::new(width, col));
        painter.line_segment([b, c], egui::Stroke::new(width, col));
    }
}

fn qat_button(ui: &mut egui::Ui, p: crate::theme::Palette, icon: Icon) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(small_h(), small_h()), egui::Sense::click());
    let painter = ui.painter();
    // Hot: the small buttons' gold face, 20 px from 2 px down (VM: y 6–25).
    if resp.hovered() && ui.is_enabled() {
        hot_small(painter, egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 2.0), rect.max), &p);
    } else {
        button_face(painter, egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 2.0), rect.max), &p, FaceState::Rest, !ui.is_enabled());
    }
    let box_ = egui::Rect::from_center_size(rect.center(), egui::vec2(img(16.0), img(16.0)));
    icons::paint(painter, box_, icon, if ui.is_enabled() { p.icon } else { disabled_ink(p) });
    resp
}

impl App {
    /// The round application button over the caption and tab rows: room
    /// for it in the tab row, its lower part a hit area that opens the
    /// menu, drawn normal / hot / open.
    fn orb_ui(&mut self, ui: &mut egui::Ui, orb: Option<(egui::Rect, [Color32; 3])>, p: crate::theme::Palette) {
        let Some((r, colors)) = orb else { return };
        // The first tab's frame at x 48 (VM).
        ui.add_space(r.right() - ui.cursor().left() + 1.0);
        let ctx = ui.ctx().clone();
        let hit = ui.interact(r, ui.id().with("fv_app_orb"), egui::Sense::click());
        // Its plain tip: the button's text «Файл» (VM).
        tips::pointer_tip(ui, &hit, TipImage::None, "", "Файл", false);
        if hit.clicked() {
            self.kt_menu(&ctx, true);
        }
        let open = self.kt_bar.is_some_and(|b| {
            let st = egui::menu::BarState::load(&ctx, b.0);
            let root: &Option<egui::menu::MenuRoot> = &st;
            root.is_some()
        });
        let hot = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|q| q.distance(r.center()) <= r.width() / 2.0);
        // Over the open main panel (VM: the orb stays whole above its top
        // band).
        let order = if open { egui::Order::Tooltip } else { egui::Order::Middle };
        paint_orb(&ui.painter().clone().with_layer_id(egui::LayerId::new(order, egui::Id::new("fv_app_orb_layer"))), r, colors, if open { 2 } else if hot { 1 } else { 0 }, p.line);
    }
}

/// The ribbon's own small menus: MFC's one-item ribbon menu (a right-click
/// on the ribbon or the QAT, or the customise arrow) and the QAT print
/// button's list.
#[derive(Clone, Copy, PartialEq)]
enum QatMenu {
    Minimize,
    Print,
}

fn qat_menu_id() -> egui::Id {
    egui::Id::new("fv_ribbon_qat_menu")
}

fn open_min_menu(ui: &egui::Ui, at: egui::Pos2) {
    open_qat_menu(ui, QatMenu::Minimize, at);
}

fn open_qat_menu(ui: &egui::Ui, menu: QatMenu, at: egui::Pos2) {
    let frame = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| d.insert_temp(qat_menu_id(), (menu, at, frame)));
}

impl App {
    /// The open small menu, if any. «Свернуть ленту» is MFC's own item
    /// (mfc120rus 17086; «Minimize the Ribbon» under an English Windows,
    /// as on the VM), checked while minimised; the QAT customise items are
    /// not offered. Commands chosen go to `cmds`.
    fn qat_menu(&mut self, ctx: &egui::Context, cmds: &mut Vec<Command>) {
        let Some((menu, at, opened)) = ctx.data(|d| d.get_temp::<(QatMenu, egui::Pos2, u64)>(qat_menu_id())) else { return };
        let mut chosen = false;
        let min = self.ribbon_minimized;
        let area = egui::Area::new(qat_menu_id()).order(egui::Order::Foreground).fixed_pos(at).constrain_to(crate::popmenu::bounds(ctx, at)).show(ctx, |ui| {
            // The minimise item is a menu row (its pads, VM); the print list
            // a panel of large items.
            let row_menu = menu == QatMenu::Minimize;
            crate::popmenu::mfc_frame_with(ui, row_menu, row_menu, |ui| match menu {
                QatMenu::Minimize => {
                    ui.set_min_width(150.0);
                    if crate::popmenu::mark_item_hot(ui, "Свернуть ленту", true, min.then_some("✓"), false).clicked() {
                        cmds.push(Command::ToggleRibbonMin);
                        chosen = true;
                    }
                }
                QatMenu::Print => {
                    ui.set_min_width(276.0);
                    crate::popmenu::title_band(ui, "Предварительный просмотр и печать документа");
                    for (label, desc, cmd, icon) in [
                        ("Параметры страницы", "Изменение параметров страницы", Command::PageSetup, Icon::Pages),
                        ("Предварительный просмотр", "Просмотр документа в полностраничном режиме", Command::PrintPreview, Icon::ZoomIn),
                        ("Печать", "Печать активного документа", Command::Print, Icon::Print),
                        ("Сохранить в PDF…", "Сохранение активного документа в файл PDF", Command::SavePdf, Icon::Save),
                    ] {
                        let paint = move |p: &egui::Painter, r: egui::Rect, c: Color32| icons::paint(p, r, icon, c);
                        if crate::popmenu::large_item(ui, label, desc, true, &paint).clicked() {
                            cmds.push(cmd);
                            chosen = true;
                        }
                    }
                }
            });
        });
        let fresh = ctx.cumulative_pass_nr() == opened;
        let away = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q)));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if chosen || esc || (away && !fresh) {
            ctx.data_mut(|d| d.remove::<(QatMenu, egui::Pos2, u64)>(qat_menu_id()));
        }
    }
}

/// The QAT's small drop-down arrow: the print split part, or the customise
/// arrow (a bar over the triangle).
fn qat_arrow(ui: &mut egui::Ui, p: crate::theme::Palette, customise: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(s(if customise { 13.0 } else { 9.0 }), small_h()), egui::Sense::click());
    let painter = ui.painter();
    if resp.hovered() && ui.is_enabled() {
        hot_small(painter, egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 2.0), rect.max), &p);
    }
    let ink = if ui.is_enabled() { p.text } else { disabled_ink(p) };
    let c = rect.center();
    if customise {
        painter.line_segment([egui::pos2(c.x - 3.0, c.y - 2.5), egui::pos2(c.x + 3.0, c.y - 2.5)], egui::Stroke::new(1.0f32, ink));
    }
    let y = if customise { c.y } else { c.y - 1.0 };
    painter.add(egui::Shape::convex_polygon(vec![egui::pos2(c.x - 3.0, y), egui::pos2(c.x + 3.0, y), egui::pos2(c.x, y + 3.0)], ink, egui::Stroke::NONE));
    resp
}

/// A category tab. The active one as the VM shows it (Office 2007 blue):
/// 23 px tall, a 1 px (141, 178, 227) frame with rounded top corners, open
/// at the bottom into the body, filled (244, 249, 255) → (222, 232, 245);
/// the label in the 9 pt UI font, 12 px of padding each side. The ribbon has
/// one tab since #324, always the active one.
fn ribbon_tab(ui: &mut egui::Ui, label: &str, p: crate::theme::Palette) -> egui::Response {
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let text = p.text;
    let tw = ui.fonts(|f| f.layout_no_wrap(label.to_owned(), font.clone(), text).size().x);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2((tw + s(24.0)).round(), tab_row_h()), egui::Sense::click());
    // Centred in the 24 px row it would sit half a pixel down: on whole
    // pixels, its frame on the band's second row (VM).
    let rect = rect.translate(egui::vec2(0.0, rect.top().ceil() - rect.top()));
    let painter = ui.painter();
    let rounding = egui::Rounding { nw: 3.0, ne: 3.0, sw: 0.0, se: 0.0 };
    painter.rect_filled(rect, rounding, p.window);
    painter.px_rect_stroke(rect.with_max_y(rect.bottom() + 2.0), 3.0, egui::Stroke::new(1.0f32, p.line));
    // Open at the bottom: the body's colour over the frame's lower edge.
    painter.rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left() + 1.0, rect.bottom()), egui::pos2(rect.right() - 1.0, rect.bottom() + 3.0)), 0.0, p.window);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, text);
    resp
}

/// A ribbon group: content row/area + centered caption + right divider.
/// The panels of each category, left to right.
/// Each panel: title, its layouts before collapsing.
/// «Объединение» has one width, then its collapsed button: the original's reduction (the default one, "most steps left,
/// ties rightmost": the original sets no collapse order, `RecalcLayout` 0x10106b37 takes its default loop 0x10106d96, as
/// L9.91 says) leaves it in its full layout until «Вычисления» and «Видимость» have collapsed (the blank-titled
/// panel with «Параметры осциллограммы» that once came last is gone, #319)
/// (clone, 100 - 200 %, #225); its icon-only layout (`Repos` 0x101227d5) is drawable but is not a width step.
const HOME_GROUPS: [(&str, usize); 4] = [("Объединение", 1), ("Диаграммы", 3), ("Видимость", 1), ("Вычисления", 3)];
fn group_width_id(title: &str, step: usize) -> egui::Id {
    egui::Id::new(("fv_ribbon_group_w", title, step))
}

pub(crate) fn group_step_id(title: &str) -> egui::Id {
    egui::Id::new(("fv_ribbon_group_step", title))
}

/// While set, panels draw this layout step and record their widths.
fn measure_id() -> egui::Id {
    egui::Id::new("fv_ribbon_measure")
}

/// A collapsed panel's button width plus the divider: the default panel
/// button (`0x10120c93`: a 16 px image, the 9 px arrow always counted) is
/// max(16 + 2 + 10, T + 5) + 2, T its balanced bottom text.
fn collapsed_width(ui: &egui::Ui, title: &str) -> f32 {
    let font = egui::FontId::proportional(crate::dpi::font(10.5));
    let (_, t) = bottom_text(title, 9.0, |s| ui.fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), Color32::BLACK).size().x));
    large_width(img(16.0) + 2.0, t) + 2.0 + 6.0
}

/// The category's reduction (`CMFCRibbonCategory::RecalcLayout`
/// `0x10106b37`): `widths[i]` are panel i's layouts, its collapsed button
/// last when it can collapse. Every panel starts at its first layout; when
/// even all the last layouts do not fit, all take them at once; otherwise,
/// while the panels overflow, the one with the most steps left takes one
/// (ties: the rightmost). Returns each panel's layout index. The fit test
/// (`0x10106fcb`): Σ(panel + 2) ≤ the category − 8 (a panel's width here
/// already holds its 2 × 4 margins); all collapse when the category − 8 ≤
/// 2 + Σ(collapsed + 2).
pub fn reduction_plan(widths: &[Vec<f32>], avail: f32) -> Vec<usize> {
    let last = |w: &Vec<f32>| w.len().saturating_sub(1);
    let total = |plan: &[usize]| widths.iter().zip(plan).map(|(w, &k)| w.get(k).copied().unwrap_or(0.0) + 2.0).sum::<f32>();
    let mut plan = vec![0; widths.len()];
    if avail - 8.0 <= 2.0 + widths.iter().map(|w| w.last().copied().unwrap_or(0.0) + 2.0).sum::<f32>() {
        return widths.iter().map(last).collect();
    }
    while total(&plan) > avail - 8.0 {
        let left = |i: usize| last(&widths[i]) - plan[i];
        let Some(i) = (0..widths.len()).filter(|&i| left(i) > 0).max_by_key(|&i| (left(i), i)) else { break };
        plan[i] += 1;
    }
    plan
}

/// A panel with `layouts` reduction steps; `content` draws step k.
fn ribbon_group<R>(ui: &mut egui::Ui, p: crate::theme::Palette, title: &str, layouts: usize, content: impl FnOnce(&mut egui::Ui, usize) -> R) {
    let measuring = ui.data(|d| d.get_temp::<usize>(measure_id()));
    let step = match measuring {
        Some(k) => k.min(layouts - 1),
        None => ui.data(|d| d.get_temp::<usize>(group_step_id(title))).unwrap_or(0),
    };
    if step >= layouts {
        // One button with the panel's name, the panel's whole height
        // (`0x10124eab`); the panel opens below it. Office 2007 draws a
        // 38 × 38 frame from the top + 3, the 16 px image at + 10 and the
        // text from + 40 with the arrow (`0x10193c7b`).
        let font = egui::FontId::proportional(crate::dpi::font(10.5));
        let (lines, _) = bottom_text(title, 9.0, |s| ui.fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), p.text).size().x));
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(collapsed_width(ui, title) - 6.0, body_inner() - 2.0), egui::Sense::click());
        let painter = ui.painter();
        if resp.hovered() {
            button_face(painter, rect, &p, FaceState::Hot, false);
        }
        let cx = rect.center().x.round();
        // The frame round the 16 px image (its side + 22), the text under it.
        let side = img(16.0) + 22.0;
        let frame = egui::Rect::from_min_size(egui::pos2(cx - (side / 2.0).floor(), rect.top() + 3.0), egui::vec2(side, side));
        painter.rect(frame, crate::theme::RADIUS, p.window, egui::Stroke::new(1.0f32, p.border));
        painter.rect_stroke(egui::Rect::from_min_size(egui::pos2(cx - (img(16.0) / 2.0).floor(), rect.top() + 10.0), egui::vec2(img(16.0), img(16.0))).shrink(2.0), 1.0f32, egui::Stroke::new(1.0f32, p.border));
        let text_top = rect.top() + side + 2.0;
        for (i, line) in lines.iter().enumerate() {
            painter.text(egui::pos2(cx, text_top + i as f32 * line_h()), egui::Align2::CENTER_TOP, line, font.clone(), p.text);
        }
        // The arrow after the last line (on line 2 when the text is one line).
        let last = lines.last().map(|l| ui.fonts(|f| f.layout_no_wrap(l.clone(), font.clone(), p.text).size().x)).unwrap_or(0.0);
        let (ax, ay) = if lines.len() > 1 { (cx + last / 2.0 + 5.0, text_top + line_h() + 2.0) } else { (cx, text_top + line_h() + 2.0) };
        painter.text(egui::pos2(ax, ay), egui::Align2::CENTER_TOP, "▾", egui::FontId::proportional(crate::dpi::font(9.0)), p.text);
        let popup = egui::Id::new(("fv_ribbon_group_popup", title));
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        egui::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.horizontal_top(|ui| {
                content(ui, 0);
            });
        });
        let r = ui.min_rect();
        ui.painter().line_segment(
            [egui::pos2(rect.right() + 2.0, r.top() + 4.0), egui::pos2(rect.right() + 2.0, r.bottom() - 2.0)],
            egui::Stroke::new(1.0f32, p.line),
        );
        ui.add_space(12.0);
        return;
    }
    let start = ui.cursor().left();
    ribbon_group_expanded(ui, p, title, |ui| content(ui, step));
    let w = ui.cursor().left() - start + ui.spacing().item_spacing.x;
    if measuring.is_some() {
        ui.data_mut(|d| d.insert_temp(group_width_id(title, step), w));
    }
}

fn ribbon_group_expanded<R>(ui: &mut egui::Ui, p: crate::theme::Palette, title: &str, content: impl FnOnce(&mut egui::Ui) -> R) {
    // The panel's caption band and frame, behind its content (set below).
    ui.scope(|ui| {
        ui.vertical(|ui| {
            // Content then a 16 px caption, touching (VM: the large
            // buttons 66 px from the panel's top + 2, the caption band
            // right under them).
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::none()
                .inner_margin(egui::Margin { left: 4.0, right: 4.0, top: 2.0, bottom: 0.0 })
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        // MFC packs a panel's elements edge to edge (the
                        // diagram buttons touch; small buttons on a 22 px
                        // pitch — seen on the VM).
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        content(ui);
                    });
                });
            // The caption in the 9 pt UI font (12 px), centred.
            let font = egui::FontId::proportional(crate::dpi::font(12.0));
            let w = ui.fonts(|f| f.layout_no_wrap(title.to_owned(), font.clone(), p.muted).size().x);
            let (cap, _) = ui.allocate_exact_size(egui::vec2(ui.min_rect().width().max(w + 8.0).max(40.0), band_h()), egui::Sense::hover());
            ui.painter().text(cap.center(), egui::Align2::CENTER_CENTER, title, font, p.muted);
        });
    });
    // right divider
    let r = ui.min_rect();
    ui.painter().line_segment(
        [egui::pos2(r.right() + 1.5, r.top() + 4.0), egui::pos2(r.right() + 1.5, r.bottom() - 2.0)],
        egui::Stroke::new(1.0f32, p.line),
    );
    // The next panel 3 px on (VM: frames at 152 / 156, 399 / 403 …).
    ui.add_space(3.0);
}

fn big_button(ui: &mut egui::Ui, p: crate::theme::Palette, icon: Icon, label: &str) -> egui::Response {
    big_button_sel(ui, p, icon, label, false)
}

fn big_button_sel(ui: &mut egui::Ui, p: crate::theme::Palette, icon: Icon, label: &str, selected: bool) -> egui::Response {
    // The 9 pt UI font is Segoe UI's 12 px, between Tahoma's 11 and 12 for
    // these words; 11 (10.5 rounds up) lays the groups out closest (VM:
    // «Диаграммы» 232 px against 242; 12 gives 262).
    let font = egui::FontId::proportional(crate::dpi::font(10.5));
    let measure = |t: &str| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), font.clone(), p.text).size().x);
    let (lines, text_w) = bottom_text(label, 0.0, measure);
    let size = egui::vec2(large_width(img(32.0), text_w), large_h());
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = &plain_painter(ui);
    let (ink, accent) = inks(ui, p);
    let lit = selected && ui.is_enabled();
    let (ink, accent) = if lit { (checked_ink(&p), p.accent) } else { (ink, accent) };
    let hovered = resp.hovered() && ui.is_enabled();
    if selected {
        checked_bg(painter, rect, &p, !ui.is_enabled());
    } else if hovered {
        hot_large(painter, rect, &p);
    } else {
        button_face(painter, rect, &p, FaceState::Rest, !ui.is_enabled());
    }
    // The 32 px image centred from the top + 3, the lines from + 38
    // (`OnDraw` `0x10100cae`); our drawings fill 28 px of it.
    // At > 100 % the image stretched (`dpi::img`), the lines from its
    // bottom + 6.
    let side = img(32.0);
    let image = egui::Rect::from_min_size(egui::pos2((rect.center().x - side / 2.0).round(), rect.top() + 3.0), egui::vec2(side, side));
    icons::paint(painter, image.shrink(2.0 * side / 32.0), icon, accent);
    for (i, line) in lines.iter().enumerate() {
        painter.text(egui::pos2(rect.center().x, rect.top() + side + 6.0 + i as f32 * line_h()), egui::Align2::CENTER_TOP, line, font.clone(), ink);
    }
    resp
}

/// A large button's height: the 32 px image + 1 + max(two text lines,
/// 33) (`GetRegularSize` `0x10101ab9`), 66 at our line height.
const LARGE_H: f32 = 66.0;
/// The bottom text's line height.
const LINE_H: f32 = 12.0;

/// A large button's width (`0x10101ab9`, margin (5, 1) in large mode):
/// max(image + 2 × 5, text + 5).
pub fn large_width(image: f32, text_w: f32) -> f32 {
    (image + 10.0).max(text_w + 5.0)
}

/// A large button's bottom text (`OnCalcTextSize` `0x10100a07`): one line
/// without a space (its width, the arrow not counted); else the break at
/// the space that minimises max(line 1, line 2 + arrow), the width rounded
/// down to even. `arrow` the menu arrow (9 px) when the button has one.
pub fn bottom_text(text: &str, arrow: f32, measure: impl Fn(&str) -> f32) -> (Vec<String>, f32) {
    let spaces: Vec<usize> = text.match_indices(' ').map(|(i, _)| i).collect();
    if spaces.is_empty() {
        return (vec![text.to_string()], measure(text));
    }
    let (w, at) = spaces.iter().map(|&i| (measure(&text[..i]).max(measure(&text[i + 1..]) + arrow), i)).fold((f32::MAX, 0), |b, c| if c.0 < b.0 { c } else { b });
    (vec![text[..at].to_string(), text[at + 1..].to_string()], ((w as i32) & !1) as f32)
}

/// Where the application menu keeps what its right column shows, with the
/// pass number it was last drawn in.
pub fn app_sub_id() -> egui::Id {
    egui::Id::new("fv_app_menu_sub")
}

/// The application menu's right column contents besides the recent files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppSub {
    Print,
    Extras,
}

/// A main-panel sub-item: the label in bold over its description (the
/// first part of the command's string).
/// An application-menu item: the original gives each its large image
/// (`0x473079`: small and large index n), so the row carries a 32 px image
/// with the text on its right.
/// Rows 44 px (max(text, 34) + 2 × 5, `0x1011cea4`), the image at the
/// left + 3 centred, the text from + 38 on one line with an end ellipsis
/// (`0x101012f1`).
/// A main panel item: its label, the letter underlined, enabled, its
/// command, the sub-items it shows.
type MainItem<'a> = (&'a str, Option<usize>, bool, Option<Command>, Option<AppSub>);

/// The application menu's main panel (Office 2007 Blue, VM): 490 px wide,
/// the item column 174, the right column 298; 590 / 703 and 200 / 240 at
/// 125 / 150 % (VM: its larger font and images).
fn main_w() -> f32 {
    crate::dpi::measured(490.0, 590.0, 703.0)
}

fn main_left_w() -> f32 {
    crate::dpi::measured(174.0, 200.0, 240.0)
}

fn main_right_w() -> f32 {
    main_w() - main_left_w() - 18.0
}

const MAIN_RULE: Color32 = Color32::from_rgb(197, 197, 197);
const MAIN_RULE_LIGHT: Color32 = Color32::from_rgb(245, 245, 245);
/// The items' and recent documents' ink, the header's, and disabled text.
const MAIN_INK: Color32 = Color32::from_rgb(21, 66, 139);
const MAIN_TITLE_INK: Color32 = Color32::from_rgb(0, 21, 110);
const MAIN_DISABLED: Color32 = Color32::from_rgb(141, 141, 141);

/// The main panel's frame and grounds from its corner `o` down to
/// `bottom` (exclusive), as the VM shows them: a 1 px (155, 175, 202)
/// outer line, white, (196, 214, 237) — the top band's first rows a
/// gradient from (215, 229, 247) —, white and the inner line, 7 px at the
/// left, 9 at the right, 25 on top and 3 below; the item column (250), a
/// (197) / (245) divider, the right column (233, 238, 238) under a 25 px
/// (222, 232, 239) header and its rule; a 4 px shadow.
fn main_panel_ground(o: egui::Pos2, bottom: f32) -> egui::Shape {
    let px = |x0: f32, y0: f32, x1: f32, y1: f32, c: Color32| egui::Shape::rect_filled(egui::Rect::from_min_max(egui::pos2(o.x + x0, y0), egui::pos2(o.x + x1, y1)), 0.0, c);
    let (t, b) = (o.y, bottom);
    #[allow(non_snake_case)]
    let MAIN_W = main_w();
    // The top band (25 rows at 100 %), the columns' divider and the right
    // column's header under it.
    let (top, div, hdr) = (s(25.0), 7.0 + main_left_w(), s(25.0));
    let outer = Color32::from_rgb(155, 175, 202);
    let blue = Color32::from_rgb(196, 214, 237);
    let mut v = Vec::new();
    // The shadow, right and below: three columns / rows fading out.
    for (i, a) in [97u8, 61, 28].into_iter().enumerate() {
        let i = i as f32;
        v.push(px(MAIN_W + i, t + 4.0 + i, MAIN_W + i + 1.0, b + i, Color32::from_black_alpha(a)));
        v.push(px(4.0 + i, b + i, MAIN_W + i, b + i + 1.0, Color32::from_black_alpha(a)));
    }
    v.extend([
        px(0.0, t, MAIN_W, b, outer),
        px(1.0, t + 1.0, MAIN_W - 1.0, b - 1.0, Color32::WHITE),
        px(2.0, t + 2.0, MAIN_W - 2.0, b - 1.0, blue),
    ]);
    let mut mesh = egui::Mesh::default();
    let g = egui::Rect::from_min_max(egui::pos2(o.x + 2.0, t + 2.0), egui::pos2(o.x + MAIN_W - 2.0, t + 12.0));
    for (pt, c) in [(g.left_top(), (215, 229, 247)), (g.right_top(), (215, 229, 247)), (g.right_bottom(), (196, 214, 237)), (g.left_bottom(), (196, 214, 237))] {
        mesh.colored_vertex(pt, Color32::from_rgb(c.0, c.1, c.2));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    v.push(egui::Shape::mesh(mesh));
    v.extend([
        // The bottom's middle row, then the white ring and the inner line.
        px(1.0, b - 2.0, MAIN_W - 1.0, b - 1.0, Color32::from_rgb(201, 238, 255)),
        px(5.0, t + top - 2.0, MAIN_W - 7.0, b - 3.0, Color32::WHITE),
        px(6.0, t + top - 1.0, MAIN_W - 8.0, b - 2.0, outer),
        px(7.0, t + top, div, b - 3.0, Color32::from_gray(250)),
        px(div, t + top, div + 1.0, b - 3.0, MAIN_RULE),
        px(div + 1.0, t + top, div + 2.0, b - 3.0, MAIN_RULE_LIGHT),
        px(div + 2.0, t + top, MAIN_W - 9.0, b - 3.0, Color32::from_rgb(233, 238, 238)),
        px(div + 2.0, t + top, MAIN_W - 9.0, t + top + hdr, Color32::from_rgb(222, 232, 239)),
        px(div + 2.0, t + top + hdr, MAIN_W - 9.0, t + top + hdr + 1.0, MAIN_RULE),
        px(div + 2.0, t + top + hdr + 1.0, MAIN_W - 9.0, t + top + hdr + 2.0, MAIN_RULE_LIGHT),
    ]);
    egui::Shape::Vec(v)
}

/// `label` at `at` (left, vertical centre) with its letter `ul` underlined
/// (the main panel shows its mnemonics, VM).
fn mnemonic_text(ui: &egui::Ui, at: egui::Pos2, label: &str, ul: Option<usize>, ink: Color32) {
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let g = ui.fonts(|f| f.layout_no_wrap(label.to_owned(), font.clone(), ink));
    let top = (at.y - g.size().y / 2.0).round();
    if let Some(i) = ul {
        let before: String = label.chars().take(i).collect();
        let ch: String = label.chars().skip(i).take(1).collect();
        let x0 = ui.fonts(|f| f.layout_no_wrap(before, font.clone(), ink).size().x);
        let w = ui.fonts(|f| f.layout_no_wrap(ch, font.clone(), ink).size().x);
        let y = top + g.size().y - 2.0;
        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2((at.x + x0).round(), y), egui::pos2((at.x + x0 + w).round(), y + 1.0)), 0.0, ink);
    }
    ui.painter().galley(egui::pos2(at.x, top), g, ink);
}

/// One item of the main panel's column: 44 px, the 32 px image at the
/// left + 3, the text from + 38 (`Repos` `0x1011cea4`), MFC's hot bar
/// under the pointer, an arrow at the right for one with sub-items.
#[allow(clippy::too_many_arguments)]
fn main_entry(ui: &mut egui::Ui, p: crate::theme::Palette, icon: Option<Icon>, label: &str, ul: Option<usize>, enabled: bool, selected: bool, arrow: bool) -> egui::Response {
    // The large image + 2 + 2 × 5 tall (44, 52, 60 px at 100, 125, 150 %).
    let side = img(32.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(main_left_w(), side + 12.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    if selected || (enabled && resp.hovered()) {
        crate::popmenu::hot_bar(ui.painter(), rect);
    }
    let ink = if enabled { MAIN_INK } else { MAIN_DISABLED };
    if let Some(icon) = icon {
        let image = egui::Rect::from_min_size(egui::pos2(rect.left() + 3.0, rect.center().y - side / 2.0), egui::vec2(side, side));
        crate::icons::paint(ui.painter(), image.shrink(4.0 * side / 32.0), icon, if enabled { p.text } else { disabled_ink(p) });
    }
    mnemonic_text(ui, egui::pos2(rect.left() + side + 6.0, rect.center().y), label, ul, ink);
    if arrow {
        let c = egui::pos2(rect.right() - s(10.0), rect.center().y);
        ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(-2.0, -4.0), c + egui::vec2(2.0, 0.0), c + egui::vec2(-2.0, 4.0)], Color32::from_rgb(86, 125, 177), egui::Stroke::NONE));
    }
    resp
}

/// The right column's header: 25 px, its title bold from + 2, the rule
/// under it painted with the panel.
fn main_header(ui: &mut egui::Ui, title: &str) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(main_right_w(), s(25.0) + 2.0), egui::Sense::hover());
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let h = ui.fonts(|f| f.row_height(&font));
    crate::lanes::bold_text(ui.painter(), egui::pos2(r.left() + 2.0, (r.top() + s(25.0) / 2.0 - h / 2.0).round()), title, font, MAIN_TITLE_INK);
}

/// A row of the right column (a recent document): 30 px, the text from
/// + 3, MFC's hot bar under the pointer.
fn recent_row(ui: &mut egui::Ui, text: &str, ul: Option<usize>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(main_right_w(), s(30.0)), egui::Sense::click());
    if resp.hovered() {
        crate::popmenu::hot_bar(ui.painter(), rect);
    }
    let room = rect.width() - 6.0;
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let shown = if ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), MAIN_INK).size().x) <= room { text.to_owned() } else { crate::dialogs::ellipsize(ui, text, font, room) };
    mnemonic_text(ui, egui::pos2(rect.left() + 3.0, rect.center().y), &shown, ul, MAIN_INK);
    resp
}

/// A small button with its text, or icon-only (a reduced panel; the text
/// becomes the tooltip).
fn small_button_mode(ui: &mut egui::Ui, p: crate::theme::Palette, icon: Icon, label: &str, selected: bool, icon_only: bool) -> egui::Response {
    let font = egui::FontId::proportional(crate::dpi::font(11.0));
    let text_w = ui.fonts(|f| f.layout_no_wrap(label.to_owned(), font.clone(), p.text).size().x);
    // `0x10101d6a` / `0x10101f92`: icon-only (image + 6)², with text the
    // text + image + 10 wide, max(16, image, text) + 6 tall.
    let w = if icon_only { small_h() } else { text_w + img(16.0) + 10.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, small_h()), egui::Sense::click());
    // (Icon-only, its tooltip is still the command's: `tips`.)
    let painter = &plain_painter(ui);
    let (ink, accent) = inks(ui, p);
    let lit = selected && ui.is_enabled();
    let (ink, accent) = if lit { (checked_ink(&p), p.accent) } else { (ink, accent) };
    if selected {
        checked_bg(painter, rect, &p, !ui.is_enabled());
    } else if resp.hovered() && ui.is_enabled() {
        hot_small(painter, rect, &p);
    } else {
        button_face(painter, rect, &p, FaceState::Rest, !ui.is_enabled());
    }
    let box_ = egui::Rect::from_min_size(egui::pos2(rect.left() + 3.0, rect.top() + 3.0), egui::vec2(img(16.0), img(16.0))).shrink(1.0);
    icons::paint(painter, box_, icon, accent);
    if !icon_only {
        painter.text(egui::pos2(rect.left() + small_h(), rect.center().y), egui::Align2::LEFT_CENTER, label, font, ink);
    }
    resp
}

/// A separator inside a panel, as tall as the button rows (an egui
/// separator would take the whole height and push the panel title out).
fn group_separator(ui: &mut egui::Ui, p: crate::theme::Palette) {
    // As tall as the large buttons: a taller one stretched its panel. 8 px
    // (VM, Blue): a light column 1 px in and a dark one beside it, from 6
    // px under the buttons' top to 6 above their bottom.
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, large_h()), egui::Sense::hover());
    let [light, dark] = [crate::theme::alpha(255, 255, 255, 160), p.line];
    let col = |dx: f32| egui::Rect::from_min_max(egui::pos2(rect.left() + dx, rect.top() + 6.0), egui::pos2(rect.left() + dx + 1.0, rect.bottom() - 5.0));
    ui.painter().rect_filled(col(1.0), 0.0, light);
    ui.painter().rect_filled(col(2.0), 0.0, dark);
}

/// An icon-only button: glyph, tooltip, enabled, checked, command.
type MiniCmd<'a> = (Mini, &'a str, bool, bool, Command);

/// A painter without egui's disabled fade: a disabled widget's painter fades
/// towards the panel colour, which makes light labels vanish on the dark
/// look; the ribbon's buttons pick their disabled colour themselves.
fn plain_painter(ui: &egui::Ui) -> egui::Painter {
    egui::Painter::new(ui.ctx().clone(), ui.layer_id(), ui.clip_rect())
}

/// A checked button's text: the accent on the `checked` fill (icons at rest take `icon`, design §4).
fn checked_ink(p: &crate::theme::Palette) -> Color32 {
    p.accent
}

/// A disabled label: the text at 40 %.
fn disabled_ink(p: crate::theme::Palette) -> Color32 {
    p.disabled()
}

/// The label and icon colours for the button's enabled state.
fn inks(ui: &egui::Ui, p: crate::theme::Palette) -> (Color32, Color32) {
    if ui.is_enabled() {
        (p.text, p.icon)
    } else {
        (disabled_ink(p), disabled_ink(p))
    }
}

/// The glyphs of the ribbon's small icon-only buttons (our drawings; the
/// original's image list is not reproduced).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mini {
    ShowDigital,
    HideDigital,
    HideUnchanged,
    ZoomH(bool),
    ZoomV(bool),
    RectZoom,
    Reset,
    Vizir(usize),
    Moment,
    Area,
    Level,
    MinMax,
    Rms,
    A1,
    Instant,
    RmsMode,
    Harm1,
}

/// A small icon-only button (26×22), framed while `on` (its tooltip the
/// command's, `tips`); clicks only while enabled.
fn mini_button(ui: &mut egui::Ui, p: crate::theme::Palette, glyph: Mini, enabled: bool, on: bool) -> egui::Response {
    // Icon-only: the small image + 6 tall (`0x10101d6a`), 26 wide with the
    // image 3 px in (VM: the hot and checked faces, «Видимость» and
    // «Вычисления»'s columns on a 26 px pitch).
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(small_h() + 4.0, small_h()), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let painter = &plain_painter(ui);
    let enabled = enabled && ui.is_enabled();
    if on {
        checked_bg(painter, rect, &p, !enabled);
    } else if enabled && resp.hovered() {
        hot_small(painter, rect, &p);
    } else {
        button_face(painter, rect, &p, FaceState::Rest, !enabled);
    }
    let col = if !enabled { disabled_ink(p) } else if on { p.accent } else { p.icon };
    paint_mini(painter, egui::Rect::from_min_size(rect.min + egui::vec2(4.0, 4.0), egui::vec2(img(16.0) - 2.0, img(16.0) - 2.0)), glyph, col);
    resp
}

pub(crate) fn paint_mini(painter: &egui::Painter, r: egui::Rect, glyph: Mini, col: Color32) {
    use egui::{pos2, Stroke};
    let s = Stroke::new(1.5f32, col);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let line = |a: egui::Pos2, b: egui::Pos2| {
        painter.line_segment([a, b], s);
    };
    let arrow = |a: egui::Pos2, b: egui::Pos2| {
        line(a, b);
        let d = (b - a).normalized() * 3.5;
        let n = egui::vec2(-d.y, d.x);
        line(b, b - d + n);
        line(b, b - d - n);
    };
    // The glyphs' text grows with the images at > 100 %.
    let fk = img(16.0) / 16.0;
    let text = |t: &str, size: f32| {
        painter.text(r.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(size * fk), col);
    };
    let wave = |amp: f32| {
        let pts: Vec<egui::Pos2> = (0..=16).map(|i| {
            let x = i as f32 / 16.0;
            at(x, 0.5 - amp * (x * std::f32::consts::TAU).sin())
        }).collect();
        painter.add(egui::Shape::line(pts, s));
    };
    match glyph {
        Mini::ShowDigital | Mini::HideDigital | Mini::HideUnchanged => {
            // Three digital traces; hidden ones dashed.
            for (i, y) in [0.2f32, 0.5, 0.8].into_iter().enumerate() {
                let hidden = match glyph {
                    Mini::ShowDigital => false,
                    Mini::HideDigital => true,
                    _ => i == 1,
                };
                if hidden {
                    painter.add(egui::Shape::dashed_line(&[at(0.0, y), at(1.0, y)], Stroke::new(1.0f32, col), 2.0, 2.0));
                } else {
                    painter.add(egui::Shape::line(vec![at(0.0, y), at(0.3, y), at(0.3, y - 0.12), at(0.7, y - 0.12), at(0.7, y), at(1.0, y)], s));
                }
            }
        }
        Mini::ZoomH(grow) | Mini::ZoomV(grow) => {
            let h = matches!(glyph, Mini::ZoomH(_));
            let (a, b) = if h { (at(0.0, 0.7), at(1.0, 0.7)) } else { (at(0.7, 1.0), at(0.7, 0.0)) };
            let c = a + (b - a) * 0.5;
            if grow {
                arrow(c, a);
                arrow(c, b);
            } else {
                arrow(a, c - (b - a) * 0.08);
                arrow(b, c + (b - a) * 0.08);
            }
            let sign = if grow { "+" } else { "−" };
            let pos = if h { at(0.5, 0.18) } else { at(0.22, 0.5) };
            painter.text(pos, egui::Align2::CENTER_CENTER, sign, egui::FontId::proportional(12.0 * fk), col);
        }
        Mini::RectZoom => {
            painter.add(egui::Shape::dashed_line(&[at(0.1, 0.1), at(0.9, 0.1), at(0.9, 0.9), at(0.1, 0.9), at(0.1, 0.1)], Stroke::new(1.0f32, col), 2.0, 2.0));
            arrow(at(0.5, 0.75), at(0.5, 0.25));
        }
        Mini::Reset => text("1:1", 11.0),
        Mini::Vizir(k) => {
            let colors = [Color32::from_rgb(255, 100, 100), Color32::from_rgb(100, 100, 255), Color32::from_rgb(0, 160, 0), Color32::from_rgb(255, 100, 100), Color32::from_rgb(100, 100, 255)];
            let vs = Stroke::new(1.5f32, colors[k]);
            if k < 3 {
                painter.line_segment([at(0.35, 0.0), at(0.35, 1.0)], vs);
            } else {
                painter.line_segment([at(0.0, 0.35), at(1.0, 0.35)], vs);
            }
            painter.text(at(0.72, 0.72), egui::Align2::CENTER_CENTER, format!("{}", if k < 3 { k + 1 } else { k - 2 }), egui::FontId::proportional(10.0 * fk), col);
        }
        Mini::Moment => {
            line(at(0.5, 0.3), at(0.5, 1.0));
            painter.rect_stroke(egui::Rect::from_min_max(at(0.1, 0.0), at(0.9, 0.3)), 1.0f32, Stroke::new(1.0f32, col));
        }
        Mini::Area => {
            painter.rect_filled(egui::Rect::from_min_max(at(0.2, 0.3), at(0.8, 1.0)), 0.0, col.gamma_multiply(0.35f32));
            painter.rect_stroke(egui::Rect::from_min_max(at(0.2, 0.3), at(0.8, 1.0)), 0.0, Stroke::new(1.0f32, col));
        }
        Mini::Level => {
            line(at(0.0, 0.6), at(1.0, 0.6));
            painter.rect_stroke(egui::Rect::from_min_max(at(0.1, 0.0), at(0.7, 0.35)), 1.0f32, Stroke::new(1.0f32, col));
        }
        Mini::MinMax => {
            line(at(0.0, 0.05), at(1.0, 0.05));
            line(at(0.0, 0.95), at(1.0, 0.95));
            wave(0.4);
        }
        Mini::Rms => {
            wave(0.4);
            line(at(0.0, 0.25), at(1.0, 0.25));
        }
        Mini::A1 => text("A1", 11.0),
        Mini::Instant => wave(0.4),
        Mini::RmsMode => {
            line(at(0.0, 0.3), at(0.4, 0.3));
            line(at(0.4, 0.3), at(0.6, 0.6));
            line(at(0.6, 0.6), at(1.0, 0.6));
        }
        Mini::Harm1 => {
            wave(0.25);
            painter.text(at(0.85, 0.15), egui::Align2::CENTER_CENTER, "1", egui::FontId::proportional(9.0 * fk), col);
        }
    }
}

// ---------------- keytips (L9.90) ----------------

impl App {
    /// This frame's keytip keys (`crate::keytips`): F10 (Alt alone never
    /// reaches the ribbon, `0x448e80`), then — while shown — Esc, Space and typed letters or digits. True
    /// when the keytips took the keyboard (no shortcuts then).
    pub fn keytips_input(&mut self, ctx: &egui::Context) -> bool {
        use crate::keytips::{Outcome, Target};
        let was = self.keytips.shown();
        let (mods, keys, pressed) = ctx.input(|i| {
            let keys: Vec<egui::Key> = i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, .. } = e { Some(*key) } else { None }).collect();
            (i.modifiers, keys, i.pointer.any_pressed())
        });
        let f10 = keys.contains(&egui::Key::F10) && !mods.shift && !mods.ctrl;
        if f10 {
            self.keytips.f10();
        }
        // Losing the focus (a click anywhere) removes them.
        if pressed {
            self.keytips.exit();
        }
        // A letter with Alt held is a system key: MFC passes it on and
        // never fires a keytip (`0x100ff240`).
        if was && self.keytips.shown() && !f10 && !mods.alt {
            for key in keys {
                let out = match key {
                    egui::Key::Escape => self.keytips.escape(),
                    egui::Key::Space => {
                        self.keytips.exit();
                        Outcome::Exit
                    }
                    k => match k.name().chars().next().filter(|c| k.name().len() == 1 && c.is_ascii_alphanumeric()) {
                        Some(c) => {
                            let rects = &self.kt_rects;
                            self.keytips.key(c, |t| rects.iter().find(|(x, ..)| *x == t).map(|r| r.2))
                        }
                        None => Outcome::None,
                    },
                };
                match out {
                    Outcome::Back => self.kt_menu(ctx, false),
                    Outcome::Activate(t) => {
                        match t {
                            Target::AppButton => self.kt_open_menu = true,
                            Target::Qat(n) => self.dispatch([Command::Open, Command::Save, Command::Print][n.min(2)].clone()),
                            Target::PrintMain => {
                                self.kt_menu(ctx, false);
                                self.dispatch(Command::Print);
                            }
                            Target::PrintMenu => {
                                let frame = ctx.cumulative_pass_nr();
                                ctx.data_mut(|d| d.insert_temp(app_sub_id(), (Some(AppSub::Print), frame.saturating_sub(1))));
                            }
                            Target::Extras => {
                                let frame = ctx.cumulative_pass_nr();
                                ctx.data_mut(|d| d.insert_temp(app_sub_id(), (Some(AppSub::Extras), frame.saturating_sub(1))));
                            }
                            Target::About => {
                                self.kt_menu(ctx, false);
                                self.dispatch(Command::About);
                            }
                            Target::Recent(n) => {
                                if let Some(path) = self.mru.get(n).cloned() {
                                    self.kt_menu(ctx, false);
                                    self.dispatch(Command::OpenPath(path));
                                }
                            }
                            Target::Preview(c) => {
                                if let Some(pv) = self.print.preview.as_mut() {
                                    pv.cmd = Some(c);
                                }
                            }
                            // The Cyrillic menu and tab keys cannot be typed;
                            // the preview tab only descends.
                            Target::AppItem(_) | Target::Tab(_) | Target::PreviewTab => {}
                        }
                        break;
                    }
                    Outcome::Exit => break,
                    Outcome::None => {}
                }
            }
        }
        was || self.keytips.shown()
    }

    /// Open or close the application menu (its egui bar state).
    fn kt_menu(&mut self, ctx: &egui::Context, open: bool) {
        // A root shows for the button whose response id it carries (last
        // frame's, stable while the layout is).
        let Some((bar, button, id)) = self.kt_bar else { return };
        let mut state = egui::menu::BarState::load(ctx, bar);
        let root: &mut Option<egui::menu::MenuRoot> = &mut state;
        *root = open.then(|| egui::menu::MenuRoot::new(button.left_bottom(), id));
        state.store(ctx, bar);
    }

    /// Draw the shown level's keytips on their elements: the keys upper-
    /// cased in a box the size of the larger of them and «O» plus 10 × 2
    /// (`0x10064ea3`), placed per element (`keytips::tip_origin`) and kept on
    /// the screen; flat in the tooltip's tokens (white, a `line` border), a disabled element's at 40 %.
    pub fn keytips_paint(&self, ctx: &egui::Context) {
        let Some(level) = self.keytips.level else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("fv_keytips")));
        // The system font, larger at > 100 %.
        let font = egui::FontId::proportional(crate::dpi::font(11.0));
        let o = painter.layout_no_wrap("O".into(), font.clone(), Color32::BLACK).size();
        for (keys, target) in crate::keytips::tips(level) {
            let Some(&(_, r, enabled)) = self.kt_rects.iter().find(|(t, ..)| *t == target) else { continue };
            // The text: `text`; a disabled element's whole box at 40 %, so its ink too.
            let ink = if enabled { crate::theme::TEXT } else { crate::theme::TEXT.gamma_multiply(0.4) };
            let g = painter.layout_no_wrap(crate::keytips::Keytips::label(keys), font.clone(), ink);
            let size = egui::vec2(g.size().x.max(o.x) + 10.0, g.size().y.max(o.y) + 2.0).round();
            let at = crate::keytips::tip_origin(target, r, size);
            let bx = crate::keytips::into_screen(egui::Rect::from_min_size(at, size), ctx.screen_rect());
            // Flat, as a tooltip: white, a 1 pt `line` border, radius 6.
            let a = if enabled { 1.0 } else { 0.4 };
            painter.rect(bx, crate::theme::RADIUS, crate::theme::WINDOW.gamma_multiply(a), egui::Stroke::new(1.0f32, crate::theme::LINE.gamma_multiply(a)));
            painter.galley(bx.center() - g.size() / 2.0, g, ink);
        }
    }
}

/// The application button's title (the menu id is derived from it).
pub const APP_MENU_TITLE: &str = "Файл ▾";

/// The top row of a caption button's glyph, from the window's top (clone, the original's close cross: maximised at
/// 100 / 125 / 150 / 175 / 200 % rows 9 / 11 / 13 / 17 / 17, in a normal window 10 / 13 / 15 / 19 / 19; Windows centres
/// it in the system's caption, not in the ribbon's taller row).
fn caption_glyph_top() -> f32 {
    if normal_window() {
        crate::dpi::measured5([10.0, 13.0, 15.0, 19.0, 19.0])
    } else {
        crate::dpi::measured5([9.0, 11.0, 13.0, 17.0, 17.0])
    }
}

/// A caption button's width at 100 / 125 / 150 / 175 / 200 % (clone, the original: 46 / 58 / 69 / 80 / 92 px, not the
/// scaled 46): the buttons' rects, their hover face, the glyphs' edge, the strip's inset and the snap-layout hit rect
/// (`views.rs`) all take it from here.
pub(crate) fn caption_button_w() -> f32 {
    crate::dpi::measured5([46.0, 58.0, 69.0, 80.0, 92.0])
}

/// A caption button's glyph, as the original's frame draws it (clone, 100 - 200 %): a square box `n` px each way
/// (10 / 12 / 15 / 15 / 20), its lines 1 px thick (2 px at 200 %), its left edge 16 / 20 / 25 / 30 / 33 px into a close
/// button, 16 / 19 / 23 / 29 / 32 into a maximise button and 17 / 19 / 23 / 28 / 33 into a minimise one, the minimise
/// line 5 / 5 / 7 / 7 / 9 rows under the box's top; close an ×, maximise a square, restore a square with the corner of
/// a second one 2 / 2 / 3 / 3 / 4 px up and right, minimise a line.
fn caption_glyph(p: &egui::Painter, r: egui::Rect, k: u8, max: bool, col: Color32) {
    let m = crate::dpi::measured5;
    let n = m([10.0, 12.0, 15.0, 15.0, 20.0]);
    let t = m([1.0, 1.0, 1.0, 1.0, 2.0]);
    let x_in = match k {
        0 => m([16.0, 20.0, 25.0, 30.0, 33.0]),
        1 => m([16.0, 19.0, 23.0, 29.0, 32.0]),
        _ => m([17.0, 19.0, 23.0, 28.0, 33.0]),
    };
    // From the button's left edge (the buttons are `caption_button_w` wide).
    let o = egui::pos2(r.left() + x_in, r.top() + caption_glyph_top());
    // A filled run of whole pixels from (x0, y0) to (x1, y1) exclusive, in the box.
    let run = |x0: f32, y0: f32, x1: f32, y1: f32| {
        p.rect_filled(egui::Rect::from_min_max(o + egui::vec2(x0, y0), o + egui::vec2(x1, y1)), 0.0, col);
    };
    let frame = |x0: f32, y0: f32, x1: f32, y1: f32| {
        run(x0, y0, x1, y0 + t);
        run(x0, y1 - t, x1, y1);
        run(x0, y0, x0 + t, y1);
        run(x1 - t, y0, x1, y1);
    };
    match (k, max) {
        (0, _) => {
            let s = egui::Stroke::new(t, col);
            let i = t - 1.0;
            p.line_segment([o + egui::vec2(i, i), o + egui::vec2(n - i, n - i)], s);
            p.line_segment([o + egui::vec2(n - i, i), o + egui::vec2(i, n - i)], s);
        }
        (1, false) => frame(0.0, 0.0, n, n),
        (1, true) => {
            let d = (n * 0.2).round();
            frame(0.0, d, n - d, n);
            run(d, 0.0, n, t);
            run(n - t, 0.0, n, n - d);
        }
        _ => {
            let y = m([5.0, 5.0, 7.0, 7.0, 9.0]);
            run(0.0, y, n, y + t);
        }
    }
}

/// The system's caption buttons as Windows 10 / 11 draw them on the DWM
/// frame (the original's caption is DWM's with composition on, L9.150):
/// minimise, maximise / restore, close (red when hot), 46 px wide each.
pub(crate) fn caption_buttons(ui: &mut egui::Ui) {
    let h = ui.available_height().max(s(22.0));
    let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    // The buttons edge to edge (VM: 46 px apart); their glyphs grey while
    // the window is inactive (VM: (163) against (25)).
    ui.spacing_mut().item_spacing.x = 0.0;
    let focused = ui.ctx().input(|i| i.viewport().focused.unwrap_or(true));
    for k in 0..3 {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(caption_button_w(), h), egui::Sense::click());
        // In the ribbon's row (the content's height, under the normal window's extra rows): the whole caption row.
        let r = if h < caption_h() { egui::Rect::from_min_size(r.min - egui::vec2(0.0, caption_pad()), egui::vec2(r.width(), caption_h())) } else { r };
        let close = k == 0;
        // The maximise button also answers `WM_NCHITTEST` (the snap-layout flyout, `winframe`): the
        // pointer over it is then non-client input, the hover known from the frame's messages.
        if k == 1 {
            // Not while a modal dialog is up (the original's frame is disabled by it), nor where
            // another layer (a floating pane) lies over the button: Windows would take its clicks.
            let ctx = ui.ctx();
            let own = ui.layer_id();
            let covered = [r.center(), r.left_top() + egui::vec2(2.0, 2.0), r.right_top() + egui::vec2(-2.0, 2.0), r.left_bottom() + egui::vec2(2.0, -2.0), r.right_bottom() - egui::vec2(2.0, 2.0)]
                .into_iter()
                .any(|p| ctx.layer_id_at(p).is_some_and(|l| l != own));
            let live = ui.is_enabled() && !crate::winframe::modal() && !covered;
            crate::winframe::publish_max_button(live.then_some(r), ctx.pixels_per_point());
        }
        let hot = resp.hovered() || (k == 1 && crate::winframe::max_button().is_some() && crate::winframe::max_hot());
        // Under the pointer (VM, maximised): a 45 × 28 face from a pixel
        // left of the button — (245) or the close button's (196, 43, 28).
        if hot {
            let face = egui::Rect::from_min_size(egui::pos2(r.left() - 1.0, r.top()), egui::vec2(caption_button_w() - 1.0, caption_h() - 2.0));
            ui.painter().rect_filled(face, 0.0, if close { Color32::from_rgb(196, 43, 28) } else { Color32::from_gray(245) });
        }
        let col = if close && hot { Color32::WHITE } else if focused || hot { Color32::BLACK } else { Color32::from_gray(163) };
        caption_glyph(ui.painter(), r, k, max, col);
        if resp.clicked() {
            ui.ctx().send_viewport_cmd(match k {
                0 => egui::ViewportCommand::Close,
                1 => egui::ViewportCommand::Maximized(!max),
                _ => egui::ViewportCommand::Minimized(true),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A button's face in each state (design §4): the pale outline at rest, `sunken` + outline under the pointer,
    /// `checked` + `accent` when checked; a disabled face (checked too) at 40 %.
    #[test]
    fn a_buttons_face_follows_the_design_in_each_state() {
        let p = crate::theme::palette();
        assert_eq!(face_colors(&p, FaceState::Rest, false), (Color32::TRANSPARENT, p.border));
        assert_eq!(face_colors(&p, FaceState::Hot, false), (p.sunken, p.border));
        assert_eq!(face_colors(&p, FaceState::Checked, false), (p.checked, p.accent));
        let (fill, line) = face_colors(&p, FaceState::Checked, true);
        assert_eq!((fill, line), (p.checked.gamma_multiply(0.4), p.accent.gamma_multiply(0.4)));
        assert_ne!(line, p.accent, "a checked but disabled button is faded");
    }

    /// A checked but disabled button paints its checked face faded, not at full strength.
    #[test]
    fn a_checked_disabled_button_is_faded() {
        let p = crate::theme::palette();
        let ctx = egui::Context::default();
        let faces = |enabled: bool| {
            let out = ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 100.0))), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    mini_button(ui, p, Mini::Instant, enabled, true);
                });
            });
            out.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == p.checked || r.fill == p.checked.gamma_multiply(0.4))).map(|c| if let egui::Shape::Rect(r) = &c.shape { (r.fill, r.stroke.color) } else { unreachable!() }).collect::<Vec<_>>()
        };
        assert_eq!(faces(true), vec![(p.checked, p.accent)]);
        assert_eq!(faces(false), vec![(p.checked.gamma_multiply(0.4), p.accent.gamma_multiply(0.4))]);
    }

    /// #224 (clone, the original, rows from the window's top, 100 / 125 / 150 / 175 / 200 %): the end of the
    /// caption row, the body's top line and its bottom line, in a maximised window and in a normal one (2 px lower).
    #[test]
    fn the_ribbon_rows_are_the_originals_at_every_scale_and_in_both_kinds_of_window() {
        let max = [(96, 30.0, 53.0, 143.0), (120, 36.0, 66.0, 178.0), (144, 43.0, 78.0, 210.0), (168, 57.0, 97.0, 250.0), (192, 72.0, 116.0, 288.0)];
        let normal = [(96, 32.0, 55.0, 145.0), (120, 39.0, 68.0, 180.0), (144, 47.0, 80.0, 212.0), (168, 61.0, 99.0, 252.0), (192, 77.0, 118.0, 290.0)];
        for (is_normal, rows) in [(false, max), (true, normal)] {
            set_normal_window(is_normal);
            for (dpi, caption, top, bottom) in rows {
                crate::dpi::set(dpi);
                let case = format!("{dpi} dpi, normal {is_normal}");
                assert_eq!(caption_h(), caption, "{case}: caption");
                assert_eq!(caption_h() + tab_row_h(), top, "{case}: body top line");
                assert_eq!(ribbon_bottom(), bottom, "{case}: body bottom line");
            }
        }
        set_normal_window(true);
        crate::dpi::set(96);
    }

    /// The caption row's content (toolbar, title) keeps the maximised row's height and, in a normal window, its distance
    /// from the row's end: the frame's extra rows lie above it, 2 / 3 / 4 / 4 / 5 px (clone, the title's and the toolbar's
    /// rows 2 / 3 px lower than maximised at 100 / 125 %).
    #[test]
    fn a_normal_windows_caption_content_lies_below_the_frames_extra_rows() {
        for (dpi, pad) in [(96, 2.0), (120, 3.0), (144, 4.0), (168, 4.0), (192, 5.0)] {
            crate::dpi::set(dpi);
            set_normal_window(false);
            assert_eq!((caption_pad(), caption_content_h()), (0.0, caption_h()), "{dpi} maximised");
            set_normal_window(true);
            assert_eq!(caption_pad(), pad, "{dpi} normal");
            assert_eq!(caption_pad() + caption_content_h(), caption_h(), "{dpi}");
        }
        crate::dpi::set(96);
    }

    /// A panel's caption band (clone, 100 - 200 %).
    #[test]
    fn a_panels_caption_band_is_the_originals() {
        for (dpi, band) in [(96, 16.0), (120, 22.0), (144, 26.0), (168, 31.0), (192, 34.0)] {
            crate::dpi::set(dpi);
            assert_eq!(band_h(), band, "{dpi}");
        }
        crate::dpi::set(96);
    }

    /// The caption buttons are the original's measured widths (clone, 100 - 200 %), not the scaled 46: each button's
    /// rect, the glyphs' edge in it, and the three together.
    #[test]
    fn the_caption_buttons_are_the_originals_widths() {
        for (dpi, w) in [(96, 46.0), (120, 58.0), (144, 69.0), (168, 80.0), (192, 92.0)] {
            crate::dpi::set(dpi);
            assert_eq!(caption_button_w(), w, "{dpi}");
            let ctx = egui::Context::default();
            let mut rects = Vec::new();
            let _ = ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 200.0))), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(caption_buttons);
                    // The maximise button's published rect, device pixels at 1 px per point.
                    rects.extend(crate::winframe::max_button());
                });
            });
            let r = rects.first().copied().expect("the maximise button is published");
            assert_eq!((r[2] - r[0]) as f32, w, "{dpi}: the middle button's width");
        }
        crate::dpi::set(96);
    }

    /// The maximise button is published as live only while no modal dialog is up (the original's frame is
    /// disabled by one): a bare context, no backdrop, only the modal flag decides.
    #[test]
    fn the_maximise_button_is_inert_while_a_modal_flag_is_set() {
        let ctx = egui::Context::default();
        let run = || {
            let _ = ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 200.0))), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| ui.horizontal(caption_buttons));
            });
        };
        crate::winframe::set_modal(false);
        run();
        assert!(crate::winframe::max_button().is_some(), "live without a dialog");
        crate::winframe::set_modal(true);
        run();
        assert_eq!(crate::winframe::max_button(), None, "inert under a dialog");
        crate::winframe::set_modal(false);
        run();
        assert!(crate::winframe::max_button().is_some(), "live again");
    }

    /// Ribbon labels stay legible: enabled, disabled and on the checked fill.
    #[test]
    fn ribbon_labels_contrast_with_their_background() {
        let lum = |c: Color32| 0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b());
        let over = |fg: Color32, bg: Color32| {
            let a = f32::from(fg.a()) / 255.0;
            let mix = |f: u8, b: u8| (f32::from(f) + f32::from(b) * (1.0 - a)) as u8;
            Color32::from_rgb(mix(fg.r(), bg.r()), mix(fg.g(), bg.g()), mix(fg.b(), bg.b()))
        };
        {
            let p = crate::theme::palette();
            let body = p.window;
            assert!((lum(p.text) - lum(body)).abs() > 60.0, "enabled");
            assert!((lum(over(disabled_ink(p), body)) - lum(body)).abs() > 25.0, "disabled");
            assert!((lum(checked_ink(&p)) - lum(p.checked)).abs() > 100.0, "checked");
            // Selected text (a pane tab, a list row) on the selection fill.
            assert!((lum(p.text) - lum(over(p.checked, body))).abs() > 60.0, "selected");
        }
    }

    /// `OnCalcTextSize` `0x10100a07`: the balanced break, rounded to even.
    #[test]
    fn large_button_text_breaks_at_the_balanced_space() {
        let m = |s: &str| s.chars().count() as f32 * 7.0;
        assert_eq!(bottom_text("Каналы", 0.0, m), (vec!["Каналы".to_string()], 42.0));
        assert_eq!(bottom_text("Дифферен циальная", 0.0, m), (vec!["Дифферен".to_string(), "циальная".to_string()], 56.0));
        // Two spaces: the break that keeps the longer line shortest.
        assert_eq!(bottom_text("Две страницы рядом", 0.0, m).0, ["Две страницы", "рядом"]);
        // The arrow counts on line 2; the width rounds down to even.
        assert_eq!(bottom_text("Ab cde", 9.0, m), (vec!["Ab".to_string(), "cde".to_string()], 30.0));
        assert_eq!(large_width(32.0, 20.0), 42.0, "at least the image + 2 × 5");
        assert_eq!(large_width(32.0, 56.0), 61.0);
    }

    #[test]
    fn panels_reduce_by_most_steps_left_rightmost_first() {
        // Layout widths per panel, the collapsed button last.
        let w = vec![vec![190.0, 150.0, 60.0], vec![270.0, 200.0, 150.0, 60.0], vec![300.0, 60.0], vec![80.0]];
        let full: f32 = 8.0 + [190.0, 270.0, 300.0, 80.0].iter().map(|x| x + 2.0).sum::<f32>();
        assert_eq!(reduction_plan(&w, full), vec![0, 0, 0, 0], "fits");
        // One step short: the panel with the most steps left (1) reduces.
        assert_eq!(reduction_plan(&w, full - 10.0), vec![0, 1, 0, 0]);
        // Then 0 and 1 tie at two steps left: the rightmost (1) again.
        assert_eq!(reduction_plan(&w, full - 80.0), vec![0, 2, 0, 0]);
        assert_eq!(reduction_plan(&w, full - 150.0), vec![1, 2, 0, 0]);
        // Below every last layout: all at once.
        assert_eq!(reduction_plan(&w, 200.0), vec![2, 3, 1, 0]);
    }
}

/// A recent file's label (MFC's `CRecentFileList::GetDisplayName`): just
/// its name when it lies in the current folder, else its path through
/// `AbbreviateName` to 30 characters (VM: «C:\Users\...\WIN_1999.cfg»).
fn mru_display(path: &std::path::Path, cwd: Option<&std::path::Path>) -> String {
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if path.parent().is_some_and(|p| cwd.is_some_and(|c| p == c)) {
        return name;
    }
    let full = path.to_string_lossy();
    let full = if cfg!(windows) { full.replace('/', "\\") } else { full.into_owned() };
    abbreviate_name(&full, 30)
}

/// MFC's `AbbreviateName(path, cchMax, TRUE)`: the whole path when it fits;
/// else the root and its first folder, «\...», and the shortest tail of
/// folders and the name that fits; the bare name when not even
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
mod mru_tests {
    use super::abbreviate_name;

    /// MFC's `AbbreviateName` at 30 characters (VM: the recent list shows
    /// «C:\Users\...\WIN_1999.cfg» for the record in fv-test\records).
    #[test]
    fn recent_names_abbreviate_as_mfc() {
        assert_eq!(abbreviate_name("C:\\Users\\devuser\\fv-test\\records\\WIN_1999.cfg", 30), "C:\\Users\\...\\WIN_1999.cfg");
        assert_eq!(abbreviate_name("C:\\data\\a.cfg", 30), "C:\\data\\a.cfg");
        assert_eq!(abbreviate_name("C:\\Users\\devuser\\records\\x.cfg", 30), "C:\\Users\\devuser\\records\\x.cfg", "30: fits whole");
        assert_eq!(abbreviate_name("C:\\Users\\devuser1\\records\\x.cfg", 30), "C:\\Users\\...\\records\\x.cfg");
        assert_eq!(abbreviate_name("C:\\Users\\a_very_long_record_name_indeed_x.cfg", 30), "a_very_long_record_name_indeed_x.cfg");
        // A Unix path (ours only): the same steps, «/home/user» as the root.
        assert_eq!(abbreviate_name("/home/user/osc/2024/records/rec.cfg", 30), "/home/user/.../records/rec.cfg");
    }
}
