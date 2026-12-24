//! The channel colour dialog: two tabs, «Звичайні» (a hexagon of fixed colour cells) and «Спектр». The
//! hexagon's colours are sampled values; the drawing is ours.

use crate::app::App;
use crate::i18n::tr;
use crate::dialogs::{dlu, win_button, win_button_en, win_edit, dlg_font};
use crate::eyedrop::{self, Eyedrop, Step};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

/// The 127 cells of the colour hexagon, row by row from the top (7, 8,
/// … 13 … 7 cells), fixed colours (sampled).
const HEX_COLORS: [u32; 127] = [
    0x000080, 0x120080, 0x270080, 0x3D0080, 0x560080, 0x6B0080, 0x800080, 0x001280, 0x0000C0, 0x2400C0,
    0x4E00C0, 0x8000C0, 0xA300C0, 0xC000C0, 0x800067, 0x002780, 0x0024C0, 0x0000FF, 0x4600FF, 0x8000FF,
    0xC000FF, 0xFF00FF, 0xC0009D, 0x800052, 0x003D80, 0x004BC0, 0x0046FF, 0x5757FF, 0x8057FF, 0xC057FF,
    0xFF57FF, 0xFF00C0, 0xC00080, 0x80003B, 0x005480, 0x0080C0, 0x0080FF, 0x5780FF, 0xA0A0FF, 0xC0A0FF,
    0xFFA0FF, 0xFF57C0, 0xFF0080, 0xC0004B, 0x800025, 0x006980, 0x00A0C0, 0x00C0FF, 0x57C0FF, 0xA0C0FF,
    0xE9E9FF, 0xFFE9FF, 0xFFA0C0, 0xFF5780, 0xFF0042, 0xC00020, 0x800010, 0x008080, 0x00C0C0, 0x00FFFF,
    0x57FFFF, 0xA0FFFF, 0xE9FFFF, 0xFFFFFF, 0xFFE9E9, 0xFFA0A0, 0xFF5757, 0xFF0000, 0xC00000, 0x800000,
    0x008069, 0x00C0A0, 0x00FFC0, 0x57FFC0, 0xA0FFC0, 0xE9FFE9, 0xFFFFE9, 0xFFC0A0, 0xFF8057, 0xFF4200,
    0xC02000, 0x801000, 0x008054, 0x00C080, 0x00FF80, 0x57FF80, 0xA0FFA0, 0xC0FFA0, 0xFFFFA0, 0xFFC057,
    0xFF8000, 0xC04B00, 0x802500, 0x00803D, 0x00C04B, 0x00FF46, 0x57FF57, 0x80FF57, 0xC0FF57, 0xFFFF57,
    0xFFC000, 0xC08000, 0x803B00, 0x008027, 0x00C024, 0x00FF00, 0x46FF00, 0x80FF00, 0xC0FF00, 0xFFFF00,
    0xC09D00, 0x805200, 0x008012, 0x00C000, 0x24C000, 0x4EC000, 0x80C000, 0xA3C000, 0xC0C000, 0x806700,
    0x008000, 0x128000, 0x278000, 0x3D8000, 0x568000, 0x6B8000, 0x808000,
];

/// The grey section (in the client): a large white and a large black
/// hexagon, and two rows of small greys between them.
const GREYS_TOP: [u8; 8] = [0xF0, 0xD2, 0xB4, 0x96, 0x78, 0x5A, 0x3C, 0x1E];
const GREYS_BOTTOM: [u8; 7] = [0xE1, 0xC0, 0xA5, 0x87, 0x69, 0x4B, 0x2D];

/// The dialog's base units against 100 %'s (6 × 13): 1 at 96 dpi.
fn base_ratios() -> (f32, f32) {
    let (bx, by) = crate::dpi::base_units();
    (bx as f32 / 6.0, by as f32 / 13.0)
}

fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// The selected cell's ring (pixel by pixel, `#` black, `o` white).
const SEL_RING: [&str; 16] = [
    "......oooo......",
    "....oo####oo....",
    "..oo###oo###oo..",
    "oo###o####o###oo",
    "###o###..###o###",
    "#o###......###o#",
    "#o#..........#o#",
    "#o#..........#o#",
    "#o#..........#o#",
    "#o#..........#o#",
    "#o#o........o#o#",
    "#o###o....o###o#",
    "###o###oo###o###",
    "..###o####o###..",
    "....###oo###....",
    "......####......",
];

