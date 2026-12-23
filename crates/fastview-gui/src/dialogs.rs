//! Modal-ish dialog windows: About, channel properties, and the comment editor.

use crate::app::App;
use crate::i18n::{tr, tr_args};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

/// A dialog window: centred on the main window at its first showing,
/// movable afterwards, in the system's dialog frame (`Dlg::show`).
pub fn dlg<'o>(ctx: &egui::Context, title: impl Into<String>) -> Dlg<'o> {
    let title = title.into();
    Dlg {
        // The first frame (egui's sizing pass, size unknown): about the
        // centre; `show` then places it exactly.
        win: egui::Window::new(title.clone()).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()),
        id: egui::Id::new(&title),
        title,
        nudge: Vec2::ZERO,
        owner: None,
        sysmenu: true,
        open: None,
        tool: false,
        margin: default_margin(),
    }
}

/// The client's default margin: the templates' 7 dialog units, each way in
/// its own unit (x by the base unit's width / 4, y by its height / 8: 11 px
/// both at 100 %, 12 × 14 at 125 %, 16 × 17 at 150 %).
pub fn default_margin() -> Vec2 {
    Vec2::new(crate::dpi::dlu_x(7), crate::dpi::dlu_y(7))
}

/// A dialog window in the flat look (design `2026-12-09-castor-layout` §4): a 1 pt `line` border, a flat caption
/// (white, the title in the semi-bold face, a hairline under it) and a white client with `text`-coloured ink. The
/// close button is a flat ✕ in `muted` that takes a `sunken` ground under the pointer. The layout inside is the
/// template's dialog-unit grid.
pub struct Dlg<'o> {
    win: egui::Window<'static>,
    id: egui::Id,
    title: String,
    nudge: Vec2,
    owner: Option<egui::Id>,
    sysmenu: bool,
    open: Option<&'o mut bool>,
    tool: bool,
    margin: Vec2,
}

use crate::theme::{ACCENT, BORDER, LINE, MUTED, PRESSED, SUNKEN, TEXT, WINDOW};

/// The corner radius of a control (button, combo box, check box), scaled with the system's DPI.
fn radius() -> f32 {
    crate::dpi::s(crate::theme::RADIUS)
}

/// A 1 pt outline drawn inside `r` (a stroke is centred on the edge it follows).
fn outline(p: &egui::Painter, r: Rect, rounding: f32, c: Color32) {
    p.rect_stroke(r.shrink(0.5), rounding, Stroke::new(1.0f32, c));
}

/// A list view's or a tree's frame: a 1 pt `border` outline inside `r`.
pub fn frame_outline(p: &egui::Painter, r: Rect) {
    outline(p, r, 0.0, BORDER);
}

/// A dialog of ours calling for attention (#433: a press on a disabled outside diagram window while it is up and
/// CASTOR is in front): its caption alternates between inactive (grey) and active, as Windows flashes a system
/// dialog's title bar — [`crate::views::outside::FLASH`]: 4 times 70 ms grey, each followed by 70 ms active.
pub fn attention_key() -> egui::Id {
    egui::Id::new("fv_dlg_attention")
}

/// The attention starts now (the main window's pass).
pub fn call_attention(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(attention_key(), now));
    ctx.request_repaint();
}

/// `elapsed` seconds into the attention: the caption grey (`Some(true)`), active (`Some(false)`), or the attention
/// over (`None`).
pub fn attention_dim(elapsed: f64) -> Option<bool> {
    let (n, ms) = crate::views::outside::FLASH;
    let step = f64::from(ms) / 1000.0;
    if !(0.0..f64::from(2 * n) * step).contains(&elapsed) {
        return None;
    }
    Some(((elapsed / step) as u32).is_multiple_of(2))
}

/// The caption is grey now for the attention; while it lasts, the next pass is asked for at the next change.
fn attention_now(ctx: &egui::Context) -> bool {
    let Some(since) = ctx.data(|d| d.get_temp::<f64>(attention_key())) else { return false };
    let elapsed = ctx.input(|i| i.time) - since;
    let Some(dim) = attention_dim(elapsed) else { return false };
    let step = f64::from(crate::views::outside::FLASH.1) / 1000.0;
    ctx.request_repaint_after(std::time::Duration::from_secs_f64((step - elapsed % step).max(0.005)));
    dim
}

/// The ink of a disabled label or glyph (`text` at 40 %).
fn off_ink() -> Color32 {
    crate::theme::palette().disabled()
}
/// The caption: 25 px, 31 / 35 at 125 / 150 % (measured on the print dialog).
pub(crate) fn caption_h() -> f32 {
    crate::dpi::measured(25.0, 31.0, 35.0)
}
/// The most height a dialog's client may take for the whole dialog to fit the work area (ours: the main window,
/// maximised on its monitor's work area, `ctx.screen_rect()`): the area's height less the caption, the 1 pt border
/// above and below, the client's `margin` above and below and the invisible 2 px frame below ([`work_area_fit`]). A
/// dialog whose client can give up height (a list that scrolls) takes at most this (#460).
pub fn client_room(ctx: &egui::Context, margin: Vec2) -> f32 {
    ctx.screen_rect().height() - caption_h() - 2.0 - 2.0 * margin.y - 2.0
}

/// The most width a dialog's client may take for the whole dialog to fit the work area: its width less the 1 pt border
/// left and right, the client's `margin` both sides and the invisible 2 px frame left and right ([`work_area_fit`]).
pub fn client_room_w(ctx: &egui::Context, margin: Vec2) -> f32 {
    ctx.screen_rect().width() - 2.0 - 2.0 * margin.x - 4.0
}

/// The centring's last step: the window rect — the visible one with
/// Windows 11's invisible 2 px frame left, right and below — moved inside
/// the work area, its right and bottom edges first, then its left and top,
/// so a dialog taller than the work area hangs from its top. Ours' work area is its
/// window (maximised, the monitor's). `at` the visible left-top.
pub fn work_area_fit(at: Pos2, size: Vec2, area: egui::Rect) -> Pos2 {
    let (w, h) = (size.x + 4.0, size.y + 2.0);
    let (mut x, mut y) = (at.x - 2.0, at.y);
    if x + w > area.right() {
        x = area.right() - w;
    }
    x = x.max(area.left());
    if y + h > area.bottom() {
        y = area.bottom() - h;
    }
    y = y.max(area.top());
    Pos2::new(x + 2.0, y)
}

/// Move the dialog titled `title` so its window's left-top lands at `at` from the next frame on, as a drag of its
/// caption does (kept until the dialog is opened anew).
pub fn move_dialog(ctx: &egui::Context, title: &str, at: Pos2) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(title).with("fv_dlg_moved"), at));
}

/// The controls' font: the templates' MS Shell Dlg 8 (the 8 pt dialog font, 11 px, here Inter); the caption is the
/// system's 9 pt (12 px).
pub fn dlg_font() -> egui::FontId {
    // MS Shell Dlg 8 at the system DPI (13 / 16 px at 125 / 150 %).
    egui::FontId::proportional(crate::dpi::dlg_font(11.0))
}

impl<'o> Dlg<'o> {
    pub fn collapsible(self, _: bool) -> Self {
        self
    }
    pub fn resizable(mut self, on: bool) -> Self {
        self.win = self.win.resizable(on);
        self
    }
    pub fn open(mut self, open: &'o mut bool) -> Self {
        self.open = Some(open);
        self
    }
    pub fn id(mut self, id: egui::Id) -> Self {
        self.win = self.win.id(id);
        self.id = id;
        self
    }
    pub fn anchor(mut self, align: egui::Align2, offset: impl Into<Vec2>) -> Self {
        self.win = self.win.anchor(align, offset);
        self
    }
    pub fn order(mut self, order: egui::Order) -> Self {
        self.win = self.win.order(order);
        self
    }
    pub fn interactable(mut self, on: bool) -> Self {
        self.win = self.win.interactable(on);
        self
    }
    /// An offset from the centred place (a window that grows after
    /// it was centred keeps its left-top).
    pub fn nudge(mut self, d: Vec2) -> Self {
        self.nudge = d;
        self
    }
    /// The dialog's owner, another of our windows (by its id): it is
    /// centred on that window instead of the main one.
    pub fn owner(mut self, id: egui::Id) -> Self {
        self.owner = Some(id);
        self
    }
    /// A template without WS_SYSMENU: no close button in the caption.
    pub fn no_close(mut self) -> Self {
        self.sysmenu = false;
        self
    }
    /// A WS_EX_TOOLWINDOW template's frame.
    pub fn tool(mut self) -> Self {
        self.tool = true;
        self
    }
    /// The client's margin (default [`default_margin`], the templates' 7
    /// dialog units); in 100 % pixels, at the system DPI's base units.
    pub fn margin(mut self, m: f32) -> Self {
        self.margin = Vec2::new(crate::dpi::dlg_x(m), crate::dpi::dlg_y(m));
        self
    }

