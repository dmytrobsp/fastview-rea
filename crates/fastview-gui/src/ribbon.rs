//! The window's top: the title bar and the one-row ribbon of the CASTOR layout (design
//! `docs/design/2026-12-09-castor-layout.md` §1, §2, §4). The content, its places and the narrow-window steps are data
//! in `ribbon_items.rs`; this file draws them in the flat look and wires each button to its command, draws the print
//! preview's ribbon in the same style, and keeps the keytips of the File menu and the preview. The application menu is
//! `appmenu.rs`.

use crate::app::{App, Command};
use crate::chansel::ItemState;
use crate::dpi::s;
use crate::i18n::{self, tr};
use crate::icons::{self, IconColors};
use crate::ribbon_items::{self as items, Act, Face, Group, Kind, Spec};
use crate::tips;
pub(crate) use crate::appmenu::{app_sub_id, AppSub};
use eframe::egui::{self, Color32};
pub(crate) use crate::widgets::text::bold_id;

thread_local! {
    /// Whether our own title row is drawn (the frame sets it each frame): with the system's title bar
    /// (`FV_SYSTEM_TITLEBAR`) there is no row and the ribbon starts at the window's top.
    static TITLE_ROW: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

pub(crate) fn set_title_row(on: bool) {
    TITLE_ROW.with(|n| n.set(on));
}

fn title_row() -> bool {
    TITLE_ROW.with(|n| n.get())
}

/// The title bar's height in pixels at `dpi`: the standard Windows caption, as the system gives it to other programs
/// (the maintainer, 2026-12-11): the caption (`SM_CYCAPTION`) plus the sizing frame (`SM_CYSIZEFRAME`) plus the
/// border padding (`SM_CXPADDEDBORDER`), each at that DPI. Chromium's custom frame builds its title bar
/// from the same metrics (`BrowserFrameViewWin::TitlebarHeight` in chrome/browser/ui/views/frame/browser_frame_view_win.cc:
/// the caption metric plus `FrameTopBorderThickness`, which is 0 in some of its states) and Windows Terminal's non-client island takes the resize band from
/// `SM_CXPADDEDBORDER` + `SM_CYSIZEFRAME` (`_GetResizeHandleHeight` in NonClientIslandWindow.cpp). 31 at 96 dpi.
/// `GetSystemMetricsForDpi` is resolved at run time (a static import would stop the exe on Windows before 10 1607,
/// as `main.rs`'s `dyn_dpi` explains); where it is missing, `GetSystemMetrics` (the system DPI's metrics, which the
/// chrome's DPI is there), and failing that 32 pt scaled by the display, as off Windows. The value is cached per DPI.
pub(crate) fn system_caption_px(dpi: u32) -> f32 {
    thread_local! {
        static CACHE: std::cell::Cell<(u32, f32)> = const { std::cell::Cell::new((0, 0.0)) };
    }
    let (d, v) = CACHE.with(|c| c.get());
    if d == dpi {
        return v;
    }
    let v = compute_caption_px(dpi);
    CACHE.with(|c| c.set((dpi, v)));
    v
}

fn compute_caption_px(dpi: u32) -> f32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXPADDEDBORDER, SM_CYCAPTION, SM_CYSIZEFRAME};
        let metrics = [SM_CYCAPTION, SM_CYSIZEFRAME, SM_CXPADDEDBORDER];
        let v = metrics.map(|m| crate::dyn_dpi::system_metric_for_dpi(m, dpi).unwrap_or_else(|| unsafe { GetSystemMetrics(m) }));
        if v.iter().all(|&x| x > 0) {
            return v.iter().sum::<i32>() as f32;
        }
    }
    (32.0 * dpi as f32 / 96.0).round()
}

/// The title bar's height (the system caption at the current DPI), or 0 without our own row. The docked strips and
/// the caption buttons' row read it.
pub(crate) fn caption_h() -> f32 {
    if title_row() {
        system_caption_px(crate::dpi::dpi())
    } else {
        0.0
    }
}

/// A title-bar button's width: 1.5 times the caption's height, like the standard buttons (47 × 31 at 100 %).
pub(crate) fn caption_button_w() -> f32 {
    (system_caption_px(crate::dpi::dpi()) * 1.5).round()
}

const RIBBON_H: f32 = 137.0;

/// The ribbon's pixel height with the lines above (title) and below.
pub(crate) fn total_h() -> f32 {
    caption_h() + if title_row() { s(1.0) } else { 0.0 } + s(RIBBON_H) + s(1.0)
}

// ---------------- the buttons' faces ----------------

/// A button's face in each state (flat, design §4): at rest only the pale `border` outline; under the pointer the
/// `sunken` fill with the same outline; pressed the `pressed` fill; checked the `checked` fill with a 1 pt `accent`
/// outline. `fade` is the disabled state's 40 %.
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
        FaceState::Pressed => (p.pressed, p.border),
        FaceState::Checked => (p.checked, p.accent),
    };
    (fill.gamma_multiply(k), outline.gamma_multiply(k))
}

/// What [`button_face`] draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FaceState {
    Rest,
    Hot,
    Pressed,
    Checked,
}

/// A checked toolbar button (the same ground as the ribbon's).
pub(crate) fn toolbar_checked(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette) {
    button_face(painter, rect, p, FaceState::Checked, false);
}

/// A small or icon-only button under the pointer.
pub(crate) fn hot_small(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette) {
    button_face(painter, rect, p, FaceState::Hot, false);
}

/// What a button looks like in its state, for what is painted on it.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// Text and `icon` colour on the face.
    ink: Color32,
    /// The face's opaque fill: a faded icon mixes towards it.
    bg: Color32,
    /// 0.4 for a disabled button, else 1.
    alpha: f32,
}

/// A button: its hit area, its face in its state, and the `Look` for its content. A disabled button only hovers.
fn button_base(ui: &egui::Ui, id: egui::Id, rect: egui::Rect, enabled: bool, checked: bool) -> (egui::Response, Look) {
    let resp = ui.interact(rect, id, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let look = paint_state(ui, rect, &resp, enabled, checked);
    (resp, look)
}

/// The face of a button whose response is `resp`, and the `Look` of its content.
fn paint_state(ui: &egui::Ui, rect: egui::Rect, resp: &egui::Response, enabled: bool, checked: bool) -> Look {
    let p = crate::theme::palette();
    let down = enabled && resp.is_pointer_button_down_on();
    let hot = enabled && resp.hovered();
    let state = if down {
        FaceState::Pressed
    } else if checked {
        FaceState::Checked
    } else if hot {
        FaceState::Hot
    } else {
        FaceState::Rest
    };
    button_face(ui.painter(), rect, &p, state, !enabled);
    let bg = match state {
        FaceState::Pressed => p.pressed,
        FaceState::Checked => p.checked,
        FaceState::Hot => p.sunken,
        FaceState::Rest => p.window,
    };
    // A checked button changes only its fill and outline: the label keeps `text`.
    let ink = if enabled { p.text } else { p.disabled() };
    Look { ink, bg, alpha: if enabled { 1.0 } else { 0.4 } }
}

/// The icon colours for a button's look.
fn icon_colors(look: &Look) -> IconColors {
    let p = crate::theme::palette();
    IconColors { icon: p.icon, accent: p.accent, muted: p.muted, phases: crate::theme::PHASE, visors: crate::theme::VISOR, background: look.bg }
}

/// The registered slot's text fitted: its lines, the font and whether it was cut.
fn slot_lines(ctx: &egui::Context, key: &str, slot: &str) -> Option<(Vec<String>, egui::FontId, bool)> {
    let f = i18n::slot_fit(ctx, key, slot)?;
    let face = i18n::fit::slots_of(key).find(|s| s.id == slot)?.face;
    Some((f.text.split('\n').map(str::to_owned).collect(), egui::FontId::new(f.size, face.family()), f.cut))
}

/// A text's lines centred on `at`, one under the other.
fn paint_lines(painter: &egui::Painter, at: egui::Pos2, lines: &[String], font: &egui::FontId, color: Color32) {
    let pitch = font.size * 1.05;
    let top = at.y - (lines.len() as f32 - 1.0) / 2.0 * pitch;
    for (k, l) in lines.iter().enumerate() {
        painter.text(egui::pos2(at.x, top + k as f32 * pitch), egui::Align2::CENTER_CENTER, l, font.clone(), color);
    }
}

/// The centres (y) of a big button's label lines under its icon: the last line sits where a single line does
/// (`LABEL_Y`, 83 pt), earlier lines above it, so a two-line label stays inside the 95 pt button.
fn label_centres(top: f32, n: usize, font_size: f32) -> Vec<f32> {
    let pitch = font_size * 1.05;
    (0..n).map(|k| top + s(83.0) - (n - 1 - k) as f32 * pitch).collect()
}

/// A big button's label lines, centred across `rect`, the last line at 83 pt (see [`label_centres`]).
fn paint_big_label(painter: &egui::Painter, rect: egui::Rect, lines: &[String], font: &egui::FontId, color: Color32) {
    for (l, y) in lines.iter().zip(label_centres(rect.top(), lines.len(), font.size)) {
        painter.text(egui::pos2(rect.center().x, y), egui::Align2::CENTER_CENTER, l, font.clone(), color);
    }
}

/// «Kст»: the first letter, the rest as small text offset down.
fn paint_ratio(painter: &egui::Painter, ctx: &egui::Context, key: &str, centre: egui::Pos2, color: Color32) {
    let Some((lines, font, _)) = slot_lines(ctx, key, "face") else { return };
    let text = lines.join("");
    let mut chars = text.chars();
    let head: String = chars.next().into_iter().collect();
    let rest: String = chars.collect();
    let small = egui::FontId::new(font.size * 0.64, font.family.clone());
    let w = |t: &str, f: &egui::FontId| ctx.fonts(|fs| fs.layout_no_wrap(t.to_owned(), f.clone(), color).size().x);
    let (w1, w2) = (w(&head, &font), w(&rest, &small));
    let x0 = centre.x - (w1 + w2) / 2.0;
    painter.text(egui::pos2(x0, centre.y), egui::Align2::LEFT_CENTER, head, font.clone(), color);
    painter.text(egui::pos2(x0 + w1, centre.y + font.size * 0.2), egui::Align2::LEFT_CENTER, rest, small, color);
}

/// A chevron (a bracket pointing down, left or right) of `half` points' reach at `c`.
pub(crate) fn chevron(painter: &egui::Painter, c: egui::Pos2, half: f32, dir: u8, stroke: egui::Stroke) {
    let (a, b, d) = match dir {
        0 => (egui::vec2(-half, -half / 2.0), egui::vec2(0.0, half / 2.0), egui::vec2(half, -half / 2.0)),
        1 => (egui::vec2(half / 2.0, -half), egui::vec2(-half / 2.0, 0.0), egui::vec2(half / 2.0, half)),
        _ => (egui::vec2(-half / 2.0, -half), egui::vec2(half / 2.0, 0.0), egui::vec2(-half / 2.0, half)),
    };
    painter.line_segment([c + a, c + b], stroke);
    painter.line_segment([c + b, c + d], stroke);
}

// ---------------- the buttons ----------------

/// What the slider (button 13) shows and does.
fn paint_slider(painter: &egui::Painter, ctx: &egui::Context, rect: egui::Rect, primary: Option<bool>, enabled: bool, hot: bool) {
    let p = crate::theme::palette();
    let k = if enabled { 1.0 } else { 0.4 };
    let track = rect.shrink(0.5);
    let fill = if hot && enabled { p.pressed } else { p.sunken };
    painter.rect(track, s(7.0), fill.gamma_multiply(k), egui::Stroke::new(1.0f32, p.border.gamma_multiply(k)));
    // The knob sits on the half of the active position (Prim. up, Sec. down) and carries its label; the other label
    // lies on the track.
    let pad = s(3.0);
    let half = (rect.height() - 3.0 * pad) / 2.0;
    let up = primary != Some(false);
    let knob_top = if up { rect.top() + pad } else { rect.bottom() - pad - half };
    let knob = egui::Rect::from_min_size(egui::pos2(rect.left() + pad, knob_top), egui::vec2(rect.width() - 2.0 * pad, half));
    let other_top = if up { rect.bottom() - pad - half } else { rect.top() + pad };
    let other = egui::Rect::from_min_size(egui::pos2(rect.left() + pad, other_top), knob.size());
    for d in [1.0f32, 0.6, 0.3] {
        painter.rect_filled(knob.translate(egui::vec2(0.0, s(d))), s(5.0), Color32::from_black_alpha((26.0 * d * k) as u8));
    }
    painter.rect(knob, s(5.0), p.window, egui::Stroke::new(1.0f32, p.border.gamma_multiply(k)));
    let (on_key, off_key) = if up { ("ribbon-primary", "ribbon-secondary") } else { ("ribbon-secondary", "ribbon-primary") };
    for (key, r, ink) in [(on_key, knob, p.text), (off_key, other, p.muted)] {
        if let Some((lines, font, _)) = slot_lines(ctx, key, "slider") {
            paint_lines(painter, r.center(), &lines, &font, ink.gamma_multiply(k));
        }
    }
}

/// The scale drop-down (button 35): a `sunken` field with the current scale and a chevron.
fn paint_scale(painter: &egui::Painter, rect: egui::Rect, enabled: bool, percent: u16) {
    let p = crate::theme::palette();
    let k = if enabled { 1.0 } else { 0.4 };
    painter.rect(rect.shrink(0.5), crate::theme::RADIUS, p.sunken.gamma_multiply(k), egui::Stroke::new(1.0f32, p.border.gamma_multiply(k)));
    let font = bold_id(painter.ctx(), crate::dpi::font(13.0));
    painter.text(egui::pos2(rect.left() + s(10.0), rect.center().y), egui::Align2::LEFT_CENTER, format!("{percent}%"), font, p.text.gamma_multiply(k));
    chevron(painter, egui::pos2(rect.right() - s(14.0), rect.center().y), s(5.0), 0, egui::Stroke::new(1.5f32, p.text.gamma_multiply(k)));
}

/// The rows of item 35's menu: the six scales, the current one carrying the radio mark.
fn scale_entries(now: u16) -> Vec<crate::popmenu::Entry<Command>> {
    use crate::popmenu::{Entry, Mark};
    App::AREA_SCALES.iter().map(|&p| Entry::item(format!("{p}%"), true, Mark::Radio(p == now), Command::AreaScale(p))).collect()
}

/// What a button's tooltip shows, and the rect it hangs under.
fn spec_tip(ui: &egui::Ui, spec: &Spec, resp: &egui::Response) {
    let title = tr(&spec.tip_title());
    let desc = if spec.is_later() { tr("tooltip-coming-later") } else { tr(&spec.tip_desc()) };
    tips::button_tip(ui, resp, &title, &desc);
}

#[cfg(test)]
thread_local! {
    /// The commands the ribbon's buttons fired, for the tests.
    static FIRED: std::cell::RefCell<Vec<Command>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Where a button's face and its content are drawn, for a test to read.
#[cfg(test)]
fn record(ctx: &egui::Context, n: u8, rect: egui::Rect) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(("fv_ribbon_btn", n)), rect));
}

