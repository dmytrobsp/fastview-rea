//! The dialog window in the flat look (`Dlg`) and the dialog manager's keyboard: the tab stops, the arrows' groups, the
//! focus cues, a message box over a dialog, the attention a dialog calls for.

use crate::i18n::tr;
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

use crate::theme::{BORDER, LINE, MUTED, PRESSED, SUNKEN, TEXT, WINDOW};

/// The corner radius of a control (button, combo box, check box), scaled with the system's DPI.
pub(super) fn radius() -> f32 {
    crate::dpi::s(crate::theme::RADIUS)
}

/// A 1 pt outline drawn inside `r` (a stroke is centred on the edge it follows).
pub(super) fn outline(p: &egui::Painter, r: Rect, rounding: f32, c: Color32) {
    p.rect_stroke(r.shrink(0.5), rounding, Stroke::new(1.0f32, c));
}

/// A list view's or a tree's frame: a 1 pt `border` outline inside `r`.
pub fn frame_outline(p: &egui::Painter, r: Rect) {
    outline(p, r, 0.0, BORDER);
}

/// The flash of `Forward::Flash` and of our dialog's `Forward::Attention`: how many times the title bar
/// flashes, and how fast (ms per flash).
pub const FLASH: (u32, u32) = (4, 70);

/// A dialog of ours calling for attention (#433: a press on a disabled outside diagram window while it is up and
/// CASTOR is in front): its caption alternates between inactive (grey) and active, as Windows flashes a system
/// dialog's title bar — [`FLASH`]: 4 times 70 ms grey, each followed by 70 ms active.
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
    let (n, ms) = FLASH;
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
    let step = f64::from(FLASH.1) / 1000.0;
    ctx.request_repaint_after(std::time::Duration::from_secs_f64((step - elapsed % step).max(0.005)));
    dim
}

/// The ink of a disabled label or glyph (`text` at 40 %).
pub(crate) fn off_ink() -> Color32 {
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
        let Dlg { win, id, title, nudge, owner, sysmenu, open, tool, margin } = self;
        if open.as_deref() == Some(&false) {
            return None;
        }
        let owner = register_shown(ctx, id, owner);
        let (win, fresh) = place(ctx, win, id, owner, nudge);
        let owns_shown = owns_another(ctx, id, owner);
        DialogKeys::take(ctx, id, fresh, owns_shown).handle(ctx);
        // The DWM shadow, its look approximated.
        let shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 6.0), blur: 24.0, spread: 0.0, color: Color32::from_black_alpha(60) };
        // The border blends over what lies behind the window: the fill is
        // painted inside it.
        let frame = egui::Frame::none().inner_margin(1.0).shadow(shadow);
        let mut close = false;
        let r = win.title_bar(false).collapsible(false).frame(frame).show(ctx, |ui| {
            // The client's fill, under the content (set once its size is known).
            let face = ui.painter().add(egui::Shape::Noop);
            let font = ui.fonts(|f| super::text::bold_font(f, crate::dpi::font(12.0))).unwrap_or_else(|| egui::FontId::proportional(crate::dpi::font(12.0)));
            let tw = ui.fonts(|f| f.layout_no_wrap(title.clone(), font.clone(), Color32::BLACK).size().x);
            let spacing = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (cap, _) = ui.allocate_exact_size(Vec2::new(crate::dpi::s(8.0) + tw + crate::dpi::s(if tool { 36.0 } else { 56.0 }), caption_h()), egui::Sense::hover());
            ui.spacing_mut().item_spacing = spacing;
            let msg_before = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("fv_msgbox_pass")));
            let outer_dlg = ui.ctx().data(|d| d.get_temp::<Option<egui::Id>>(egui::Id::new("fv_cur_dlg"))).flatten();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_cur_dlg"), Some(id)));
            let inner = client(ui, id, margin, add_contents);
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_cur_dlg"), outer_dlg));
            // Inactive under a message box (not the box's own window) or a
            // dialog it owns: the caption's text and ✕ grey.
            let holds_msg = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("fv_msgbox_pass"))) != msg_before;
            ui.ctx().data_mut(|d| d.insert_temp(id.with("fv_is_msg"), holds_msg));
            let inactive = owns_shown || (under_message(ui.ctx()) && !holds_msg) || attention_now(ui.ctx());
            let full = ui.min_rect();
            let cap = Rect::from_min_max(Pos2::new(full.left(), cap.top()), Pos2::new(full.right(), cap.bottom()));
            paint_frame(ui.painter(), face, full, cap, &title, font, inactive);
            close = caption_input(ui, id, full, cap, sysmenu, inactive);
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