    pub fn show<R>(self, ctx: &egui::Context, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> Option<egui::InnerResponse<Option<R>>> {
        let Dlg { mut win, id, title, nudge, mut owner, sysmenu, open, tool, margin } = self;
        if open.as_deref() == Some(&false) {
            return None;
        }
        // The dialogs shown, in drawing order, this pass and the last. A
        // message box with no owner given is centred on the dialog shown
        // last before it (Windows centres a MessageBox on its owner, the
        // active window — e.g. «Неправильне ім'я каналу.» over «Додати
        // нову формулу», off the screen's centre).
        let seen_id = egui::Id::new("fv_dlg_seen");
        let pass = ctx.cumulative_pass_nr();
        let prev_shown: Vec<egui::Id> = ctx.data_mut(|d| {
            let v: &mut (u64, Vec<egui::Id>, Vec<egui::Id>) = d.get_temp_mut_or_default(seen_id);
            if v.0 != pass {
                v.2 = std::mem::take(&mut v.1);
                v.0 = pass;
            }
            v.1.push(id);
            v.2.clone()
        });
        let is_msg = |ctx: &egui::Context, d: egui::Id| ctx.data(|m| m.get_temp::<bool>(d.with("fv_is_msg"))).unwrap_or(false);
        if owner.is_none() && is_msg(ctx, id) {
            owner = prev_shown.iter().rev().find(|&&d| d != id && !is_msg(ctx, d)).copied();
        }
        // Centred at every opening (a dialog opened again is placed
        // anew), from the window's measured size — for its first frames
        // after it appears (egui's own pivot placement rounds half-way
        // positions by the size it had a frame before); movable after.
        let key = id.with("fv_dlg_placed");
        let frame = ctx.cumulative_pass_nr();
        let size = ctx.memory(|m| m.area_rect(id)).map(|r| r.size());
        // (the last frame shown, its size, whether the size has settled)
        let prev: Option<(u64, Option<Vec2>, bool)> = ctx.data(|d| d.get_temp(key));
        let settled = match prev {
            Some((last, prev_size, settled)) if last + 1 == frame => settled || (size.is_some() && size == prev_size),
            _ => false,
        };
        if let Some(size) = size {
            // egui keeps the pivot's position: once placed, the left-top.
            win = win.pivot(egui::Align2::LEFT_TOP);
            if !settled {
                // The window rect is centred on its owner's, both
                // holding Windows 11's invisible 2 px frame left, right and
                // below the visible one: the owner's centre is
                // (⌊(l + r)/2⌋, ⌊(t + b + 2)/2⌋) of its visible rect (r, b
                // exclusive), the maximised main window's the screen's
                // centre; the visible left-top (cx − ⌊(w + 4)/2⌋ + 2,
                // cy − ⌊(h + 2)/2⌋). Measured: the channel, ratio and record-parameter
                // dialogs at (1101, 306), (1023, 475), (1019, 457) about (1280, 696); the
                // add-formula dialog on «Швидкий аналіз» (1016–1688 × 317–1036) at (1038, 411).
                let o = owner.and_then(|o| ctx.memory(|m| m.area_rect(o)));
                let (cx, cy) = match o {
                    Some(o) => (((o.left() + o.right()) / 2.0).floor(), ((o.top() + o.bottom() + 2.0) / 2.0).floor()),
                    None => {
                        let s = ctx.screen_rect();
                        (((s.left() + s.right()) / 2.0).floor(), ((s.top() + s.bottom()) / 2.0).floor())
                    }
                };
                let at = Pos2::new(cx - ((size.x + 4.0) / 2.0).floor() + 2.0, cy - ((size.y + 2.0) / 2.0).floor());
                win = win.current_pos(work_area_fit(at + nudge, size, ctx.screen_rect()));
            }
        }
        ctx.data_mut(|d| d.insert_temp(key, (frame, size, settled)));
        // A dialog moves by its caption only (Windows): egui's own dragging
        // of a window by its background is off; a caption drag keeps the
        // place it reached until the dialog is opened anew.
        let moved_key = id.with("fv_dlg_moved");
        if prev.is_none_or(|(last, _, _)| last + 1 != frame) {
            ctx.data_mut(|d| d.remove::<Pos2>(moved_key));
        }
        if let Some(at) = ctx.data(|d| d.get_temp::<Pos2>(moved_key)) {
            win = win.current_pos(at);
        }
        let win = win.movable(false);
        // A dialog owning another shown is inactive (this pass or the last).
        if let Some(o) = owner {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_dlg_owner").with(o), frame));
        }
        let owns_shown = ctx.data(|d| d.get_temp::<u64>(egui::Id::new("fv_dlg_owner").with(id))).is_some_and(|p| p + 1 >= frame);
        // The keyboard as Windows' dialog manager handles it. The controls
        // register their tab stops as they are drawn (`tab_stop`); the
        // ring of the last pass is the dialog's tab order. With no control
        // focused the first stop holds the focus (as the dialog's initial
        // focus). The focus cues start as the last input left them and
        // show from the first Tab or Alt.
        let fresh = prev.is_none_or(|(last, _, _)| last + 1 != frame);
        let ring_key = id.with("fv_tab_ring");
        let ring: Vec<(egui::Id, StopKind)> = ctx.data_mut(|d| {
            let r: &mut Ring = d.get_temp_mut_or_default(ring_key);
            if fresh {
                *r = Ring::default();
            }
            if r.pass != frame {
                let mut stops = std::mem::take(&mut r.stops);
                stops.sort_by_key(|s| s.2);
                r.prev = stops.into_iter().map(|s| (s.0, s.1)).collect();
                r.prev_items = group_list(std::mem::take(&mut r.items));
                r.brk = false;
                r.cont = false;
                r.start = false;
                r.pass = frame;
            }
            r.prev.clone()
        });
        let items = ctx.data(|d| d.get_temp::<Ring>(ring_key)).map(|r| r.prev_items).unwrap_or_default();
        let cues_key = id.with("fv_cues");
        let mut cues = if fresh { ctx.data(|d| d.get_temp::<bool>(egui::Id::new("fv_last_input_key"))).unwrap_or(false) } else { ctx.data(|d| d.get_temp::<bool>(cues_key)).unwrap_or(false) };
        let was_msg = ctx.data(|d| d.get_temp::<bool>(id.with("fv_is_msg"))).unwrap_or(false);
        let active = !owns_shown && (was_msg || !under_message(ctx));
        // Inactive under a box or a dialog it owns, its focus is the other
        // window's: kept aside, and given back once active again (Win32
        // restores the focus it had).
        let saved_key = id.with("fv_saved_focus");
        let mine = |f: &egui::Id| ring.iter().any(|s| s.0 == *f);
        let focus_here = ctx.memory(|m| m.focused()).filter(mine);
        // Or the focus a message box took from it (`message_box`).
        let taken = ctx.data(|d| d.get_temp::<Option<egui::Id>>(egui::Id::new("fv_box_took"))).flatten().filter(mine);
        let focus_here = focus_here.or(taken.filter(|_| !active));
        if taken.is_some() && !active {
            ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(egui::Id::new("fv_box_took")));
        }
        if !active {
            if let Some(f) = focus_here {
                ctx.data_mut(|d| d.insert_temp(saved_key, Some(f)));
                ctx.memory_mut(|m| m.surrender_focus(f));
            }
        } else if let Some(f) = ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(saved_key)).flatten() {
            if ctx.memory(|m| m.focused()).is_none() {
                ctx.memory_mut(|m| m.request_focus(f));
            }
        }
        if active {
            let (alt, enter) = ctx.input(|i| (i.modifiers.alt, i.key_pressed(egui::Key::Enter) && i.modifiers.is_none()));
            cues |= alt;
            // The Tab presses kept from egui for this pass (`take_dialog_tabs`).
            let tabs = ctx.data_mut(|d| d.remove_temp::<(u64, Vec<bool>)>(egui::Id::new("fv_tabs"))).filter(|(p, _)| p + 1 >= frame).map(|t| t.1).unwrap_or_default();
            for back in tabs {
                if ring.is_empty() {
                    break;
                }
                let n = ring.len();
                let cur = focused_stop(ctx, &ring).and_then(|f| ring.iter().position(|s| s.0 == f)).unwrap_or(0);
                let mut next = ring[if back { (cur + n - 1) % n } else { (cur + 1) % n }].0;
                // From a control with no tab stop (the page list, a progress bar) the dialog manager
                // starts at that control: the next / previous stop after it in the template's order.
                let focus = ctx.memory(|m| m.focused());
                let at_end = ctx.data(|d| d.get_temp::<(u64, egui::Id)>(id.with("fv_tab_end"))).filter(|(p, _)| p + 2 >= ctx.cumulative_pass_nr()).map(|e| e.1);
                if focus.is_some() && focus == at_end {
                    next = ring[if back { n - 1 } else { 0 }].0;
                } else if let Some(at) = focus.filter(|f| !ring.iter().any(|s| s.0 == *f)).and_then(|f| items.iter().position(|s| s.0 == f)) {
                    let m = items.len();
                    if let Some(id) = (1..m).map(|i| items[if back { (at + m - i) % m } else { (at + i) % m }].0).find(|id| ring.iter().any(|s| s.0 == *id)) {
                        next = id;
                    }
                }
                ctx.memory_mut(|m| m.request_focus(next));
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_tabbed_to"), (next, frame)));
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(KEY_FOCUS_MOVED), (next, frame)));
                cues = true;
            }
            // The arrows along the focused control's group.
            let on = ctx.memory(|m| m.focused()).and_then(|f| items.iter().position(|s| s.0 == f && s.1 != GroupKind::Other));
            if let Some(mut at) = on {
                for key in take_arrows(ctx) {
                    at = group_step(&items, at, matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowUp));
                    let (to, kind, ..) = items[at];
                    ctx.memory_mut(|m| m.request_focus(to));
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new(KEY_FOCUS_MOVED), (to, frame)));
                    if kind == GroupKind::Radio {
                        ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_arrow_click"), (to, frame)));
                    }
                    cues = true;
                }
            }
            // Enter on a focused push button presses that button, not the
            // default one: egui's keyboard click (Space), unseen by the
            // dialog's own Enter.
            let on_button = ctx.memory(|m| m.focused()).is_some_and(|f| ring.iter().any(|s| s.0 == f && s.1 == StopKind::Button));
            if enter && on_button {
                ctx.input_mut(|i| {
                    for e in &mut i.events {
                        if let egui::Event::Key { key, pressed: true, .. } = e {
                            if *key == egui::Key::Enter {
                                *key = egui::Key::Space;
                            }
                        }
                    }
                });
            }
        }
        ctx.data_mut(|d| d.insert_temp(cues_key, cues));
        // The DWM shadow, its look approximated.
        let shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 6.0), blur: 24.0, spread: 0.0, color: Color32::from_black_alpha(60) };
        // The border blends over what lies behind the window: the fill is
        // painted inside it.
        let frame = egui::Frame::none().inner_margin(1.0).shadow(shadow);
        let mut close = false;
        let r = win.title_bar(false).collapsible(false).frame(frame).show(ctx, |ui| {
            // The client's fill, under the content (set once its size is known).
            let face = ui.painter().add(egui::Shape::Noop);
            let font = ui.fonts(|f| crate::lanes::bold_font(f, crate::dpi::font(12.0))).unwrap_or_else(|| egui::FontId::proportional(crate::dpi::font(12.0)));
            let tw = ui.fonts(|f| f.layout_no_wrap(title.clone(), font.clone(), Color32::BLACK).size().x);
            let spacing = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (cap, _) = ui.allocate_exact_size(Vec2::new(crate::dpi::s(8.0) + tw + crate::dpi::s(if tool { 36.0 } else { 56.0 }), caption_h()), egui::Sense::hover());
            ui.spacing_mut().item_spacing = spacing;
            let msg_before = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("fv_msgbox_pass")));
            let outer_dlg = ui.ctx().data(|d| d.get_temp::<Option<egui::Id>>(egui::Id::new("fv_cur_dlg"))).flatten();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_cur_dlg"), Some(id)));
            let inner = egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(margin.x, margin.y))
                .show(ui, |ui| {
                    ui.visuals_mut().override_text_color = Some(TEXT);
                    // A client laid out on its template places every control
                    // itself: no spacing after any of them.
                    if margin == Vec2::ZERO {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                    }
                    // The templates' MS Shell Dlg 8 (the 8 pt font, 11 px, here Inter).
                    for st in [egui::TextStyle::Body, egui::TextStyle::Button] {
                        ui.style_mut().text_styles.insert(st, dlg_font());
                    }
                    // A client taller or wider than the work area leaves (a large display scale, a 768 px screen)
                    // scrolls inside the room there is, so the whole dialog — its caption, its ✕ and, by scrolling,
                    // every control — stays within the work area (#460). Decided by the client's own size at the last
                    // frame; a client that fits is laid out as it always was.
                    let room = Vec2::new(client_room_w(ui.ctx(), margin), client_room(ui.ctx(), margin)).floor();
                    let size_key = id.with("fv_dlg_client_size");
                    let last: Option<Vec2> = ui.ctx().data(|d| d.get_temp(size_key));
                    let over = last.map_or([false; 2], |l| [l.x > room.x + 0.5, l.y > room.y + 0.5]);
                    if over[0] || over[1] {
                        let out = egui::ScrollArea::new(over).id_salt("fv_dlg_fit").max_width(room.x).max_height(room.y).auto_shrink([true, true]).show(ui, |ui| {
                            let r = add_contents(ui);
                            // The control the keyboard focused this pass (Tab, Shift+Tab, an arrow along a group) scrolls
                            // into view, at once (no animation). Its id does not depend on the scroll ([`place_id`]), so
                            // it keeps the focus as it moves. The area's clip reaches past its view by the clip margin:
                            // the target is widened by as much, so the control comes wholly inside the view. A control
                            // taller than the view (a long multi-line edit) shows from its top.
                            let moved = ui.ctx().data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new(KEY_FOCUS_MOVED))).filter(|(_, p)| *p == ui.ctx().cumulative_pass_nr()).map(|t| t.0);
                            if let Some(rect) = moved.and_then(|t| ui.ctx().read_response(t)).map(|r| r.rect.expand(ui.visuals().clip_rect_margin)) {
                                let align = (rect.height() > ui.clip_rect().height()).then_some(egui::Align::TOP);
                                ui.scroll_to_rect_animation(rect, align, egui::style::ScrollAnimation::none());
                            }
                            r
                        });
                        ui.ctx().data_mut(|d| d.insert_temp(size_key, out.content_size));
                        out.inner
                    } else {
                        let at = ui.min_rect().min;
                        let r = add_contents(ui);
                        let size = ui.min_rect().max - at;
                        ui.ctx().data_mut(|d| d.insert_temp(size_key, size));
                        r
                    }
                })
                .inner;
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_cur_dlg"), outer_dlg));
            // Inactive under a message box (not the box's own window) or a
            // dialog it owns: the caption's text and ✕ grey.
            let holds_msg = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("fv_msgbox_pass"))) != msg_before;
            ui.ctx().data_mut(|d| d.insert_temp(id.with("fv_is_msg"), holds_msg));
            let inactive = owns_shown || (under_message(ui.ctx()) && !holds_msg) || attention_now(ui.ctx());
            let full = ui.min_rect();
            let cap = Rect::from_min_max(Pos2::new(full.left(), cap.top()), Pos2::new(full.right(), cap.bottom()));
            let p = ui.painter();
            p.set(face, egui::Shape::rect_filled(Rect::from_min_max(Pos2::new(full.left(), cap.bottom()), full.max), 0.0, WINDOW));
            p.rect_filled(cap, 0.0, WINDOW);
            p.hline(cap.left()..=cap.right(), cap.bottom() - 0.5, Stroke::new(1.0f32, BORDER));
            p.text(Pos2::new(cap.left() + crate::dpi::s(8.0), cap.center().y), egui::Align2::LEFT_CENTER, &title, font, if inactive { off_ink() } else { TEXT });
            // The border: 1 pt `line` around the client and caption, as lines on
            // the pixel centres (a 1 px filled rect is feathered twice).
            let o = full.expand(1.0);
            let b = Stroke::new(1.0f32, LINE);
            p.hline(o.left()..=o.right(), o.top() + 0.5, b);
            p.hline(o.left()..=o.right(), o.bottom() - 0.5, b);
            p.vline(o.left() + 0.5, o.top() + 1.0..=o.bottom() - 1.0, b);
            p.vline(o.right() - 0.5, o.top() + 1.0..=o.bottom() - 1.0, b);
            // The close button (the right border is at o.right() − 1).
            let rb = o.right() - 1.0;
            use crate::dpi::s;
            // Flat: a ✕ of 10 pt in a square cell, the same for a tool window.
            let cell = cap.height().min(s(28.0));
            let btn = Rect::from_min_size(Pos2::new(rb - cell - s(4.0), cap.center().y - cell / 2.0), Vec2::splat(cell));
            let glyph = Rect::from_center_size(btn.center(), Vec2::splat(s(10.0)));
            let drag = ui.interact(Rect::from_min_max(cap.min, Pos2::new(btn.left(), cap.bottom())), ui.id().with("fv_dlg_caption"), egui::Sense::drag());
            if drag.dragged() {
                let to = o.min + drag.drag_delta();
                ui.ctx().data_mut(|d| d.insert_temp(moved_key, to));
            }
            if !sysmenu {
                return inner;
            }
            let resp = ui.interact(btn, ui.id().with("fv_dlg_close"), egui::Sense::click());
            close = resp.clicked();
            let (bg, ink) = match (resp.is_pointer_button_down_on(), resp.hovered(), inactive) {
                (_, _, true) => (None, off_ink()),
                (true, _, _) => (Some(PRESSED), TEXT),
                (_, true, _) => (Some(SUNKEN), TEXT),
                _ => (None, MUTED),
            };
            if let Some(bg) = bg {
                p.rect_filled(btn, radius(), bg);
            }
            let st = Stroke::new(1.5f32, ink);
            p.line_segment([glyph.left_top(), glyph.right_bottom()], st);
            p.line_segment([glyph.right_top(), glyph.left_bottom()], st);
            inner
        });
        if close {
            if let Some(o) = open {
                *o = false;
            }
        }
        r
    }
}


/// A text of a dialog control in a slot `width` wide (design 6.2): the dialog font, shrunk to 85 % and then cut with
/// "…" when a language's wording is longer than the template's room. The text itself is kept for ids and tests.
pub fn fit_dlg(ui: &egui::Ui, text: &str, width: f32) -> (String, egui::FontId) {
    let font = dlg_font();
    let f = crate::i18n::fit::fit(ui.ctx(), text, crate::i18n::fit::Face::Regular, font.size, width.max(0.0));
    (f.text, egui::FontId::proportional(f.size))
}

/// A dialog's push button at its template rectangle (flat look, design §4): white with the pale `border` outline
/// at rest, `sunken` under the pointer, `pressed` while pressed; the default button (and the focused one) with an
/// `accent` outline; the text centred in `text`.
pub fn win_button(ui: &mut egui::Ui, r: Rect, text: &str, default: bool) -> egui::Response {
    win_button_en(ui, r, text, default, true)
}

/// `win_button`, disabled: a paler face and grey text, deaf to clicks
/// (the disabled look approximated).
pub fn win_button_en(ui: &mut egui::Ui, r: Rect, text: &str, default: bool, enabled: bool) -> egui::Response {
    let resp = ui.interact(r, place_id(ui, "fv_btn", text, r), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    // A tab stop. A focused push button takes the default look, which the
    // default button loses meanwhile (as in a Windows dialog;
    // e.g. the print dialog's OK plain while «Властивості...» has the focus); its focus
    // rectangle with the cues.
    group_item(ui, resp.id, GroupKind::Push, enabled);
    let focused = tab_stop_if(ui, resp.id, StopKind::Button, enabled);
    let default = (default && !other_button_focused(ui, resp.id)) || focused;
    let face = r.shrink(1.0);
    if !enabled {
        let p = ui.painter();
        p.rect_filled(face, radius(), WINDOW);
        outline(p, face, radius(), BORDER.gamma_multiply(0.6));
        let (shown, font) = fit_dlg(ui, text, face.width() - crate::dpi::dlg_x(8.0));
        ui.painter().text(face.center(), egui::Align2::CENTER_CENTER, shown, font, off_ink());
        return resp;
    }
    let (fill, edge) = match (resp.is_pointer_button_down_on(), resp.hovered(), default) {
        (true, _, true) => (PRESSED, ACCENT),
        (true, _, false) => (PRESSED, BORDER),
        (false, true, true) => (SUNKEN, ACCENT),
        (false, true, false) => (SUNKEN, BORDER),
        (false, false, true) => (WINDOW, ACCENT),
        (false, false, false) => (WINDOW, BORDER),
    };
    let (shown, font) = fit_dlg(ui, text, face.width() - crate::dpi::dlg_x(8.0));
    let p = ui.painter();
    p.rect_filled(face, radius(), fill);
    outline(p, face, radius(), edge);
    // Its text shrunk, then cut with an ellipsis, at the face (and clipped there as a last resort).
    p.with_clip_rect(face.intersect(ui.clip_rect())).text(face.center(), egui::Align2::CENTER_CENTER, shown, font, TEXT);
    // The focus cue, inside the face: the default button keeps its `accent` outline while the focus is elsewhere.
    if focused && cues(ui) {
        focus_rect(p, face.shrink(3.0));
    }
    resp
}

/// A template rectangle in the client's pixels: each field through MulDiv
/// at MS Shell Dlg 8's base units (6 × 13), as the dialog manager converts
/// a template's controls (e.g. the ratio dialog's list at 7, 7, 327 × 221 DLU is
/// 11, 11, 491 × 359 px).
pub fn dlu(client: Rect, x: i32, y: i32, w: i32, h: i32) -> Rect {
    // At the system DPI's base units (`dpi::base_units`).
    let (bx, by) = crate::dpi::base_units();
    let md = |a: i32, b: i32, c: i32| ((a * b * 2 + c) / (2 * c)) as f32;
    Rect::from_min_size(client.min + Vec2::new(md(x, bx, 4), md(y, by, 8)), Vec2::new(md(w, bx, 4), md(h, by, 8)))
}

/// A template's client size in dialog units, in pixels at the system
/// DPI's base units.
pub fn dlu_size(w: i32, h: i32) -> Vec2 {
    Vec2::new(crate::dpi::dlu_x(w), crate::dpi::dlu_y(h))
}

/// A client size given in 100 % pixels (6 × 13 base units), at the system
/// DPI's base units. (Windows' page setup is the system's: only ours elsewhere uses it.)
#[cfg_attr(windows, allow(dead_code))]
pub fn dp_size(w: f32, h: f32) -> Vec2 {
    Vec2::new(crate::dpi::dlg_x(w), crate::dpi::dlg_y(h))
}

/// A rectangle laid out in 100 % pixels of the client (a template's
/// controls at the 6 × 13 base units), at the system DPI's base units.
pub fn dp(client: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    use crate::dpi::{dlg_x, dlg_y};
    // The size is a length of its own, as the dialog manager maps cx / cy.
    Rect::from_min_size(client.min + Vec2::new(dlg_x(x), dlg_y(y)), Vec2::new(dlg_x(w), dlg_y(h)))
}

/// A static control's text: from its rectangle's top, word-wrapped to its
/// width, SS_LEFT or SS_RIGHT; a disabled one in the theme's (109). A
/// one-line control keeps its text on one line and unclipped: our font is
/// wider than Tahoma, and wrapping there would drop words the template
/// was sized to show.
pub fn win_label(ui: &egui::Ui, r: Rect, text: &str, right: bool, enabled: bool) {
    let ink = if enabled { TEXT } else { off_ink() };
    let one_line = r.height() < crate::dpi::dy(26.0);
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), dlg_font(), ink, if one_line { f32::INFINITY } else { r.width() });
    job.halign = if right { egui::Align::RIGHT } else { egui::Align::LEFT };
    let g = ui.fonts(|f| f.layout_job(job));
    let at = if right { Pos2::new(r.right(), r.top()) } else { r.left_top() };
    // A multi-line one is clipped at its sides only: a line more in our
    // font stays readable below it.
    let clip = if one_line { ui.clip_rect() } else { Rect::from_min_max(r.min, Pos2::new(r.right(), ui.clip_rect().bottom())).intersect(ui.clip_rect()) };
    ui.painter().with_clip_rect(clip).galley(at, g, ink);
}

/// A static one-line text of a dialog template (design 6.2): [`win_label`] with the text fitted to the rectangle's
/// width first (shrunk to 85 %, then cut with "…"), so a language's longer wording never runs into the control
/// beside it. The rectangle is the label's whole room (up to the next control on its line); register the key in
/// `i18n/dialog_slots.rs` with that width. Texts from a file (values, names) and wrapped ones (a taller rectangle)
/// use [`win_label`], which never cuts.
pub fn win_label_fit(ui: &egui::Ui, r: Rect, text: &str, right: bool, enabled: bool) {
    let (shown, font) = fit_dlg(ui, text, r.width());
    let ink = if enabled { TEXT } else { off_ink() };
    let g = ui.painter().layout_no_wrap(shown, font, ink);
    let at = if right { Pos2::new(r.right() - g.size().x, r.top()) } else { r.left_top() };
    ui.painter().with_clip_rect(ui.clip_rect()).galley(at, g, ink);
}

/// A group box at its template rectangle (flat look): a 1 pt `line` frame at the left and right − 1, top + 6 and
/// bottom − 2; the title from left + 9 in `muted`, the top line broken from left + 7 to 2 px past it. A disabled
/// one looks the same.
pub fn win_group(ui: &egui::Ui, r: Rect, title: &str) {
    group_break(ui);
    let p = ui.painter();
    let line = Stroke::new(1.0f32, LINE);
    let (x0, x1, y0, y1) = (r.left() + 0.5, r.right() - 0.5, r.top() + crate::dpi::half(6.5), r.bottom() - 1.5);
    p.vline(x0, y0..=y1, line);
    p.vline(x1, y0..=y1, line);
    p.hline(x0..=x1, y1, line);
    if title.is_empty() {
        p.hline(x0..=x1, y0, line);
    } else {
        let (shown, font) = fit_dlg(ui, title, r.width() - crate::dpi::dlg_x(20.0));
        let t = ui.painter().text(Pos2::new(r.left() + crate::dpi::s(9.0), r.top()), egui::Align2::LEFT_TOP, shown, font, MUTED);
        p.hline(x0..=r.left() + crate::dpi::s(7.0), y0, line);
        p.hline(t.right() + 2.0..=x1, y0, line);
    }
}

/// The id of the radio button `text` at `r` ([`win_radio`]), for a dialog that gives it the focus.
pub fn radio_id(ui: &egui::Ui, r: Rect, text: &str) -> egui::Id {
    place_id(ui, "fv_radio", text, r)
}