#[cfg(test)]
pub(crate) fn recorded(ctx: &egui::Context, n: u8) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(("fv_ribbon_btn", n))))
}

impl App {
    /// The state of a ribbon button: enabled and checked (design §2).
    pub(crate) fn spec_state(&self, spec: &Spec) -> ItemState {
        let off = ItemState { enabled: false, checked: false };
        match &spec.act {
            Act::Later => off,
            Act::Scale => ItemState { enabled: true, checked: false },
            Act::File => ItemState { enabled: true, checked: false },
            Act::Values => {
                let st = self.command_state(&Command::SetPrimaryValues(true));
                ItemState { enabled: st.enabled, checked: false }
            }
            Act::Cmd(c) => match c {
                // A diagram pane shows without a record.
                Command::TogglePane(p) | Command::DiagramButton(p) => ItemState { enabled: true, checked: self.pane_checked(*p) },
                Command::Save => ItemState { enabled: self.can_save(), checked: false },
                c => self.command_state(c),
            },
        }
    }

    /// One button of the ribbon at `rect`: its face, content, tooltip and click. `popup` tells the popup of a collapsed
    /// group from the ribbon itself (distinct widget ids).
    fn draw_spec(&mut self, ui: &mut egui::Ui, spec: &Spec, rect: egui::Rect, popup: bool, cmds: &mut Vec<Command>) {
        let ctx = ui.ctx().clone();
        let st = self.spec_state(spec);
        let id = egui::Id::new(("fv_rb", spec.n, popup));
        #[cfg(test)]
        record(&ctx, spec.n, rect);
        let primary = self.active_doc().and_then(|d| d.primary_shown());
        let checked = st.checked;
        let resp;
        match spec.face {
            Face::Slider => {
                resp = ui.interact(rect, id, if st.enabled { egui::Sense::click() } else { egui::Sense::hover() });
                paint_slider(ui.painter(), &ctx, rect, primary, st.enabled, resp.hovered());
            }
            Face::Scale => {
                resp = ui.interact(rect, id, egui::Sense::click());
                paint_scale(ui.painter(), rect, true, self.area_percent());
                self.scale_menu(&ctx, &resp, rect, popup, cmds);
            }
            _ => {
                let (r, look) = if spec.act == Act::File {
                    // The menu's anchor is the button's hit area; its face is ours.
                    let (r, open, rects) = self.app_menu(ui, rect, cmds);
                    self.geo.kt_rects.extend(rects);
                    let look = paint_state(ui, rect, &r, true, open);
                    (r, look)
                } else {
                    button_base(ui, id, rect, st.enabled, checked)
                };
                self.paint_face(ui, &ctx, spec, rect, &look);
                resp = r;
            }
        }
        spec_tip(ui, spec, &resp);
        if resp.clicked() && st.enabled {
            match &spec.act {
                Act::Cmd(c) => cmds.push(c.clone()),
                Act::Values => cmds.push(Command::SetPrimaryValues(primary != Some(true))),
                Act::File | Act::Later | Act::Scale => {}
            }
        }
        if spec.act == Act::File {
            self.geo.kt_rects.push((crate::keytips::Target::AppButton, rect, true));
        }
    }

    /// The drop-down of item 35: a menu of the scales with radio marks under the field, opened by a click on it.
    fn scale_menu(&mut self, ctx: &egui::Context, resp: &egui::Response, rect: egui::Rect, popup: bool, cmds: &mut Vec<Command>) {
        use crate::popmenu::{self, PopMenu};
        let key = egui::Id::new(("fv_scale_menu", popup));
        let mut menu: Option<PopMenu> = ctx.data(|d| d.get_temp(key));
        let was_open = menu.is_some();
        let eat_key = egui::Id::new("fv_scale_eat");
        // Only the field reads the flag (no other button is touched). It lives from the press that closes the menu to
        // the release; a new press, or a frame with the pointer idle, with no menu open starts afresh.
        if !was_open && ctx.input(|i| i.pointer.any_pressed() || !(i.pointer.any_down() || i.pointer.any_released())) {
            ctx.data_mut(|d| d.insert_temp(eat_key, false));
        }
        if let Some(mut m) = menu {
            let now = self.area_percent();
            let entries = scale_entries(now);
            let out = popmenu::show(ctx, "fv_scale_menu_area", &mut m, &entries);
            menu = (!out.close).then_some(m);
            if out.eat {
                ctx.data_mut(|d| d.insert_temp(eat_key, true));
            }
            if let Some(c) = out.chosen {
                cmds.push(c);
            }
        }
        let eaten = ctx.data(|d| d.get_temp::<bool>(eat_key)).unwrap_or(false);
        if resp.clicked() && !was_open && !eaten {
            if popmenu::click_ends_pass(ctx) {
                menu = Some(PopMenu::new(ctx.cumulative_pass_nr(), rect.left_bottom()).anchored(rect.top()).unpadded());
            } else {
                // Press, release, press in one pass: the click opens it and the second press closes it at once. That
                // press is swallowed as any closing one, so its release does not open the menu again (#438).
                ctx.data_mut(|d| d.insert_temp(eat_key, true));
            }
        }
        ctx.data_mut(|d| match menu {
            Some(m) => d.insert_temp(key, m),
            None => {
                d.remove::<PopMenu>(key);
            }
        });
    }

    /// What a button's face carries: the icon (and the label under a big one) or the text.
    fn paint_face(&self, ui: &egui::Ui, ctx: &egui::Context, spec: &Spec, rect: egui::Rect, look: &Look) {
        let painter = ui.painter();
        match spec.face {
            Face::Icon(icon) => {
                let colors = icon_colors(look);
                if spec.kind == Kind::Big {
                    // Icon 56 in a 66 box 9 under the top, the label under it.
                    let c = egui::pos2(rect.center().x, rect.top() + s(9.0 + 33.0));
                    icons::paint_ribbon_icon(painter, egui::Rect::from_center_size(c, egui::Vec2::splat(s(56.0))), icon, &colors, look.alpha);
                    if let Some((lines, font, _)) = spec.label.and_then(|k| slot_lines(ctx, k, "button")) {
                        paint_big_label(painter, rect, &lines, &font, look.ink);
                    }
                } else {
                    icons::paint_ribbon_icon(painter, egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(s(21.0))), icon, &colors, look.alpha);
                }
            }
            Face::Text(key) => {
                if let Some((lines, font, _)) = slot_lines(ctx, key, "face") {
                    paint_lines(painter, rect.center(), &lines, &font, look.ink);
                }
            }
            Face::Ratio(key) => paint_ratio(painter, ctx, key, rect.center(), look.ink),
            Face::Slider | Face::Scale => {}
        }
    }

    /// A group's buttons, from its left edge `left` and the band's top `top`.
    fn draw_items(&mut self, ui: &mut egui::Ui, g: &Group, left: f32, top: f32, popup: bool, cmds: &mut Vec<Command>) {
        for spec in &g.items {
            let rect = egui::Rect::from_min_size(egui::pos2(left + s(spec.x), top + s(spec.y)), egui::vec2(s(spec.w), s(spec.h)));
            self.draw_spec(ui, spec, rect, popup, cmds);
        }
    }

    /// A group collapsed into one drop-down: the first button's icon, the group's name and a chevron; a click opens
    /// the group's buttons in a popup under it.
    fn draw_collapsed(&mut self, ui: &mut egui::Ui, index: usize, wide: &Group, rect: egui::Rect, cmds: &mut Vec<Command>) {
        let ctx = ui.ctx().clone();
        let id = egui::Id::new(("fv_ribbon_collapsed", index));
        let open_id = egui::Id::new(("fv_ribbon_group_popup", index));
        let open = ui.memory(|m| m.is_popup_open(open_id));
        let (resp, look) = button_base(ui, id, rect, true, open);
        let (key, slot, icon) = wide.collapsed;
        let colors = icon_colors(&look);
        let painter = ui.painter();
        let c = egui::pos2(rect.center().x, rect.top() + s(9.0 + 33.0));
        icons::paint_ribbon_icon(painter, egui::Rect::from_center_size(c, egui::Vec2::splat(s(56.0))), icon, &colors, 1.0);
        if let Some((lines, font, _)) = slot_lines(&ctx, key, slot) {
            let w = ctx.fonts(|f| f.layout_no_wrap(lines.join(" "), font.clone(), look.ink).size().x);
            let chev = s(10.0);
            let x0 = rect.center().x - (w + chev) / 2.0;
            let y = rect.top() + s(83.0);
            painter.text(egui::pos2(x0, y), egui::Align2::LEFT_CENTER, lines.join(" "), font, look.ink);
            chevron(painter, egui::pos2(x0 + w + chev * 0.6, y), s(3.5), 0, egui::Stroke::new(1.5f32, look.ink));
        }
        // The collapsed group's name is its tooltip's title.
        tips::button_tip(ui, &resp, &tr(key), &tr("tip-collapsed-desc"));
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(open_id));
        }
        egui::popup_below_widget(ui, open_id, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            let pad = s(8.0);
            let size = egui::vec2(s(wide.width) + 2.0 * pad, s(items::BIG.1) + 2.0 * pad);
            let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let top = area.top() + pad;
            self.draw_items(ui, wide, area.left() + pad, top, true, cmds);
        });
    }
}