/// A pointy-top hexagon over [l, r) × [t, b) with tips `tip` px deep.
fn hexagon(l: f32, t: f32, r: f32, b: f32, tip: f32) -> Vec<Pos2> {
    let cx = (l + r) / 2.0;
    vec![Pos2::new(cx, t), Pos2::new(r, t + tip), Pos2::new(r, b - tip), Pos2::new(cx, b), Pos2::new(l, b - tip), Pos2::new(l, t + tip)]
}

/// The dialog's state while open: the new colour and the tab.
#[derive(Clone, Copy)]
struct ColorState {
    new: Color32,
    spectrum: bool,
    /// «Вибір...»'s pick mode, while it runs.
    pick: Option<Eyedrop>,
}

impl App {
    /// The channel colour dialog, started from the first
    /// selected channel's colour (the «Поточний» half of the swatch); OK
    /// gives the new colour to every selected channel.
    pub fn color_window(&mut self, ctx: &egui::Context) {
        let key = egui::Id::new("fv_color_state");
        let Some(current) = self.dialogs.color_dialog else {
            // The dialog went away (a document closed, say) in the middle of
            // a pick: the capture goes back.
            if ctx.data(|d| d.get_temp::<ColorState>(key)).is_some_and(|st| st.pick.is_some()) {
                self.dialogs.screen.release();
            }
            ctx.data_mut(|d| d.remove::<ColorState>(key));
            return;
        };
        let mut st: ColorState = ctx.data(|d| d.get_temp(key)).unwrap_or(ColorState { new: current, spectrum: false, pick: None });
        // «Вибір...»'s pick mode: the mouse is captured; the new
        // colour follows the screen pixel under the pointer until a click,
        // Enter or Esc, read from this window's own input events.
        if let Some(mut e) = st.pick {
            self.dialogs.screen.show_cursor();
            self.dialogs.screen.keep_capture();
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            ctx.request_repaint();
            let evs = eyedrop::input_events(&ctx.input(|i| i.events.clone()));
            match e.step(&evs, self.dialogs.screen.pixel(), st.new, self.dialogs.screen.capture_lost() || self.dialogs.screen.displaced()) {
                Step::Preview(c) => {
                    st.new = c;
                    st.pick = Some(e);
                }
                Step::Done(c) | Step::Restore(c) => {
                    st.new = c;
                    st.pick = None;
                    self.dialogs.screen.release();
                }
            }
            // Every key but the two that steer the mode is dropped, and
            // those are not the dialog's (Enter / Esc end the pick only).
            ctx.input_mut(|i| i.events.retain(|ev| !matches!(ev, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))));
            // The click that ends the pick reaches no widget: a screen-wide
            // shield over everything of ours.
            egui::Area::new(egui::Id::new("fv_eyedrop_shield")).order(egui::Order::Foreground).fixed_pos(ctx.screen_rect().min).interactable(true).show(ctx, |ui| {
                ui.allocate_exact_size(ctx.screen_rect().size(), egui::Sense::click_and_drag());
            });
        }
        // «Вибір...» stays enabled during the pick (the shield stops clicks on it).
        let can_pick = self.dialogs.screen.available();
        let mut open = true;
        let mut done: Option<bool> = None;
        let mut start_pick = false;
        // The «Кольори» template: 252 × 180 DLU (378 × 293 px).
        crate::dialogs::dlg(ctx, tr("color-title")).margin(0.0).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(252, 180), egui::Sense::hover());
            // The tab control and the picker's cells grow with the template
            // at > 100 % (its 100 % pixels times the base units' ratios).
            let (fx, fy) = base_ratios();
            let at = |x: f32, y: f32| client.min + Vec2::new(x * fx, y * fy);
            let p = ui.painter().clone();
            // The tab control (4, 4, 182 × 172 DLU), flat: the page white in a `border` frame from y 27; the
            // selected tab white from y 7, open into the page, the other `sunken` from y 9, both framed.
            let tabs = Rect::from_min_size(at(6.0, 6.0), Vec2::new(crate::dpi::dx(273.0), crate::dpi::dy(280.0)));
            let page = Rect::from_min_max(Pos2::new(tabs.left(), tabs.top() + crate::dpi::dy(21.0)), tabs.max);
            let line = crate::theme::BORDER;
            p.rect_filled(page, 0.0, line);
            p.rect_filled(page.shrink(1.0), 0.0, crate::theme::WINDOW);
            let mut x = tabs.left();
            for (k, title) in [tr("color-tab-normal"), tr("color-tab-spectrum")].into_iter().enumerate() {
                let sel = st.spectrum == (k == 1);
                let w = ui.fonts(|f| f.layout_no_wrap(title.clone(), dlg_font(), crate::theme::TEXT).size().x).round() + crate::dpi::s(14.0);
                let top = tabs.top() + if sel { 1.0 } else { 3.0 };
                let r = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + w + 1.0, page.top() + 1.0));
                p.rect_filled(r, 0.0, line);
                let fill = Rect::from_min_max(r.min + Vec2::splat(1.0), Pos2::new(r.right() - 1.0, if sel { page.top() + 1.0 } else { page.top() }));
                p.rect_filled(fill, 0.0, if sel { crate::theme::WINDOW } else { crate::theme::SUNKEN });
                p.text(Pos2::new(r.center().x, r.top() + crate::dpi::dy(10.0)), egui::Align2::CENTER_CENTER, title, dlg_font(), if sel { crate::theme::ACCENT } else { crate::theme::TEXT });
                if ui.interact(r, ui.id().with(("fv_color_tab", k)), egui::Sense::click()).clicked() {
                    st.spectrum = k == 1;
                }
                x += w;
            }
            p.text(at(13.0, 36.0), egui::Align2::LEFT_TOP, tr("color-colors"), dlg_font(), crate::theme::TEXT);
            if st.spectrum {
                spectrum_page(ui, &p, client, &mut st.new);
            } else {
                // The hexagon: 13 × 15 px cells 14 px apart in rows
                // 12 px apart, centred at (143.5, 144.5); the cell of the new
                // colour outlined.
                let mut k = 0;
                let mut hot = None;
                for r in 0..13 {
                    let n = 7 + r.min(12 - r);
                    let cy = (144.5 + 12.0 * (r as f32 - 6.0)) * fy;
                    for c in 0..n {
                        let cx = (143.5 - 7.0 * (n as f32 - 1.0) + 14.0 * c as f32) * fx;
                        // Tiling the plane as GDI's cells do (no seams): 14
                        // wide, 16 tall, 4 px tips on 12 px rows.
                        // (0.6 px over: egui feathers every edge, which would
                        // show the page through between the cells.)
                        let (hw, hh) = (7.0 * fx + 0.6, 8.0 * fy + 0.6);
                        let pts = hexagon(client.left() + cx - hw, client.top() + cy - hh, client.left() + cx + hw, client.top() + cy + hh, 4.0 * fy + 0.3);
                        let col = rgb(HEX_COLORS[k]);
                        p.add(egui::Shape::convex_polygon(pts.clone(), col, Stroke::NONE));
                        if col == st.new {
                            hot = Some((Rect::from_center_size(Pos2::new(client.left() + cx, client.top() + cy), Vec2::new(14.0 * fx, 16.0 * fy)), 4.0 * fy));
                        }
                        let cell = Rect::from_center_size(Pos2::new(client.left() + cx, client.top() + cy), Vec2::new(13.0 * fx, 12.0 * fy));
                        if ui.interact(cell, ui.id().with(("fv_hex", k)), egui::Sense::click()).clicked() {
                            st.new = col;
                        }
                        k += 1;
                    }
                }
                // The greys: the large white and black hexagons, the two rows
                // of small ones between them.
                let mut greys: Vec<(Rect, f32, Color32)> = vec![
                    (Rect::from_min_max(at(13.0, 244.0), at(54.0, 283.0)), 10.0 * fy, Color32::WHITE),
                    (Rect::from_min_max(at(232.0, 244.0), at(273.0, 283.0)), 10.0 * fy, Color32::BLACK),
                ];
                for (i, g) in GREYS_TOP.iter().enumerate() {
                    greys.push((Rect::from_min_size(at(63.0 + 20.0 * i as f32, 244.0), Vec2::new(20.0 * fx, 22.0 * fy)), 5.5 * fy, Color32::from_gray(*g)));
                }
                for (i, g) in GREYS_BOTTOM.iter().enumerate() {
                    greys.push((Rect::from_min_size(at(73.0 + 20.0 * i as f32, 261.0), Vec2::new(20.0 * fx, 22.0 * fy)), 5.5 * fy, Color32::from_gray(*g)));
                }
                for (i, (r, tip, col)) in greys.into_iter().enumerate() {
                    let pts = hexagon(r.left() - 0.6, r.top() - 0.6, r.right() + 0.6, r.bottom() + 0.6, tip);
                    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
                    if col == st.new {
                        hot = Some((r, tip));
                    }
                    if ui.interact(r.shrink2(Vec2::new(0.0, tip / 2.0)), ui.id().with(("fv_grey", i)), egui::Sense::click()).clicked() {
                        st.new = col;
                    }
                }
                // The selected cell's ring (16 × 16 pixels about the cell's centre: black and
                // white steps along its outline).
                // The greys' larger cells keep a three-line outline.
                if let Some((r, tip)) = hot.filter(|(r, _)| r.width() > 15.0 * fx) {
                    for (i, ink) in [Color32::BLACK, Color32::WHITE, Color32::BLACK].into_iter().enumerate() {
                        let d = 0.5 + i as f32;
                        p.add(egui::Shape::closed_line(hexagon(r.left() + d, r.top() + d, r.right() - d, r.bottom() - d, (tip - i as f32 * 0.5).max(1.0)), Stroke::new(1.0f32, ink)));
                    }
                } else if let Some((r, _)) = hot {
                    let o = Pos2::new((r.center().x - 8.5).round(), (r.center().y - 8.5).round());
                    for (y, row) in SEL_RING.iter().enumerate() {
                        for (x, ch) in row.chars().enumerate() {
                            let ink = match ch {
                                '#' => Color32::BLACK,
                                'o' => Color32::WHITE,
                                _ => continue,
                            };
                            p.rect_filled(Rect::from_min_size(o + Vec2::new(x as f32, y as f32), Vec2::splat(1.0)), 0.0, ink);
                        }
                    }
                }
            }
            // The right column (template): OK, Cancel, «Вибір...», «Новий»,
            // the swatch — the new colour above the current one, in a `line`
            // frame — and «Поточний».
            if win_button(ui, dlu(client, 194, 16, 53, 14), &tr("btn-ok"), true).clicked() {
                done = Some(true);
            }
            if win_button(ui, dlu(client, 194, 34, 53, 14), &tr("btn-cancel"), false).clicked() {
                done = Some(false);
            }
            // «Вибір...» picks a colour off the screen (eyedrop.rs); greyed
            // where the platform has no screen read.
            if win_button_en(ui, dlu(client, 194, 65, 53, 14), &tr("color-pick"), false, can_pick).clicked() {
                st.pick = Some(Eyedrop::new(st.new));
                start_pick = true;
            }
            let new_l = dlu(client, 194, 110, 53, 9);
            p.text(Pos2::new(new_l.center().x, new_l.top()), egui::Align2::CENTER_TOP, tr("color-new"), dlg_font(), crate::theme::TEXT);
            let sw = dlu(client, 194, 122, 53, 41);
            p.rect_filled(sw, 0.0, crate::theme::LINE);
            let inner = sw.shrink(1.0);
            let mid = inner.top() + (inner.height() / 2.0).floor();
            p.rect_filled(Rect::from_min_max(inner.min, Pos2::new(inner.right(), mid)), 0.0, st.new);
            p.rect_filled(Rect::from_min_max(Pos2::new(inner.left(), mid), inner.max), 0.0, current);
            let cur_l = dlu(client, 194, 166, 53, 10);
            p.text(Pos2::new(cur_l.center().x, cur_l.top()), egui::Align2::CENTER_TOP, tr("color-current"), dlg_font(), crate::theme::TEXT);
        });
        let done = done.or_else(|| self.dialog_keys(ctx));
        // The mode starts here (the button's click) with the capture taken;
        // a dialog that ends this frame hands it back at once.
        if start_pick {
            self.dialogs.screen.capture();
        }
        if (done.is_some() || !open) && st.pick.is_some() {
            self.dialogs.screen.release();
        }
        match done {
            Some(true) => {
                let target = self.dialogs.color_target;
                if let Some(d) = self.active_doc_mut() {
                    // One undo step when the OK changes a colour, none when it changes nothing.
                    let before = App::snapshot_of_doc(d);
                    let was = d.colour_state();
                    match target {
                        crate::app::ColorTarget::Curve => d.set_color_selected(st.new),
                        crate::app::ColorTarget::Name => d.set_name_color_selected(st.new),
                        crate::app::ColorTarget::CurveOf(k) => d.set_color_of(k, st.new),
                        crate::app::ColorTarget::NameOf(k) => d.set_name_color_of(k, st.new),
                    }
                    if d.colour_state() != was {
                        App::push_undo(d, before);
                    }
                }
                // The dialog ends in the refresh-all, whatever it returned.
                self.refresh_blocks();
                self.dialogs.color_dialog = None;
                ctx.data_mut(|d| d.remove::<ColorState>(key));
            }
            Some(false) => {
                self.refresh_blocks();
                self.dialogs.color_dialog = None;
                ctx.data_mut(|d| d.remove::<ColorState>(key));
            }
            None if open => ctx.data_mut(|d| d.insert_temp(key, st)),
            None => {
                self.refresh_blocks();
                self.dialogs.color_dialog = None;
                ctx.data_mut(|d| d.remove::<ColorState>(key));
            }
        }
    }
}