/// The control the dialog's keyboard (Tab, Shift+Tab, an arrow along a group) gave the focus, and the pass: a dialog
/// whose client scrolls brings it into view (#460).
const KEY_FOCUS_MOVED: &str = "fv_key_focus_moved";

/// A control's id from its kind, its text and its place: the place within its `ui` (from the ui's own top-left), not
/// on the screen, so the id — and with it the focus — stays while the dialog moves or its client scrolls (#460).
fn place_id(ui: &egui::Ui, kind: &str, text: &str, r: Rect) -> egui::Id {
    let at = r.min - ui.max_rect().min;
    ui.id().with((kind, text, at.x.round() as i32, at.y.round() as i32))
}

/// An auto radio button at its template rectangle (flat look): a 13 pt disc centred in the row — checked an `accent`
/// ring with an `accent` dot, else a `border` ring on white (`sunken` under the pointer) — the text from 16 pt in.
/// Returns the click.
pub fn win_radio(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool) -> bool {
    win_radio_en(ui, r, text, checked, true)
}

/// `win_radio`, disabled: its ring and text at 40 %, deaf to clicks.
pub fn win_radio_en(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool, enabled: bool) -> bool {
    let resp = ui.interact(r, radio_id(ui, r, text), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    // A group's checked button is its tab stop (Tab enters a group there);
    // a press focuses an unchecked one too (as in the frequency settings), which holds
    // the focus as it gets checked.
    let pressed = ui.input(|i| i.pointer.primary_pressed()) && resp.contains_pointer();
    let held = ui.memory(|m| m.has_focus(resp.id));
    group_item(ui, resp.id, GroupKind::Radio, enabled);
    let focused = tab_stop_if(ui, resp.id, StopKind::Other, enabled && (checked || pressed || held));
    // The theme's 13 px disc, larger at > 100 %.
    let (rad, dot) = (crate::dpi::half(6.5), (3.0 * crate::dpi::k()).round());
    let c = Pos2::new(r.left() + rad, r.top() + (r.height() / 2.0).floor());
    let p = ui.painter();
    let (ring, dot_c) = if enabled { (ACCENT, ACCENT) } else { (off_ink(), off_ink()) };
    if checked {
        p.circle_filled(c, rad, WINDOW);
        p.circle_stroke(c, rad - 0.75, Stroke::new(1.5f32, ring));
        p.circle_filled(c, dot, dot_c);
    } else {
        p.circle_filled(c, rad, if resp.hovered() && enabled { SUNKEN } else { WINDOW });
        p.circle_stroke(c, rad - 0.5, Stroke::new(1.0f32, if enabled { LINE } else { BORDER }));
    }
    let ink = if enabled { TEXT } else { off_ink() };
    let (shown, font) = fit_dlg(ui, text, r.width() - crate::dpi::s(16.0));
    let t = ui.painter().text(Pos2::new(r.left() + crate::dpi::s(16.0), c.y), egui::Align2::LEFT_CENTER, shown, font, ink);
    if focused && cues(ui) {
        focus_rect(p, t.expand2(Vec2::new(1.0, 1.0)));
    }
    // Reached by an arrow: clicked (BM_CLICK).
    let pass = ui.ctx().cumulative_pass_nr();
    let arrowed = ui.ctx().data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_arrow_click"))).is_some_and(|(to, p)| to == resp.id && p + 1 >= pass);
    if arrowed {
        ui.ctx().data_mut(|d| d.remove::<(egui::Id, u64)>(egui::Id::new("fv_arrow_click")));
    }
    keyboard_free_click(ui, &resp) || (enabled && arrowed)
}

/// A click by the pointer, or Space with the focus — not Enter, which the
/// dialog gives its default button.
fn keyboard_free_click(ui: &egui::Ui, resp: &egui::Response) -> bool {
    resp.clicked_by(egui::PointerButton::Primary) || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Space)))
}

/// Whether the last input was the keyboard's (a key, or a copy / paste
/// egui-winit made of one) rather than a button press: a window opened
/// after it starts with its focus cues shown, after a click hidden. Called at the start of a pass.
pub fn track_input(ctx: &egui::Context) {
    let id = egui::Id::new("fv_last_input_key");
    let last = ctx.input(|i| {
        i.events.iter().rev().find_map(|e| match e {
            egui::Event::Key { pressed: true, .. } | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => Some(true),
            egui::Event::PointerButton { pressed: true, .. } => Some(false),
            _ => None,
        })
    });
    if let Some(k) = last {
        ctx.data_mut(|d| d.insert_temp(id, k));
    }
}

/// A message box is up over the dialog (this pass or the last): the
/// dialog is inactive, its edit shows neither selection nor caret (no
/// ES_NOHIDESEL; e.g. a refused value's message).
pub fn under_message(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(egui::Id::new("fv_msgbox_pass"))).is_some_and(|p| p + 1 >= pass)
}

fn hide_focus(v: &mut egui::Visuals) {
    v.selection.bg_fill = Color32::TRANSPARENT;
    v.text_cursor.stroke = Stroke::NONE;
}

/// The edit took the focus from the keyboard (Tab / Shift+Tab) this pass.
fn tabbed_in(ui: &egui::Ui, r: &egui::Response) -> bool {
    let pass = ui.ctx().cumulative_pass_nr();
    r.gained_focus() && ui.ctx().data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to"))).is_some_and(|(id, p)| id == r.id && p + 1 >= pass)
}

/// A single-line edit at its template rectangle (flat look): white in a 1 pt `border` outline (`accent` while it
/// has the focus), radius 4; the selection in the `selection` tint, the text `text`, from 6 px in. `focus` focuses it with its text selected
/// (as a dialog's first edit opens, or after a refused value's message).
pub fn win_edit(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, focus: bool) -> egui::Response {
    let painter = ui.painter().clone();
    let frame = painter.add(egui::Shape::Noop);
    let inner = Rect::from_min_max(r.min + Vec2::new(5.0, 2.0), r.max - Vec2::new(2.0, 2.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.visuals_mut().selection.bg_fill = crate::theme::SELECTION;
    child.visuals_mut().selection.stroke = Stroke::new(1.0f32, ACCENT);
    let inactive = under_message(ui.ctx());
    if inactive {
        hide_focus(child.visuals_mut());
    }
    let mut out = egui::TextEdit::singleline(text).id(id).frame(false).font(dlg_font()).margin(egui::Margin::symmetric(1.0, 1.0)).desired_width(inner.width() - 2.0).show(&mut child);
    tab_stop(ui, out.response.id, StopKind::Edit);
    // Focused by the dialog, or reached with Tab (the dialog manager's
    // EM_SETSEL for DLGC_HASSETSEL; e.g. Tab into «Кількість гармонік» then a
    // digit replaces its text): the text selected.
    if focus || tabbed_in(ui, &out.response) {
        out.response.request_focus();
        let n = text.chars().count();
        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
        out.state.store(ui.ctx(), out.response.id);
    }
    let focused = (out.response.has_focus() || focus) && !inactive;
    painter.set(frame, edit_frame(r, focused));
    out.response
}

/// `win_edit`, or when disabled its text at 40 % on `sunken` in a `border` frame, not editable.
pub fn win_edit_en(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, focus: bool, enabled: bool) {
    if enabled {
        win_edit(ui, r, id, text, focus);
        return;
    }
    tab_stop_if(ui, id, StopKind::Edit, false);
    let p = ui.painter();
    p.rect_filled(r, crate::dpi::s(4.0), SUNKEN);
    outline(p, r, crate::dpi::s(4.0), BORDER);
    p.with_clip_rect(r.shrink(1.0)).text(Pos2::new(r.left() + 6.0, r.center().y), egui::Align2::LEFT_CENTER, text.as_str(), dlg_font(), off_ink());
}

/// The frame of an edit field: white, a 1 pt outline (`border`, `accent` with the focus), radius 4.
fn edit_frame(r: Rect, focused: bool) -> egui::Shape {
    let rd = crate::dpi::s(4.0);
    egui::Shape::Vec(vec![egui::Shape::rect_filled(r, rd, WINDOW), egui::Shape::rect_stroke(r.shrink(0.5), rd, Stroke::new(1.0f32, if focused { ACCENT } else { BORDER }))])
}

/// A multi-line edit at its template rectangle: the single-line edit's frame. `focus` gives it the focus.
pub fn win_edit_multiline(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, focus: bool) -> egui::Response {
    let painter = ui.painter().clone();
    let frame = painter.add(egui::Shape::Noop);
    let inner = Rect::from_min_max(r.min + Vec2::new(4.0, 3.0), r.max - Vec2::new(2.0, 3.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    let out = egui::ScrollArea::vertical()
        .id_salt(id.with("scroll"))
        .max_height(inner.height())
        .show(&mut child, |ui| {
            ui.visuals_mut().selection.bg_fill = crate::theme::SELECTION;
            ui.visuals_mut().selection.stroke = Stroke::new(1.0f32, ACCENT);
            let inactive = under_message(ui.ctx());
            if inactive {
                hide_focus(ui.visuals_mut());
            }
            let mut out = egui::TextEdit::multiline(text).id(id).frame(false).font(dlg_font()).margin(egui::Margin::ZERO).desired_width(inner.width() - 16.0).desired_rows(1).min_size(inner.size() - Vec2::new(16.0, 0.0)).show(ui);
            tab_stop(ui, out.response.id, StopKind::Edit);
            // Focused as the dialog's first tab stop, its text selected
            // (the comment reopened shows all of it selected).
            if focus || tabbed_in(ui, &out.response) {
                out.response.request_focus();
                let n = text.chars().count();
                out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                out.state.store(ui.ctx(), id);
            }
            out.response
        });
    let resp = out.inner;
    let focused = resp.has_focus() && !under_message(ui.ctx());
    painter.set(frame, edit_frame(r, focused));
    resp
}

/// «Коментарі до діаграми»'s body on its 379 × 307 DLU
/// template (569 × 499 px): the edit at 6, 6 (366 × 276), OK (the default)
/// and «Скасувати» at 244 and 310, 288 (62 × 14) — the code-page combo
/// (at 6, 288) stays hidden. The edit, the first tab stop, has the
/// focus whenever no other control has (a dialog always has one).
/// Returns the button pressed.
pub fn comment_dialog_body(ui: &mut egui::Ui, id: egui::Id, text: &mut String) -> Option<bool> {
    let (client, _) = ui.allocate_exact_size(dlu_size(379, 307), egui::Sense::hover());
    let focus = ui.memory(|m| m.focused().is_none());
    win_edit_multiline(ui, dlu(client, 6, 6, 366, 276), id, text, focus);
    // The buttons follow the edit in its span (template, no WS_GROUP).
    group_continue(ui);
    if win_button(ui, dlu(client, 244, 288, 62, 14), &tr("btn-ok"), true).clicked() {
        return Some(true);
    }
    // Esc is Cancel; Enter stays the edit's new line (ES_WANTRETURN).
    if win_button(ui, dlu(client, 310, 288, 62, 14), &tr("btn-cancel"), false).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(false);
    }
    None
}

/// `text` cut to `width` with «...» at its end (a grid cell's
/// DT_END_ELLIPSIS).
pub fn ellipsize(ui: &egui::Ui, text: &str, font: egui::FontId, width: f32) -> String {
    let w = |s: &str| ui.fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), Color32::BLACK).size().x);
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 0 && w(&format!("{}...", chars[..n].iter().collect::<String>())) > width {
        n -= 1;
    }
    format!("{}...", chars[..n].iter().collect::<String>())
}

/// An auto check box at its template rectangle (flat look): a 13 pt box rounded 3 pt, centred in the row — checked
/// an `accent` fill with a white tick, else a `line` frame on white (`sunken` under the pointer) — the text from
/// 16 pt in.
/// Returns the click.
pub fn win_check(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool) -> bool {
    win_check_ex(ui, r, text, checked, true, false)
}

/// `win_check`, greyed when disabled (the look approximated) and, with
/// BS_LEFTTEXT (`left`), the box at the control's right end and the text
/// right-aligned before it.
pub fn win_check_ex(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool, enabled: bool, left: bool) -> bool {
    let resp = ui.interact(r, place_id(ui, "fv_check", text, r), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    group_item(ui, resp.id, GroupKind::Check, enabled);
    let focused = tab_stop_if(ui, resp.id, StopKind::Other, enabled);
    // The theme's 13 px box, larger at > 100 % (150 %: 20 px).
    let side = crate::dpi::s(13.0);
    let bx = if left { r.right() - side } else { r.left() };
    let b = Rect::from_min_size(Pos2::new(bx, r.top() + ((r.height() - side) / 2.0).floor()), Vec2::splat(side));
    let p = ui.painter();
    if checked {
        p.rect_filled(b, 3.0, if enabled { ACCENT } else { off_ink() });
        let o = b.min;
        let k = side / 13.0;
        p.add(egui::Shape::line(vec![o + Vec2::new(3.0, 6.5) * k, o + Vec2::new(5.5, 9.0) * k, o + Vec2::new(10.0, 4.0) * k], Stroke::new(1.5f32, Color32::WHITE)));
    } else {
        p.rect_filled(b, 3.0, if resp.hovered() && enabled { SUNKEN } else { WINDOW });
        outline(p, b, 3.0, if enabled { LINE } else { BORDER });
    }
    let ink = if enabled { TEXT } else { off_ink() };
    let (shown, font) = fit_dlg(ui, text, r.width() - crate::dpi::dlg_x(19.0));
    let p = ui.painter();
    let t = if left {
        // BS_LEFTTEXT: the text right-aligned 3 px before the box.
        p.text(Pos2::new(b.left() - 3.0, b.center().y), egui::Align2::RIGHT_CENTER, shown, font, ink)
    } else {
        p.text(Pos2::new(r.left() + crate::dpi::s(16.0), b.center().y), egui::Align2::LEFT_CENTER, shown, font, ink)
    };
    if focused && cues(ui) {
        focus_rect(p, t.expand2(Vec2::new(1.0, 1.0)));
    }
    keyboard_free_click(ui, &resp) && enabled
}

/// One visible row of a TreeView.
pub struct TreeRow {
    pub depth: usize,
    pub label: String,
    pub has_children: bool,
    pub expanded: bool,
    pub selected: bool,
}

/// With a dialog up (last pass), its Tab presses are kept from egui — whose
/// own focus move follows the order widgets are drawn, and is decided as a
/// pass begins — for the dialog manager in `Dlg::show`. Called on each
/// pass's raw input before the pass.
pub fn take_dialog_tabs(ctx: &egui::Context, raw: &mut egui::RawInput) {
    let pass = ctx.cumulative_pass_nr();
    let up = ctx.data(|d| d.get_temp::<(u64, Vec<egui::Id>, Vec<egui::Id>)>(egui::Id::new("fv_dlg_seen"))).is_some_and(|(p, cur, prev)| p + 2 >= pass && !(cur.is_empty() && prev.is_empty()));
    if !up {
        return;
    }
    // The arrows too while a control other than an edit has the focus
    // (egui would move its focus by them; a combo takes them instead).
    // (Not while a drop-down list is open: its own keys.)
    let list_open = ctx.data(|d| d.get_temp::<u64>(egui::Id::new("fv_combo_popup"))).is_some_and(|f| f + 2 >= pass);
    let not_edit = !list_open && ctx.data(|d| d.get_temp::<(u64, StopKind)>(egui::Id::new("fv_focus_kind"))).is_some_and(|(p, k)| p + 2 >= pass && k != StopKind::Edit);
    let on_combo = ctx.data(|d| d.get_temp::<(u64, StopKind)>(egui::Id::new("fv_focus_kind"))).is_some_and(|(p, k)| p + 2 >= pass && k == StopKind::Combo);
    let arrow = |k: &egui::Key| matches!(k, egui::Key::ArrowUp | egui::Key::ArrowDown | egui::Key::ArrowLeft | egui::Key::ArrowRight);
    let (mut tabs, mut arrows) = (Vec::new(), Vec::new());
    raw.events.retain(|e| match e {
        egui::Event::Key { key: egui::Key::Tab, pressed, modifiers, .. } => {
            if *pressed {
                tabs.push(modifiers.shift);
            }
            false
        }
        egui::Event::Key { key, pressed, modifiers, .. } if not_edit && arrow(key) => {
            let alt_down = modifiers.alt && *key == egui::Key::ArrowDown;
            // Alt+↓ is the combo box's (it opens its list): kept for it. Any other control ignores it (a Win32
            // dialog does nothing), neither a step nor egui's own move of the focus.
            if alt_down && on_combo {
                return true;
            }
            if *pressed && !alt_down {
                arrows.push(*key);
            }
            false
        }
        _ => true,
    });
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new("fv_tabs"), (pass, tabs));
        d.insert_temp(egui::Id::new("fv_arrows"), (pass, arrows));
    });
}

/// The arrow presses kept from egui this pass (`take_dialog_tabs`), taken.
fn take_arrows(ctx: &egui::Context) -> Vec<egui::Key> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.remove_temp::<(u64, Vec<egui::Key>)>(egui::Id::new("fv_arrows"))).filter(|(p, _)| p + 1 >= pass).map(|a| a.1).unwrap_or_default()
}

/// The arrows for the control `id` that holds the focus: those a dialog
/// kept from egui (`take_dialog_tabs`), or, outside a dialog (the merge
/// bar's combo boxes: ↑ / ↓ change the choice there too), those
/// of this pass, which egui is told not to turn into a focus move (nor Esc
/// into a loss of the focus: a closed list leaves the combo focused).
pub fn focused_arrows(ui: &egui::Ui, id: egui::Id) -> Vec<egui::Key> {
    let ctx = ui.ctx();
    let mut keys = take_arrows(ctx);
    ctx.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
    for k in [egui::Key::ArrowUp, egui::Key::ArrowDown, egui::Key::ArrowLeft, egui::Key::ArrowRight] {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k)) {
            keys.push(k);
        }
    }
    keys
}