impl App {
    /// The window's top: the title bar (with our own caption), the ribbon, and the lines between and under them. The
    /// print preview shows its own ribbon in the same row.
    pub fn ribbon_ui(&mut self, ui: &mut egui::Ui) {
        let p = crate::theme::palette();
        let mut cmds: Vec<Command> = Vec::new();
        self.geo.kt_rects.clear();
        let full = ui.max_rect();
        ui.painter().rect_filled(egui::Rect::from_min_size(full.min, egui::vec2(full.width(), total_h())), 0.0, p.window);
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let width = full.width();
        if self.chrome.own_caption {
            self.title_bar(ui, width);
            let (r, _) = ui.allocate_exact_size(egui::vec2(width, s(1.0)), egui::Sense::hover());
            ui.painter().rect_filled(r, 0.0, p.line);
        }
        let (row, _) = ui.allocate_exact_size(egui::vec2(width, s(RIBBON_H)), egui::Sense::hover());
        if self.print.preview.is_some() {
            self.ribbon_preview(ui, row);
        } else {
            self.ribbon_main(ui, row, &mut cmds);
        }
        let (r, _) = ui.allocate_exact_size(egui::vec2(width, s(1.0)), egui::Sense::hover());
        ui.painter().rect_filled(r, 0.0, p.line);
        #[cfg(test)]
        FIRED.with(|f| f.borrow_mut().extend(cmds.iter().cloned()));
        for c in cmds {
            self.dispatch_from_menu(ui.ctx(), c);
        }
        self.keytips_paint(ui.ctx());
    }

    /// The title bar (design §1): the program icon, «CASTOR» in the semibold face spaced 0.08 em, and the window's
    /// three buttons; the free area drags the window, a double click maximises or restores.
    fn title_bar(&mut self, ui: &mut egui::Ui, width: f32) {
        let p = crate::theme::palette();
        let h = system_caption_px(crate::dpi::dpi());
        ui.allocate_ui_with_layout(egui::vec2(width, h), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // The row is its full size even when the buttons are drawn elsewhere.
            ui.set_min_size(egui::vec2(width, h));
            let row = ui.max_rect();
            // Beside a side strip the buttons stay at the window's edge (drawn by the frame, `views/dock_ui.rs`).
            if self.geo.strip_inset[1] > 0.0 || self.geo.strip_inset[2] > 0.0 {
                ui.add_space((3.0 * caption_button_w() - self.geo.strip_inset[1]).max(0.0));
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
            // The program icon (our logo until the maintainer's arrives) and the name.
            let side = (h * 0.6).round();
            let logo = egui::Rect::from_min_size(egui::pos2(row.left() + (h * 0.35).round(), row.center().y - side / 2.0), egui::Vec2::splat(side));
            paint_logo(ui.painter(), logo.shrink2(egui::vec2(side * 0.1, side * 0.2)), p.accent, 2.4);
            let font = bold_id(ui.ctx(), (h * 0.4).round());
            spaced_text(ui.painter().with_clip_rect(free.union(logo)), egui::pos2(row.left() + (h * 1.29).round(), row.center().y), crate::app::APP_TITLE, &font, p.text, 0.08);
        });
    }

    /// A menu opened from the ribbon is open: the scale menu (either place), the File menu, or a collapsed group's popup.
    fn ribbon_menu_open(&self, ctx: &egui::Context) -> bool {
        let scale = [false, true].into_iter().any(|popup| ctx.data(|d| d.get_temp::<crate::popmenu::PopMenu>(egui::Id::new(("fv_scale_menu", popup)))).is_some());
        let file = self.chrome.kt_bar.is_some_and(|(bar, ..)| egui::menu::BarState::load(ctx, bar).is_some());
        scale || file || ctx.memory(|m| m.any_popup_open())
    }

    /// The one-row ribbon: the groups at the plan for this width, the separators between them, the captions under
    /// them; when even the narrowest plan does not fit, the row scrolls with arrow buttons at its ends.
    fn ribbon_main(&mut self, ui: &mut egui::Ui, row: egui::Rect, cmds: &mut Vec<Command>) {
        let p = crate::theme::palette();
        let ctx = ui.ctx().clone();
        let plan = items::plan(row.width() / crate::dpi::k());
        let groups = items::groups();
        let starts = items::starts(&groups, &plan.collapsed);
        let scroll_id = egui::Id::new("fv_ribbon_scroll");
        // Scrolling: the arrow buttons take the row's ends, the groups run between them.
        let arrow_w = if plan.scrolls { s(24.0) } else { 0.0 };
        let view = row.shrink2(egui::vec2(arrow_w, 0.0));
        let max_off = (s(plan.total) - view.width()).max(0.0);
        let mut offset = if plan.scrolls { ctx.data(|d| d.get_temp::<f32>(scroll_id)).unwrap_or(0.0).clamp(0.0, max_off) } else { 0.0 };
        if !plan.scrolls {
            // The stored offset does not outlive the scrolling: a later narrowing starts from the left.
            ctx.data_mut(|d| d.remove::<f32>(scroll_id));
        } else if self.chrome.keytips.shown() || self.chrome.kt_open_menu {
            // The keytips (F10) and the File menu opened from the keyboard point at the File button: show it.
            offset = 0.0;
        } else if ui.rect_contains_pointer(row) && !self.ribbon_menu_open(&ctx) {
            // The wheel (vertical) and a swipe (horizontal) move the ribbon sideways; nothing else scrolls with it
            // (the lanes and panes read the wheel only under their own pointer: clearing egui's deltas is defensive).
            // Not while a menu opened from the ribbon is open: it stays where it opened.
            let d = ctx.input_mut(|i| {
                let d = i.smooth_scroll_delta;
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                i.raw_scroll_delta = egui::Vec2::ZERO;
                d
            });
            offset = (offset - if d.x != 0.0 { d.x } else { d.y }).clamp(0.0, max_off);
        }
        // The content is clipped to the row; its buttons answer only inside it.
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(row).id_salt("fv_ribbon_content"));
        cui.set_clip_rect(view.intersect(ui.clip_rect()));
        let top = row.top();
        for (i, g) in groups.iter().enumerate() {
            let left = view.left() - offset + s(starts[i]);
            if plan.collapsed[i] {
                let rect = egui::Rect::from_min_size(egui::pos2(left, top + s(items::BAND_TOP)), egui::vec2(s(items::BIG.0), s(items::BIG.1)));
                self.draw_collapsed(&mut cui, i, &groups[i], rect, cmds);
                continue;
            }
            self.draw_items(&mut cui, g, left, top + s(items::BAND_TOP), false, cmds);
            if let Some(key) = g.caption {
                let (from, to) = g.caption_span;
                if let Some((lines, font, cut)) = slot_lines(&ctx, key, "caption") {
                    let at = egui::pos2(left + s((from + to) / 2.0), top + s(items::CAPTION_Y));
                    paint_lines(cui.painter(), at, &lines, &font, p.muted);
                    if cut {
                        let r = egui::Rect::from_center_size(at, egui::vec2(s(to - from), font.size * 1.5));
                        let resp = cui.interact(r, egui::Id::new(("fv_ribbon_caption", i)), egui::Sense::hover());
                        tips::button_tip(&cui, &resp, "", &tr(key));
                    }
                }
            }
        }
        for x in items::separators(&groups, &plan.collapsed) {
            let x = (view.left() - offset + s(x)).floor() + 0.5;
            cui.painter().vline(x, egui::Rangef::new(top + s(items::SEP_Y.0), top + s(items::SEP_Y.1)), egui::Stroke::new(1.0f32, p.line));
        }
        if plan.scrolls {
            for (dir, at_left) in [(1u8, true), (2u8, false)] {
                let r = if at_left { egui::Rect::from_min_size(row.min, egui::vec2(arrow_w, row.height())) } else { egui::Rect::from_min_max(egui::pos2(row.right() - arrow_w, row.top()), row.max) };
                let more = if at_left { offset > 0.0 } else { offset < max_off };
                let resp = ui.interact(r, egui::Id::new(("fv_ribbon_arrow", dir)), if more { egui::Sense::click() } else { egui::Sense::hover() });
                let painter = ui.painter();
                painter.rect_filled(r, 0.0, p.window.gamma_multiply(0.95));
                let fill = if resp.is_pointer_button_down_on() && more { p.pressed } else if resp.hovered() && more { p.sunken } else { Color32::TRANSPARENT };
                painter.rect_filled(egui::Rect::from_center_size(r.center(), egui::vec2(arrow_w - s(4.0), s(40.0))), crate::theme::RADIUS, fill);
                chevron(painter, r.center(), s(5.0), dir, egui::Stroke::new(1.5f32, if more { p.icon } else { p.disabled() }));
                if resp.clicked() && more {
                    offset = (offset + if at_left { -s(160.0) } else { s(160.0) }).clamp(0.0, max_off);
                }
            }
            ctx.data_mut(|d| d.insert_temp(scroll_id, offset));
        }
    }
}

/// `text` from `at` (left edge, vertical centre), each letter its advance plus `spacing` em further.
fn spaced_text(painter: egui::Painter, at: egui::Pos2, text: &str, font: &egui::FontId, color: Color32, spacing: f32) {
    let mut x = at.x;
    for ch in text.chars() {
        let g = painter.layout_no_wrap(ch.to_string(), font.clone(), color);
        let w = g.size().x;
        painter.galley(egui::pos2(x, at.y - g.size().y / 2.0), g, color);
        x += w + spacing * font.size;
    }
}

/// Our emblem: two chevrons, `color` over green, across `rect`; the
/// title bar's slot shows it until the maintainer's icon arrives.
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

// ---------------- the print preview's ribbon ----------------

/// A preview button: its place in the row (design points from the ribbon's left), its icon, its label key (a big
/// button) and its function.
type PreviewItem = (f32, crate::icons::Icon, &'static str, &'static str, crate::print_ui::PreviewCmd);

impl App {
    /// The print preview's ribbon in the same one-row style: «Назад» (the preview's close) where File is, then
    /// Print, the zoom buttons and the page-count switch, the page buttons.
    fn ribbon_preview(&mut self, ui: &mut egui::Ui, row: egui::Rect) {
        use crate::print_ui::PreviewCmd as P;
        let p = crate::theme::palette();
        let ctx = ui.ctx().clone();
        let Some(pv) = self.print.preview.as_ref() else { return };
        let numpage = if pv.two { "preview-one-page" } else { "preview-two-pages" };
        let state: Vec<(P, bool)> = [P::Print, P::ZoomIn, P::ZoomOut, P::NumPage, P::Next, P::Prev, P::Close].into_iter().map(|c| (c, pv.enabled(c))).collect();
        let on = |c: P| state.iter().any(|&(k, e)| k == c && e);
        use crate::icons::Icon as I;
        let list: [PreviewItem; 7] = [
            (21.0, I::ClosePreview, "preview-back", "back", P::Close),
            (125.0, I::Print, "preview-print", "print", P::Print),
            (231.0, I::ZoomIn, "preview-zoom-in", "zoom-in", P::ZoomIn),
            (325.0, I::ZoomOut, "preview-zoom-out", "zoom-out", P::ZoomOut),
            (419.0, I::Pages, numpage, "pages", P::NumPage),
            (525.0, I::PrevPage, "preview-prev", "prev", P::Prev),
            (619.0, I::NextPage, "preview-next", "next", P::Next),
        ];
        let mut fire = None;
        let top = row.top() + s(items::BAND_TOP);
        for &(x, icon, key, tip, c) in list.iter() {
            let rect = egui::Rect::from_min_size(egui::pos2(row.left() + s(x), top), egui::vec2(s(items::BIG.0), s(items::BIG.1)));
            let enabled = on(c);
            let (resp, look) = button_base(ui, egui::Id::new(("fv_preview_btn", tip)), rect, enabled, false);
            let painter = ui.painter();
            let box_ = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + s(9.0 + 33.0)), egui::Vec2::splat(s(56.0)));
            icons::paint(painter, box_.shrink(s(6.0)), icon, if enabled { p.icon } else { p.disabled() });
            if let Some((lines, font, _)) = slot_lines(&ctx, key, "button") {
                paint_big_label(painter, rect, &lines, &font, look.ink);
            }
            tips::button_tip(ui, &resp, &tr(&format!("tip-preview-{tip}-title")), &tr(&format!("tip-preview-{tip}-desc")));
            self.geo.kt_rects.push((crate::keytips::Target::Preview(c), rect, enabled));
            if resp.clicked() && enabled {
                fire = Some(c);
            }
        }
        for x in [114.0, 219.0, 513.0] {
            let x = (row.left() + s(x)).floor() + 0.5;
            ui.painter().vline(x, egui::Rangef::new(row.top() + s(items::SEP_Y.0), row.top() + s(items::SEP_Y.1)), egui::Stroke::new(1.0f32, p.line));
        }
        if let (Some(c), Some(pv)) = (fire, self.print.preview.as_mut()) {
            pv.cmd = Some(c);
        }
    }
}

// ---------------- the window's buttons ----------------