/// «Спектр» (the template's page): the hue × saturation spectrum (2, 14,
/// 120 × 80 DLU) at full lightness ½, the lightness bar beside it (126, 14,
/// 18 × 80) and the six fields «Відтінок», «Насиченість», «Яскравість»,
/// «Червоний», «Зелений», «Синій» (0…255).
fn spectrum_page(ui: &mut egui::Ui, p: &egui::Painter, client: Rect, new: &mut Color32) {
    let page = Rect::from_min_size(client.min + Vec2::new(crate::dpi::dx(10.0), crate::dpi::dy(30.0)), Vec2::ZERO);
    let spec = dlu(page, 2, 14, 120, 80);
    let n = 24;
    let mut mesh = egui::Mesh::default();
    for i in 0..n {
        for j in 0..2 {
            let (h0, h1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let (s0, s1) = (1.0 - j as f32 / 2.0, 1.0 - (j + 1) as f32 / 2.0);
            let x0 = spec.left() + spec.width() * h0;
            let x1 = spec.left() + spec.width() * h1;
            let y0 = spec.top() + spec.height() * (1.0 - s0);
            let y1 = spec.top() + spec.height() * (1.0 - s1);
            let k = mesh.vertices.len() as u32;
            for (x, y, h, s) in [(x0, y0, h0, s0), (x1, y0, h1, s0), (x1, y1, h1, s1), (x0, y1, h0, s1)] {
                mesh.colored_vertex(Pos2::new(x, y), hsl(h, s, 0.5));
            }
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k, k + 2, k + 3);
        }
    }
    p.add(mesh);
    let (h, s, l) = to_hsl(*new);
    let resp = ui.interact(spec, ui.id().with("fv_spec"), egui::Sense::click_and_drag());
    if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
        let hh = ((q.x - spec.left()) / spec.width()).clamp(0.0, 1.0);
        let ss = 1.0 - ((q.y - spec.top()) / spec.height()).clamp(0.0, 1.0);
        *new = hsl(hh, ss, l);
    }
    let mark = Pos2::new(spec.left() + spec.width() * h, spec.top() + spec.height() * (1.0 - s));
    p.circle_stroke(mark, crate::dpi::s(4.0), Stroke::new(1.0f32, Color32::BLACK));
    let bar = dlu(page, 126, 14, 18, 80);
    let mut mesh = egui::Mesh::default();
    for i in 0..16 {
        let (l0, l1) = (1.0 - i as f32 / 16.0, 1.0 - (i + 1) as f32 / 16.0);
        let (y0, y1) = (bar.top() + bar.height() * i as f32 / 16.0, bar.top() + bar.height() * (i + 1) as f32 / 16.0);
        let k = mesh.vertices.len() as u32;
        for (x, y, ll) in [(bar.left(), y0, l0), (bar.right(), y0, l0), (bar.right(), y1, l1), (bar.left(), y1, l1)] {
            mesh.colored_vertex(Pos2::new(x, y), hsl(h, s, ll));
        }
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k, k + 2, k + 3);
    }
    p.add(mesh);
    let resp = ui.interact(bar, ui.id().with("fv_lum"), egui::Sense::click_and_drag());
    if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
        *new = hsl(h, s, 1.0 - ((q.y - bar.top()) / bar.height()).clamp(0.0, 1.0));
    }
    let [r, g, b, _] = new.to_array();
    let vals = [(h * 255.0).round() as u8, (s * 255.0).round() as u8, (l * 255.0).round() as u8, r, g, b];
    let fields = [((2, 103, 38), (45, 102), tr("color-hue")), ((2, 120, 44), (45, 119), tr("color-saturation")), ((2, 137, 38), (45, 136), tr("color-lightness")), ((79, 103, 32), (115, 102), tr("color-red")), ((79, 120, 33), (115, 119), tr("color-green")), ((79, 137, 28), (115, 136), tr("color-blue"))];
    for (k, ((lx, ly, _), (ex, ey), label)) in fields.into_iter().enumerate() {
        // The label's room runs up to its edit, less one unit.
        crate::dialogs::win_label_fit(ui, dlu(page, lx, ly, ex - lx - 1, 8), &label, false, true);
        let id = egui::Id::new(("fv_color_field", k));
        let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| vals[k].to_string());
        let resp = win_edit(ui, dlu(page, ex, ey, 30, 13), id, &mut text, false);
        if resp.changed() {
            if let Ok(v) = text.trim().parse::<u8>() {
                let mut v6 = vals;
                v6[k] = v;
                *new = if k < 3 { hsl(v6[0] as f32 / 255.0, v6[1] as f32 / 255.0, v6[2] as f32 / 255.0) } else { Color32::from_rgb(v6[3], v6[4], v6[5]) };
            }
            ui.data_mut(|d| d.insert_temp(id, text));
        } else if !resp.has_focus() {
            ui.data_mut(|d| d.remove::<String>(id));
        }
    }
}