/// What a tab stop is, for the keys the dialog manager gives it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StopKind {
    /// A push button: Enter presses it while it has the focus.
    Button,
    /// An edit: the arrows move its caret.
    Edit,
    /// A drop-down list's combo box: Alt+↓ drops the list (any other control ignores that key).
    Combo,
    Other,
}

/// A dialog's tab stops: those drawn this pass, and last pass's (the
/// order Tab follows).
#[derive(Clone, Default)]
struct Ring {
    pass: u64,
    /// This pass's stops with their place in the order.
    stops: Vec<(egui::Id, StopKind, u32)>,
    prev: Vec<(egui::Id, StopKind)>,
    /// This pass's controls for the arrows' groups (whether each starts
    /// one), a group box drawn since the last, and last pass's.
    items: Vec<RawItem>,
    brk: bool,
    /// The next control starts a span of its own (`group_start`).
    start: bool,
    /// The next control continues the group before it (no WS_GROUP).
    cont: bool,
    prev_items: Vec<(egui::Id, GroupKind, bool, bool)>,
}

/// A control as the arrows see it (the dialog manager's
/// GetNextDlgGroupItem): from a push button, a radio or a check box they
/// pass the focus along its group, round from end to start, and an auto
/// radio reached is clicked; other controls keep the arrows. A group
/// (WS_GROUP in the templates) is approximated as a run of controls of
/// one of the first three kinds with no group box drawn between: the
/// templates' radio sets each in their frame and their OK / Cancel pairs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GroupKind {
    Push,
    Radio,
    Check,
    /// A visible, enabled control with no tab stop that takes no key of its own (a progress bar): the
    /// arrows reach it and leave it (as a native dialog's progress bar and push button, no WS_GROUP).
    Bar,
    Other,
    /// A static the dialog manager passes on its way (a label, a group box): an arrow whose next stop is one stays
    /// where it is (the zero, phase-phase and differential quick-analysis pages: ↓ from the span's last control, which
    /// wraps to the static that begins the span, and ↑ from the first radio, whose predecessor is the group
    /// box, move nothing). Never a source of an arrow, never focused.
    Static,
}

/// Register `id` as the next control of the dialog being drawn for the
/// arrows' groups. A disabled one stays in its span (with its WS_GROUP) and
/// the arrows skip it, as the dialog manager does.
fn group_item(ui: &egui::Ui, id: egui::Id, kind: GroupKind, enabled: bool) {
    let ctx = ui.ctx();
    let Some(d) = cur_dlg(ctx) else { return };
    if ctx.data(|m| m.get_temp::<bool>(egui::Id::new("fv_no_span"))).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|m| {
        let r: &mut Ring = m.get_temp_mut_or_default(d.with("fv_tab_ring"));
        if r.items.iter().any(|s| s.id == id) {
            return;
        }
        // Its place in the template's order, where the drawing order differs.
        let place = m.get_temp::<Option<u32>>(egui::Id::new("fv_tab_index")).flatten();
        let r: &mut Ring = m.get_temp_mut_or_default(d.with("fv_tab_ring"));
        let place = place.unwrap_or(10_000 + r.items.len() as u32);
        let (brk, cont) = (r.brk || r.start, r.cont);
        r.items.push(RawItem { id, kind, brk, cont, place, enabled });
        r.brk = false;
        r.cont = false;
        r.start = false;
    });
}

/// The arrows' spans of the dialog `title` as of the last frame, each a run
/// of kinds in the template's order (tests).
#[cfg(test)]
pub fn arrow_spans(ctx: &egui::Context, title: &str) -> Vec<Vec<GroupKind>> {
    let ring: Ring = ctx.data(|d| d.get_temp(egui::Id::new(title).with("fv_tab_ring"))).unwrap_or_default();
    let mut out: Vec<Vec<GroupKind>> = Vec::new();
    for (_, kind, start, enabled) in ring.prev_items {
        if start || out.is_empty() {
            out.push(Vec::new());
        }
        if enabled && kind != GroupKind::Static {
            out.last_mut().unwrap().push(kind);
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// `arrow_spans` with the disabled controls kept (each with whether it is enabled; tests).
#[cfg(test)]
pub fn arrow_spans_all(ctx: &egui::Context, title: &str) -> Vec<Vec<(GroupKind, bool)>> {
    let ring: Ring = ctx.data(|d| d.get_temp(egui::Id::new(title).with("fv_tab_ring"))).unwrap_or_default();
    let mut out: Vec<Vec<(GroupKind, bool)>> = Vec::new();
    for (_, kind, start, enabled) in ring.prev_items {
        if start || out.is_empty() {
            out.push(Vec::new());
        }
        if kind != GroupKind::Static {
            out.last_mut().unwrap().push((kind, enabled));
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// The kind of the control of dialog `title` that holds the focus, among those the arrows see (tests).
#[cfg(test)]
pub fn focused_kind(ctx: &egui::Context, title: &str) -> Option<GroupKind> {
    let ring: Ring = ctx.data(|d| d.get_temp(egui::Id::new(title).with("fv_tab_ring"))).unwrap_or_default();
    let f = ctx.memory(|m| m.focused())?;
    ring.prev_items.iter().find(|s| s.0 == f).map(|s| s.1)
}

/// The kinds of the span (statics left out) holding the focused control of dialog `title` (tests).
#[cfg(test)]
pub fn focused_span(ctx: &egui::Context, title: &str) -> Vec<GroupKind> {
    let ring: Ring = ctx.data(|d| d.get_temp(egui::Id::new(title).with("fv_tab_ring"))).unwrap_or_default();
    let Some(f) = ctx.memory(|m| m.focused()) else { return Vec::new() };
    let Some(at) = ring.prev_items.iter().position(|s| s.0 == f) else { return Vec::new() };
    let start = (0..=at).rev().find(|&k| ring.prev_items[k].2).unwrap_or(0);
    let end = (at + 1..ring.prev_items.len()).find(|&k| ring.prev_items[k].2).unwrap_or(ring.prev_items.len());
    ring.prev_items[start..end].iter().map(|s| s.1).filter(|k| *k != GroupKind::Static).collect()
}

/// A control drawn for the arrows' groups, before the groups are made.
#[derive(Clone, Copy)]
struct RawItem {
    id: egui::Id,
    kind: GroupKind,
    /// A group box was drawn before it.
    brk: bool,
    /// It has no WS_GROUP of its own: it continues the span before it
    /// whatever that holds (the zero page's radios after the combo box of «Ic»).
    cont: bool,
    place: u32,
    enabled: bool,
}

/// The controls in the template's order with whether each starts a group:
/// after a group box, or when it is another kind than the one before it, or
/// a control that keeps the arrows (a label and its combo or edit begin a
/// span in the templates) — unless the template gives it no WS_GROUP.
fn group_list(mut raw: Vec<RawItem>) -> Vec<(egui::Id, GroupKind, bool, bool)> {
    raw.sort_by_key(|i| i.place);
    let mut out: Vec<(egui::Id, GroupKind, bool, bool)> = Vec::new();
    for i in raw {
        // The control after a static continues its span.
        let after_static = out.last().is_some_and(|l| l.1 == GroupKind::Static);
        let start = !i.cont && (i.brk || (!after_static && (i.kind == GroupKind::Static || i.kind == GroupKind::Other || out.last().is_none_or(|l| l.1 != i.kind))));
        out.push((i.id, i.kind, start, i.enabled));
    }
    out
}

/// The next control has a WS_GROUP of its own: it starts a span (a push
/// button after a group box that the drawing order puts elsewhere: print).
pub fn group_start(ui: &egui::Ui) {
    let ctx = ui.ctx();
    if let Some(d) = cur_dlg(ctx) {
        ctx.data_mut(|m| m.get_temp_mut_or_default::<Ring>(d.with("fv_tab_ring")).start = true);
    }
}

/// The next control has no WS_GROUP: it joins the span before it, a combo
/// box included (the zero page: ↑ from «Розрахований» reaches the combo box
/// of «Ic», ↓ from «Виміряний» goes round to it).
pub fn group_continue(ui: &egui::Ui) {
    let ctx = ui.ctx();
    if let Some(d) = cur_dlg(ctx) {
        ctx.data_mut(|m| m.get_temp_mut_or_default::<Ring>(d.with("fv_tab_ring")).cont = true);
    }
}

/// A label or group box lies in the template before the next control, in its span: `starts` when it is the span's
/// first member (a label has WS_GROUP), else it sits inside one (a group box has none). An arrow that reaches it
/// stays where it is (`GroupKind::Static`). Call it right after `tab_index`, before the control. `enabled` is the
/// static's own state: the dialog manager skips a disabled one (a label greys with the control it heads, a group
/// box is always enabled).
pub fn group_static(ui: &egui::Ui, starts: bool, enabled: bool) {
    let ctx = ui.ctx();
    let Some(d) = cur_dlg(ctx) else { return };
    if ctx.data(|m| m.get_temp::<bool>(egui::Id::new("fv_no_span"))).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|m| {
        let place = m.get_temp::<Option<u32>>(egui::Id::new("fv_tab_index")).flatten();
        let r: &mut Ring = m.get_temp_mut_or_default(d.with("fv_tab_ring"));
        let id = d.with(("fv_static", r.items.len()));
        let place = place.unwrap_or(10_000 + r.items.len() as u32);
        r.items.push(RawItem { id, kind: GroupKind::Static, brk: false, cont: !starts, place, enabled });
        r.brk = false;
        r.cont = false;
        r.start = false;
    });
}

/// A group box (no WS_GROUP) closes the span before it: the span's last member is a static, and the next control
/// starts a span of its own (the settings dialog's «...» and its first radio pair).
pub fn group_static_end(ui: &egui::Ui) {
    group_static(ui, false, true);
    group_start(ui);
}

/// A group box drawn: the next control starts a group.
fn group_break(ui: &egui::Ui) {
    let ctx = ui.ctx();
    if let Some(d) = cur_dlg(ctx) {
        ctx.data_mut(|m| m.get_temp_mut_or_default::<Ring>(d.with("fv_tab_ring")).brk = true);
    }
}

/// The item an arrow (`back`: ← / ↑) passes the focus to from `at`.
fn group_step(items: &[(egui::Id, GroupKind, bool, bool)], at: usize, back: bool) -> usize {
    let s = (0..=at).rev().find(|&k| items[k].2).unwrap_or(0);
    let e = (at + 1..items.len()).find(|&k| items[k].2).unwrap_or(items.len());
    let n = e - s;
    // Round the span, past the disabled controls; nothing else enabled: stay.
    // A static met on the way (the span's own first member after a wrap, a group box inside it) is no place
    // for the focus: the arrow moves nothing.
    match (1..n).map(|i| s + (at - s + if back { n - i } else { i }) % n).find(|&k| items[k].3) {
        Some(k) if items[k].1 != GroupKind::Static => k,
        _ => at,
    }
}

/// The stop holding the focus: the focused control when it is one of
/// `ring`, else the first (the dialog's initial focus).
fn focused_stop(ctx: &egui::Context, ring: &[(egui::Id, StopKind)]) -> Option<egui::Id> {
    let f = ctx.memory(|m| m.focused());
    f.filter(|f| ring.iter().any(|s| s.0 == *f)).or_else(|| ring.first().map(|s| s.0))
}

/// The dialog being drawn.
fn cur_dlg(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.data(|d| d.get_temp::<Option<egui::Id>>(egui::Id::new("fv_cur_dlg"))).flatten()
}

/// Register `id` as the next tab stop of the dialog being drawn (in the
/// template's order: the order drawn); whether it holds the focus.
pub fn tab_stop(ui: &egui::Ui, id: egui::Id, kind: StopKind) -> bool {
    // Push buttons, radios and checks registered themselves; the rest
    // keep the arrows.
    group_item(ui, id, GroupKind::Other, true);
    let ctx = ui.ctx();
    // A press on it gives it the focus (a Windows control takes the focus
    // when the button goes down; egui gives none but to its text edits).
    if kind != StopKind::Edit && ctx.input(|i| i.pointer.primary_pressed()) && ctx.read_response(id).is_some_and(|r| r.contains_pointer()) {
        ctx.memory_mut(|m| m.request_focus(id));
    }
    let no_tab = ctx.data(|d| d.get_temp::<bool>(egui::Id::new("fv_no_tab"))).unwrap_or(false);
    let Some(d) = cur_dlg(ctx).filter(|_| !no_tab) else { return ctx.memory(|m| m.has_focus(id)) };
    let place = ctx.data_mut(|m| m.remove_temp::<Option<u32>>(egui::Id::new("fv_tab_index"))).flatten();
    let ring = ctx.data_mut(|m| {
        let r: &mut Ring = m.get_temp_mut_or_default(d.with("fv_tab_ring"));
        let k = place.unwrap_or(10_000 + r.stops.len() as u32);
        r.stops.push((id, kind, k));
        r.prev.clone()
    });
    if ctx.memory(|m| m.has_focus(id)) {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|m| m.insert_temp(egui::Id::new("fv_focus_kind"), (pass, kind)));
    }
    focused_stop(ctx, &ring) == Some(id)
}

/// The next tab stop drawn takes place `n` in its dialog's tab order (the
/// template's z-order where the drawing order differs); the others follow
/// in their drawing order after every numbered one.
pub fn tab_index(ui: &egui::Ui, n: u32) {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_tab_index"), Some(n)));
}

/// `tab_stop` for a control that is one only when `on` (enabled, or a
/// checked radio); otherwise it takes up its `tab_index` all the same.
pub fn tab_stop_if(ui: &egui::Ui, id: egui::Id, kind: StopKind, on: bool) -> bool {
    if on {
        return tab_stop(ui, id, kind);
    }
    // A disabled control stays in its span, skipped when stepping (the dialog
    // manager keeps it there, its WS_GROUP included).
    group_item(ui, id, GroupKind::Other, false);
    ui.ctx().data_mut(|d| d.remove_temp::<Option<u32>>(egui::Id::new("fv_tab_index")));
    false
}

/// Controls drawn in `add` are no tab stops (a template control without
/// WS_TABSTOP, e.g. the record-parameter dialog's sample-rate combo).
pub fn no_tab_stop<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_no_tab"), true));
    let r = add(ui);
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_no_tab"), false));
    r
}

/// Controls drawn in `add` are in none of the dialog's spans (a hosted child
/// dialog with a keyboard of its own: the add-formula dialog's form).
pub fn outside_the_spans<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_no_span"), true));
    let r = add(ui);
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_no_span"), false));
    r
}

/// Whether another push button of the dialog being drawn holds the focus.
fn other_button_focused(ui: &egui::Ui, id: egui::Id) -> bool {
    let ctx = ui.ctx();
    let Some(d) = cur_dlg(ctx) else { return false };
    let ring = ctx.data(|m| m.get_temp::<Ring>(d.with("fv_tab_ring"))).map(|r| r.prev).unwrap_or_default();
    focused_stop(ctx, &ring).is_some_and(|f| f != id && ring.iter().any(|s| s.0 == f && s.1 == StopKind::Button))
}

/// Whether the dialog being drawn shows its focus cues.
pub fn cues(ui: &egui::Ui) -> bool {
    cur_dlg(ui.ctx()).is_some_and(|d| ui.ctx().data(|m| m.get_temp::<bool>(d.with("fv_cues"))).unwrap_or(false))
}

/// What the pointer did to a TreeView's rows this frame.
#[derive(Default)]
pub struct TreeEvents {
    pub clicked: Option<usize>,
    pub double_clicked: Option<usize>,
    pub toggled: Option<usize>,
    /// Each row's image-and-label rect.
    pub rects: Vec<Rect>,
}

/// A TreeView (flat look; geometry measured on Windows 11): 16 px rows indented 19 px a level; with
/// TVS_LINESATROOT a row's line at 11 + 19·depth from the inner left, its
/// image's 16 px cell at 22 + 19·depth and its label 19 px after it (one
/// level less without it: the roots then have no line nor box); dotted
/// `line` lines on every other pixel — the vertical ones on even rows, a
/// row's branch from its line to its image along its middle — continued
/// for the ancestors with later siblings; the ± box 9 px on the line, a
/// flat white box in a `line` frame with the sign 5 px in `text`; the selected
/// label `text` on the `selection` tint. `icon`
/// draws row k's image into its cell; `top_row` scrolls row k to the top
/// this frame. Without the focus (`start_focused` until a press inside,
/// lost to a press outside) the selection is `sunken` behind `text`, as
/// TVS_SHOWSELALWAYS draws it (the finder's tree on opening).
/// `sel_always` (TVS_SHOWSELALWAYS): the selection stays marked, grey,
/// without the focus; else it is not marked then.
#[allow(clippy::too_many_arguments)]
pub fn win_tree(ui: &mut egui::Ui, r: Rect, id: egui::Id, rows: &[TreeRow], lines_at_root: bool, top_row: Option<usize>, start_focused: bool, sel_always: bool, icon: &mut dyn FnMut(&egui::Painter, Rect, usize)) -> TreeEvents {
    let mut ev = TreeEvents::default();
    let focus_id = id.with("fv_tree_focus");
    let stored = ui.data(|d| d.get_temp::<bool>(focus_id));
    let mut focused = stored.unwrap_or(start_focused);
    // A press elsewhere takes the focus — not the one that opened the
    // dialog, in the frame the tree first shows.
    if let Some(p) = ui.input(|i| i.pointer.any_pressed().then(|| crate::lanes::press_pos(i)).flatten()).filter(|_| stored.is_some()) {
        focused = r.contains(p);
    }
    // A tab stop of its dialog: Tab onto it gives it the focus, Tab off
    // takes it.
    tab_stop(ui, id, StopKind::Other);
    let pass = ui.ctx().cumulative_pass_nr();
    if let Some((to, p)) = ui.ctx().data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to"))).filter(|(_, p)| *p == pass) {
        let _ = p;
        focused = to == id;
    }
    ui.data_mut(|d| d.insert_temp(focus_id, focused));
    // Under a message box the focus is the box's: the tree draws as
    // unfocused, its focus back after.
    let focused = focused && !under_message(ui.ctx());
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0, WINDOW);
    outline(&p, r, 0.0, BORDER);
    let inner = r.shrink(1.0);
    // Whether row i has a later sibling (a row of its depth before any
    // shallower one).
    let more: Vec<bool> = (0..rows.len())
        .map(|i| {
            let d = rows[i].depth;
            rows[i + 1..].iter().take_while(|r| r.depth >= d).any(|r| r.depth == d)
        })
        .collect();
    let dot = LINE;
    // Scrolled by whole rows: the window scroll bar (Windows 11's, as the
    // view's) whenever the rows overflow, the wheel three rows a notch.
    // The rows from the font's height at > 100 % (`tree_row_h`).
    let rh = tree_row_h();
    let scroll_id = id.with("fv_tree_scroll");
    let content_h = rh * rows.len() as f32;
    let page = (inner.height() / rh).floor() * rh;
    let max_off = (content_h - page).max(0.0);
    let mut off: f32 = ui.data(|d| d.get_temp(scroll_id)).unwrap_or(0.0);
    if let Some(k) = top_row {
        off = rh * k as f32;
    }
    if ui.rect_contains_pointer(inner) {
        // A notch each (egui-winit merges a frame's notches).
        for dy in ui.input(|i| crate::lanes::wheel_deltas(&i.events)) {
            off -= dy.signum() * 3.0 * rh;
        }
    }
    let sb = crate::dpi::s(17.0);
    let content = if max_off > 0.0 { Rect::from_min_max(inner.min, Pos2::new(inner.right() - sb, inner.bottom())) } else { inner };
    if max_off > 0.0 {
        let bar = Rect::from_min_max(Pos2::new(content.right(), inner.top()), inner.max);
        if let Some(v) = crate::lanes::scrollbar(ui, bar, false, off, max_off, page, rh, page, 0.0) {
            off = v;
        }
    }
    off = ((off / rh).round() * rh).clamp(0.0, max_off);
    ui.data_mut(|d| d.insert_temp(scroll_id, off));
    {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content));
        child.set_clip_rect(content.intersect(ui.clip_rect()));
        let ui = &mut child;
        {
            let all = Rect::from_min_size(Pos2::new(content.left(), content.top() - off), Vec2::new(content.width(), content_h));
            let p = ui.painter().clone();
            let shift = if lines_at_root { 0.0 } else { -19.0 };
            let line_x = |d: usize| all.left() + shift + 11.0 + 19.0 * d as f32;
            let vdots = |x: f32, y0: f32, y1: f32| {
                let mut y = y0;
                while y < y1 {
                    p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::splat(1.0)), 0.0, dot);
                    y += 2.0;
                }
            };
            let mut stack: Vec<usize> = Vec::new();
            for (i, row) in rows.iter().enumerate() {
                let top = all.top() + rh * i as f32;
                let mid = top + (rh / 2.0).floor();
                while stack.last().is_some_and(|&a| rows[a].depth >= row.depth) {
                    stack.pop();
                }
                let lined = lines_at_root || row.depth > 0;
                // The ancestors' lines through this row.
                for &a in &stack {
                    if more[a] && (lines_at_root || rows[a].depth > 0) {
                        vdots(line_x(rows[a].depth), top, top + rh);
                    }
                }
                let x = line_x(row.depth);
                if lined {
                    let first_root = i == 0;
                    vdots(x, if first_root { mid } else { top }, if more[i] { top + rh } else { mid + 1.0 });
                    let mut hx = x + 2.0;
                    while hx < x + 11.0 {
                        p.rect_filled(Rect::from_min_size(Pos2::new(hx, mid), Vec2::splat(1.0)), 0.0, dot);
                        hx += 2.0;
                    }
                    if row.has_children {
                        let b = Rect::from_min_size(Pos2::new(x - 4.0, mid - 4.0), Vec2::splat(9.0));
                        // A flat box with a `muted` sign.
                        p.rect_filled(b, 2.0, WINDOW);
                        outline(&p, b, 2.0, MUTED);
                        let sign = Stroke::new(1.0f32, MUTED);
                        p.hline(b.left() + 2.0..=b.right() - 2.0, b.center().y, sign);
                        if !row.expanded {
                            p.vline(b.center().x, b.top() + 2.0..=b.bottom() - 2.0, sign);
                        }
                        if ui.interact(b.expand(2.0), id.with(("box", i)), egui::Sense::click()).clicked() {
                            ev.toggled = Some(i);
                        }
                    }
                }
                let cell = Rect::from_min_size(Pos2::new(x + 11.0, mid - 8.0), Vec2::splat(16.0));
                icon(&p, cell, i);
                let g = ui.fonts(|f| f.layout_no_wrap(row.label.clone(), dlg_font(), TEXT));
                let lr = Rect::from_min_size(Pos2::new(cell.left() + 19.0, top), Vec2::new(g.size().x + 5.0, rh));
                if row.selected && (focused || sel_always) {
                    p.rect_filled(lr, 3.0, if focused { crate::theme::CHECKED } else { SUNKEN });
                }
                p.galley(Pos2::new(lr.left() + 2.0, (mid - g.size().y / 2.0).round()), g, if row.selected && focused { ACCENT } else { TEXT });
                let hit = Rect::from_min_max(Pos2::new(cell.left(), top), lr.max);
                ev.rects.push(hit);
                let resp = ui.interact(hit, id.with(("item", i)), egui::Sense::click());
                if resp.clicked() {
                    ev.clicked = Some(i);
                }
                if resp.double_clicked() {
                    ev.double_clicked = Some(i);
                }
                stack.push(i);
            }
        }
    }
    ev
}