/// A caption button's glyph, drawn as the picture has it: minimise a line, maximise a square (restore two), close a
/// cross; 1.5 pt strokes in `ink`. The glyphs follow the button's height `r.height()` like the system's (10 px in a
/// 31 px caption): the cross and the square have the half-size h/6, the restore pair h/7.5, the line is
/// h/3 wide.
fn caption_glyph(p: &egui::Painter, r: egui::Rect, k: u8, max: bool, ink: Color32) {
    let st = egui::Stroke::new(1.5f32, ink);
    let c = r.center();
    let h = r.height();
    match (k, max) {
        (0, _) => {
            let d = (h / 6.0).round();
            p.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], st);
            p.line_segment([c + egui::vec2(d, -d), c + egui::vec2(-d, d)], st);
        }
        (1, false) => {
            let d = (h / 6.0).round();
            p.rect_stroke(egui::Rect::from_center_size(c, egui::Vec2::splat(2.0 * d)), 0.0, st);
        }
        (1, true) => {
            let d = (h / 7.5).round();
            let o = (h / 30.0).round().max(1.0);
            let back = egui::Rect::from_center_size(c + egui::vec2(o, -o), egui::Vec2::splat(2.0 * d));
            let front = egui::Rect::from_center_size(c + egui::vec2(-o, o), egui::Vec2::splat(2.0 * d));
            p.line_segment([back.left_top() + egui::vec2(o * 2.0, 0.0), back.right_top()], st);
            p.line_segment([back.right_top(), back.right_bottom() - egui::vec2(0.0, o * 2.0)], st);
            p.rect_stroke(front, 0.0, st);
        }
        _ => {
            let w = (h / 6.0).round();
            p.line_segment([c + egui::vec2(-w, 0.0), c + egui::vec2(w, 0.0)], st);
        }
    }
}

/// The window's three buttons in a right-to-left row: close, maximise / restore, minimise; flat, `sunken` under the
/// pointer and a red ground under the close button as Windows draws it.
pub(crate) fn caption_buttons(ui: &mut egui::Ui) {
    let p = crate::theme::palette();
    let h = ui.available_height().max(s(22.0));
    let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    ui.spacing_mut().item_spacing.x = 0.0;
    // Drawn inactive while another window has the focus, an outside diagram window too (#423: as Windows draws it).
    let focused = ui.ctx().input(|i| i.viewport().focused.unwrap_or(true));
    for k in 0..3 {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(caption_button_w(), h), egui::Sense::click());
        let close = k == 0;
        // The maximise button also answers `WM_NCHITTEST` (the snap-layout flyout, `winframe`): the pointer over it
        // is then non-client input, the hover known from the frame's messages.
        if k == 1 {
            // Not while a modal dialog is up (the frame is disabled by it), nor where another layer (a floating
            // pane) lies over the button: Windows would take its clicks.
            let ctx = ui.ctx();
            let own = ui.layer_id();
            let covered = [r.center(), r.left_top() + egui::vec2(2.0, 2.0), r.right_top() + egui::vec2(-2.0, 2.0), r.left_bottom() + egui::vec2(2.0, -2.0), r.right_bottom() - egui::vec2(2.0, 2.0)]
                .into_iter()
                .any(|p| ctx.layer_id_at(p).is_some_and(|l| l != own));
            let live = ui.is_enabled() && !crate::winframe::modal() && !covered;
            crate::winframe::publish_max_button(live.then_some(r), ctx.pixels_per_point());
        }
        let hot = resp.hovered() || (k == 1 && crate::winframe::max_button().is_some() && crate::winframe::max_hot());
        if hot {
            ui.painter().rect_filled(r, 0.0, if close { Color32::from_rgb(196, 43, 28) } else { p.sunken });
        }
        let ink = if close && hot { Color32::WHITE } else if focused || hot { p.text } else { p.disabled() };
        caption_glyph(ui.painter(), r, k, max, ink);
        if resp.clicked() {
            ui.ctx().send_viewport_cmd(match k {
                0 => egui::ViewportCommand::Close,
                1 => egui::ViewportCommand::Maximized(!max),
                _ => egui::ViewportCommand::Minimized(true),
            });
        }
    }
}

// ---------------- keytips ----------------