/// HSL (0…1 each) to a colour.
fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h * 6.0) % 6.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let q = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(q(r), q(g), q(b))
}

/// A colour to HSL (0…1 each).
fn to_hsl(c: Color32) -> (f32, f32, f32) {
    let [r, g, b, _] = c.to_array().map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let sector = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    ((sector / 6.0).clamp(0.0, 1.0), s, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_round_trips() {
        for c in [Color32::from_rgb(192, 192, 0), Color32::from_rgb(0, 128, 128), Color32::from_rgb(255, 87, 87), Color32::from_gray(150)] {
            let (h, s, l) = to_hsl(c);
            let back = hsl(h, s, l).to_array();
            for (a, b) in back.iter().zip(c.to_array()) {
                assert!((*a as i32 - b as i32).abs() <= 1, "{c:?} → {back:?}");
            }
        }
    }

    use crate::eyedrop::{Eyedrop, ScreenSource};
    use std::{cell::RefCell, rc::Rc};

    /// A screen of the test's making: the pixel under the pointer, and a log
    /// of the capture calls.
    #[derive(Default)]
    struct Log {
        pixel: Option<Color32>,
        released: u32,
        lost: bool,
        displaced: bool,
    }
    struct Fake(Rc<RefCell<Log>>);
    impl ScreenSource for Fake {
        fn available(&self) -> bool {
            true
        }
        fn pixel(&mut self) -> Option<Color32> {
            self.0.borrow().pixel
        }
        fn release(&mut self) {
            self.0.borrow_mut().released += 1;
        }
        fn capture_lost(&self) -> bool {
            self.0.borrow().lost
        }
        fn displaced(&self) -> bool {
            self.0.borrow().displaced
        }
    }

    const START: Color32 = Color32::from_rgb(40, 50, 60);
    const SEEN: Color32 = Color32::from_rgb(11, 22, 33);

    /// An app with the dialog open and the pick mode running over `Fake`.
    fn picking() -> (App, egui::Context, Rc<RefCell<Log>>) {
        let mut app = App::new();
        app.dialogs.color_dialog = Some(Color32::from_rgb(1, 2, 3));
        let log = Rc::new(RefCell::new(Log { pixel: Some(SEEN), ..Log::default() }));
        app.dialogs.screen = Box::new(Fake(log.clone()));
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_color_state"), ColorState { new: START, spectrum: false, pick: Some(Eyedrop::new(START)) }));
        (app, ctx, log)
    }

    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let _ = ctx.run(egui::RawInput { events, ..Default::default() }, |c| app.color_window(c));
    }

    fn state(ctx: &egui::Context) -> Option<ColorState> {
        ctx.data(|d| d.get_temp(egui::Id::new("fv_color_state")))
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }
    }

    fn button(button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: Pos2::new(5.0, 5.0), button, pressed, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn the_new_colour_follows_the_pointer_and_the_capture_stays() {
        let (mut app, ctx, log) = picking();
        frame(&mut app, &ctx, vec![]);
        let st = state(&ctx).unwrap();
        assert_eq!(st.new, SEEN);
        assert!(st.pick.is_some());
        assert_eq!(log.borrow().released, 0);
    }

    /// Enter and Esc end the pick only: the dialog stays open, the capture
    /// goes back (the pick loop keeps them from the dialog).
    #[test]
    fn enter_and_escape_end_the_pick_and_leave_the_dialog_open() {
        for (k, want) in [(egui::Key::Enter, SEEN), (egui::Key::Escape, START)] {
            let (mut app, ctx, log) = picking();
            frame(&mut app, &ctx, vec![key(k)]);
            assert!(app.dialogs.color_dialog.is_some(), "{k:?}: the dialog stays");
            let st = state(&ctx).unwrap();
            assert!(st.pick.is_none(), "{k:?}: the pick ended");
            assert_eq!(st.new, want, "{k:?}");
            assert_eq!(log.borrow().released, 1, "{k:?}: the capture was given back");
        }
    }

    /// A press and its release inside one frame (a tap) end the pick; so
    /// does a right button's press. Neither reaches the dialog's widgets.
    #[test]
    fn a_quick_click_and_the_right_button_end_the_pick() {
        use egui::PointerButton as B;
        for evs in [vec![button(B::Primary, true), button(B::Primary, false)], vec![button(B::Secondary, true)]] {
            let (mut app, ctx, log) = picking();
            frame(&mut app, &ctx, evs);
            assert!(app.dialogs.color_dialog.is_some());
            let st = state(&ctx).unwrap();
            assert!(st.pick.is_none());
            assert_eq!(st.new, SEEN);
            assert_eq!(log.borrow().released, 1);
        }
    }

    /// Other keys are dropped during the pick (the dialog's Tab, Space, typing).
    #[test]
    fn other_keys_do_nothing_during_the_pick() {
        let (mut app, ctx, log) = picking();
        frame(&mut app, &ctx, vec![key(egui::Key::Tab), key(egui::Key::Space), egui::Event::Text("x".into())]);
        assert!(state(&ctx).unwrap().pick.is_some());
        assert_eq!(log.borrow().released, 0);
    }

    /// The frame minimised or deactivated mid-pick (Win+D, Alt+Tab), or the helper popup out of place,
    /// ends the pick as a lost capture does: the starting colour goes back and the capture is released (#275).
    #[test]
    fn a_displaced_frame_ends_the_pick_and_restores_the_start() {
        let (mut app, ctx, log) = picking();
        frame(&mut app, &ctx, vec![]);
        assert!(state(&ctx).unwrap().pick.is_some(), "an ordinary frame keeps the pick");
        log.borrow_mut().displaced = true;
        frame(&mut app, &ctx, vec![]);
        let st = state(&ctx).unwrap();
        assert!(st.pick.is_none());
        assert_eq!(st.new, START);
        assert_eq!(log.borrow().released, 1);
    }

    #[test]
    fn a_lost_capture_cancels_the_pick() {
        let (mut app, ctx, log) = picking();
        log.borrow_mut().lost = true;
        frame(&mut app, &ctx, vec![]);
        let st = state(&ctx).unwrap();
        assert!(st.pick.is_none());
        assert_eq!(st.new, START);
        assert_eq!(log.borrow().released, 1);
    }

    /// The software runner hands a frame's press and release over in two
    /// passes, with winit's capture already let go: the first pass must not
    /// cancel, the second takes the colour.
    #[test]
    fn a_click_split_in_two_passes_takes_the_colour() {
        use egui::PointerButton as B;
        let (mut app, ctx, log) = picking();
        frame(&mut app, &ctx, vec![button(B::Primary, true)]);
        assert!(state(&ctx).unwrap().pick.is_some(), "the press alone ends nothing");
        assert_eq!(log.borrow().released, 0);
        frame(&mut app, &ctx, vec![button(B::Primary, false)]);
        let st = state(&ctx).unwrap();
        assert!(st.pick.is_none());
        assert_eq!(st.new, SEEN);
        assert_eq!(log.borrow().released, 1);
    }

    /// The dialog going away in the middle of a pick gives the capture back.
    #[test]
    fn closing_the_dialog_mid_pick_releases_the_capture() {
        let (mut app, ctx, log) = picking();
        app.dialogs.color_dialog = None;
        frame(&mut app, &ctx, vec![]);
        assert_eq!(log.borrow().released, 1);
        assert!(state(&ctx).is_none());
    }
}