/// A window with no tab stop that the dialog manager's arrows still reach and leave (a progress bar,
/// the quick-analysis sheet's page list): it joins the arrow span being drawn and can hold the focus
/// (a press on it gives none).
pub fn arrow_only_stop(ui: &egui::Ui, id: egui::Id, r: Rect, enabled: bool) {
    arrow_stop(ui, id, r, enabled, GroupKind::Bar, true);
}

/// A control with no tab stop that keeps the arrows (the property sheet's SysTabControl32, after the page
/// list on the formula page): with `in_span` the arrows reach it along its span
/// (`group_continue` before it) and never leave it; without, it is only a focus holder (the other pages).
/// In the dialog manager's Tab order it is the end: Tab from it goes to the first stop, Shift+Tab to the
/// last one (formula page: Tab -> the page's first control, Shift+Tab -> the last button).
/// Returns the arrow keys pressed while it holds the focus (the caller reads ← / →).
pub fn arrow_keeper_at_end(ui: &egui::Ui, id: egui::Id, r: Rect, in_span: bool) -> Vec<egui::Key> {
    arrow_stop(ui, id, r, true, GroupKind::Other, in_span);
    if let Some(d) = cur_dlg(ui.ctx()) {
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx().data_mut(|m| m.insert_temp(d.with("fv_tab_end"), (pass, id)));
    }
    if ui.ctx().memory(|m| m.has_focus(id)) {
        take_arrows(ui.ctx())
    } else {
        Vec::new()
    }
}

fn arrow_stop(ui: &egui::Ui, id: egui::Id, r: Rect, enabled: bool, kind: GroupKind, in_span: bool) {
    ui.interact(r, id, egui::Sense::focusable_noninteractive());
    if in_span {
        group_item(ui, id, kind, enabled);
    }
    if ui.ctx().memory(|m| m.has_focus(id)) {
        // The dialog manager takes its arrows too (it is no edit).
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_focus_kind"), (pass, StopKind::Other)));
    }
}

/// A progress bar (msctls_progress32, Windows 11 theme; not measured —
/// none stayed up long enough): a (188) frame on (230), the done
/// part (6, 176, 37).
pub fn win_progress(ui: &egui::Ui, r: Rect, fraction: f32) {
    // A member of the dialog's arrow span (it has no tab stop): the focus can sit on it.
    arrow_only_stop(ui, place_id(ui, "fv_progress", "", r), r, true);
    let p = ui.painter();
    let rd = (r.height() / 2.0).min(crate::dpi::s(4.0));
    p.rect_filled(r, rd, SUNKEN);
    outline(p, r, rd, BORDER);
    let inner = r.shrink(1.0);
    let w = (inner.width() * fraction.clamp(0.0, 1.0)).round();
    if w > 0.0 {
        p.rect_filled(Rect::from_min_size(inner.min, Vec2::new(w, inner.height())), (rd - 1.0).max(0.0), ACCENT);
    }
}

/// A TreeView's row: 16 px, the font's height + 3 at > 100 % (19 / 22).
pub fn tree_row_h() -> f32 {
    (crate::dpi::base_units().1 as f32 + 3.0).max(16.0)
}

/// A combo box's closed height (Windows for the template font): 21 px,
/// the font's height + 8 at > 100 %.
pub fn combo_h() -> f32 {
    crate::dpi::base_units().1 as f32 + 8.0
}

/// The look of a closed combo box (flat look): white with the `border` outline (a drop-down list under the pointer
/// `sunken`; an editable one a white field with an `accent` outline under it), `sunken` with a pale outline when
/// disabled; while its list is open an `accent` outline. The chevron: a 1.5 pt `muted` V at the right.
fn combo_face(ui: &egui::Ui, r: Rect, edit: bool, enabled: bool, open: bool, hover: bool) {
    let p = ui.painter();
    let rd = if edit { crate::dpi::s(4.0) } else { radius() };
    let (fill, edge) = if open {
        (WINDOW, ACCENT)
    } else if !enabled {
        (SUNKEN, BORDER)
    } else if edit {
        (WINDOW, if hover { ACCENT } else { BORDER })
    } else {
        (if hover { SUNKEN } else { WINDOW }, BORDER)
    };
    p.rect_filled(r, rd, fill);
    outline(p, r, rd, edge);
    let ink = if enabled { MUTED } else { off_ink() };
    let (x, y) = (r.right(), r.center().y);
    let k = crate::dpi::k();
    p.add(egui::Shape::line(vec![Pos2::new(x - 12.0 * k, y - 2.0 * k), Pos2::new(x - 8.5 * k, y + 1.5 * k), Pos2::new(x - 5.0 * k, y - 2.0 * k)], Stroke::new(1.5f32, ink)));
}

/// An open drop-down list owns Enter and Esc (a Win32 list's keys:
/// Enter picks the highlighted item and the dialog stays): at a frame's
/// start, while a list was open in the last one, they are taken out of the
/// input before any dialog reads them, and kept for the list.
pub fn route_combo_keys(ctx: &egui::Context) {
    let id = egui::Id::new("fv_combo_popup");
    let pass = ctx.cumulative_pass_nr();
    let open = ctx.data(|d| d.get_temp::<u64>(id)).is_some_and(|f| f + 1 >= pass);
    let keys = if open { ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))) } else { (false, false) };
    ctx.data_mut(|d| d.insert_temp(id.with("keys"), keys));
}

/// Enter and Esc for an open list: pressed, or routed to it.
fn combo_keys(ctx: &egui::Context) -> (bool, bool) {
    let (enter, esc) = ctx.data(|d| d.get_temp::<(bool, bool)>(egui::Id::new("fv_combo_popup").with("keys"))).unwrap_or_default();
    ctx.input(|i| (enter || i.key_pressed(egui::Key::Enter), esc || i.key_pressed(egui::Key::Escape)))
}

/// A combo box's drop-down list under `r` (a Win32 list's geometry): its width, a 1 pt
/// `line` border, 13 px items, the one under the pointer (at first
/// the current one) white on (0, 120, 212), a soft shadow at the right.
/// Returns the item picked; closes on a pick or a press elsewhere.
pub fn combo_popup(ui: &egui::Ui, r: Rect, id: egui::Id, items: &[String], current: Option<usize>) -> Option<usize> {
    // Items the font's height (13 px at 100 %).
    combo_popup_in(ui, r, id, items, current, crate::dpi::base_units().1 as f32, dlg_font())
}

/// [`combo_popup`] with items `ih` high and their text in `font`: a property grid's in-place list takes the
/// grid's font, its items that font's height — the grid's row less 4 px (at 125 / 150 %).
pub fn combo_popup_in(ui: &egui::Ui, r: Rect, id: egui::Id, items: &[String], current: Option<usize>, ih: f32, font: egui::FontId) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let open_id = id.with("open");
    let mut picked = None;
    let list = Rect::from_min_size(Pos2::new(r.left(), r.bottom()), Vec2::new(r.width(), 2.0 + ih * items.len() as f32));
    let area = egui::Area::new(id.with("popup")).order(egui::Order::Foreground).fixed_pos(list.min).show(&ctx, |ui| {
        ui.allocate_exact_size(list.size(), egui::Sense::hover());
        let p = ui.painter();
        // The list: white, a 1 pt `line` border, a pale shadow under it.
        p.rect_filled(list.translate(Vec2::new(0.0, 2.0)).expand(1.0), radius(), Color32::from_black_alpha(14));
        p.rect_filled(list, radius(), WINDOW);
        outline(p, list, radius(), LINE);
        let hover = ui.input(|i| i.pointer.interact_pos()).filter(|q| list.contains(*q)).and_then(|q| {
            let k = ((q.y - list.top() - 1.0) / ih).floor();
            (k >= 0.0 && (k as usize) < items.len()).then_some(k as usize)
        });
        // The keyboard's item: ↑ / ↓ move it from the current one, Enter
        // picks it (a Win32 list's keys); the pointer's item wins.
        let key_id = id.with("key_hot");
        let mut key_hot: Option<usize> = ui.data(|d| d.get_temp(key_id)).unwrap_or(current);
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        let enter = combo_keys(ui.ctx()).0;
        if !items.is_empty() && (up || down) {
            let k = key_hot.map_or(0, |k| if down { (k + 1).min(items.len() - 1) } else { k.saturating_sub(1) });
            key_hot = Some(k);
        }
        if hover.is_some() {
            key_hot = hover;
        }
        ui.data_mut(|d| d.insert_temp(key_id, key_hot));
        if enter {
            picked = key_hot;
        }
        let hot = key_hot;
        // Long items are cut at the list's edge.
        let text_p = p.with_clip_rect(list.shrink(1.0));
        for (k, t) in items.iter().enumerate() {
            let row = Rect::from_min_size(Pos2::new(list.left() + 1.0, list.top() + 1.0 + ih * k as f32), Vec2::new(list.width() - 2.0, ih));
            if hot == Some(k) {
                p.rect_filled(row.shrink2(Vec2::new(crate::dpi::s(2.0), 0.0)), crate::dpi::s(3.0), SUNKEN);
            }
            let ink = TEXT;
            text_p.text(row.left_center() + Vec2::new(2.0, 0.0), egui::Align2::LEFT_CENTER, t, font.clone(), ink);
        }
        if ui.input(|i| i.pointer.primary_released()) && hover.is_some() {
            picked = hover;
        }
    });
    let outside = ctx.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default()) && !r.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default());
    if picked.is_some() || outside || combo_keys(&ctx).1 {
        ctx.data_mut(|d| {
            d.insert_temp(open_id, false);
            d.remove::<Option<usize>>(id.with("key_hot"));
        });
    } else {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_combo_popup"), pass));
    }
    picked
}

/// A drop-down list combo (CBS_DROPDOWNLIST) at its closed rectangle:
/// returns the item picked from its list.
pub fn win_combo_list(ui: &mut egui::Ui, r: Rect, id: egui::Id, items: &[String], current: usize, enabled: bool) -> Option<usize> {
    win_combo_list_in(ui, r, id, items, current, enabled, dlg_font())
}

/// [`win_combo_list`] with its text in `font` (a control bar's 9 pt UI
/// font); `current` past the items shows an empty field.
pub fn win_combo_list_in(ui: &mut egui::Ui, r: Rect, id: egui::Id, items: &[String], current: usize, enabled: bool, font: egui::FontId) -> Option<usize> {
    let r = Rect::from_min_size(r.min, Vec2::new(r.width(), combo_h()));
    let resp = ui.interact(r, id, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let focused = tab_stop_if(ui, resp.id, StopKind::Combo, enabled);
    let open_id = id.with("open");
    let mut open = enabled && ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    // The pointer opens it; Enter goes to the default button and Space does
    // nothing (a CBS_DROPDOWNLIST).
    if resp.clicked_by(egui::PointerButton::Primary) {
        open = !open;
        ui.data_mut(|d| d.insert_temp(open_id, open));
    }
    combo_face(ui, r, false, enabled, open, resp.hovered() && enabled);
    let ink = if enabled { TEXT } else { off_ink() };
    let text_r = Rect::from_min_max(r.min + Vec2::new(4.0, 0.0), Pos2::new(r.right() - crate::dpi::s(17.0), r.bottom()));
    if let Some(t) = items.get(current) {
        ui.painter().with_clip_rect(text_r).text(text_r.left_center(), egui::Align2::LEFT_CENTER, t, font, ink);
    }
    if focused && cues(ui) && !open {
        focus_rect(ui.painter(), Rect::from_min_max(r.min + Vec2::new(3.0, 3.0), Pos2::new(r.right() - crate::dpi::s(17.0) - 2.0, r.bottom() - 3.0)));
    }
    if open {
        return combo_popup(ui, r, id, items, (current < items.len()).then_some(current));
    }
    // Closed with the focus: F4 and Alt+↓ drop the list (e.g. the merge bar's
    // method combo box; Space does nothing), ↑ / ↓ pick the previous / next
    // item.
    if resp.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F4) || i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)) {
        ui.data_mut(|d| d.insert_temp(open_id, true));
        return None;
    }
    if resp.has_focus() && !items.is_empty() {
        let keys = focused_arrows(ui, resp.id);
        let up = keys.iter().any(|k| matches!(k, egui::Key::ArrowUp | egui::Key::ArrowLeft));
        let down = keys.iter().any(|k| matches!(k, egui::Key::ArrowDown | egui::Key::ArrowRight));
        if down && current + 1 < items.len() {
            return Some(current + 1);
        }
        if up && current > 0 && current <= items.len() {
            return Some(current - 1);
        }
    }
    None
}