impl App {
    /// This frame's keytip keys (`crate::keytips`): F10 (Alt alone never reaches the ribbon), then — while
    /// shown — Esc, Space and typed letters or digits. True when the keytips took the keyboard (no shortcuts then).
    pub fn keytips_input(&mut self, ctx: &egui::Context) -> bool {
        use crate::keytips::{Level, Outcome, Target};
        let was = self.chrome.keytips.shown();
        let (mods, keys, pressed) = ctx.input(|i| {
            let keys: Vec<egui::Key> = i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, .. } = e { Some(*key) } else { None }).collect();
            (i.modifiers, keys, i.pointer.any_pressed())
        });
        let f10 = keys.contains(&egui::Key::F10) && !mods.shift && !mods.ctrl;
        if f10 {
            self.chrome.keytips.f10();
            // The print preview has only its own ribbon: its keytips show at once.
            if self.print.preview.is_some() && self.chrome.keytips.level == Some(Level::Tabs) {
                self.chrome.keytips.level = Some(Level::Preview);
            }
        }
        // Losing the focus (a click anywhere) removes them.
        if pressed {
            self.chrome.keytips.exit();
        }
        // A letter with Alt held is a system key: it goes on to the window and never fires a keytip.
        if was && self.chrome.keytips.shown() && !f10 && !mods.alt {
            for key in keys {
                let out = match key {
                    egui::Key::Escape => self.chrome.keytips.escape(),
                    egui::Key::Space => {
                        self.chrome.keytips.exit();
                        Outcome::Exit
                    }
                    k => match k.name().chars().next().filter(|c| k.name().len() == 1 && c.is_ascii_alphanumeric()) {
                        Some(c) => {
                            let rects = &self.geo.kt_rects;
                            self.chrome.keytips.key(c, |t| rects.iter().find(|(x, ..)| *x == t).map(|r| r.2))
                        }
                        None => Outcome::None,
                    },
                };
                match out {
                    Outcome::Back => self.kt_menu(ctx, false),
                    Outcome::Activate(t) => {
                        match t {
                            Target::AppButton => self.chrome.kt_open_menu = true,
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
                            // A menu row's letter does what a click on the row does: close the menu, run its command.
                            Target::AppItem(k) => {
                                if let Some((_, true, Some(cmd), _)) = self.main_items().get(k).cloned() {
                                    self.kt_menu(ctx, false);
                                    self.dispatch(cmd);
                                }
                            }
                        }
                        break;
                    }
                    Outcome::Exit => break,
                    Outcome::None => {}
                }
            }
        }
        was || self.chrome.keytips.shown()
    }

    /// Open or close the application menu (its egui bar state).
    pub(crate) fn kt_menu(&mut self, ctx: &egui::Context, open: bool) {
        // A root shows for the button whose response id it carries (last frame's, stable while the layout is).
        let Some((bar, button, id)) = self.chrome.kt_bar else { return };
        let mut state = egui::menu::BarState::load(ctx, bar);
        let root: &mut Option<egui::menu::MenuRoot> = &mut state;
        *root = open.then(|| egui::menu::MenuRoot::new(button.left_bottom(), id));
        state.store(ctx, bar);
    }

    /// Draw the shown level's keytips on their elements: the keys upper-cased in a box the size of the larger of them
    /// and «O» plus 10 × 2, placed per element (`keytips::tip_origin`) and kept on the screen; flat in
    /// the tooltip's tokens (white, a `line` border), a disabled element's at 40 %.
    pub fn keytips_paint(&self, ctx: &egui::Context) {
        let Some(level) = self.chrome.keytips.level else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("fv_keytips")));
        let font = egui::FontId::proportional(crate::dpi::font(11.0));
        let o = painter.layout_no_wrap("O".into(), font.clone(), Color32::BLACK).size();
        for (keys, target) in crate::keytips::tips(level) {
            let Some(&(_, r, enabled)) = self.geo.kt_rects.iter().find(|(t, ..)| *t == target) else { continue };
            let ink = if enabled { crate::theme::TEXT } else { crate::theme::TEXT.gamma_multiply(0.4) };
            let g = painter.layout_no_wrap(crate::keytips::Keytips::label(&keys), font.clone(), ink);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paneid::PaneId;

    /// A button's face in each state (design §4): the pale outline at rest, `sunken` + outline under the pointer,
    /// `pressed` while pressed, `checked` + `accent` when checked; a disabled face (checked too) at 40 %.
    #[test]
    fn a_buttons_face_follows_the_design_in_each_state() {
        let p = crate::theme::palette();
        assert_eq!(face_colors(&p, FaceState::Rest, false), (Color32::TRANSPARENT, p.border));
        assert_eq!(face_colors(&p, FaceState::Hot, false), (p.sunken, p.border));
        assert_eq!(face_colors(&p, FaceState::Pressed, false), (p.pressed, p.border));
        assert_eq!(face_colors(&p, FaceState::Checked, false), (p.checked, p.accent));
        let (fill, line) = face_colors(&p, FaceState::Checked, true);
        assert_eq!((fill, line), (p.checked.gamma_multiply(0.4), p.accent.gamma_multiply(0.4)));
        assert_ne!(line, p.accent, "a checked but disabled button is faded");
    }

    /// #423 (replacing decision 5): the caption's buttons are drawn inactive whenever the main window has not the
    /// focus — an outside diagram window having it too — and active when it has it.
    #[test]
    fn the_caption_follows_the_main_windows_own_focus() {
        let ink = |focused: bool| {
            let ctx = egui::Context::default();
            let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 60.0))), ..Default::default() };
            raw.viewports.insert(egui::ViewportId::ROOT, egui::ViewportInfo { focused: Some(focused), ..Default::default() });
            let out = ctx.run(raw, |c| {
                egui::CentralPanel::default().show(c, |ui| ui.horizontal(caption_buttons));
            });
            // The maximise glyph: a 1.5-point square.
            out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.stroke.width == 1.5 => Some(r.stroke.color),
                _ => None,
            })
        };
        let p = crate::theme::palette();
        assert_eq!(ink(true), Some(p.text), "focused: active");
        assert_eq!(ink(false), Some(p.disabled()), "another window (an outside diagram window too) has the focus: inactive");
    }

    // ---- the wired ribbon (design §2) ----

    /// A window with fonts, driving whole frames of the app headlessly.
    struct Rig {
        ctx: egui::Context,
        app: App,
        size: egui::Vec2,
        t: f64,
    }

    impl Rig {
        fn new(app: App, w: f32) -> Rig {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let mut r = Rig { ctx, app, size: egui::vec2(w, 700.0), t: 0.0 };
            r.app.chrome.own_caption = true;
            r.frames(vec![vec![], vec![]]);
            r
        }

        fn frames(&mut self, batches: Vec<Vec<egui::Event>>) {
            for events in batches {
                self.t += 0.05;
                let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), time: Some(self.t), events, ..Default::default() };
                let app = &mut self.app;
                let _ = self.ctx.run(raw, |ctx| app.frame_ui(ctx));
            }
        }

        fn click(&mut self, at: egui::Pos2) -> Vec<Command> {
            FIRED.with(|f| f.borrow_mut().clear());
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frames(vec![vec![egui::Event::PointerMoved(at)], vec![ev(true)], vec![ev(false)], vec![egui::Event::PointerMoved(egui::pos2(-50.0, -50.0))], vec![]]);
            FIRED.with(|f| f.borrow().clone())
        }

        /// A touchpad tap: press and release in one frame.
        fn tap(&mut self, at: egui::Pos2) -> Vec<Command> {
            FIRED.with(|f| f.borrow_mut().clear());
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frames(vec![vec![egui::Event::PointerMoved(at)], vec![ev(true), ev(false)], vec![egui::Event::PointerMoved(egui::pos2(-50.0, -50.0))], vec![]]);
            FIRED.with(|f| f.borrow().clone())
        }

        fn rect(&self, n: u8) -> egui::Rect {
            recorded(&self.ctx, n).unwrap_or_else(|| panic!("button {n} was not drawn"))
        }
    }

    /// Item 35 (design §3.5): the field shows the scale, a click opens the menu of six scales with the current one
    /// marked, and the choice is `Command::AreaScale`.
    #[test]
    fn the_scale_drop_down_opens_a_menu_and_runs_its_command() {
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let mut rig = Rig::new(demo_app(), 1920.0);
            let key = egui::Id::new(("fv_scale_menu", false));
            let open = |rig: &Rig| rig.ctx.data(|d| d.get_temp::<crate::popmenu::PopMenu>(key)).is_some();
            assert!(!open(&rig));
            let field = rig.rect(35);
            rig.click(field.center());
            assert!(open(&rig), "a click opens the menu");
            let m = rig.ctx.data(|d| d.get_temp::<crate::popmenu::PopMenu>(key)).unwrap();
            assert_eq!(m.pos, field.left_bottom(), "under the field");
            // Down to the third row (125 %) and Enter.
            let k = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
            let mut fired = Vec::new();
            for key in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Enter] {
                rig.frames(vec![k(key), vec![]]);
                fired.extend(FIRED.with(|f| f.borrow().clone()));
            }
            assert_eq!(fired, [Command::AreaScale(125)]);
            assert!(!open(&rig), "the choice closes the menu");
            assert_eq!(App::AREA_SCALES, [75, 100, 125, 150, 175, 200]);
        });
    }

    /// The menu opened by a click on the field is first shown in the pass after the click: a second press on the
    /// field in that pass (a fast double click on a slow frame) closes it, as with an idle pass between (#156: the
    /// first-showing exemption is only for the press of the opening click, in its own pass).
    #[test]
    fn a_second_press_in_the_pass_after_the_opening_click_closes_the_scale_menu() {
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let mut rig = Rig::new(demo_app(), 1920.0);
            let key = egui::Id::new(("fv_scale_menu", false));
            let open = |rig: &Rig| rig.ctx.data(|d| d.get_temp::<crate::popmenu::PopMenu>(key)).is_some();
            let at = rig.rect(35).center();
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            rig.frames(vec![vec![egui::Event::PointerMoved(at)], vec![ev(true), ev(false)]]);
            assert!(open(&rig), "the click opens it");
            rig.frames(vec![vec![ev(true)], vec![ev(false)], vec![]]);
            assert!(!open(&rig), "the next pass's press closes it, its release does not reopen it");
        });
    }

    /// A press, a release and another press on the closed field in one pass (a fast double press) open no menu: the
    /// second press would close it at once (#438); the same events with the menu open leave it closed.
    #[test]
    fn press_release_press_in_one_frame_leaves_the_scale_menu_closed() {
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let mut rig = Rig::new(demo_app(), 1920.0);
            let key = egui::Id::new(("fv_scale_menu", false));
            let open = |rig: &Rig| rig.ctx.data(|d| d.get_temp::<crate::popmenu::PopMenu>(key)).is_some();
            let at = rig.rect(35).center();
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            rig.frames(vec![vec![egui::Event::PointerMoved(at)], vec![ev(true), ev(false), ev(true)], vec![ev(false)], vec![]]);
            assert!(!open(&rig), "press, release, press in one pass opens nothing");
            rig.click(at);
            assert!(open(&rig), "an ordinary click still opens it");
            rig.frames(vec![vec![ev(true), ev(false), ev(true)], vec![ev(false)], vec![]]);
            assert!(!open(&rig), "with the menu open the same events leave it closed");
        });
    }

    /// A second click on the field closes the menu (the press that closes it is swallowed, so its release does not
    /// reopen it); a tap or click on another button closes the menu and also runs that button, as with the File menu
    /// and the collapsed groups' popups (the press is not swallowed), whichever side of the field the button is on.
    #[test]
    fn a_second_click_or_tap_on_the_field_closes_the_menu_and_taps_elsewhere_still_fire() {
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let mut rig = Rig::new(demo_app(), 1920.0);
            let key = egui::Id::new(("fv_scale_menu", false));
            let open = |rig: &Rig| rig.ctx.data(|d| d.get_temp::<crate::popmenu::PopMenu>(key)).is_some();
            let field = rig.rect(35).center();
            rig.click(field);
            assert!(open(&rig));
            rig.click(field);
            assert!(!open(&rig), "a second click on the field closes the menu");
            rig.click(field);
            assert!(open(&rig), "and a third opens it again");
            // A tap (press and release in one frame) on the field closes the menu and does not reopen it.
            let field_tap = |rig: &mut Rig| rig.tap(field);
            field_tap(&mut rig);
            assert!(!open(&rig), "a tap closes the open menu");
            field_tap(&mut rig);
            assert!(open(&rig), "a tap opens it");
            field_tap(&mut rig);
            assert!(!open(&rig), "a second tap closes it");
            // A tap on a button left of the field runs its command, with the menu open or closed beforehand.
            let b33 = rig.rect(33).center();
            let got = rig.tap(b33);
            assert_eq!(got.len(), 1, "a tap on button 33 fires it: {got:?}");
            rig.click(field);
            assert!(open(&rig));
            let got = rig.tap(b33);
            assert!(!open(&rig) && got.len() == 1, "with the menu open the tap closes it and fires: {got:?}");
            let got = rig.tap(b33);
            assert_eq!(got.len(), 1, "the next tap fires it: {got:?}");
            // An ordinary click on it with the menu open, and a tap on item 36 (drawn after the field, so a stale
            // closing-press flag read by the other buttons would swallow it): each closes the menu and fires.
            let b36 = rig.rect(36).center();
            rig.click(field);
            assert!(open(&rig));
            let got = rig.click(b33);
            assert!(!open(&rig) && got == [Command::ZoomY(true)], "a click on 33 with the menu open closes it and fires: {got:?}");
            rig.click(field);
            assert!(open(&rig));
            let got = rig.tap(b36);
            assert!(!open(&rig) && got == [Command::ZoomY(false)], "a tap on 36 with the menu open closes it and fires: {got:?}");
            let got = rig.tap(b36);
            assert_eq!(got, [Command::ZoomY(false)], "the next tap on 36 fires it: {got:?}");
            // Closed by a click elsewhere, the next tap on the button still fires.
            rig.click(field);
            rig.click(egui::pos2(300.0, 400.0));
            assert!(!open(&rig));
            let got = rig.tap(b33);
            assert_eq!(got.len(), 1, "a tap after an outside close fires it: {got:?}");
        });
    }

    /// The menu's rows: the six scales, the radio mark on the current one only; the field shows the current value.
    #[test]
    fn the_scale_menu_marks_the_current_scale_and_the_field_shows_it() {
        use crate::popmenu::{Entry, Mark};
        let marks = |now| -> Vec<(String, bool)> {
            scale_entries(now)
                .into_iter()
                .map(|e| match e {
                    Entry::Item { label, check: Mark::Radio(on), .. } => (label, on),
                    _ => panic!("a radio item"),
                })
                .collect()
        };
        let m = marks(150);
        assert_eq!(m.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["75%", "100%", "125%", "150%", "175%", "200%"]);
        assert_eq!(m.iter().filter(|(_, on)| *on).map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["150%"]);
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let mut app = demo_app();
            app.dispatch(Command::AreaScale(175));
            let mut rig = Rig::new(app, 1920.0);
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, rig.size)), time: Some(1.0), ..Default::default() };
            let app = &mut rig.app;
            let out = rig.ctx.run(raw, |ctx| app.frame_ui(ctx));
            let texts: Vec<String> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
            assert!(texts.iter().any(|t| t == "175%"), "the field paints the live value: {texts:?}");
        });
    }

    /// The scale change keeps the top lane anchored, clamps what it must, drops open edits and drags, is stored under
    /// `View/AreaScale`, restored at start-up and never written into a `.set`.
    #[test]
    fn changing_the_scale_rescales_the_view_and_is_stored() {
        crate::dpi::with_zoom(1.0, || {
            let mut app = demo_app();
            app.persist = false;
            app.active_doc_mut().unwrap().vscroll = -200.0;
            app.drags.rename_edit = Some((0, "x".into()));
            app.drags.level_edit = Some((0, "1".into()));
            app.drags.rect_zoom = crate::app::RectZoom::Dragging { chan: 0, x: 1.0, y0: 1.0, y1: 2.0 };
            app.drags.comment_drag = Some((0, 1));
            app.drags.vizir_drag = Some(crate::lanes::VizDrag::V(0));
            app.drags.stats_drag_arm = Some((egui::Pos2::ZERO, 0.0, Vec::new()));
            app.drags.drag_scroll = Some((1, 0.0));
            app.drags.merge_drag = Some((0.0, 0.0));
            app.active_doc_mut().unwrap().vbar_pos = Some((1.0, 2.0));
            let (before, set_before) = (app.active_doc().unwrap().settings_print(), app.area_percent());
            assert_eq!(set_before, 100);
            app.dispatch(Command::AreaScale(150));
            assert_eq!((app.area_percent(), crate::dpi::zoom()), (150, 1.5));
            assert_eq!(app.active_doc().unwrap().vscroll, -300.0, "the offset follows the lanes");
            assert!(app.drags.rename_edit.is_none() && app.drags.level_edit.is_none(), "open edit boxes are cancelled");
            assert_eq!(app.drags.rect_zoom, crate::app::RectZoom::Armed, "a drag is cancelled");
            assert!(app.drags.comment_drag.is_none() && app.drags.vizir_drag.is_none() && app.drags.stats_drag_arm.is_none(), "drags are cancelled");
            assert!(app.drags.drag_scroll.is_none() && app.drags.merge_drag.is_none(), "drags are cancelled");
            assert!(app.active_doc().unwrap().vbar_pos.is_none(), "the scroll bar position is dropped");
            assert_eq!(app.store.view.get("View/AreaScale").map(String::as_str), Some("150"));
            assert_eq!(app.active_doc().unwrap().settings_print(), before, "not in a `.set`");
            assert!(!app.active_doc().unwrap().settings_print().contains("AreaScale"));
            // Start-up: the stored value is the scale; a value off the menu is ignored.
            let mut fresh = App::new();
            fresh.store.view.insert("View/AreaScale".into(), "175".into());
            fresh.apply_stored_area_scale();
            assert_eq!((fresh.area_percent(), crate::dpi::zoom()), (175, 1.75));
            fresh.store.view.insert("View/AreaScale".into(), "130".into());
            fresh.apply_stored_area_scale();
            assert_eq!(fresh.area_percent(), 100);
            // The command takes only the menu's values.
            fresh.dispatch(Command::AreaScale(130));
            assert_eq!(fresh.area_percent(), 100, "130 is not on the menu");
        });
    }

    fn demo_app() -> App {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app
    }

    /// Every button runs its command when it can act and does nothing when disabled: all of the wide layout, with an
    /// analog and a discrete lane selected (so every real function can act).
    #[test]
    fn each_button_fires_its_command_and_a_disabled_one_does_nothing() {
        let _g = i18n::isolate();
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.extend([crate::app::ChanKey::Analog(0), crate::app::ChanKey::Digital(0)]);
        let mut rig = Rig::new(app, 1920.0);
        let mut fired_buttons = 0;
        let mut off = Vec::new();
        for g in items::groups() {
            for spec in &g.items {
                // The File button opens the menu: tested apart.
                if spec.n == 1 {
                    continue;
                }
                // Hiding lanes drops the selection: select the two lanes again for each button.
                let d = rig.app.active_doc_mut().unwrap();
                d.selection.clear();
                d.selection.extend([crate::app::ChanKey::Analog(0), crate::app::ChanKey::Digital(0)]);
                rig.frames(vec![vec![]]);
                let st = rig.app.spec_state(spec);
                if !st.enabled {
                    off.push(spec.n);
                }
                let got = rig.click(rig.rect(spec.n).center());
                match &spec.act {
                    Act::Cmd(c) if st.enabled => {
                        assert_eq!(got, vec![c.clone()], "button {} ({})", spec.n, spec.tip);
                        fired_buttons += 1;
                    }
                    Act::Values if st.enabled => {
                        assert!(matches!(got.as_slice(), [Command::SetPrimaryValues(_)]), "button 13: {got:?}");
                        fired_buttons += 1;
                    }
                    // The drop-down opens its menu and fires nothing by itself.
                    Act::Scale => {
                        assert!(got.is_empty(), "the drop-down only opens its menu: {got:?}");
                        fired_buttons += 1;
                        // Close it (Escape): the next button's press would only close it.
                        let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
                        rig.frames(vec![vec![esc], vec![]]);
                    }
                    _ => assert!(got.is_empty(), "button {} ({}) is disabled or the menu: {got:?}", spec.n, spec.tip),
                }
                // A dialog a button opened is answered with Esc before the next click.
                let esc = vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
                rig.frames(vec![esc, vec![], vec![]]);
            }
        }
        // All but File and the placeholders; Undo / Redo / Save / Paste join once the earlier clicks made something to
        // undo, copied lanes or (not here) a file.
        // Off: Undo / Redo (nothing to undo yet) and the seven placeholders; every other button but File fired.
        assert_eq!(off, vec![2, 3, 17, 23, 29, 32, 41, 42], "exactly these are disabled");
        assert_eq!(fired_buttons + off.len(), 42 - 1, "every other button fired");
    }

    /// The not-yet-built buttons never act and say so in their tooltip key; the ones that cannot act with no record
    /// open (design §2) are off, File and the diagram panes stay on.
    #[test]
    fn disabled_and_no_record_states_follow_the_design() {
        let _g = i18n::isolate();
        let app = App::new();
        let groups = items::groups();
        let spec = |n: u8| groups.iter().flat_map(|g| g.items.iter()).find(|s| s.n == n).unwrap().clone();
        for n in [17, 23, 29, 32, 41, 42] {
            assert!(!app.spec_state(&spec(n)).enabled, "{n} is a placeholder");
        }
        let on: Vec<u8> = groups.iter().flat_map(|g| g.items.iter()).filter(|s| app.spec_state(s).enabled).map(|s| s.n).collect();
        assert_eq!(on, [1, 5, 6, 7, 8, 35], "with no record: File, the panes and the scale (a program setting)");
        // With the demo record: -A / -C and -D can act, the value modes and the flags need an analog selection.
        let mut app = demo_app();
        let on = |app: &App, n: u8| app.spec_state(&spec(n)).enabled;
        assert!(on(&app, 10) && on(&app, 11) && on(&app, 12) && on(&app, 13) && on(&app, 14) && on(&app, 38));
        assert!(!on(&app, 15) && !on(&app, 16) && !on(&app, 21) && !on(&app, 22), "no analog selection");
        app.active_doc_mut().unwrap().selection.insert(crate::app::ChanKey::Analog(0));
        assert!(on(&app, 15) && on(&app, 16) && on(&app, 21) && on(&app, 22), "an analog selection");
        // Without discrete lanes -D is off; without analog lanes -A and -C are.
        let d = app.active_doc_mut().unwrap();
        d.osc.digital.clear();
        assert!(!on(&app, 11), "no discrete lanes");
        let d = app.active_doc_mut().unwrap();
        d.chans.clear();
        d.osc.analog.clear();
        assert!(!on(&app, 10) && !on(&app, 12), "no analog lanes");
    }

    /// The checked states follow the model: a toggle's face is the `checked` fill while its function is on, and the
    /// click turns it on and off.
    #[test]
    fn toggles_show_the_model_checked() {
        let _g = i18n::isolate();
        let p = crate::theme::palette();
        let spec = |n: u8| items::groups().iter().flat_map(|g| g.items.iter()).find(|s| s.n == n).cloned().unwrap();
        let mut rig = Rig::new(demo_app(), 1920.0);
        let before = rig.app.spec_state(&spec(24)).checked;
        assert_eq!(before, rig.app.active_doc().unwrap().v_shown[0]);
        rig.click(rig.rect(24).center());
        let after = rig.app.spec_state(&spec(24)).checked;
        assert_ne!(before, after, "the click toggled the visor and its button");
        assert_eq!(after, rig.app.active_doc().unwrap().v_shown[0]);
        // The same through the paint: the face's fill in a rendered frame is `checked` exactly while it is on.
        for on in [false, true] {
            let mut app = demo_app();
            app.chrome.own_caption = true;
            if on {
                app.dispatch(Command::ToggleVizir(0));
            }
            let want = app.is_checked(&Command::ToggleVizir(0));
            let c = crate::raster::render_input(egui::vec2(1920.0, 400.0), 1.0, Some(&crate::app_fonts()), vec![vec![]; 3], |ctx| app.frame_ui(ctx));
            let r = button_rect(24);
            let px = c.px[(r.center().y as usize) * c.w + (r.left() as usize + 3)];
            let checked = px == [p.checked.r(), p.checked.g(), p.checked.b()];
            assert_eq!(checked, want, "visor 1 {on}: pixel {px:?}");
        }
        // A pane button is checked while its pane shows.
        assert_eq!(rig.app.spec_state(&spec(5)).checked, rig.app.pane_checked(crate::app::Pane::Vector));
    }

    /// A checked button changes only its fill and outline (maintainer, 2026-12-10): its label and icon keep the
    /// colours they have at rest.
    #[test]
    fn a_checked_button_keeps_its_label_and_icon_colours() {
        let p = crate::theme::palette();
        let ctx = egui::Context::default();
        let mut looks = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(40.0, 40.0));
                for (n, checked) in [(1, false), (2, true)] {
                    let (_, look) = button_base(ui, egui::Id::new(n), rect, true, checked);
                    looks.push(look);
                }
            });
        });
        assert_eq!(looks[0].ink, looks[1].ink);
        assert_eq!(looks[1].ink, p.text);
        assert_eq!(icon_colors(&looks[0]).icon, icon_colors(&looks[1]).icon);
        assert_ne!(icon_colors(&looks[1]).icon, p.accent);
        assert_ne!(looks[0].bg, looks[1].bg, "only the fill differs");
    }

    /// The wide layout's button `n` as a rect in a 1920-wide window (own title bar): from the drawing's numbers.
    fn button_rect(n: u8) -> egui::Rect {
        let groups = items::groups();
        let starts = items::starts(&groups, &[false; 5]);
        for (g, x) in groups.iter().zip(starts) {
            if let Some(s) = g.items.iter().find(|s| s.n == n) {
                return egui::Rect::from_min_size(egui::pos2(x + s.x, caption_h() + 1.0 + items::BAND_TOP + s.y), egui::vec2(s.w, s.h));
            }
        }
        panic!("no button {n}");
    }

    /// Button 13 flips from a click anywhere on it, and shows the other label on the knob.
    #[test]
    fn the_slider_flips_from_a_click_anywhere() {
        let _g = i18n::isolate();
        let mut rig = Rig::new(demo_app(), 1920.0);
        let r = rig.rect(13);
        assert_eq!((r.width(), r.height()), (28.0, 61.0));
        for at in [r.center_top() + egui::vec2(0.0, 4.0), r.center(), r.center_bottom() - egui::vec2(0.0, 4.0)] {
            let before = rig.app.active_doc().unwrap().primary_shown();
            let got = rig.click(at);
            assert_eq!(got, vec![Command::SetPrimaryValues(before != Some(true))], "a click at {at:?}");
        }
        // Two states, whatever the first.
        let now = rig.app.active_doc().unwrap().primary_shown();
        assert!(now.is_some());
    }

    /// The narrow steps at given windows (design §1, the maintainer's decisions of 2026-12-11): nothing while the full
    /// ribbon fits; then Diagrams alone becomes a drop-down; then the ribbon scrolls (Editing never collapses). No big
    /// button ever shrinks. At 100 % and at 165 % (window widths are device pixels).
    #[test]
    fn the_narrow_window_steps_draw_as_planned() {
        let _g = i18n::isolate();
        let w = items::groups();
        let diag = [false, true, false, false, false];
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            let k = crate::dpi::k();
            let px = |pt: f32| pt * k;
            let top = caption_h() + s(1.0);
            let big = |r: &Rig, n: u8| (r.rect(n).width(), r.rect(n).height()) == (s(82.0), s(95.0));
            let full = Rig::new(demo_app(), px(items::total_width(&w, &[false; 5])).ceil());
            assert!(big(&full, 5) && big(&full, 9) && big(&full, 38), "{dpi}: the full ribbon fits: nothing changes");
            // Step 1: Diagrams one drop-down, Channels and Create still big.
            let s1 = Rig::new(demo_app(), px(items::total_width(&w, &[false; 5]) - 1.0).floor());
            assert!(recorded(&s1.ctx, 5).is_none() && recorded(&s1.ctx, 8).is_none(), "{dpi}: Diagrams collapsed");
            assert!(big(&s1, 9) && big(&s1, 38) && big(&s1, 1), "{dpi}: Channels / Create stay big");
            // Step 2: the ribbon scrolls; nothing shrinks, Editing stays expanded with its big Create.
            let mut s3 = Rig::new(demo_app(), px(items::total_width(&w, &diag) - 1.0).floor());
            assert!(items::plan(items::total_width(&w, &diag) - 1.0).scrolls);
            assert!(big(&s3, 9) && big(&s3, 38) && big(&s3, 1) && big(&s3, 42), "{dpi}: the big buttons stay big while scrolling");
            assert!(recorded(&s3.ctx, 5).is_none(), "{dpi}: Diagrams still a drop-down");
            let before = s3.rect(24).left();
            let wpx = s3.size.x;
            s3.click(egui::pos2(wpx - s(12.0), top + s(70.0)));
            assert!(s3.rect(24).left() < before, "{dpi}: scrolled: {before} -> {}", s3.rect(24).left());
        }
        crate::dpi::set(96);
    }

    /// A 1500 px window at 158 dpi (about 911 pt): big «Channels» and «Create», and the ribbon scrolls; a wheel over
    /// it (vertical, or a horizontal swipe) moves it sideways in both directions and stops at both ends, and the
    /// arrows still work.
    #[test]
    fn the_wheel_scrolls_a_narrow_ribbon_and_stops_at_both_ends() {
        let _g = i18n::isolate();
        crate::dpi::set(158);
        let mut rig = Rig::new(demo_app(), 1500.0);
        let big = |r: &Rig, n: u8| (r.rect(n).width(), r.rect(n).height()) == (s(82.0), s(95.0));
        assert!(big(&rig, 9) && big(&rig, 38), "Channels and Create are big");
        assert!(items::plan(1500.0 / crate::dpi::k()).scrolls);
        let over = egui::pos2(700.0, caption_h() + s(1.0) + s(70.0));
        let wheel = |rig: &mut Rig, d: egui::Vec2| {
            let ev = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: d, modifiers: Default::default() };
            rig.frames(vec![vec![egui::Event::PointerMoved(over)], vec![ev], vec![], vec![], vec![], vec![]]);
        };
        let x0 = rig.rect(24).left();
        wheel(&mut rig, egui::vec2(0.0, -120.0));
        let x1 = rig.rect(24).left();
        assert!(x1 < x0, "a vertical wheel scrolls sideways: {x0} -> {x1}");
        wheel(&mut rig, egui::vec2(60.0, 0.0));
        assert!(rig.rect(24).left() > x1, "a horizontal swipe scrolls too");
        // Back to the start and no further.
        for _ in 0..30 {
            wheel(&mut rig, egui::vec2(0.0, 400.0));
        }
        assert_eq!(rig.rect(24).left(), x0, "stops at the left end");
        // To the end and no further.
        for _ in 0..60 {
            wheel(&mut rig, egui::vec2(0.0, -400.0));
        }
        let end = rig.rect(24).left();
        wheel(&mut rig, egui::vec2(0.0, -400.0));
        assert_eq!(rig.rect(24).left(), end, "stops at the right end");
        assert!(end < x0);
        // The arrow still works: the left one moves back.
        let top = caption_h() + s(1.0);
        rig.click(egui::pos2(s(12.0), top + s(70.0)));
        assert!(rig.rect(24).left() > end, "the left arrow scrolls back");
        crate::dpi::set(96);
    }

    /// The stored scroll offset does not outlive the scrolling: widen the window, narrow it again, and the ribbon starts
    /// from the left.
    #[test]
    fn a_ribbon_that_stopped_scrolling_starts_from_the_left_next_time() {
        let _g = i18n::isolate();
        crate::dpi::set(158);
        let mut rig = Rig::new(demo_app(), 1500.0);
        let over = egui::pos2(700.0, caption_h() + s(1.0) + s(70.0));
        let x0 = rig.rect(1).left();
        let ev = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -400.0), modifiers: Default::default() };
        rig.frames(vec![vec![egui::Event::PointerMoved(over)], vec![ev], vec![], vec![]]);
        assert!(rig.rect(1).left() < x0);
        rig.size.x = 2400.0;
        rig.frames(vec![vec![egui::Event::PointerMoved(egui::pos2(-50.0, -50.0))], vec![], vec![]]);
        rig.size.x = 1500.0;
        rig.frames(vec![vec![], vec![], vec![]]);
        assert_eq!(rig.rect(1).left(), x0, "back from the left");
        crate::dpi::set(96);
    }

    /// The wheel over a scrolling ribbon changes neither the lanes' first sample nor their vertical scroll.
    #[test]
    fn a_wheel_over_the_ribbon_leaves_the_lanes_alone() {
        let _g = i18n::isolate();
        crate::dpi::set(158);
        let mut rig = Rig::new(demo_app(), 1500.0);
        {
            let d = rig.app.active_doc_mut().unwrap();
            d.first = 7;
            d.vscroll = 12.0;
        }
        rig.frames(vec![vec![], vec![]]);
        let (first, vscroll) = {
            let d = rig.app.active_doc().unwrap();
            (d.first, d.vscroll)
        };
        assert_eq!(first, 7);
        let over = egui::pos2(700.0, caption_h() + s(1.0) + s(70.0));
        let x0 = rig.rect(24).left();
        for d in [egui::vec2(0.0, -120.0), egui::vec2(-80.0, 0.0)] {
            let ev = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: d, modifiers: Default::default() };
            rig.frames(vec![vec![egui::Event::PointerMoved(over)], vec![ev], vec![], vec![]]);
        }
        assert!(rig.rect(24).left() < x0, "the ribbon scrolled");
        let d = rig.app.active_doc().unwrap();
        assert_eq!((d.first, d.vscroll), (first, vscroll), "the lanes did not move");
        crate::dpi::set(96);
    }

    /// While a menu opened from the ribbon is open (the scale menu), the wheel does not scroll the ribbon.
    #[test]
    fn the_wheel_does_not_scroll_the_ribbon_under_an_open_menu() {
        let _g = i18n::isolate();
        crate::dpi::set(158);
        let mut rig = Rig::new(demo_app(), 1500.0);
        let over = egui::pos2(700.0, caption_h() + s(1.0) + s(70.0));
        let wheel = |rig: &mut Rig| {
            let ev = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -120.0), modifiers: Default::default() };
            rig.frames(vec![vec![egui::Event::PointerMoved(over)], vec![ev], vec![], vec![]]);
        };
        rig.click(rig.rect(35).center());
        let key = egui::Id::new(("fv_scale_menu", false));
        assert!(rig.ctx.data(|d| d.get_temp::<crate::popmenu::PopMenu>(key)).is_some(), "the scale menu is open");
        let x0 = rig.rect(24).left();
        wheel(&mut rig);
        assert_eq!(rig.rect(24).left(), x0, "an open menu keeps the ribbon still");
        crate::dpi::set(96);
    }

    /// The keytips (F10) and the File menu opened by the keyboard show the File button: the ribbon goes back to its start.
    #[test]
    fn the_keytips_scroll_the_ribbon_to_the_file_button() {
        let _g = i18n::isolate();
        crate::dpi::set(158);
        let mut rig = Rig::new(demo_app(), 1500.0);
        let over = egui::pos2(700.0, caption_h() + s(1.0) + s(70.0));
        let x0 = rig.rect(1).left();
        let ev = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -400.0), modifiers: Default::default() };
        rig.frames(vec![vec![egui::Event::PointerMoved(over)], vec![ev], vec![], vec![]]);
        assert!(rig.rect(1).left() < x0, "scrolled away from File");
        let f10 = |pressed| egui::Event::Key { key: egui::Key::F10, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        rig.frames(vec![vec![f10(true), f10(false)], vec![], vec![]]);
        assert!(rig.app.chrome.keytips.shown());
        assert_eq!(rig.rect(1).left(), x0, "F10 shows the File button");
        crate::dpi::set(96);
    }

    /// A 2178 px window at 165 %: the full ribbon (1335 pt = 2197 px at 158 dpi) does not fit, so Diagrams is one drop-down and
    /// Channels and Create are big.
    #[test]
    fn a_2178_window_at_165_percent_keeps_the_big_buttons() {
        let _g = i18n::isolate();
        crate::dpi::set(158);
        let rig = Rig::new(demo_app(), 2178.0);
        assert!(recorded(&rig.ctx, 5).is_none(), "Diagrams is a drop-down");
        for n in [9, 38] {
            assert_eq!((rig.rect(n).width(), rig.rect(n).height()), (s(82.0), s(95.0)), "button {n} big");
        }
        crate::dpi::set(96);
    }

    /// A collapsed group opens its buttons in a popup under the drop-down.
    #[test]
    fn a_collapsed_group_opens_its_buttons() {
        let _g = i18n::isolate();
        let w = items::total_width(&items::groups(), &[false; 5]) - 1.0;
        let mut rig = Rig::new(demo_app(), w);
        assert!(recorded(&rig.ctx, 5).is_none());
        // The Diagrams drop-down: its place from the plan.
        let groups = items::groups();
        let collapsed = [false, true, false, false, false];
        let starts = items::starts(&groups, &collapsed);
        rig.click(egui::pos2(starts[1] + 41.0, caption_h() + 1.0 + items::BAND_TOP + 47.0));
        assert!(recorded(&rig.ctx, 5).is_some() && recorded(&rig.ctx, 8).is_some(), "the popup shows the group's buttons");
        // The popup's button works: it toggles its pane.
        let got = rig.click(rig.rect(5).center());
        assert_eq!(got, vec![Command::DiagramButton(crate::app::Pane::Vector)]);
    }

    /// The program's title row: «CASTOR» only, our window buttons, and none of it with the system's title bar.
    #[test]
    fn the_title_row_is_drawn_only_with_our_caption() {
        let _g = i18n::isolate();
        for own in [true, false] {
            let mut app = demo_app();
            app.chrome.own_caption = own;
            let c = crate::raster::render_input(egui::vec2(1000.0, 300.0), 1.0, Some(&crate::app_fonts()), vec![vec![]; 3], |ctx| app.frame_ui(ctx));
            // The separator under the title: a row of `line` pixels under the caption, none there without it.
            let line = [crate::theme::LINE.r(), crate::theme::LINE.g(), crate::theme::LINE.b()];
            let row_is_line = |y: usize| (700..900).all(|x| c.px[y * c.w + x] == line);
            let cap = system_caption_px(96) as usize;
            assert_eq!(row_is_line(cap), own, "own caption {own}");
            assert_eq!(caption_h(), if own { cap as f32 } else { 0.0 });
        }
        set_title_row(true);
    }

    /// The title bar is the system's caption height at the DPI (design decision of 2026-12-11), its buttons 1.5 times
    /// that wide, and the caption's areas (drag, buttons) lie inside it.
    #[test]
    fn the_title_bar_has_the_system_caption_height() {
        let _g = i18n::isolate();
        set_title_row(true);
        for d in [96u32, 120, 158] {
            crate::dpi::set(d);
            #[cfg(windows)]
            {
                use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
                use windows_sys::Win32::UI::WindowsAndMessaging::{SM_CXPADDEDBORDER, SM_CYCAPTION, SM_CYSIZEFRAME};
                let want = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, d) + GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) };
                assert_eq!(caption_h(), want as f32, "{d} dpi");
            }
            assert!(caption_h() > 0.0 && (caption_h() - 32.0 * d as f32 / 96.0).abs() <= 0.1 * 32.0 * d as f32 / 96.0 + 2.0, "{d} dpi: {}", caption_h());
            assert_eq!(caption_button_w(), (caption_h() * 1.5).round());
            // The window's three buttons and the drag area share the row.
            let mut app = demo_app();
            app.chrome.own_caption = true;
            let c = crate::raster::render_input(egui::vec2(1000.0, 300.0), 1.0, Some(&crate::app_fonts()), vec![vec![]; 3], |ctx| app.frame_ui(ctx));
            assert!(c.w > 0);
            let r = crate::winframe::max_button().expect("published");
            assert_eq!((r[1], r[3]), (0, caption_h() as i32), "{d} dpi: the maximise button spans the caption");
        }
        crate::dpi::set(96);
    }

    /// The window's buttons' glyphs follow the caption height: their ink stays within 0.4 h of the button's height and
    /// is not tiny (at least 0.2 h), for the cross, the square, the restore pair and the line, at 96 / 120 / 158 dpi.
    #[test]
    fn the_caption_glyphs_scale_with_the_row() {
        let _g = i18n::isolate();
        for d in [96u32, 120, 158] {
            crate::dpi::set(d);
            let (h, w) = (system_caption_px(d), caption_button_w());
            for (k, max) in [(0u8, false), (1, false), (1, true), (2, false)] {
                let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(w, h));
                let c = crate::raster::render_input(egui::vec2(120.0, 120.0), 1.0, Some(&crate::app_fonts()), vec![vec![]; 3], |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| caption_glyph(ui.painter(), rect, k, max, Color32::BLACK));
                });
                let ink: Vec<(usize, usize)> = (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).filter(|&(x, y)| c.px[y * c.w + x] != [255, 255, 255]).collect();
                let (x0, x1) = (ink.iter().map(|p| p.0).min().unwrap(), ink.iter().map(|p| p.0).max().unwrap() + 1);
                let (y0, y1) = (ink.iter().map(|p| p.1).min().unwrap(), ink.iter().map(|p| p.1).max().unwrap() + 1);
                let (iw, ih) = ((x1 - x0) as f32, (y1 - y0) as f32);
                assert!(iw.max(ih) <= 0.4 * h + 2.0 && iw.max(ih) >= 0.2 * h, "{d} dpi glyph {k}/{max}: ink {iw} x {ih} in a {w} x {h} button");
            }
        }
        crate::dpi::set(96);
    }

    /// The sizes scale with the chrome DPI: at 150 % the ribbon is 1.5 times taller and the big button 123 wide.
    #[test]
    fn the_ribbon_scales_with_the_chrome() {
        let _g = i18n::isolate();
        crate::dpi::set(144);
        let rig = Rig::new(demo_app(), 3000.0);
        assert_eq!((rig.rect(5).width(), rig.rect(5).height()), (123.0, 143.0));
        assert_eq!(total_h(), caption_h() + 2.0 * s(1.0) + s(RIBBON_H));
        crate::dpi::set(96);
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
        let p = crate::theme::palette();
        let body = p.window;
        assert!((lum(p.text) - lum(body)).abs() > 60.0, "enabled");
        assert!((lum(over(p.disabled(), body)) - lum(body)).abs() > 25.0, "disabled");
        assert!((lum(p.text) - lum(over(p.checked, body))).abs() > 60.0, "selected");
    }

    /// The two-line labels of the print-preview ribbon's big buttons lie inside their buttons, glyph boxes and all, in
    /// both languages at every DPI step (the slot test only checks the width).
    #[test]
    fn preview_labels_stay_inside_their_buttons() {
        let _g = i18n::isolate();
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let keys = ["preview-back", "preview-print", "preview-zoom-in", "preview-zoom-out", "preview-one-page", "preview-two-pages", "preview-prev", "preview-next"];
        let mut two_lines = 0;
        for lang in ["uk", "en"] {
            assert!(i18n::set_language(lang));
            for dpi in [96, 120, 144, 158, 192] {
                crate::dpi::set(dpi);
                let (w, h) = (s(items::BIG.0), s(items::BIG.1));
                for key in keys {
                    let (lines, font, _) = slot_lines(&ctx, key, "button").unwrap();
                    two_lines += usize::from(lines.len() > 1);
                    for (l, y) in lines.iter().zip(label_centres(0.0, lines.len(), font.size)) {
                        let g = ctx.fonts(|f| f.layout_no_wrap(l.clone(), font.clone(), Color32::BLACK).size());
                        assert!(y - g.y / 2.0 >= 0.0 && y + g.y / 2.0 <= h - 1.0, "{lang} {dpi} dpi {key}: line {l:?} spans {}..{} of {h}", y - g.y / 2.0, y + g.y / 2.0);
                        assert!(g.x <= w, "{lang} {dpi} dpi {key}: {l:?} is {} wide in {w}", g.x);
                    }
                }
            }
        }
        crate::dpi::set(96);
        assert!(two_lines > 0, "the keys do have two-line labels");
    }

    // ---- the diagram buttons (#426: no toggle, no ▾) ----

    use crate::app::Pane;

    /// The diagrams of `kind` that show, by number.
    fn shown_of(app: &App, kind: Pane) -> Vec<u32> {
        app.pane_ids(kind).into_iter().filter(|&p| app.panes.visible(p)).map(|p| p.n).collect()
    }

    /// #426: a click on a diagram button shows the type's first diagram when none of the type shows; every further
    /// click adds a new copy (a tab beside the first, shown and in front, numbered in its name) — in both languages.
    #[test]
    fn a_diagram_button_shows_the_first_diagram_then_adds_copies() {
        for (lang, names) in [("uk", ["Векторна діаграма", "Векторна діаграма 2", "Векторна діаграма 3"]), ("en", ["Vector diagram", "Vector diagram 2", "Vector diagram 3"])] {
            let _g = i18n::isolate();
            assert!(i18n::set_language(lang));
            crate::dpi::with_zoom(1.0, || {
                let mut rig = Rig::new(demo_app(), 1920.0);
                rig.app.dispatch(Command::HidePane(PaneId::VECTOR));
                assert!(!rig.app.pane_checked(Pane::Vector));
                let got = rig.click(rig.rect(5).center());
                assert_eq!(got, [Command::DiagramButton(Pane::Vector)], "{lang}");
                assert_eq!(rig.app.pane_ids(Pane::Vector), [PaneId::VECTOR], "{lang}: the first diagram shows, no copy");
                assert!(rig.app.panes.visible(PaneId::VECTOR) && rig.app.panes.active == PaneId::VECTOR);
                for (n, name) in [(1u32, names[1]), (2, names[2])] {
                    rig.click(rig.rect(5).center());
                    let copy = PaneId { kind: Pane::Vector, n };
                    assert_eq!(rig.app.pane_ids(Pane::Vector).len(), n as usize + 1, "{lang}: one more");
                    assert!(rig.app.panes.visible(copy) && rig.app.panes.active == copy, "{lang}: shown and in front");
                    assert_eq!(rig.app.dock.docks.host(copy), rig.app.dock.docks.host(PaneId::VECTOR), "{lang}: a tab of the type's group");
                    assert_eq!(crate::views::pane_name(copy), name);
                }
                assert_eq!(crate::views::pane_name(PaneId::VECTOR), names[0]);
                assert_eq!(shown_of(&rig.app, Pane::Vector), [0, 1, 2], "{lang}: nothing was hidden by the clicks");
                // The other types are untouched.
                assert_eq!(rig.app.pane_ids(Pane::Circle), [PaneId::CIRCLE]);
            });
        }
    }

    /// #426: the button's look is on while any diagram of the type shows and a click never hides anything; with
    /// none shown it is off, and a click shows the type's diagram rather than adding one.
    #[test]
    fn the_button_is_on_while_any_diagram_of_the_type_shows() {
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let mut rig = Rig::new(demo_app(), 1920.0);
            let checked = |rig: &Rig| rig.app.spec_state(&items::groups()[1].items[0]).checked;
            assert!(checked(&rig));
            rig.click(rig.rect(5).center());
            assert!(checked(&rig), "a click does not turn it off");
            assert_eq!(shown_of(&rig.app, Pane::Vector), [0, 1]);
            // №1 closed: №2 is №1 now and keeps it on.
            rig.app.remove_diagram(PaneId::VECTOR);
            assert_eq!(shown_of(&rig.app, Pane::Vector), [0]);
            assert!(checked(&rig), "the other diagram keeps it on");
            // The last one closes by hiding (the type's only diagram stays, hidden).
            rig.app.dispatch(Command::HidePane(PaneId::VECTOR));
            assert!(!checked(&rig), "none shown: off");
            rig.click(rig.rect(5).center());
            assert_eq!(shown_of(&rig.app, Pane::Vector), [0], "the diagram again, no new one");
            assert_eq!(rig.app.pane_ids(Pane::Vector).len(), 1);
            assert!(checked(&rig));
        });
    }

    /// Review of #426, Important 1: in an auto-hidden group (the button never checks there) a click still adds a
    /// diagram while one of the type is shown, and slides the group out; with none shown it shows the type's diagram
    /// and slides the group out with it.
    #[test]
    fn the_button_works_for_an_auto_hidden_group() {
        let _g = i18n::isolate();
        let mut app = demo_app();
        let host = app.dock.docks.host(PaneId::VECTOR);
        app.dock.docks[host].pin();
        assert!(app.dock.docks[host].auto_hidden() && !app.pane_checked(Pane::Vector), "pinned: the look is off");
        for n in 2..=4 {
            app.dispatch(Command::DiagramButton(Pane::Vector));
            assert_eq!(app.pane_ids(Pane::Vector).len(), n, "a click adds one");
        }
        assert!(app.dock.docks[app.dock.docks.host(PaneId::VECTOR)].show_requested(), "the group slides out");
        assert_eq!(shown_of(&app, Pane::Vector), [0, 1, 2, 3]);
        // None shown: the click shows the diagram and slides the group out.
        let mut app = demo_app();
        let host = app.dock.docks.host(PaneId::VECTOR);
        app.dock.docks[host].pin();
        app.dispatch(Command::HidePane(PaneId::VECTOR));
        app.dock.docks[host].hide();
        app.dispatch(Command::DiagramButton(Pane::Vector));
        assert_eq!(shown_of(&app, Pane::Vector), [0]);
        assert_eq!(app.pane_ids(Pane::Vector).len(), 1, "shown, not added");
        assert!(app.dock.docks[host].show_requested() && app.panes.active == PaneId::VECTOR);
    }

    /// #426: no ▾ under the diagram buttons: the button is the whole control, a click just under it does nothing.
    #[test]
    fn there_is_no_arrow_under_a_diagram_button() {
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let mut rig = Rig::new(demo_app(), 1920.0);
            for n in [5u8, 6, 7, 8] {
                let r = rig.rect(n);
                assert_eq!(r.height(), s(items::BIG.1), "button {n}");
                let got = rig.click(egui::pos2(r.center().x, r.bottom() + s(4.0)));
                assert!(got.is_empty(), "button {n}: nothing under it, got {got:?}");
            }
            assert_eq!(rig.app.pane_ids(Pane::Vector).len(), 1);
            assert!(rig.ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(("fv_ribbon_more", 0u8)))).is_none());
        });
    }

    /// #426: the copy a button adds is clean — the program's default options, view and characteristics, no channel
    /// chosen for any record, the visors followed — whatever the first diagram has been set to.
    #[test]
    fn a_new_copy_is_clean_not_a_copy_of_the_first() {
        let _g = i18n::isolate();
        for kind in [Pane::Vector, Pane::Circle, Pane::Differential, Pane::Frequency] {
            let mut app = demo_app();
            let first = PaneId::first(kind);
            // The first diagram, set up away from every default.
            {
                let i = &mut app.insts[first];
                i.opts.vec_radians = true;
                i.opts.vec_direction_only = true;
                i.opts.circle_readout = 2;
                i.opts.circle_between_cursors = true;
                i.opts.diff_between = true;
                i.opts.freq_periods = 3;
                i.opts.freq_percent = false;
                i.view.z = 2.5;
                i.visor = crate::diaginst::VisorChoice::One(2);
            }
            let d = app.active_doc_mut().unwrap();
            d.chans.iter_mut().for_each(|c| (c.on_vector, c.on_freq, c.on_circle) = (true, true, true));
            let copy = app.add_copy(kind);
            let (a, b) = (&app.insts[first], &app.insts[copy]);
            assert_eq!(b.opts, crate::diaginst::DiagOpts::default(), "{kind:?}: default options");
            assert_eq!(b.view, crate::diagram::PlaneView { initial_pending: kind == Pane::Differential, ..Default::default() }, "{kind:?}: default view");
            assert_eq!(b.visor, crate::diaginst::VisorChoice::Follow, "{kind:?}");
            assert_ne!(a.opts, b.opts, "{kind:?}: the first was changed");
            assert_eq!(b.chars.as_ref().map(|c| (c.block_idx, c.chars.len(), c.selected_char)), a.chars.as_ref().map(|_| (0, 0, None)), "{kind:?}: «Немає» and no state");
            let shown = app.shown(copy).unwrap();
            let d = app.active_doc().unwrap();
            assert!(d.chans.len() > 1);
            assert!((0..d.osc.analog.len()).all(|i| !shown.analog(i)), "{kind:?}: no channel chosen");
            assert!((0..d.computed.len()).all(|j| !shown.computed(j)));
            assert!(shown.rx_pairs().is_empty() && shown.dif_pairs().is_empty(), "{kind:?}: no pairs");
            // A record the copy has no choice for yet is clean for it too.
            app.insts[copy].chans.clear();
            let shown = app.shown(copy).unwrap();
            let d = app.active_doc().unwrap();
            assert!((0..d.osc.analog.len()).all(|i| !shown.analog(i)) && (0..d.computed.len()).all(|j| !shown.computed(j)), "{kind:?}: no entry, nothing shown");
            let first_shown = app.shown(first).unwrap();
            assert!(kind == Pane::Differential || (0..d.osc.analog.len()).any(|i| first_shown.analog(i)), "{kind:?}: the first still shows the record's");
        }
    }

    /// #426 (further answers): the numbers of a type are always 1…N. A new diagram takes N + 1; a closed one's
    /// later diagrams move down one number, and their names follow («… 3» is «… 2» now).
    #[test]
    fn numbers_are_always_one_to_n() {
        for (lang, n2, n3, n4) in [("uk", "Кругова діаграма 2", "Кругова діаграма 3", "Кругова діаграма 4"), ("en", "Circle diagram 2", "Circle diagram 3", "Circle diagram 4")] {
            let _g = i18n::isolate();
            assert!(i18n::set_language(lang));
            let mut app = demo_app();
            let nums = |app: &App| app.pane_ids(Pane::Circle).iter().map(|p| p.n).collect::<Vec<_>>();
            let uids = |app: &App| app.pane_ids(Pane::Circle).iter().map(|&p| app.insts[p].uid).collect::<Vec<_>>();
            // The demo shows the circle diagram: each click adds one.
            for _ in 0..2 {
                app.dispatch(Command::DiagramButton(Pane::Circle));
            }
            assert_eq!(nums(&app), [0, 1, 2], "{lang}");
            let [two, three] = [PaneId { kind: Pane::Circle, n: 1 }, PaneId { kind: Pane::Circle, n: 2 }];
            assert_eq!([crate::views::pane_name(two), crate::views::pane_name(three)], [n2, n3]);
            let [u1, _, u3] = uids(&app)[..] else { panic!() };
            app.dispatch(Command::RemoveDiagram(two));
            assert_eq!(nums(&app), [0, 1], "{lang}: no gap");
            assert_eq!(uids(&app), [u1, u3], "{lang}: «… 3» is «… 2» now");
            app.dispatch(Command::DiagramButton(Pane::Circle));
            assert_eq!(nums(&app), [0, 1, 2], "{lang}: N + 1");
            assert_ne!(uids(&app)[2], u3, "{lang}: a new diagram");
            app.dispatch(Command::DiagramButton(Pane::Circle));
            assert_eq!(crate::views::pane_name(PaneId { kind: Pane::Circle, n: 3 }), n4);
            // №1 closed: every other one moves down.
            let before = uids(&app);
            app.dispatch(Command::RemoveDiagram(PaneId::CIRCLE));
            assert_eq!((nums(&app), uids(&app)), (vec![0, 1, 2], before[1..].to_vec()), "{lang}");
            // Another type has its own numbers.
            app.dispatch(Command::DiagramButton(Pane::Frequency));
            assert_eq!(app.pane_ids(Pane::Frequency).iter().map(|p| p.n).collect::<Vec<_>>(), [0, 1]);
            // The type's only diagram never goes.
            app.dispatch(Command::RemoveDiagram(PaneId::DIFFERENTIAL));
            assert_eq!(app.pane_ids(Pane::Differential), [PaneId::DIFFERENTIAL]);
        }
    }

    /// #426: the narrow ribbon's «Діаграми» drop-down holds the same four buttons with the same rule, and no strip
    /// or «+ one more» button is left behind.
    #[test]
    fn the_narrow_drop_down_has_the_same_buttons_and_rule() {
        let _g = i18n::isolate();
        crate::dpi::with_zoom(1.0, || {
            let w = items::total_width(&items::groups(), &[false; 5]) - 1.0;
            let mut rig = Rig::new(demo_app(), w);
            assert!(recorded(&rig.ctx, 5).is_none(), "collapsed");
            let groups = items::groups();
            let starts = items::starts(&groups, &[false, true, false, false, false]);
            let open = egui::pos2(starts[1] + 41.0, caption_h() + 1.0 + items::BAND_TOP + 47.0);
            for (n, kind) in [(5u8, Pane::Vector), (6, Pane::Frequency), (7, Pane::Circle), (8, Pane::Differential)] {
                rig.click(open);
                assert_eq!(rig.rect(n).height(), s(items::BIG.1), "{kind:?}: a plain big button, nothing under it");
                let got = rig.click(rig.rect(n).center());
                assert_eq!(got, [Command::DiagramButton(kind)]);
                assert_eq!(rig.app.pane_ids(kind).len(), 2, "{kind:?}: shown, so one more");
                assert!(!rig.ctx.memory(|m| m.any_popup_open()), "{kind:?}: the popup closed, nothing stays");
            }
            // The rule on a hidden type: the first diagram.
            rig.app.dispatch(Command::HidePane(PaneId::FREQUENCY));
            rig.app.dispatch(Command::HidePane(PaneId { kind: Pane::Frequency, n: 1 }));
            rig.click(open);
            rig.click(rig.rect(6).center());
            assert_eq!(shown_of(&rig.app, Pane::Frequency), [0]);
        });
    }
}