/// `id` joins the dialogs shown in this pass; its owner: the one it was given, else, for a message box, the dialog
/// shown last before it.
fn register_shown(ctx: &egui::Context, id: egui::Id, mut owner: Option<egui::Id>) -> Option<egui::Id> {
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
    owner
}

/// The window at its place: centred on its owner until its size has settled, then where its caption was dragged to.
/// And whether the dialog was opened anew (it was not shown in the last pass).
fn place(ctx: &egui::Context, mut win: egui::Window<'static>, id: egui::Id, owner: Option<egui::Id>, nudge: Vec2) -> (egui::Window<'static>, bool) {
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
    let fresh = prev.is_none_or(|(last, _, _)| last + 1 != frame);
    if fresh {
        ctx.data_mut(|d| d.remove::<Pos2>(moved_key));
    }
    if let Some(at) = ctx.data(|d| d.get_temp::<Pos2>(moved_key)) {
        win = win.current_pos(at);
    }
    (win.movable(false), fresh)
}

/// A dialog owning another shown is inactive (this pass or the last).
fn owns_another(ctx: &egui::Context, id: egui::Id, owner: Option<egui::Id>) -> bool {
    let frame = ctx.cumulative_pass_nr();
    if let Some(o) = owner {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_dlg_owner").with(o), frame));
    }
    ctx.data(|d| d.get_temp::<u64>(egui::Id::new("fv_dlg_owner").with(id))).is_some_and(|p| p + 1 >= frame)
}

/// The keyboard as Windows' dialog manager handles it. The controls
/// register their tab stops as they are drawn (`tab_stop`); the
/// ring of the last pass is the dialog's tab order. With no control
/// focused the first stop holds the focus (as the dialog's initial
/// focus). The focus cues start as the last input left them and
/// show from the first Tab or Alt.
struct DialogKeys {
    id: egui::Id,
    /// This pass.
    frame: u64,
    /// The tab stops of the last pass, in the tab order.
    ring: Vec<(egui::Id, StopKind)>,
    /// Its controls as the arrows see them.
    items: Vec<(egui::Id, GroupKind, bool, bool)>,
    /// The focus cues show.
    cues: bool,
    /// Under no message box and no dialog it owns: the keys are its.
    active: bool,
}

impl DialogKeys {
    /// The dialog's keyboard as this pass begins: the last pass's tab order taken, this pass's begun empty.
    fn take(ctx: &egui::Context, id: egui::Id, fresh: bool, owns_shown: bool) -> DialogKeys {
        let frame = ctx.cumulative_pass_nr();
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
        let cues = if fresh { ctx.data(|d| d.get_temp::<bool>(egui::Id::new("fv_last_input_key"))).unwrap_or(false) } else { ctx.data(|d| d.get_temp::<bool>(id.with("fv_cues"))).unwrap_or(false) };
        let was_msg = ctx.data(|d| d.get_temp::<bool>(id.with("fv_is_msg"))).unwrap_or(false);
        let active = !owns_shown && (was_msg || !under_message(ctx));
        DialogKeys { id, frame, ring, items, cues, active }
    }

    /// The pass's keys: the focus kept aside or given back, then, while the dialog is active, Tab, the arrows and Enter.
    fn handle(mut self, ctx: &egui::Context) {
        self.keep_focus(ctx);
        if self.active {
            let (alt, enter) = ctx.input(|i| (i.modifiers.alt, i.key_pressed(egui::Key::Enter) && i.modifiers.is_none()));
            self.cues |= alt;
            self.tabs(ctx);
            self.arrows(ctx);
            if enter {
                self.enter_to_button(ctx);
            }
        }
        ctx.data_mut(|d| d.insert_temp(self.id.with("fv_cues"), self.cues));
    }