/// An editable combo (CBS_DROPDOWN) at its closed rectangle: the edit over
/// the field (`focus` selects its text and focuses it), the button at the
/// right opening the list; returns the item picked.
pub fn win_combo_edit(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, items: &[String], focus: bool) -> Option<usize> {
    let r = Rect::from_min_size(r.min, Vec2::new(r.width(), combo_h()));
    let button = Rect::from_min_max(Pos2::new(r.right() - crate::dpi::s(17.0), r.top()), r.max);
    let resp = ui.interact(button, id, egui::Sense::click());
    let open_id = id.with("open");
    let mut open = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(open_id, open));
    }
    let hover = ui.rect_contains_pointer(r);
    combo_face(ui, r, true, true, open, hover);
    let field = Rect::from_min_max(r.min + Vec2::new(3.0, 3.0), Pos2::new(button.left(), r.bottom() - 3.0));
    let mut out = egui::TextEdit::singleline(text).frame(false).font(dlg_font()).margin(egui::Margin::symmetric(1.0, 0.0)).desired_width(field.width()).show(&mut ui.new_child(egui::UiBuilder::new().max_rect(field)));
    tab_stop(ui, out.response.id, StopKind::Edit);
    if focus {
        out.response.request_focus();
        let n = text.chars().count();
        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
        out.state.store(ui.ctx(), out.response.id);
    }
    if open {
        let cur = items.iter().position(|t| t == text);
        if let Some(k) = combo_popup(ui, r, id, items, cur) {
            *text = items[k].clone();
            return Some(k);
        }
    }
    None
}

/// A caption bar's close button: 17 × 17 at (the bar's right − 20, the
/// box's top), its cross, the hot look only under the pointer, a «Close»
/// tip (the plain box 18 px under the pointer, 3 px inside the screen's
/// right edge). Returns a click.
pub fn caption_close(ui: &mut egui::Ui, bar: Rect, id: egui::Id) -> bool {
    use crate::dpi::s;
    let r = Rect::from_min_size(Pos2::new(bar.right() - s(20.0), bar.top()), Vec2::splat(s(17.0)));
    let resp = ui.interact(r, id, egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, radius(), SUNKEN);
    }
    crate::tips::pointer_tip_inset(ui, &resp, crate::tips::TipImage::None, "", &tr("btn-close"), false, 3.0);
    // The glyph: a 1.5 pt cross in `muted`.
    let g = Rect::from_center_size(r.center(), Vec2::splat(crate::dpi::s(8.0)));
    let st = Stroke::new(1.5f32, MUTED);
    ui.painter().line_segment([g.left_top(), g.right_bottom()], st);
    ui.painter().line_segment([g.right_top(), g.left_bottom()], st);
    resp.clicked()
}

/// A transparent full-screen layer at `order` that swallows the pointer
/// below a modal window (the windows of a higher order stay live).
pub fn modal_backdrop(ctx: &egui::Context, id: &str, order: egui::Order) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_modal_pass"), pass));
    backdrop(ctx, id, order);
}

/// The layer of [`modal_backdrop`] alone (the frame's own, while a modal
/// window is up: not itself a reason to be modal).
pub fn backdrop(ctx: &egui::Context, id: &str, order: egui::Order) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new(id)).order(order).fixed_pos(screen.min).show(ctx, |ui| {
        ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
    });
}

/// The icon of a message box: the exclamation by default (an OK or OK /
/// Cancel box), the question for a Yes / No (/ Cancel) box, the error mark
/// where a box asks for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MsgIcon {
    #[default]
    Exclamation,
    Error,
    Question,
}

/// A message box's client (the layout is Windows' MessageBox, the look flat): a white area —
/// the 32 px icon at (21, 23) (our drawing of the system icons), the text
/// from x 61 centred on the icon's middle, 31 px clear at the right, at
/// least 23 px above and below — over a 42 px `sunken` strip with the buttons
/// (75 × 23, 10 px down, 10 px apart, the last 15 px from the right edge);
/// the first is the default one, with the focus rectangle. As the dialog
/// manager runs it: ← / → (↑ / ↓) move the focus along the buttons,
/// round from the last to the first (one group, `GroupKind`); «Так» and «Ні» (`btn-yes`, `btn-no`) have
/// their first letter underlined with the cues, and that letter pressed
/// presses the button. Returns the button pressed.
pub fn message_box(ui: &mut egui::Ui, icon: MsgIcon, text: &str, buttons: &[&str]) -> Option<usize> {
    let pass = ui.ctx().cumulative_pass_nr();
    let shown_before = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("fv_msgbox_pass"))).is_some_and(|p| p + 1 >= pass);
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_msgbox_pass"), pass));
    // The focus rectangle only with the focus cues on: a box raised by a
    // key shows it, one raised by a click not until a key is pressed in it
    // (an OK clicked — no dotted frame).
    let cues_id = egui::Id::new("fv_msgbox_cues");
    let cues = if shown_before { ui.ctx().data(|d| d.get_temp::<bool>(cues_id)).unwrap_or(true) } else { ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("fv_last_input_key"))).unwrap_or(true) }
        || ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
    ui.ctx().data_mut(|d| d.insert_temp(cues_id, cues));
    // The box's buttons draw their focus by the box's own rule.
    if let Some(d) = cur_dlg(ui.ctx()) {
        ui.ctx().data_mut(|m| m.insert_temp(d.with("fv_cues"), cues));
    }
    // Windows' own box, at the system DPI: its font, icon, margins and
    // buttons grown with it.
    use crate::dpi::s;
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let g = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::BLACK));
    let n = buttons.len() as f32;
    let side = crate::dpi::img(32.0);
    let (bw, bh, gap) = (s(75.0), s(23.0), s(10.0));
    let w = (s(61.0) + g.size().x + s(31.0)).max(s(15.0) + bw * n + gap * (n - 1.0) + s(15.0)).ceil();
    let white_h = (s(23.0) + side + s(23.0)).max(g.size().y + s(46.0)).ceil();
    let (client, _) = ui.allocate_exact_size(Vec2::new(w, white_h + s(42.0)), egui::Sense::hover());
    let white = Rect::from_min_size(client.min, Vec2::new(w, white_h));
    ui.painter().rect_filled(white, 0.0, WINDOW);
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(client.left(), white.bottom()), client.max), 0.0, SUNKEN);
    ui.painter().hline(client.left()..=client.right(), white.bottom() + 0.5, Stroke::new(1.0f32, BORDER));
    let cell = Rect::from_min_size(white.min + Vec2::new(s(21.0), s(23.0)), Vec2::splat(side));
    message_icon(ui.painter(), cell, icon);
    let mid = if g.size().y > side { white.center().y } else { cell.center().y };
    ui.painter().galley(Pos2::new(white.left() + s(61.0), (mid - g.size().y / 2.0).round()), g, TEXT);
    let mut pressed = None;
    let mut ids = Vec::new();
    let typed: Vec<String> = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.to_lowercase()) } else { None }).collect());
    for (k, label) in buttons.iter().enumerate() {
        let x = client.right() - s(15.0) - bw * (n - k as f32) - gap * (n - 1.0 - k as f32);
        let r = Rect::from_min_size(Pos2::new(x, white.bottom() + gap), Vec2::new(bw, bh));
        let resp = win_button(ui, r, label, k == 0);
        if resp.clicked() {
            pressed = Some(k);
        }
        // user32's mnemonics: the first letter of «&Yes» / «&No» (in the interface language).
        if *label == tr("btn-yes") || *label == tr("btn-no") {
            let first: String = label.chars().take(1).collect();
            if cues {
                let face = r.shrink(1.0);
                let w = |t: &str| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), dlg_font(), Color32::BLACK).size());
                let (all, one) = (w(label), w(&first));
                let x0 = (face.center().x - all.x / 2.0).round();
                let y = (face.center().y - all.y / 2.0).round() + all.y - 2.0;
                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x0 + one.x.round(), y + 1.0)), 0.0, TEXT);
            }
            if typed.iter().any(|t| *t == first.to_lowercase()) {
                pressed = Some(k);
            }
        }
        ids.push(resp.id);
    }
    // The default (first) button holds the focus from the start, as in
    // Windows' message box, so the arrows find it.
    let at = ids.iter().position(|id| ui.memory(|m| m.has_focus(*id)));
    if at.is_none() && pressed.is_none() {
        // The control it takes the focus from is its owner's to restore.
        let prev = ui.memory(|m| m.focused());
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_box_took"), prev));
        ui.memory_mut(|m| m.request_focus(ids[0]));
    }
    pressed
}

/// A system file dialog owned by the frame: the
/// frame disabled while it is up and the dialog kept in front of it (an
/// unowned one let a click on the frame raise the frozen frame over the dialog).
pub fn file_dialog() -> rfd::FileDialog {
    let d = rfd::FileDialog::new();
    #[cfg(windows)]
    if let Some(o) = Owner::active() {
        return d.set_parent(&o);
    }
    d
}

/// The thread's active window (the frame, as a command runs) as a
/// system dialog's owner.
#[cfg(windows)]
pub struct Owner(std::num::NonZeroIsize);

#[cfg(windows)]
impl Owner {
    pub fn active() -> Option<Owner> {
        // SAFETY: no arguments; the calling (UI) thread's active window.
        let h = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        // An outside diagram window active: the main window owns the dialog (#156).
        std::num::NonZeroIsize::new(crate::views::outside::dialog_owner(h as isize)).map(Owner)
    }

    pub fn hwnd(&self) -> windows_sys::Win32::Foundation::HWND {
        self.0.get() as windows_sys::Win32::Foundation::HWND
    }
}

#[cfg(windows)]
impl raw_window_handle::HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let raw = raw_window_handle::RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(self.0));
        // SAFETY: the frame outlives the dialog it owns (the call blocks).
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw) })
    }
}

#[cfg(windows)]
impl raw_window_handle::HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}

/// The focus rectangle: a 1 pt `accent` outline, corners rounded 2 pt.
pub fn focus_rect(p: &egui::Painter, r: Rect) {
    p.rect_stroke(r.shrink(0.5), 2.0, Stroke::new(1.0f32, ACCENT));
}

/// Our drawing of a message icon in its 32 pt cell, flat: the error a `visor`-red disc with a white ✕; the question
/// an `accent` disc with a white «?»; the exclamation an amber rounded triangle with a dark «!».
fn message_icon(p: &egui::Painter, r: Rect, icon: MsgIcon) {
    let c = r.center();
    // The 32 pt icon's drawing stretched with its cell at > 100 %.
    let k = r.width() / 32.0;
    match icon {
        MsgIcon::Error => {
            p.circle_filled(c, 15.5 * k, crate::theme::ERROR);
            let st = Stroke::new(2.5f32 * k, Color32::WHITE);
            p.line_segment([c + Vec2::new(-5.5, -5.5) * k, c + Vec2::new(5.5, 5.5) * k], st);
            p.line_segment([c + Vec2::new(-5.5, 5.5) * k, c + Vec2::new(5.5, -5.5) * k], st);
        }
        MsgIcon::Question => {
            p.circle_filled(c, 15.5 * k, ACCENT);
            p.text(c + Vec2::new(0.0, 0.5), egui::Align2::CENTER_CENTER, "?", p.ctx().fonts(|f| crate::lanes::bold_font(f, 22.0 * k)).unwrap_or_else(|| egui::FontId::proportional(22.0 * k)), Color32::WHITE);
        }
        MsgIcon::Exclamation => {
            let amber = crate::theme::WARNING;
            let (top, bl, br) = (Pos2::new(c.x, r.top() + 2.0), Pos2::new(r.left() + 2.0, r.bottom() - 3.0), Pos2::new(r.right() - 2.0, r.bottom() - 3.0));
            p.add(egui::Shape::convex_polygon(vec![top, br, bl], amber, Stroke::new(3.0f32 * k, amber)));
            p.line_segment([Pos2::new(c.x, c.y - 4.0 * k), Pos2::new(c.x, c.y + 5.0 * k)], Stroke::new(2.5f32 * k, Color32::WHITE));
            p.circle_filled(Pos2::new(c.x, c.y + 9.0 * k), 1.6 * k, Color32::WHITE);
        }
    }
}

/// Whether a dialog window (egui's `Order::Middle` layer, where every
/// `egui::Window` of ours lives or puts its backdrop) was shown last frame.
/// A floating diagram pane is a Middle window too but no dialog: it is an
/// ordinary tool window and the frame keeps working;
/// `panes` every pane ([`crate::docking::Docks::ids`]).
pub fn window_up(ctx: &egui::Context, panes: &[(crate::app::PaneId, u64)]) -> bool {
    // A backdrop shown in the last pass counts too, whatever its order (a
    // message box over a dialog sits above the Middle windows).
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(egui::Id::new("fv_modal_pass"))).is_some_and(|p| p + 1 >= pass)
        || ctx.memory(|m| m.areas().visible_layer_ids().iter().any(|l| l.order == egui::Order::Middle && !crate::views::is_floating_pane_layer(*l, panes)))
}

impl App {
    pub fn dialogs_ui(&mut self, ctx: &egui::Context) {
        self.about_window(ctx);
        self.windows_dialog(ctx);
        self.comment_window(ctx);
        self.channel_map_window(ctx);
        self.color_window(ctx);
        self.finder_window(ctx);
        self.loading_window(ctx);
        self.record_dialogs_ui(ctx);
        self.quick_sheet_window(ctx);
        self.formula_dlg_window(ctx);
        self.save_prompt_window(ctx);
    }

    /// «Завантаження осцилограми»: an indeterminate progress bar per large file
    /// being read, and «Скасувати», which abandons that open.
    fn loading_window(&mut self, ctx: &egui::Context) {
        self.poll_loading();
        if self.loading.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let now = ctx.input(|i| i.time);
        let mut cancel = None;
        // The loading dialog: a progress bar 0..100 and «Скасувати», no close box, no
        // text; the bar is set every 500 ms.
        for (i, l) in self.loading.iter_mut().enumerate().filter(|(_, l)| l.big) {
            if now - l.shown.1 >= 0.5 {
                l.shown = (l.progress.percent(), now);
            }
            // Its template: 200 × 25 DLU (300 × 41 px), no WS_SYSMENU — no
            // close button; the bar at 5, 7 and «Скасувати» at 135, 6.
            crate::dialogs::dlg(ctx, tr("loading-title")).id(egui::Id::new(("fv_loading", i))).margin(0.0).no_close().collapsible(false).resizable(false).show(ctx, |ui| {
                let (client, _) = ui.allocate_exact_size(dlu_size(200, 25), egui::Sense::hover());
                win_progress(ui, dlu(client, 5, 7, 120, 11), l.shown.0 as f32 / 100.0);
                // No WS_GROUP on «Скасувати»: it is in the bar's span (template).
                group_continue(ui);
                if win_button(ui, dlu(client, 135, 6, 60, 12), &tr("btn-cancel"), false).clicked() {
                    cancel = Some(i);
                }
            });
        }
        // «Скасувати» sets the flag the readers poll; the open is abandoned.
        if let Some(i) = cancel {
            self.loading[i].progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.loading.remove(i);
        }
    }

    /// Channel-role assignment (not «Відображення каналів», the visibility grid,
    /// `chandlg`): pick which analog channel plays Ua/Ub/Uc and Ia/Ib/Ic
    /// for our analyses and diagrams. Pre-filled from the names.
    fn channel_map_window(&mut self, ctx: &egui::Context) {
        if !self.show_channel_map {
            return;
        }
        let mut open = true;
        crate::dialogs::dlg(ctx, tr("chanmap-title"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                let Some(d) = self.active.and_then(|a| self.docs.get_mut(a)) else {
                    ui.label(tr("chanmap-none-active"));
                    return;
                };
                let ids: Vec<(usize, String)> = d
                    .osc
                    .analog
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (i, format!("{} [{}]", c.id, c.unit)))
                    .collect();
                ui.label(tr("chanmap-currents"));
                let calc_ib = d.analysis.calc_ib;
                egui::Grid::new("imap").num_columns(2).spacing([crate::dpi::s(10.0), crate::dpi::s(4.0)]).show(ui, |ui| {
                    role_combo(ui, "Ia:", &mut d.analysis.i_abc[0], &ids, true);
                    ui.end_row();
                    role_combo(ui, "Ib:", &mut d.analysis.i_abc[1], &ids, !calc_ib);
                    ui.end_row();
                    role_combo(ui, "Ic:", &mut d.analysis.i_abc[2], &ids, true);
                    ui.end_row();
                });
                ui.checkbox(&mut d.analysis.calc_ib, tr("chanmap-calc-ib"));
                ui.separator();
                ui.label(tr("chanmap-voltages"));
                egui::Grid::new("umap").num_columns(2).spacing([crate::dpi::s(10.0), crate::dpi::s(4.0)]).show(ui, |ui| {
                    role_combo(ui, "Ua:", &mut d.analysis.u_abc[0], &ids, true);
                    ui.end_row();
                    role_combo(ui, "Ub:", &mut d.analysis.u_abc[1], &ids, true);
                    ui.end_row();
                    role_combo(ui, "Uc:", &mut d.analysis.u_abc[2], &ids, true);
                    ui.end_row();
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(tr("chanmap-note"))
                    .small()
                    .weak(),
                );
            });
        self.show_channel_map = open;
    }

    /// `Command::About`, the about box:
    /// a borderless 630 × 400 modal centred on the main window over its own
    /// picture (drawn here: the program's title on a (51,104,154) ground);
    /// white Verdana 14 text at (35,300)
    /// — the version, then the site and support lines —, the two links
    /// underlined in (0,172,134) with a hand cursor, the bottom-right corner
    /// (530,350)–(630,400) closing it; Esc / Enter close it too. The texts
    /// are this program's own.
    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        const BG: egui::Color32 = egui::Color32::from_rgb(51, 104, 154);
        const LINK: egui::Color32 = egui::Color32::from_rgb(0, 172, 134);
        const SITE: &str = "https://github.com/dmytrobsp/fastview-rea";
        const ISSUES: &str = "https://github.com/dmytrobsp/fastview-rea/issues";
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter));
        modal_backdrop(ctx, "fv_about_block", egui::Order::Middle);
        let size = Vec2::new(630.0, 400.0);
        egui::Area::new(egui::Id::new("fv_about"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let p = ui.painter();
                let o = rect.min;
                p.rect_filled(rect, 0.0, BG);
                // The name in large type, the words it stands for under it (no mark, no maker).
                p.text(o + Vec2::new(36.0, 44.0), egui::Align2::LEFT_TOP, crate::app::APP_TITLE, egui::FontId::proportional(34.0), egui::Color32::WHITE);
                p.text(o + Vec2::new(38.0, 92.0), egui::Align2::LEFT_TOP, &crate::app::about_lines()[0], egui::FontId::proportional(15.0), egui::Color32::WHITE);
                p.text(o + Vec2::new(38.0, 116.0), egui::Align2::LEFT_TOP, crate::app::about_lines()[1..].join("\n"), egui::FontId::proportional(14.0), egui::Color32::from_gray(220));
                // The text block at (35,300), 14 px lines.
                let font = egui::FontId::proportional(12.5);
                let line = |k: f32| o + Vec2::new(35.0, 300.0 + 14.0 * k);
                p.text(line(0.0), egui::Align2::LEFT_TOP, tr_args("about-version", &[("version", env!("CARGO_PKG_VERSION").into())]), font.clone(), egui::Color32::WHITE);
                let link = |k: f32, label: &str, text: &str, url: &str| {
                    let g = p.text(line(k), egui::Align2::LEFT_TOP, label, font.clone(), egui::Color32::WHITE);
                    let at = egui::pos2(g.right() + 4.0, g.top());
                    let r = p.text(at, egui::Align2::LEFT_TOP, text, font.clone(), LINK);
                    p.hline(r.x_range(), r.bottom(), egui::Stroke::new(1.0f32, LINK));
                    let resp = ui.interact(r, ui.id().with(url), egui::Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        crate::shell::open_url(url);
                    }
                };
                link(1.0, &tr("about-site"), "github.com/dmytrobsp/fastview-rea", SITE);
                link(2.0, &tr("about-feedback"), "github.com/dmytrobsp/fastview-rea/issues", ISSUES);
                // The close corner.
                let corner = Rect::from_min_max(o + Vec2::new(530.0, 350.0), o + Vec2::new(630.0, 400.0));
                p.text(corner.center(), egui::Align2::CENTER_CENTER, tr("about-close"), egui::FontId::proportional(14.0), egui::Color32::WHITE);
                let resp = ui.interact(corner, ui.id().with("fv_about_close"), egui::Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                close |= resp.clicked();
            });
        if close {
            self.show_about = false;
        }
    }

}

/// A labelled channel-role combo bound to an `Option<usize>` slot.
fn role_combo(ui: &mut egui::Ui, label: &str, slot: &mut Option<usize>, ids: &[(usize, String)], enabled: bool) {
    ui.label(label);
    let cur = slot
        .and_then(|i| ids.iter().find(|(j, _)| *j == i))
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| tr("role-none"));
    ui.add_enabled_ui(enabled, |ui| {
        egui::ComboBox::from_id_salt(label).selected_text(cur).width(crate::dpi::s(170.0)).show_ui(ui, |ui| {
            ui.selectable_value(slot, None, tr("role-none"));
            for (i, n) in ids {
                ui.selectable_value(slot, Some(*i), n);
            }
        });
    });
}

/// An integer field's value: its first 63 characters read as C's `%d`
/// reads them — leading blanks and a sign,
/// then at least one digit; anything after the number is ignored ("50.5"
/// → 50, "12 Гц" → 12); `None` = «Введіть ціле число.» (`diag-error-int`).
pub fn parse_int_field(s: &str) -> Option<i32> {
    let s: String = s.chars().take(63).collect();
    let t = s.trim_start();
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: Vec<u32> = rest.chars().map_while(|c| c.to_digit(10)).collect();
    if digits.is_empty() {
        return None;
    }
    // Overflow wraps (as the CRT's conversion does).
    let v = digits.iter().fold(0i32, |a, &d| a.wrapping_mul(10).wrapping_add(d as i32));
    Some(if neg { v.wrapping_neg() } else { v })
}

#[cfg(test)]
mod int_field_tests {
    #[test]
    fn int_field_reads_leading_number() {
        use super::parse_int_field;
        assert_eq!(parse_int_field(" 50.5"), Some(50));
        assert_eq!(parse_int_field("12 Гц"), Some(12));
        assert_eq!(parse_int_field("-7x"), Some(-7));
        assert_eq!(parse_int_field("0x10"), Some(0));
        assert_eq!((parse_int_field(""), parse_int_field("-"), parse_int_field("abc")), (None, None, None));
    }
}

#[cfg(test)]
mod combo_tests {
    use super::*;