    /// Inactive under a box or a dialog it owns, its focus is the other
    /// window's: kept aside, and given back once active again (Win32
    /// restores the focus it had).
    fn keep_focus(&self, ctx: &egui::Context) {
        let saved_key = self.id.with("fv_saved_focus");
        let mine = |f: &egui::Id| self.ring.iter().any(|s| s.0 == *f);
        let focus_here = ctx.memory(|m| m.focused()).filter(mine);
        // Or the focus taken from it before it was seen to be covered: by a message box (`message_box`), or by the
        // tree of a dialog it opened in this very pass (`win_tree`).
        let taken = ctx.data(|d| d.get_temp::<Option<egui::Id>>(egui::Id::new("fv_focus_took"))).flatten().filter(mine);
        let focus_here = focus_here.or(taken.filter(|_| !self.active));
        if taken.is_some() && !self.active {
            ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(egui::Id::new("fv_focus_took")));
        }
        if !self.active {
            if let Some(f) = focus_here {
                ctx.data_mut(|d| d.insert_temp(saved_key, Some(f)));
                ctx.memory_mut(|m| m.surrender_focus(f));
            }
        } else if let Some(f) = ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(saved_key)).flatten() {
            if ctx.memory(|m| m.focused()).is_none() {
                ctx.memory_mut(|m| m.request_focus(f));
            }
        }
    }

    /// The Tab presses kept from egui for this pass (`take_dialog_tabs`).
    fn tabs(&mut self, ctx: &egui::Context) {
        let frame = self.frame;
        let tabs = ctx.data_mut(|d| d.remove_temp::<(u64, Vec<bool>)>(egui::Id::new("fv_tabs"))).filter(|(p, _)| p + 1 >= frame).map(|t| t.1).unwrap_or_default();
        for back in tabs {
            if self.ring.is_empty() {
                break;
            }
            let next = self.next_stop(ctx, back);
            ctx.memory_mut(|m| m.request_focus(next));
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_tabbed_to"), (next, frame)));
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(KEY_FOCUS_MOVED), (next, frame)));
            self.cues = true;
        }
    }

    /// The stop a Tab (`back`: Shift+Tab) goes to; the ring is not empty.
    fn next_stop(&self, ctx: &egui::Context, back: bool) -> egui::Id {
        let (ring, items) = (&self.ring, &self.items);
        let n = ring.len();
        let cur = focused_stop(ctx, ring).and_then(|f| ring.iter().position(|s| s.0 == f)).unwrap_or(0);
        let mut next = ring[if back { (cur + n - 1) % n } else { (cur + 1) % n }].0;
        // From a control with no tab stop (the page list, a progress bar) the dialog manager
        // starts at that control: the next / previous stop after it in the template's order.
        let focus = ctx.memory(|m| m.focused());
        let at_end = ctx.data(|d| d.get_temp::<(u64, egui::Id)>(self.id.with("fv_tab_end"))).filter(|(p, _)| p + 2 >= ctx.cumulative_pass_nr()).map(|e| e.1);
        if focus.is_some() && focus == at_end {
            next = ring[if back { n - 1 } else { 0 }].0;
        } else if let Some(at) = focus.filter(|f| !ring.iter().any(|s| s.0 == *f)).and_then(|f| items.iter().position(|s| s.0 == f)) {
            let m = items.len();
            if let Some(id) = (1..m).map(|i| items[if back { (at + m - i) % m } else { (at + i) % m }].0).find(|id| ring.iter().any(|s| s.0 == *id)) {
                next = id;
            }
        }
        next
    }

    /// The arrows along the focused control's group.
    fn arrows(&mut self, ctx: &egui::Context) {
        let (items, frame) = (&self.items, self.frame);
        let on = ctx.memory(|m| m.focused()).and_then(|f| items.iter().position(|s| s.0 == f && s.1 != GroupKind::Other));
        if let Some(mut at) = on {
            for key in take_arrows(ctx) {
                at = group_step(items, at, matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowUp));
                let (to, kind, ..) = items[at];
                ctx.memory_mut(|m| m.request_focus(to));
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(KEY_FOCUS_MOVED), (to, frame)));
                if kind == GroupKind::Radio {
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_arrow_click"), (to, frame)));
                }
                self.cues = true;
            }
        }
    }

    /// Enter on a focused push button presses that button, not the
    /// default one: egui's keyboard click (Space), unseen by the
    /// dialog's own Enter.
    fn enter_to_button(&self, ctx: &egui::Context) {
        let on_button = ctx.memory(|m| m.focused()).is_some_and(|f| self.ring.iter().any(|s| s.0 == f && s.1 == StopKind::Button));
        if on_button {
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
}

/// The dialog's client: its contents inside the margin, scrolled when they do not fit the work area.
fn client<R>(ui: &mut egui::Ui, id: egui::Id, margin: Vec2, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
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
        .inner
}

/// The dialog's frame round `full` (its caption and client): the client's fill in the slot `face`, the caption `cap`
/// with its title and hairline, the border.
fn paint_frame(p: &egui::Painter, face: egui::layers::ShapeIdx, full: Rect, cap: Rect, title: &str, font: egui::FontId, inactive: bool) {
    p.set(face, egui::Shape::rect_filled(Rect::from_min_max(Pos2::new(full.left(), cap.bottom()), full.max), 0.0, WINDOW));
    p.rect_filled(cap, 0.0, WINDOW);
    p.hline(cap.left()..=cap.right(), cap.bottom() - 0.5, Stroke::new(1.0f32, BORDER));
    p.text(Pos2::new(cap.left() + crate::dpi::s(8.0), cap.center().y), egui::Align2::LEFT_CENTER, title, font, if inactive { off_ink() } else { TEXT });
    // The border: 1 pt `line` around the client and caption, as lines on
    // the pixel centres (a 1 px filled rect is feathered twice).
    let o = full.expand(1.0);
    let b = Stroke::new(1.0f32, LINE);
    p.hline(o.left()..=o.right(), o.top() + 0.5, b);
    p.hline(o.left()..=o.right(), o.bottom() - 0.5, b);
    p.vline(o.left() + 0.5, o.top() + 1.0..=o.bottom() - 1.0, b);
    p.vline(o.right() - 0.5, o.top() + 1.0..=o.bottom() - 1.0, b);
}

/// The caption's own controls: its drag moves the dialog, and its close button (`sysmenu`), painted here. Returns a
/// click on the button.
fn caption_input(ui: &egui::Ui, id: egui::Id, full: Rect, cap: Rect, sysmenu: bool, inactive: bool) -> bool {
    use crate::dpi::s;
    let o = full.expand(1.0);
    // The close button (the right border is at o.right() − 1).
    let rb = o.right() - 1.0;
    // Flat: a ✕ of 10 pt in a square cell, the same for a tool window.
    let cell = cap.height().min(s(28.0));
    let btn = Rect::from_min_size(Pos2::new(rb - cell - s(4.0), cap.center().y - cell / 2.0), Vec2::splat(cell));
    let glyph = Rect::from_center_size(btn.center(), Vec2::splat(s(10.0)));
    let drag = ui.interact(Rect::from_min_max(cap.min, Pos2::new(btn.left(), cap.bottom())), ui.id().with("fv_dlg_caption"), egui::Sense::drag());
    if drag.dragged() {
        let to = o.min + drag.drag_delta();
        ui.ctx().data_mut(|d| d.insert_temp(id.with("fv_dlg_moved"), to));
    }
    if !sysmenu {
        return false;
    }
    let resp = ui.interact(btn, ui.id().with("fv_dlg_close"), egui::Sense::click());
    let (bg, ink) = match (resp.is_pointer_button_down_on(), resp.hovered(), inactive) {
        (_, _, true) => (None, off_ink()),
        (true, _, _) => (Some(PRESSED), TEXT),
        (_, true, _) => (Some(SUNKEN), TEXT),
        _ => (None, MUTED),
    };
    let p = ui.painter();
    if let Some(bg) = bg {
        p.rect_filled(btn, radius(), bg);
    }
    let st = Stroke::new(1.5f32, ink);
    p.line_segment([glyph.left_top(), glyph.right_bottom()], st);
    p.line_segment([glyph.right_top(), glyph.left_bottom()], st);
    resp.clicked()
}

/// The control the dialog's keyboard (Tab, Shift+Tab, an arrow along a group) gave the focus, and the pass: a dialog
/// whose client scrolls brings it into view (#460).
const KEY_FOCUS_MOVED: &str = "fv_key_focus_moved";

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
pub(super) fn group_item(ui: &egui::Ui, id: egui::Id, kind: GroupKind, enabled: bool) {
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
pub(super) fn group_break(ui: &egui::Ui) {
    let ctx = ui.ctx();
    if let Some(d) = cur_dlg(ctx) {
        ctx.data_mut(|m| m.get_temp_mut_or_default::<Ring>(d.with("fv_tab_ring")).brk = true);
    }
}

/// The item an arrow (`back`: ← / ↑) passes the focus to from `at`.
pub(super) fn group_step(items: &[(egui::Id, GroupKind, bool, bool)], at: usize, back: bool) -> usize {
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
pub(super) fn cur_dlg(ctx: &egui::Context) -> Option<egui::Id> {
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
pub(super) fn other_button_focused(ui: &egui::Ui, id: egui::Id) -> bool {
    let ctx = ui.ctx();
    let Some(d) = cur_dlg(ctx) else { return false };
    let ring = ctx.data(|m| m.get_temp::<Ring>(d.with("fv_tab_ring"))).map(|r| r.prev).unwrap_or_default();
    focused_stop(ctx, &ring).is_some_and(|f| f != id && ring.iter().any(|s| s.0 == f && s.1 == StopKind::Button))
}

/// Whether the dialog being drawn shows its focus cues.
pub fn cues(ui: &egui::Ui) -> bool {
    cur_dlg(ui.ctx()).is_some_and(|d| ui.ctx().data(|m| m.get_temp::<bool>(d.with("fv_cues"))).unwrap_or(false))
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