    /// #433: a dialog calling for attention draws its caption grey and active by turns, 70 ms each, four times
    /// grey, then stays active; nothing changes without the call.
    #[test]
    fn a_dialog_calling_for_attention_greys_its_caption_by_turns() {
        assert_eq!(attention_dim(0.0), Some(true));
        assert_eq!(attention_dim(0.069), Some(true));
        assert_eq!(attention_dim(0.071), Some(false));
        assert_eq!(attention_dim(0.141), Some(true));
        assert_eq!(attention_dim(0.535), Some(false), "the fourth active turn");
        assert_eq!(attention_dim(0.561), None, "over after 4 × 2 × 70 ms");
        assert_eq!(attention_dim(-0.01), None);
        let ctx = egui::Context::default();
        let caption = |t: f64, call: bool| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                if call {
                    call_attention(ctx);
                }
                dlg(ctx, "Тест").margin(0.0).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 100.0), egui::Sense::hover());
                });
            });
            let ink = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(s) if s.galley.text() == "Тест" => s.galley.job.sections.first().map(|x| x.format.color),
                _ => None,
            });
            (ink.expect("the caption's title"), out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay))
        };
        // (egui's first passes of a new window size it unseen.)
        let warm = |k: u32| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(0.1 * f64::from(k)), ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "Тест").margin(0.0).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 100.0), egui::Sense::hover());
                });
            });
        };
        for k in 0..3 {
            warm(k);
        }
        assert_eq!(caption(0.5, false).0, TEXT, "active without the call");
        assert_eq!(caption(1.0, true).0, off_ink(), "grey at once");
        assert_eq!(caption(1.03, false).0, off_ink());
        assert_eq!(caption(1.1, false).0, TEXT);
        // The next turn is asked for by the attention itself (the call's own repaint is used up by now).
        let (ink, delay) = caption(1.15, false);
        assert_eq!(ink, off_ink());
        assert!(delay.is_some_and(|d| d > std::time::Duration::ZERO && d <= std::time::Duration::from_millis(60)), "the next turn asked for: {delay:?}");
        let (ink, delay) = caption(1.6, false);
        assert_eq!(ink, TEXT, "over");
        assert_eq!(delay, Some(std::time::Duration::MAX), "over: nothing more asked for");
    }

    /// A dialog moves by its caption only: a drag on the caption moves it
    /// by the drag, a press and drag on its body does not.
    #[test]
    fn dialog_moves_by_its_caption() {
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "Тест").margin(0.0).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 100.0), egui::Sense::hover());
                });
            });
        };
        for _ in 0..4 {
            frame(vec![]);
        }
        let rect = || ctx.memory(|m| m.area_rect(egui::Id::new("Тест"))).unwrap();
        let r0 = rect();
        let drag = |from: Pos2, by: Vec2| {
            let b = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            vec![vec![egui::Event::PointerMoved(from)], vec![b(from, true)], vec![egui::Event::PointerMoved(from + by * 0.5)], vec![egui::Event::PointerMoved(from + by)], vec![b(from + by, false)], vec![]]
        };
        for evs in drag(r0.center() + Vec2::new(0.0, 20.0), Vec2::new(40.0, 30.0)) {
            frame(evs);
        }
        assert_eq!(rect().min, r0.min, "the body does not drag the window");
        for evs in drag(Pos2::new(r0.left() + 30.0, r0.top() + 12.0), Vec2::new(40.0, 30.0)) {
            frame(evs);
        }
        assert_eq!(rect().min, r0.min + Vec2::new(40.0, 30.0));
    }

    /// A click opens the list under the combo; a click on an item picks it
    /// and closes the list.
    #[test]
    fn drop_down_list_opens_and_picks() {
        let ctx = egui::Context::default();
        let items = vec!["866 MS-DOS".to_string(), "Windows-1251".to_string()];
        let r = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(120.0, combo_h()));
        let mut picked = None;
        let mut t = 0.0;
        let mut frame = |events: Vec<egui::Event>, picked: &mut Option<usize>| {
            t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(k) = win_combo_list(ui, r, egui::Id::new("cp"), &items, 1, true) {
                        *picked = Some(k);
                    }
                });
            });
        };
        let click = |pos: Pos2| {
            let ev = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            vec![vec![egui::Event::PointerMoved(pos)], vec![ev(true)], vec![ev(false)]]
        };
        frame(vec![], &mut picked);
        for evs in click(r.center()) {
            frame(evs, &mut picked);
        }
        frame(vec![], &mut picked);
        // Item 0: the list's first 13 px row under the combo.
        for evs in click(Pos2::new(r.left() + 20.0, r.bottom() + 1.0 + 6.0)) {
            frame(evs, &mut picked);
        }
        assert_eq!(picked, Some(0));
        frame(vec![], &mut picked);
        assert_eq!(ctx.data(|d| d.get_temp::<bool>(egui::Id::new("cp").with("open"))), Some(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dialog manager's keys: Tab follows the controls in their order
    /// (one outside the tab stops skipped), Shift+Tab back, and Enter on a
    /// focused push button presses that button, not the dialog's Enter.
    #[test]
    fn tab_follows_the_stops_and_enter_presses_the_focused_button() {
        let ctx = egui::Context::default();
        let ids = std::cell::RefCell::new(Vec::new());
        let pressed = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| -> bool {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let mut enter = false;
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 100.0), egui::Sense::hover());
                    let r = |x: f32| Rect::from_min_size(client.min + Vec2::new(x, 10.0), Vec2::new(60.0, 23.0));
                    let a = win_button(ui, r(0.0), "A", true);
                    let mut c = String::new();
                    no_tab_stop(ui, |ui| win_edit(ui, r(70.0), egui::Id::new("c"), &mut c, false));
                    let b = win_button(ui, r(140.0), "B", false);
                    *ids.borrow_mut() = vec![a.id, b.id];
                    for (name, resp) in [("A", a), ("B", b)] {
                        if resp.clicked() {
                            pressed.borrow_mut().push(name);
                        }
                    }
                });
                enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
            });
            enter
        };
        let key = |key, shift| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE } }];
        for _ in 0..3 {
            pass(vec![]);
        }
        let focused = || ctx.memory(|m| m.focused());
        pass(key(egui::Key::Tab, false));
        pass(vec![]);
        assert_eq!(focused(), Some(ids.borrow()[1]), "A (the first stop) → B, the edit skipped");
        pass(key(egui::Key::Tab, true));
        pass(vec![]);
        assert_eq!(focused(), Some(ids.borrow()[0]), "Shift+Tab back to A");
        pass(key(egui::Key::Tab, false));
        pass(vec![]);
        let dialog_saw_enter = pass(key(egui::Key::Enter, false));
        assert_eq!(*pressed.borrow(), vec!["B"]);
        assert!(!dialog_saw_enter, "the Enter went to B");
    }

    /// The Yes / No mnemonics are the first letters of the interface language's words (#348): in English «y» and «n»
    /// press them, not the Ukrainian «т» and «н».
    #[test]
    fn the_message_box_mnemonics_follow_the_language() {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language("en"));
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let mut t = 0.0;
        let mut run = |events: Vec<Vec<egui::Event>>| {
            let mut got = None;
            for events in std::iter::repeat_n(vec![], 3).chain(events).chain(std::iter::repeat_n(vec![], 2)) {
                t += 0.05;
                let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
                take_dialog_tabs(&ctx, &mut raw);
                let _ = ctx.run(raw, |ctx| {
                    dlg(ctx, "m").show(ctx, |ui| {
                        if let Some(k) = message_box(ui, MsgIcon::Question, "?", &[&tr("btn-yes"), &tr("btn-no"), &tr("btn-cancel")]) {
                            got = got.or(Some(k));
                        }
                    });
                });
            }
            got
        };
        assert_eq!(run(vec![vec![egui::Event::Text("n".into())]]), Some(1), "«&No»");
        assert_eq!(run(vec![vec![egui::Event::Text("y".into())]]), Some(0), "«&Yes»");
    }

    /// A dialog control's text longer than its slot shrinks to 85 % and then is cut with an ellipsis (design 6.2); one
    /// that fits is drawn as it is.
    #[test]
    fn a_dialog_text_longer_than_its_slot_shrinks_then_is_cut() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let font = dlg_font();
                let (same, f) = fit_dlg(ui, "OK", 100.0);
                assert_eq!((same.as_str(), f.size), ("OK", font.size));
                let long = "A text far longer than any dialog button can hold";
                let (cut, f) = fit_dlg(ui, long, 60.0);
                assert!(cut.ends_with('…') && cut.len() < long.len(), "{cut:?}");
                assert!((f.size - font.size * 0.85).abs() < 0.01, "{}", f.size);
                let natural = ui.fonts(|f| f.layout_no_wrap("Run the analysis".to_owned(), font.clone(), Color32::BLACK).size().x);
                let (mid, f) = fit_dlg(ui, "Run the analysis", natural * 0.92);
                assert!(!mid.ends_with('…') && f.size < font.size && f.size >= font.size * 0.85, "{mid:?} {}", f.size);
            });
        });
    }

    /// The English page-range message has a singular (M3 of the review): "1 page", not "1 pages".
    #[test]
    fn the_english_page_past_message_has_a_singular() {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language("en"));
        let say = |n: i64| crate::i18n::tr_args("range-past", &[("n", n.into())]);
        assert!(say(1).ends_with("only 1 page."), "{}", say(1));
        assert!(say(5).ends_with("only 5 pages."), "{}", say(5));
    }

    /// The controls that take a text fit it themselves (M2 of the review): in a rectangle far too narrow each one
    /// draws its text shrunk and cut with an ellipsis, and in a wide one draws it whole. Removing the fit from any
    /// of them fails here.
    #[test]
    fn each_dialog_control_fits_its_text_to_its_rectangle() {
        fn texts(ctx: &egui::Context, draw: impl FnOnce(&mut egui::Ui)) -> Vec<String> {
            let mut draw = Some(draw);
            let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0))), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(d) = draw.take() {
                        d(ui)
                    }
                });
            });
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        }
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let long = "A text far longer than any control of a dialog can hold";
        let narrow = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(90.0, 20.0));
        let wide = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(600.0, 20.0));
        type Draw = fn(&mut egui::Ui, Rect, &str);
        let controls: [(&str, Draw); 5] = [
            ("button", |ui, r, t| {
                win_button(ui, r, t, false);
            }),
            ("group", |ui, r, t| win_group(ui, r, t)),
            ("radio", |ui, r, t| {
                win_radio_en(ui, r, t, false, true);
            }),
            ("check", |ui, r, t| {
                win_check_ex(ui, r, t, false, true, false);
            }),
            ("label", |ui, r, t| win_label_fit(ui, r, t, false, true)),
        ];
        for (name, draw) in controls {
            let cut = texts(&ctx, |ui| draw(ui, narrow, long));
            assert!(cut.iter().any(|t| t.ends_with('…') && t.len() < long.len()), "{name}: {cut:?}");
            let whole = texts(&ctx, |ui| draw(ui, wide, long));
            assert!(whole.iter().any(|t| t == long), "{name}: {whole:?}");
        }
    }

    /// A radio button's text, however tightly it fits, ends inside its rectangle at every scaling step: the room is
    /// taken from the same offset the text starts at (the disc and its gap, scaled like the disc).
    #[test]
    fn a_radio_text_never_ends_past_its_rectangle() {
        let _g = crate::i18n::isolate();
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let text = "A radio text of middling length";
        for dpi in [96, 120, 144, 158, 192] {
            crate::dpi::set(dpi);
            let mut w = crate::dpi::s(16.0) + 60.0;
            while w < crate::dpi::s(16.0) + 400.0 {
                w += 0.5;
                let r = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(w, 20.0));
                let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0))), ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        win_radio_en(ui, r, text, false, true);
                    });
                });
                for c in &out.shapes {
                    if let egui::epaint::Shape::Text(t) = &c.shape {
                        let end = t.pos.x + t.galley.size().x;
                        assert!(end <= r.right() + 0.01, "at {dpi} dpi, width {w}: the text ends at {end}, past {}", r.right());
                    }
                }
            }
        }
        crate::dpi::set(96);
    }

    /// A message box as user32 runs it: ← from the first button goes round
    /// to the last, Enter presses the focused one, and «Ні»'s letter
    /// presses «Ні» (as Yes / No / Cancel boxes do; «n» answers No).
    #[test]
    fn a_message_box_takes_arrows_and_its_mnemonics() {
        let run = |keys: Vec<Vec<egui::Event>>| -> Option<usize> {
            let ctx = egui::Context::default();
            let mut t = 0.0;
            let mut got = None;
            for events in std::iter::repeat_n(vec![], 3).chain(keys).chain(std::iter::repeat_n(vec![], 2)) {
                t += 0.05;
                let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
                take_dialog_tabs(&ctx, &mut raw);
                let _ = ctx.run(raw, |ctx| {
                    dlg(ctx, "m").show(ctx, |ui| {
                        if let Some(k) = message_box(ui, MsgIcon::Question, "?", &[&tr("btn-yes"), &tr("btn-no"), &tr("btn-cancel")]) {
                            got = got.or(Some(k));
                        }
                    });
                });
            }
            got
        };
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        assert_eq!(run(vec![vec![egui::Event::Text("н".into())]]), Some(1), "«&Ні»");
        assert_eq!(run(vec![key(egui::Key::ArrowLeft), vec![], key(egui::Key::Enter)]), Some(2), "round to «Cancel»");
        assert_eq!(run(vec![key(egui::Key::ArrowRight), vec![], key(egui::Key::Enter)]), Some(1));
    }

    /// A message box over a dialog takes the focus to its button, and on
    /// closing the dialog's own focus comes back (Win32 restores it).
    #[test]
    fn a_message_box_gives_the_dialogs_focus_back() {
        let ctx = egui::Context::default();
        let box_up = std::cell::Cell::new(false);
        let ids = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "p").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 100.0), egui::Sense::hover());
                    let r = |x: f32| Rect::from_min_size(client.min + Vec2::new(x, 10.0), Vec2::new(60.0, 23.0));
                    let a = win_button(ui, r(0.0), "A", true);
                    let b = win_button(ui, r(70.0), "B", false);
                    *ids.borrow_mut() = vec![a.id, b.id];
                });
                if box_up.get() {
                    dlg(ctx, "m").show(ctx, |ui| {
                        if message_box(ui, MsgIcon::Exclamation, "!", &["OK"]).is_some() {
                            box_up.set(false);
                        }
                    });
                }
            });
        };
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        for _ in 0..3 {
            pass(vec![]);
        }
        pass(key(egui::Key::Tab));
        pass(vec![]);
        let b = ids.borrow()[1];
        assert_eq!(ctx.memory(|m| m.focused()), Some(b));
        box_up.set(true);
        for _ in 0..3 {
            pass(vec![]);
        }
        assert_ne!(ctx.memory(|m| m.focused()), Some(b), "the box's OK has it");
        pass(key(egui::Key::Enter));
        for _ in 0..3 {
            pass(vec![]);
        }
        assert!(!box_up.get(), "Enter pressed OK");
        assert_eq!(ctx.memory(|m| m.focused()), Some(b), "back on B");
    }

    /// The arrows' groups: a run of one kind from its start, round at its
    /// end; another kind or a group box starts the next.
    #[test]
    fn an_arrow_steps_round_its_group() {
        let id = |n: u32| egui::Id::new(("g", n));
        let items = [(id(0), GroupKind::Other, true, true), (id(1), GroupKind::Radio, true, true), (id(2), GroupKind::Radio, false, true), (id(3), GroupKind::Radio, false, true), (id(4), GroupKind::Push, true, true), (id(5), GroupKind::Push, false, true)];
        assert_eq!(group_step(&items, 1, false), 2);
        assert_eq!(group_step(&items, 3, false), 1, "round to the first radio");
        assert_eq!(group_step(&items, 1, true), 3, "back round to the last");
        assert_eq!(group_step(&items, 5, false), 4);
    }

    /// A span that mixes kinds (the zero page: the radios after the combo
    /// box of «Ic» have no WS_GROUP): ↑ from the first radio focuses that
    /// combo box (it is not clicked), ↓ from the last goes round to it, and
    /// the combo box keeps its arrows. The template's order is not the
    /// drawing order here (the radios are drawn first).
    #[test]
    fn an_arrow_reaches_the_combo_of_a_mixed_span() {
        let ctx = egui::Context::default();
        let ids = std::cell::RefCell::new(Vec::new());
        let choice = std::cell::Cell::new(0usize);
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 200.0), egui::Sense::hover());
                    let r = |y: f32| Rect::from_min_size(client.min + Vec2::new(10.0, y), Vec2::new(150.0, 18.0));
                    group_continue(ui);
                    tab_index(ui, 3);
                    let a = win_radio_en(ui, r(40.0), "a", true, true);
                    tab_index(ui, 3);
                    let b = win_radio_en(ui, r(70.0), "b", false, true);
                    let items = vec!["x".to_string(), "y".to_string(), "z".to_string()];
                    tab_index(ui, 2);
                    if let Some(k) = win_combo_list(ui, r(10.0), egui::Id::new("combo"), &items, choice.get(), true) {
                        choice.set(k);
                    }
                    let _ = (a, b);
                    *ids.borrow_mut() = vec![egui::Id::new("combo")];
                });
            });
        };
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        for _ in 0..3 {
            pass(vec![]);
        }
        let combo = ids.borrow()[0];
        let focused = || ctx.memory(|m| m.focused());
        // Tab: combo (2), radio a (3, the checked one); ↑ from it.
        pass(key(egui::Key::Tab));
        pass(vec![]);
        assert!(focused().is_some_and(|f| f != combo), "the checked radio holds the focus");
        pass(key(egui::Key::ArrowUp));
        pass(vec![]);
        assert_eq!(focused(), Some(combo), "↑ from the first radio reaches the combo box");
        assert_eq!(choice.get(), 0, "it is focused, not stepped");
        pass(key(egui::Key::ArrowDown));
        pass(vec![]);
        assert_eq!((focused(), choice.get()), (Some(combo), 1), "the combo box keeps its arrows");
    }

    /// A disabled control stays in its span and the arrows step over it (the
    /// dialog manager's way); with nothing else enabled in the span they stay.
    #[test]
    fn a_disabled_control_is_skipped_by_the_arrows() {
        let id = |n: u32| egui::Id::new(("g", n));
        let items = [(id(0), GroupKind::Push, true, true), (id(1), GroupKind::Push, false, false), (id(2), GroupKind::Push, false, true), (id(3), GroupKind::Push, true, false), (id(4), GroupKind::Push, false, true)];
        assert_eq!(group_step(&items, 0, false), 2, "↓ past the disabled one");
        assert_eq!(group_step(&items, 2, true), 0, "↑ past it");
        assert_eq!(group_step(&items, 2, false), 0, "round to the first");
        assert_eq!(group_step(&items, 4, false), 4, "alone in its span: stays");
        assert_eq!(group_step(&items, 4, true), 4);
    }

    /// ↓ on a focused radio focuses and clicks the next one of its frame
    /// (e.g. the frequency settings' «Абсолютні величини» → «У відсотках (нормалізовано)»), not the
    /// next frame's.
    #[test]
    fn an_arrow_checks_the_next_radio_of_its_frame() {
        let ctx = egui::Context::default();
        let checked = std::cell::Cell::new([0usize, 0]);
        let at = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 200.0), egui::Sense::hover());
                    let r = |y: f32| Rect::from_min_size(client.min + Vec2::new(10.0, y), Vec2::new(150.0, 18.0));
                    *at.borrow_mut() = vec![r(20.0)];
                    for (g, top) in [(0usize, 0.0f32), (1, 100.0)] {
                        win_group(ui, Rect::from_min_size(client.min + Vec2::new(0.0, top), Vec2::new(200.0, 90.0)), "G");
                        for k in 0..2 {
                            if win_radio_en(ui, r(top + 20.0 + 25.0 * k as f32), &format!("{g}{k}"), checked.get()[g] == k, true) {
                                let mut c = checked.get();
                                c[g] = k;
                                checked.set(c);
                            }
                        }
                    }
                });
            });
        };
        for _ in 0..3 {
            pass(vec![]);
        }
        let a = at.borrow()[0].center();
        let button = |pressed| egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(vec![egui::Event::PointerMoved(a), button(true)]);
        pass(vec![button(false)]);
        pass(vec![]);
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        pass(key(egui::Key::ArrowDown));
        pass(vec![]);
        assert_eq!(checked.get(), [1, 0], "the frame's second, the other frame untouched");
        pass(key(egui::Key::ArrowDown));
        pass(vec![]);
        assert_eq!(checked.get(), [0, 0], "round to the first");
    }

    /// #460: in a dialog whose client scrolls (a frame of ten radios 60 px apart, 700 px tall, on a 300 px screen), ↓
    /// and ↑ along the frame give the next radio the focus, which it keeps, and bring it wholly into the view.
    #[test]
    fn an_arrow_brings_the_radio_it_focuses_into_a_scrolled_dialogs_view() {
        let ctx = egui::Context::default();
        let checked = std::cell::Cell::new(0usize);
        // Each pass: the radios' ids and places, and the view (the scroll area's clip less its margin).
        let seen = std::cell::RefCell::new((Vec::<(egui::Id, Rect)>::new(), Rect::NOTHING));
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 300.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 700.0), egui::Sense::hover());
                    win_group(ui, Rect::from_min_size(client.min, Vec2::new(200.0, 660.0)), "G");
                    let mut radios = Vec::new();
                    for k in 0..10 {
                        let r = Rect::from_min_size(client.min + Vec2::new(10.0, 30.0 + 60.0 * k as f32), Vec2::new(150.0, 18.0));
                        radios.push((radio_id(ui, r, &format!("{k}")), r));
                        if win_radio_en(ui, r, &format!("{k}"), checked.get() == k, true) {
                            checked.set(k);
                        }
                    }
                    *seen.borrow_mut() = (radios, ui.clip_rect().shrink(ui.visuals().clip_rect_margin));
                });
            });
        };
        for _ in 0..4 {
            pass(vec![]);
        }
        let first = seen.borrow().0[0].1.center();
        let button = |pressed| egui::Event::PointerButton { pos: first, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(vec![egui::Event::PointerMoved(first), button(true)]);
        pass(vec![button(false), egui::Event::PointerGone]);
        pass(vec![]);
        let (radios, view) = seen.borrow().clone();
        assert_eq!(ctx.memory(|m| m.focused()), Some(radios[0].0), "the press focused the first radio");
        assert!(radios.iter().any(|r| !view.contains_rect(r.1)), "the frame reaches past the view: {view:?}");
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
        let steps: Vec<(egui::Key, usize)> = (1..10).map(|k| (egui::Key::ArrowDown, k)).chain((0..9).rev().map(|k| (egui::Key::ArrowUp, k))).collect();
        for (arrow, k) in steps {
            pass(key(arrow));
            for p in 0..2 {
                pass(vec![]);
                let (radios, view) = seen.borrow().clone();
                assert_eq!(ctx.memory(|m| m.focused()), Some(radios[k].0), "{arrow:?} to radio {k}, pass {p}: it has the focus");
                if p == 1 {
                    assert!(view.expand(0.5).contains_rect(radios[k].1), "{arrow:?} to radio {k}: {:?} lies outside the view {view:?}", radios[k].1);
                }
            }
            assert_eq!(checked.get(), k, "the arrow checked radio {k}");
        }
    }

    /// A press on an unchecked radio gives it the focus, which it keeps as
    /// it gets checked (the frequency settings' «Абсолютні величини» shows the
    /// focus rect and the edit loses its selection).
    #[test]
    fn a_press_on_an_unchecked_radio_focuses_it() {
        let ctx = egui::Context::default();
        let checked = std::cell::Cell::new(0);
        let at = std::cell::RefCell::new(Vec::new());
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "t").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(Vec2::new(300.0, 100.0), egui::Sense::hover());
                    let mut e = String::from("1");
                    let first = ui.memory(|m| m.focused().is_none());
                    win_edit(ui, Rect::from_min_size(client.min + Vec2::new(10.0, 5.0), Vec2::new(60.0, 20.0)), egui::Id::new("e"), &mut e, first);
                    let r = |y: f32| Rect::from_min_size(client.min + Vec2::new(10.0, y), Vec2::new(150.0, 18.0));
                    *at.borrow_mut() = vec![r(40.0), r(65.0)];
                    for k in 0..2 {
                        if win_radio_en(ui, r(40.0 + 25.0 * k as f32), if k == 0 { "A" } else { "B" }, checked.get() == k, true) {
                            checked.set(k);
                        }
                    }
                });
            });
        };
        for _ in 0..3 {
            pass(vec![]);
        }
        let edit = ctx.memory(|m| m.focused());
        assert!(edit.is_some(), "the edit starts focused");
        let b = at.borrow()[1].center();
        let button = |pressed| egui::Event::PointerButton { pos: b, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        pass(vec![egui::Event::PointerMoved(b), button(true)]);
        pass(vec![]);
        let held = ctx.memory(|m| m.focused());
        pass(vec![button(false)]);
        pass(vec![]);
        assert_eq!(checked.get(), 1, "B checked on the release");
        assert!(held.is_some() && ctx.memory(|m| m.focused()) == held, "B focused from the press on");
        assert_ne!(held, edit);
    }

    /// #78: the client's margin is 7 dialog units each way in its own unit
    /// (x by the width unit, y by the height unit): 11 × 11 px at 100 %,
    /// 12 × 14 at 125 %, 16 × 17 at 150 %.
    /// The (fill, stroke colour) of the plain rectangles among `shapes`, nested shapes flattened.
    fn rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Color32, Color32)> {
        fn walk(s: &egui::Shape, out: &mut Vec<(Color32, Color32)>) {
            match s {
                egui::Shape::Rect(r) => out.push((r.fill, if r.stroke.width > 0.0 { r.stroke.color } else { Color32::TRANSPARENT })),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    fn run_frame(ctx: &egui::Context, events: Vec<egui::Event>, add: impl FnMut(&egui::Context)) -> Vec<(Color32, Color32)> {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))), events, ..Default::default() };
        rects(&ctx.run(raw, add).shapes)
    }

    /// The flat look: a push button has the pale `border` outline at rest and an `accent` one when it is the
    /// default; a hovered one is filled `sunken`.
    #[test]
    fn a_push_button_has_the_pale_outline_and_the_default_one_the_accent() {
        let r = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(75.0, 23.0));
        let ctx = egui::Context::default();
        let rest = run_frame(&ctx, vec![], |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                win_button(ui, r, "OK", false);
                win_button(ui, r.translate(Vec2::new(100.0, 0.0)), "OK2", true);
            });
        });
        let strokes = |v: &[(Color32, Color32)], c: Color32| v.iter().filter(|(_, s)| *s == c).count();
        assert_eq!(strokes(&rest, crate::theme::BORDER), 1, "{rest:?}");
        assert_eq!(strokes(&rest, crate::theme::ACCENT), 1, "{rest:?}");
        // The pointer on it: the `sunken` fill.
        let ctx = egui::Context::default();
        let mut hovered = Vec::new();
        for _ in 0..3 {
            hovered = run_frame(&ctx, vec![egui::Event::PointerMoved(r.center())], |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    win_button(ui, r, "OK", false);
                });
            });
        }
        assert!(hovered.iter().any(|(f, s)| *f == crate::theme::SUNKEN && *s == Color32::TRANSPARENT), "{hovered:?}");
    }

    /// An edit field is white with the `border` outline, `accent` with the focus.
    #[test]
    fn an_edit_field_is_outlined_and_its_focus_ring_is_the_accent() {
        let r = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(120.0, 20.0));
        let ctx = egui::Context::default();
        let mut text = String::from("12");
        let id = egui::Id::new("ed");
        let mut frame = |focus: bool| {
            let t = &mut text;
            run_frame(&ctx, vec![], |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    win_edit(ui, r, id, t, focus);
                });
            })
        };
        let plain = frame(false);
        assert!(plain.iter().any(|(_, s)| *s == crate::theme::BORDER) && !plain.iter().any(|(_, s)| *s == crate::theme::ACCENT), "{plain:?}");
        let _ = frame(true);
        let focused = frame(false);
        assert!(focused.iter().any(|(_, s)| *s == crate::theme::ACCENT), "{focused:?}");
    }

    #[test]
    fn the_default_margin_is_seven_units_each_way() {
        for (dpi, want) in [(96, (11.0, 11.0)), (120, (12.0, 14.0)), (144, (16.0, 17.0))] {
            crate::dpi::set(dpi);
            assert_eq!((default_margin().x, default_margin().y), want, "{dpi}");
        }
        crate::dpi::set(96);
    }

    /// #78 at 150 %: `dp` maps a control's position and size each as the
    /// dialog manager does (MulDiv of x, y, cx, cy on their own, not of the
    /// far edge): «Коефіцієнти трансформації»' OK (181, 234, 73 × 14 DLU)
    /// and list (7, 7, 327 × 221), «Параметри сторінки»' buttons.
    #[test]
    fn dp_maps_sizes_as_lengths() {
        crate::dpi::set(144);
        let client = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0));
        let r = dp(client, 272.0, 380.0, 110.0, 23.0);
        assert_eq!((r.min.x, r.min.y, r.width(), r.height()), (407.0, 556.0, 164.0, 33.0));
        let r = dp(client, 11.0, 11.0, 491.0, 359.0);
        assert_eq!((r.min.x, r.min.y, r.width(), r.height()), (16.0, 17.0, 736.0, 525.0));
        crate::dpi::set(96);
    }

    /// #78 through `dlg()`: a dialog that keeps the default margin has the
    /// 7 dialog units each way in the client's own units around its
    /// content (120 dpi: 12 across, 14 down) inside the 1 px frame and the
    /// 31 px caption.
    #[test]
    fn a_default_margin_dialog_insets_its_client_by_seven_units() {
        crate::dpi::set(120);
        let ctx = egui::Context::default();
        let mut area = None;
        for pass in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))), time: Some(pass as f64 * 0.1), ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                dlg(ctx, "Поле").collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::new(200.0, 60.0), egui::Sense::hover());
                });
            });
            area = ctx.memory(|m| m.area_rect(egui::Id::new("Поле")));
        }
        let a = area.expect("the dialog is up");
        assert_eq!((a.width(), a.height()), (200.0 + 24.0 + 2.0, 31.0 + 60.0 + 28.0 + 2.0));
        crate::dpi::set(96);
    }
}
