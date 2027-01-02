//! The lanes' input: presses, drags, the wheel and the keys, the acts they make and what applies them, and the fields edited in place.

use super::*;

/// What the input phases read of one frame: its layout, what the paint phases found, and the pointer and the keys. The
/// phases run in the order `lanes_ui` calls them, and each adds its acts to the one list: they are applied in that order.
pub(super) struct LaneInput<'a> {
    pub(super) lv: &'a LaneView<'a>,
    resp: &'a egui::Response,
    hover: Option<Pos2>,
    pub(super) menu_busy: bool,
    /// The selected comment, the horizontal visors' rows and the vertical ones (sample, shown).
    hot: Option<usize>,
    hrows: [Option<f32>; 2],
    viz: [(usize, bool); 3],
    shift: bool,
    ctrl: bool,
    pub(super) alt: bool,
    pressed_l: bool,
    pressed_r: bool,
    /// Ctrl + the right button pressed in the plot: it selects a stretch of time ([`TimeZoom`]), and is no press for anything else.
    pub(super) time_press: Option<Pos2>,
    press_pos: Option<Pos2>,
    pub(super) primary_down: bool,
    released: bool,
    latest: Option<Pos2>,
    pub(super) now_t: f64,
    dbl_delay: f64,
    /// The grips (`lanesize`): a lane's bottom border and the panel's right edge, while no tool or drag is under way.
    grips: bool,
    /// The pointer drag under way, if any, is this view's: only the view of the document that started one follows it.
    own: bool,
}

impl<'a> LaneInput<'a> {
    pub(super) fn new(app: &App, ui: &egui::Ui, paint: &LanePaint<'a>, resp: &'a egui::Response, hot: Option<usize>, hrows: [Option<f32>; 2]) -> LaneInput<'a> {
        let (lv, menu_busy) = (paint.lv, paint.menu_busy);
        let doc = lv.fr.doc;
        let (shift, ctrl, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.command || i.modifiers.ctrl, i.modifiers.alt));
        let (pressed_l, pressed_r, press_pos) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.secondary_pressed(), press_pos(i)));
        let (primary_down, released, latest) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.latest_pos()));
        let (now_t, dbl_delay) = (ui.input(|i| i.time), ui.ctx().options(|o| o.input_options.max_double_click_delay));
        let grips = !menu_busy && !shift && app.drags.rect_zoom == RectZoom::Off && doc.comment_mode == 0 && app.drags.vizir_drag.is_none() && app.drags.comment_drag.is_none() && app.drags.merge_drag.is_none() && !app.slots.modal_up;
        let own = app.drags.drag_doc.is_none_or(|s| s == doc.serial);
        let viz = paint.ov.viz().map(|(k, shown, ..)| (k, shown));
        // (The keys held at the press: in a slow frame they may be up by its end. With Shift it is a horizontal visor's place.)
        let ctrl_held = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { button: egui::PointerButton::Secondary, pressed: true, modifiers: m, .. } if (m.ctrl || m.command) && !m.shift)));
        let in_plot = |p: &Pos2| lv.client.contains(*p) && p.x < lv.fr.right && hit_test(*p, &lv.fr.geo()) == Hit::Plot;
        let time_press = press_pos.filter(|p| pressed_r && ctrl_held && !menu_busy && resp.hovered() && in_plot(p));
        let pressed_r = pressed_r && time_press.is_none();
        // While the stretch is dragged the left button does nothing in the view.
        let pressed_l = pressed_l && time_press.is_none() && !app.drags.time_zoom.as_ref().is_some_and(|z| z.live && z.of(doc));
        LaneInput { lv, resp, hover: paint.hover, menu_busy, hot, hrows, viz, shift, ctrl, alt, pressed_l, pressed_r, time_press, press_pos, primary_down, released, latest, now_t, dbl_delay, grips, own }
    }

    /// Hit test (on integer pixels): a visor at
    /// trunc(leftW + (s − first)·25·f) — not the painter's column search —
    /// within |Δ| < 3.
    fn v_hit(&self, x: f32) -> Option<usize> {
        let (client, viz) = (self.lv.client, &self.viz);
        let LaneFrame { f, first, left, .. } = self.lv.fr;
        let x_rel_left = left - client.left();
        // The grab reach of a visor: 3 px at 100 %, in the channel area's scale.
        let reach = crate::dpi::zs(3.0);
        let px = (x - client.left()).floor();
        (0..3).find(|&k| viz[k].1 && (px - (x_rel_left as f64 + (viz[k].0 as f64 - first as f64) * g::px_per_sample() * f).trunc() as f32).abs() < reach)
    }

    /// A ГВ at its drawn y, likewise.
    fn h_hit(&self, y: f32) -> Option<usize> {
        let (doc, hrows, reach) = (self.lv.fr.doc, &self.hrows, crate::dpi::zs(3.0));
        (0..2).find(|&j| doc.hviz[j].shown && hrows[j].is_some_and(|hy| (hy.floor() - y.floor()).abs() < reach))
    }

    /// Whether `y` is over a pending (pasted, not yet merged) lane.
    fn pending_at(&self, y: f32) -> bool {
        let LaneFrame { doc, ref rows, ref tops, .. } = self.lv.fr;
        rows.iter().zip(tops).any(|(r, &t)| {
            y >= t && y < t + r.h && matches!(r.key, Lane::Computed(i) if doc.computed[i].formula == crate::merge_ui::PENDING)
        })
    }

    /// The added time axis whose row `y` is on.
    fn axis_at(&self, y: f32) -> Option<u32> {
        let LaneFrame { ref rows, ref tops, .. } = self.lv.fr;
        rows.iter().zip(tops).find(|(r, &t)| y >= t && y < t + r.h).and_then(|(r, _)| if let Lane::Axis(id) = r.key { Some(id) } else { None })
    }

    /// A press on one of an analog lane's toggles: the lane's channels and the toggle.
    fn marker_hit(&self, pos: Pos2) -> Option<(Vec<ChanKey>, crate::laneheader::Marker)> {
        let LaneView { ref fr, client, left_w, .. } = *self.lv;
        let LaneFrame { doc, ref rows, ref tops, .. } = *fr;
        rows.iter().zip(tops).filter(|(r, &t)| pos.y >= t && pos.y < t + r.h && has_curves(doc, r)).find_map(|(r, &t)| {
            crate::laneheader::marker_at(doc, &r.members, pos, client.left(), left_w, t, r.h).map(|tg| (r.members.clone(), tg))
        })
    }

    fn in_view(&self, p: Pos2) -> bool {
        self.lv.client.contains(p) && p.x < self.lv.fr.right
    }

    /// Both grips yield to what a press would otherwise take there: in the plot a visor, a comment's part, a pasted
    /// lane (its time drag); in the edge's own columns a visor on the first sample (drawn on the edge); in the header a
    /// toggle; and Shift+press anywhere (a horizontal visor / a range selection). A visor scrolled off to the left
    /// maps into the header, where it is not drawn: the header's border grip does not yield to it.
    fn yields(&self, p: Pos2) -> bool {
        let client = self.lv.client;
        let LaneFrame { left, plot_bottom, .. } = self.lv.fr;
        let plot_side = p.x >= left && (self.v_hit(p.x).is_some() || self.h_hit(p.y).is_some() || self.lv.part_at(p).is_some() || self.pending_at(p.y));
        let on_edge = crate::lanesize::edge_at(p, left, client.top(), plot_bottom) && self.v_hit(p.x).is_some();
        plot_side || on_edge || (p.x < left && self.marker_hit(p).is_some())
    }

    fn border_of(&self, p: Pos2) -> Option<usize> {
        let (client, fr) = (self.lv.client, &self.lv.fr);
        if self.grips && !self.yields(p) { crate::lanesize::border_at(fr.doc, &fr.rows, &fr.tops, p, client.left(), fr.right) } else { None }
    }

    fn edge_of(&self, p: Pos2) -> bool {
        let (client, fr) = (self.lv.client, &self.lv.fr);
        self.grips && !self.yields(p) && crate::lanesize::edge_at(p, fr.left, client.top(), fr.plot_bottom) && self.border_of(p).is_none()
    }

    /// Drag auto-scroll during the channel drag only (the view has no
    /// timer of its own): inside the client but within 11 px of an edge, a code of a
    /// horizontal (left / right) and a vertical (top / bottom) line
    /// part; a new code restarts the 50 ms delay, a step comes once
    /// strictly more than it has passed, then every 50 ms. The view's
    /// scroll drops the horizontal part and scrolls up only
    /// for a vertical line-up — everything else down (a line, 100 px):
    /// the side bands scroll down.
    ///
    /// Returns the band's code while the pointer is in it.
    pub(super) fn drag_scroll_input(&self, ctx: &egui::Context, scroll: &mut Option<(u16, f64)>, actions: &mut Vec<Act>) -> Option<u16> {
        let (client, vscroll) = (self.lv.client, self.lv.vscroll);
        let (now, t) = (self.latest, self.now_t);
        let code = now.filter(|p| client.contains(*p) && egui::DragAndDrop::has_payload_of_type::<ChanDrag>(ctx)).and_then(|p| {
            let inset = drag_inset();
            let h = if p.x < client.left() + inset { 0u8 } else if p.x >= client.right() - inset { 1 } else { 0xff };
            let v = if p.y < client.top() + inset { 0u8 } else if p.y >= client.bottom() - inset { 1 } else { 0xff };
            (h != 0xff || v != 0xff).then_some(u16::from(v) << 8 | u16::from(h))
        });
        match code {
            Some(code) => {
                if scroll.is_none_or(|d| d.0 != code) {
                    *scroll = Some((code, t));
                }
                if let Some((_, last)) = scroll.as_mut() {
                    if t - *last > DRAG_SCROLL_S + 1e-9 {
                        *last = t;
                        let up = code >> 8 == 0;
                        actions.push(Act::SetVScroll(vscroll + if up { vscroll_line() } else { -vscroll_line() }));
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(DRAG_SCROLL_S));
            }
            None => *scroll = None,
        }
        code
    }

    /// Wheel, per step ([`wheel_deltas`]: one a notch): Alt
    /// = lane height, exactly Ctrl (no button held) = time zoom, exactly
    /// Shift = a page of the horizontal scroll bar sideways — one step
    /// each, whatever the delta —, else the lanes scroll by the raw delta
    /// in pixels (120 a notch); see [`hscroll_page`].
    pub(super) fn wheel_input(&self, ui: &egui::Ui, actions: &mut Vec<Act>) {
        let LaneInput { lv, resp, menu_busy, shift, ctrl, alt, .. } = *self;
        let LaneView { ref fr, full, vscroll, visible, hmax, .. } = *lv;
        let LaneFrame { doc, first, n, .. } = *fr;
        if resp.hovered() && !menu_busy {
            let (wheels, buttons) = ui.input(|i| (wheel_deltas(&i.events), i.pointer.any_down()));
            let (mut first_w, mut vscroll_w) = (first as i64, vscroll);
            // The bar's position as the last Shift+wheel left it, while the view is as it left it.
            let vh = full.height().round() as i64;
            let mut hpos_w = doc.hscroll_pos.filter(|&(f, v, nn, _, h)| f == first && v == visible && nn == n && h == vh).map(|k| k.3);
            for delta in wheels {
                let up = delta > 0.0;
                if alt {
                    actions.push(Act::Cmd(Command::ZoomY(up)));
                } else if ctrl && !shift && !buttons {
                    actions.push(Act::Cmd(Command::ZoomX(up)));
                } else if shift && !ctrl && !buttons {
                    let (f, pos) = hscroll_page(first_w.max(0) as usize, n, visible, up, hpos_w);
                    first_w = (f as i64).clamp(0, hmax as i64);
                    hpos_w = Some(pos);
                    // A test run on Windows reads the bar's position from this trace (FV_SOFTLOG).
                    #[cfg(windows)]
                    crate::softrun::trace(&format!("hscroll up={up} first={first_w} pos={pos} visible={visible} n={n}"));
                    actions.push(Act::SetFirst(first_w as usize));
                    actions.push(Act::SetHPos(Some((first_w as usize, visible, n, pos, vh))));
                } else {
                    vscroll_w += g::wheel_px(delta);
                    actions.push(Act::SetVScroll(vscroll_w));
                }
            }
        }
    }
}

pub(super) enum Act {
    PlaceV(usize, usize),
    MoveV(usize, usize),
    SetH(usize, ChanKey, f64),
    /// What the visor just put by the mouse stands on.
    Snapped(Option<Snapped>),
    /// The pointer has left the place where the visor was taken.
    VizirLeft,
    Drag(VizDrag),
    EndDrag,
    /// A drag whose record was closed ends at the release without being applied to any record.
    DropGoneDrag,
    SetFirst(usize),
    /// The horizontal bar's position as the wheel left it: the first sample, the samples shown and the record's with it.
    SetHPos(Option<(usize, usize, usize, usize, i64)>),
    SetVScroll(f32),
    /// The vertical bar's own command: its position (the offset clamps it in the view).
    SetVBar(f32),
    PlaceComment(crate::comments::Comment, bool),
    CommentDrag(usize, crate::comments::Part),
    MoveComment(usize, crate::comments::Part, usize, Option<(ChanKey, Option<f64>)>),
    EndCommentDrag,
    RectZoom(RectZoom),
    MergeDrag(Option<(f32, f64)>),
    MergeOffset(f64),
    WindowZoom(usize, f64, f64),
    TimeZoom(Option<TimeZoom>),
    /// The view from this sample on at this scale.
    ShowTime(usize, f64),
    EditComment(usize),
    Hot(Option<usize>),
    Rename(usize),
    Select(ChanKey, SelClick),
    /// A plain press on one of several selected rows; `None`: it is over.
    PressRow(Option<(ChanKey, Pos2)>),
    /// A click on a lane's -DC / -1 / RMS toggle: the lane's channels.
    LaneMarker(Vec<ChanKey>, crate::laneheader::Marker),
    ClearSelection,
    OpenMenu(Pos2, LaneMenuKind),
    DropCombine(Vec<ChanKey>, ChanKey),
    /// The channels' lanes dropped between lanes: before this row of the layout (`lanesize`).
    MoveLanes(Vec<ChanKey>, usize),
    LaneResizeStart(crate::lanesize::LaneResize),
    /// The dragged lanes' new height (100 % units).
    LaneHeight(Vec<Vec<ChanKey>>, f32),
    LaneResizeEnd,
    /// A grip released without a move: kept for a double click; in the header it is the press it replaced (it selects
    /// the lane under it), in the plot it does nothing.
    GripClick(Pos2, bool, bool, Option<Vec<Vec<ChanKey>>>),
    /// The kept grip click is past its double-click delay (or of another document): a press forgets it.
    ForgetGrip,
    LaneReset(Vec<Vec<ChanKey>>),
    PanelStart(crate::lanesize::PanelResize),
    /// The panel's new width (100 % units).
    PanelWidth(f32),
    PanelEnd,
    PanelReset,
    Cmd(Command),
}

/// What [`App::apply_acts`] reads of the frame the acts come from (the frame itself borrows the document they change).
pub(super) struct ActFrame {
    pub(super) rows: Vec<Row>,
    pub(super) tops: Vec<f32>,
    pub(super) row_keys: Vec<ChanKey>,
    pub(super) left: f32,
    pub(super) axis_top: f32,
    pub(super) axis_bottom: f32,
    pub(super) vmin: f32,
    pub(super) hmax: usize,
    pub(super) now_t: f64,
}

impl ActFrame {
    pub(super) fn geo(&self) -> RowGeo<'_> {
        RowGeo { left: self.left, axis_top: self.axis_top, axis_bottom: self.axis_bottom, tops: &self.tops, rows: &self.rows }
    }
}

/// The drag payload of the stats panel: every selected row of the active document but the pasted digital ones, which wait
/// where they will be merged. A diagram pane and the combining of lanes take the analog-kind channels among them only,
/// pasted lanes included (#102).
#[derive(Debug, Clone, PartialEq)]
pub struct ChanDrag {
    pub chans: Vec<usize>,
    /// The formula channels among them, pasted (pending) lanes too
    /// (analog-kind records of the same list, the drop walks them all).
    pub computed: Vec<usize>,
    /// The added time axes among the dragged rows: they are moved, no diagram takes them and nothing is combined with them.
    pub axes: Vec<u32>,
    /// The discrete channels among them: they are moved, as the axes.
    pub digital: Vec<usize>,
    /// The record the drag started in (its serial): the payload carries
    /// channel numbers only, so a drop on another record's view or pane
    /// must not apply them there (#74).
    pub doc: u64,
    /// The row pressed and where: a release there is no drop (#640).
    pub from: Option<(ChanKey, Pos2)>,
}

impl ChanDrag {
    pub(super) fn of(keys: Vec<ChanKey>, doc: u64) -> ChanDrag {
        let pick = |f: fn(&ChanKey) -> Option<usize>| keys.iter().filter_map(f).collect::<Vec<_>>();
        ChanDrag { chans: pick(|k| if let ChanKey::Analog(i) = k { Some(*i) } else { None }), computed: pick(|k| if let ChanKey::Computed(j) = k { Some(*j) } else { None }), axes: keys.iter().filter_map(|k| if let ChanKey::Axis(id) = k { Some(*id) } else { None }).collect(), digital: pick(|k| if let ChanKey::Digital(i) = k { Some(*i) } else { None }), doc, from: None }
    }

    /// Whether there are channels among them that a diagram may take.
    pub fn has_channels(&self) -> bool {
        !self.chans.is_empty() || !self.computed.is_empty()
    }

    /// The dragged rows as keys, the discrete ones and the axes too: what a drop between lanes moves.
    pub(super) fn row_keys(&self) -> Vec<ChanKey> {
        let others = self.digital.iter().map(|&i| ChanKey::Digital(i)).chain(self.axes.iter().map(|&id| ChanKey::Axis(id)));
        self.keys().into_iter().chain(others).collect()
    }

    /// Where the drag would land at `p` (`lanesize`): nowhere on the row it began on, or within a click's slack of the press.
    pub(super) fn zone(&self, doc: &Doc, rows: &[Row], tops: &[f32], p: Pos2) -> Option<crate::lanesize::DropZone> {
        let y = p.y;
        let on = |k: ChanKey| rows.iter().zip(tops).any(|(r, &t)| y >= t && y < t + r.h && r.has(k));
        if self.from.is_some_and(|(k, at)| on(k) || within_click(p, at)) {
            return None;
        }
        if self.has_channels() && self.digital.is_empty() {
            crate::lanesize::drop_zone(doc, rows, tops, y)
        } else {
            crate::lanesize::nearest_border(rows, tops, y).map(crate::lanesize::DropZone::Between)
        }
    }

    /// The dragged analog-kind channels as keys.
    pub fn keys(&self) -> Vec<ChanKey> {
        let a = self.chans.iter().map(|&i| ChanKey::Analog(i));
        a.chain(self.computed.iter().map(|&j| ChanKey::Computed(j))).collect()
    }
}

/// What a drop target shows for a move drop. The intended shape is OLE's
/// move-drop cursor (an arrow with a small box); egui's cursor set has
/// no such shape, the plain arrow is the nearest here — on Windows the main
/// window draws that cursor instead (`dragcursor`, #157).
pub const MOVE_DROP_CURSOR: egui::CursorIcon = egui::CursorIcon::Default;

/// Which OLE picture the last pass showed for a channel drag (move over a
/// target, copy with Ctrl in the scroll band, none).
#[cfg(test)]
pub fn drop_picture(ctx: &egui::Context) -> crate::dragcursor::Drop {
    ctx.data(|d| d.get_temp::<crate::dragcursor::Drop>(egui::Id::new("fv_drag_cursor").with("kind")).unwrap_or(crate::dragcursor::Drop::None))
}

impl App {
    /// The channel drag's cursor: what a target put in `drag_cursor` this
    /// frame, "no-drop" everywhere else (ribbon, bars, the differential
    /// pane, captions, other records' views, #73). egui's own end-of-pass
    /// hook sets its "grabbing" cursor for any drag, after everything the
    /// frame drew, so ours runs after it (callbacks run in the order they
    /// were registered) and the frame hands it the decision.
    pub fn finish_drag_cursor(&mut self, ctx: &egui::Context) {
        let key = egui::Id::new("fv_drag_cursor");
        if !ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
            ctx.data_mut(|d| d.insert_temp(key, true));
            ctx.on_end_pass(
                "fv_drag_cursor",
                std::sync::Arc::new(move |ctx: &egui::Context| {
                    let mut kind = crate::dragcursor::Drop::None;
                    if egui::DragAndDrop::has_payload_of_type::<ChanDrag>(ctx) {
                        let set = ctx.data(|d| d.get_temp::<Option<egui::CursorIcon>>(key.with("icon")).flatten());
                        ctx.set_cursor_icon(set.unwrap_or(egui::CursorIcon::NoDrop));
                        kind = match set {
                            Some(c) if c == MOVE_DROP_CURSOR => crate::dragcursor::Drop::Move,
                            Some(egui::CursorIcon::Copy) => crate::dragcursor::Drop::Copy,
                            _ => crate::dragcursor::Drop::None,
                        };
                    }
                    // The OLE pictures of move and copy where the platform
                    // has them (#157, `dragcursor`); egui's cursor set has
                    // none.
                    ctx.data_mut(|d| d.insert_temp(key.with("kind"), kind));
                    crate::dragcursor::show(kind);
                }),
            );
        }
        let set = self.drag_cursor.take();
        ctx.data_mut(|d| d.insert_temp(key.with("icon"), set));
    }
}

/// How long the button is held before a drag starts without a move, in s (200 ms, Windows' default drag delay).
const DRAG_DELAY: f64 = 0.2;
/// The width of the auto-scroll band along the view's edges during a channel drag (Windows' default drag-scroll
/// inset); a step there comes after a 50 ms delay, then every 50 ms.
const DRAG_INSET: f32 = 11.0;
/// [`DRAG_INSET`] in the channel area's scale (the band along the view's edges grows with it).
fn drag_inset() -> f32 {
    crate::dpi::zs(DRAG_INSET)
}
const DRAG_SCROLL_S: f64 = 0.05;

/// Whether the pointer at `p` is where it was pressed, `at`, but for the hand's slack.
fn within_click(p: Pos2, at: Pos2) -> bool {
    let slack = crate::dpi::zs(crate::lanesize::GRIP_SLACK);
    (p.x - at.x).abs() <= slack && (p.y - at.y).abs() <= slack
}

/// Whether the row of `k` is one of several selected ones.
fn several_selected(doc: &Doc, rows: &[Row], k: ChanKey) -> bool {
    rows.iter().any(|r| r.key == k && r.selected(doc)) && rows.iter().filter(|r| r.selected(doc)).count() > 1
}

impl App {
    /// Applies the frame's acts in the order they were pushed, then keeps the offsets in their range and runs the
    /// refresh a scroll, a new selection or a pasted lane's move ends in.
    pub(super) fn apply_acts(&mut self, ui: &egui::Ui, ai: usize, actions: Vec<Act>, at: &ActFrame) {
        let ActFrame { vmin: vmin_c, hmax: hmax_c, .. } = *at;
        let v_before = self.docs.get(ai).map(|d| d.vscroll);
        let sel_before = self.docs.get(ai).map(|d| d.selection.clone());
        let scale_before = self.docs.get(ai).and_then(|d| d.xscale);
        let paste_dragged = actions.iter().any(|a| matches!(a, Act::MergeOffset(_)));
        for a in actions {
            self.apply_act(ui, ai, a, at);
        }
        // Only a document that needs it is written to (a frame with no change takes no mutable access, #323).
        if self.docs.get(ai).is_some_and(|d| d.first > hmax_c || d.vscroll.clamp(vmin_c, 0.0) != d.vscroll) {
            let d: &mut Doc = &mut self.docs[ai];
            // (A new scale has another last screen: what set it has kept the first sample within.)
            if d.xscale == scale_before {
                d.first = d.first.min(hmax_c);
            }
            let clamped = d.vscroll.clamp(vmin_c, 0.0);
            if clamped != d.vscroll {
                d.vscroll = clamped;
                d.vbar_pos = None;
            }
        }
        // The view's scroll ends in the refresh-all, as does a click that has selected a channel and
        // the pasted lanes' drag in time (drag mode 6).
        if self.docs.get(ai).map(|d| d.vscroll) != v_before || self.docs.get(ai).map(|d| d.selection.clone()) != sel_before || paste_dragged {
            self.refresh_blocks();
        }
    }

    fn apply_act(&mut self, ui: &egui::Ui, ai: usize, a: Act, at: &ActFrame) {
        let ActFrame { ref row_keys, vmin: vmin_c, hmax: hmax_c, .. } = *at;
        let d = &mut self.docs[ai];
        match a {
            Act::PlaceV(k, s) => {
                match k {
                    0 => d.main_cursor = s,
                    _ => d.aux_cursor = s,
                }
                d.v_shown[k] = true;
                d.v1_placed |= k == 0;
            }
            Act::MoveV(k, s) => {
                match k {
                    0 => d.main_cursor = s,
                    1 => d.aux_cursor = s,
                    _ => d.v3_cursor = s,
                }
                d.v_shown[k] = true;
                d.v1_placed |= k == 0;
            }
            Act::SetH(j, ch, v) => {
                d.hviz[j] = crate::app::HVizir { shown: true, chan: Some(ch), value: v };
            }
            Act::Snapped(s) => self.drags.snapped = s,
            Act::VizirLeft => self.drags.vizir_from = None,
            Act::Drag(k) => {
                self.drags.vizir_drag = Some(k);
                self.drags.vizir_from = ui.input(|i| i.pointer.press_origin());
                self.drags.drag_doc = Some(d.serial);
            }
            Act::EndDrag => self.drags.vizir_drag = None,
            Act::DropGoneDrag => {
                self.drags.vizir_drag = None;
                self.drags.comment_drag = None;
                self.drags.merge_drag = None;
                self.drags.rect_zoom = RectZoom::Off;
                self.drags.drag_doc = None;
            }
            Act::SetFirst(v) => d.first = v.min(hmax_c),
            Act::SetHPos(k) => d.hscroll_pos = k,
            Act::SetVScroll(v) => {
                let v = v.clamp(vmin_c, 0.0);
                // Not the bar's command: the thumb follows the offset again, but only once the offset moves (a
                // wheel or drag-scroll at the end of the range moves nothing and keeps the bar where it was).
                if v != d.vscroll {
                    d.vscroll = v;
                    d.vbar_pos = None;
                }
            }
            Act::SetVBar(v) => {
                d.vscroll = (-v).clamp(vmin_c, 0.0);
                d.vbar_pos = Some((v, d.vscroll));
            }
            Act::PlaceComment(c, drag) => {
                // The tools are one-shot: a moment ends here, a level line or
                // an area when the button is released.
                d.comments.push(c);
                if drag {
                    self.drags.comment_drag = Some((d.comments.len() - 1, 1));
                    self.drags.drag_doc = Some(d.serial);
                } else {
                    d.comment_mode = 0;
                }
            }
            Act::CommentDrag(i, part) => {
                self.drags.comment_drag = Some((i, part));
                self.drags.drag_doc = Some(d.serial);
            }
            Act::RectZoom(z) => {
                if matches!(z, RectZoom::Dragging { .. }) {
                    self.drags.drag_doc = Some(d.serial);
                }
                self.drags.rect_zoom = z;
            }
            Act::MergeDrag(s) => {
                if s.is_some() {
                    self.drags.drag_doc = Some(d.serial);
                }
                self.drags.merge_drag = s;
            }
            Act::MergeOffset(o) => d.set_merge_offset(o),
            Act::WindowZoom(chan, a, b) => {
                let serial = d.serial;
                self.lane_step(serial, |d| d.apply_window_zoom(chan, a, b));
                self.drags.rect_zoom = RectZoom::Off;
            }
            Act::TimeZoom(z) => self.drags.time_zoom = z,
            Act::ShowTime(first, f) => {
                d.show_time(first, f);
                ui.ctx().request_repaint();
            }
            Act::MoveComment(i, part, k, under) => {
                if let Some(c) = d.comments.get_mut(i) {
                    c.drag(part, k, under);
                }
            }
            Act::EndCommentDrag => {
                if let Some((i, part)) = self.drags.comment_drag.take() {
                    if let Some(c) = d.comments.get_mut(i) {
                        c.normalise();
                    }
                    // The element stays the selected one (a level
                    // just drawn keeps its 3 px line and its info box
                    // with the pointer still).
                    d.comment_hot = Some(i);
                    if part == 1 {
                        d.comment_mode = 0;
                    }
                }
            }
            Act::EditComment(idx) => self.open_comment_editor(ai, idx),
            Act::Rename(i) => {
                // A fresh edit: the earlier one's state (an edit closed from outside leaves it) must not stay.
                let opened = egui::Id::new(("fv_rename_opened", i));
                ui.data_mut(|dd| dd.remove::<bool>(opened));
                edit_keys_disarm(ui, opened);
                self.drags.rename_doc = Some(d.serial);
                self.drags.rename_seen = ui.ctx().cumulative_pass_nr();
                self.drags.rename_edit = Some((i, d.osc.analog[i].id.clone()));
            }
            Act::Select(k, how) => {
                let (mut sel, mut anchor) = (std::mem::take(&mut d.selection), d.sel_anchor);
                select_click(&mut sel, &mut anchor, row_keys, k, how);
                d.selection = sel;
                d.sel_anchor = anchor;
            }
            Act::PressRow(k) => {
                self.drags.pressed_row = k.map(|(row, at)| PressedRow { doc: d.serial, row, at, seen: ui.ctx().cumulative_pass_nr() });
                // The release is looked for in the next frames.
                ui.ctx().request_repaint();
            }
            Act::LaneMarker(members, t) => self.lane_marker(&members, t),
            Act::MoveLanes(keys, slot) => {
                let serial = d.serial;
                self.lane_step(serial, |d| {
                    d.move_lanes(&keys, slot);
                });
            }
            Act::LaneResizeStart(r) => self.drags.lane_resize = Some(r),
            Act::LaneHeight(lanes, h) => {
                d.set_lane_heights(&lanes, h);
                self.drags.last_grip = None;
                if let Some(r) = &mut self.drags.lane_resize {
                    r.engaged = true;
                }
            }
            Act::GripClick(p, shift, ctrl, lanes) => self.apply_grip_click(ai, (p, shift, ctrl), lanes, at),
            // A drag (not a still click) is one undo step, every lane it resized together (#394).
            Act::LaneResizeEnd => {
                if let Some(r) = self.drags.lane_resize.take().filter(|r| r.engaged) {
                    let step = self.docs.iter().find(|d| d.serial == r.doc).and_then(|d| crate::lanesize::ViewStep::lanes(*r.before, d.lane_view_state()));
                    self.push_view_step(r.doc, step);
                }
            }
            Act::ForgetGrip => self.drags.last_grip = None,
            Act::LaneReset(lanes) => {
                let serial = d.serial;
                self.lane_step(serial, |d| d.reset_lane_heights(&lanes));
            }
            Act::PanelStart(p) => self.drags.panel_resize = Some(p),
            Act::PanelWidth(w) => {
                // The drag acts only in its own document's view: this document.
                d.set_panel_w(Some(w));
                self.drags.last_grip = None;
                if let Some(r) = &mut self.drags.panel_resize {
                    r.engaged = true;
                }
            }
            Act::PanelEnd => {
                if let Some(r) = self.drags.panel_resize.take().filter(|r| r.engaged) {
                    let after = self.docs.iter().find(|d| d.serial == r.doc).and_then(|d| d.panel_w);
                    self.push_view_step(r.doc, crate::lanesize::ViewStep::panel(r.before, after));
                }
            }
            Act::PanelReset => {
                let (serial, before) = (d.serial, d.panel_w);
                d.set_panel_w(None);
                self.push_view_step(serial, crate::lanesize::ViewStep::panel(before, None));
            }
            Act::ClearSelection => d.selection.clear(),
            Act::Hot(h) => d.comment_hot = h,
            Act::DropCombine(chans, target) => self.apply_drop_combine(ai, chans, target),
            Act::OpenMenu(pos, kind) => {
                self.lane_menu_serial += 1;
                let doc = d.serial;
                self.lane_menu = Some(LaneMenu { serial: self.lane_menu_serial, doc, pos, kind });
            }
            Act::Cmd(c) => self.dispatch(c),
        }
    }

    /// A still click keeps what it would have resized for a double click after it. In the header it
    /// is the press it replaces: it selects the lane under it (clears the selection below the last
    /// lane); in the plot the resize cursor was showing, so it does nothing.
    fn apply_grip_click(&mut self, ai: usize, (p, shift, ctrl): (Pos2, bool, bool), lanes: Option<Vec<Vec<ChanKey>>>, at: &ActFrame) {
        let ActFrame { ref rows, ref tops, ref row_keys, left, now_t, .. } = *at;
        let d = &mut self.docs[ai];
        self.drags.last_grip = Some(crate::lanesize::LastGrip { pos: p, lanes, time: now_t, doc: d.serial });
        if p.x < left {
            match rows.iter().zip(tops).find(|(r, &t)| p.y >= t && p.y < t + r.h).map(|(r, _)| r.key) {
                Some(k) => {
                    let how = if shift && ctrl { SelClick::CtrlShift } else if shift { SelClick::Shift } else if ctrl { SelClick::Ctrl } else { SelClick::Plain };
                    let (mut sel, mut anchor) = (std::mem::take(&mut d.selection), d.sel_anchor);
                    select_click(&mut sel, &mut anchor, row_keys, k, how);
                    d.selection = sel;
                    d.sel_anchor = anchor;
                }
                // Below the last lane: the time-axis band's press cleared the selection with Ctrl too, the
                // panel's empty rows' press without it only.
                None if !ctrl || matches!(hit_test(p, &at.geo()), Hit::Axis | Hit::Below) => d.selection.clear(),
                None => {}
            }
        }
    }

    /// The dragged channels and the target are selected (other
    /// selections stay), then the combine or `msg-combine-units`.
    fn apply_drop_combine(&mut self, ai: usize, chans: Vec<ChanKey>, target: ChanKey) {
        let d = &mut self.docs[ai];
        d.selection.extend(chans.iter().chain([&target]).copied());
        if d.can_combine() {
            if d.combine_step() {
                // The combine reaches the refresh-all.
                self.refresh_blocks();
            } else {
                // After the box (and a repaint) the target stays selected beside the dragged lane.
                self.dlg.push_alert_icon(tr(MSG_COMBINE_RATES), crate::dialogs::MsgIcon::Error);
            }
        } else {
            self.dlg.push_alert(tr(MSG_COMBINE_UNITS));
        }
    }

    /// Is no document of this serial open any more?
    pub(super) fn doc_gone(&self, serial: u64) -> bool {
        !self.docs.iter().any(|d| d.serial == serial)
    }

    /// The grips of the lanes' heights and the panel's width: their press, the kept click of a double one and the drag
    /// under way; and the end of a drag whose document was closed. Returns whether this frame's press took a grip.
    pub(super) fn grip_input(&self, ui: &egui::Ui, inp: &LaneInput, actions: &mut Vec<Act>) -> bool {
        let LaneInput { lv, resp, shift, ctrl, pressed_l, pressed_r, press_pos, primary_down, now_t, dbl_delay, .. } = *inp;
        let LaneView { ref fr, full, left_w, .. } = *lv;
        let LaneFrame { doc, ref rows, .. } = *fr;
        // A press on a grip while a rename is open commits the rename (`rename_ui`, as every press outside the field) and starts
        // the grip; a press in the field itself is the field's (the view is not hovered under the field's area).
        let grip_press = if pressed_l && !pressed_r { press_pos.filter(|p| inp.in_view(*p) && resp.hovered()) } else { None };
        let border_press = grip_press.and_then(|p| inp.border_of(p).map(|li| (p, li)));
        let edge_press = grip_press.filter(|p| border_press.is_none() && inp.edge_of(*p));
        if let Some((p, li)) = border_press {
            let r = &rows[li];
            let min_h = (crate::laneheader::lane_need(doc, r) / crate::dpi::kz()).ceil();
            actions.push(Act::LaneResizeStart(crate::lanesize::LaneResize { lanes: doc.resize_targets(&r.members), start_y: p.y, start_h: r.h, min_h, engaged: false, shift, ctrl, press: p, doc: doc.serial, before: Box::new(doc.lane_view_state()) }));
        } else if let Some(p) = edge_press {
            actions.push(Act::PanelStart(crate::lanesize::PanelResize { start_x: p.x, start_w: left_w, engaged: false, shift, ctrl, press: p, doc: doc.serial, before: doc.panel_w }));
        }
        // The kept grip click pairs only with a double click within egui's double-click delay of its release, in this
        // document; a press in this view after that (or in another document's view) forgets it. Only this view's own
        // presses: the other tab groups' views are drawn in the same frame and must not forget it for this one.
        let view_press = (pressed_l || pressed_r) && press_pos.is_some_and(|p| inp.in_view(p) && resp.hovered());
        if view_press && self.drags.last_grip.as_ref().is_some_and(|g| g.doc != doc.serial || now_t - g.time > dbl_delay) {
            actions.push(Act::ForgetGrip);
        }
        let slack = crate::dpi::zs(crate::lanesize::GRIP_SLACK);
        // A grip drag is followed only by its own document's view (other tab groups are drawn in the same frame); one
        // whose document has been closed ends at the release.
        if self.drags.lane_resize.as_ref().is_some_and(|lr| lr.doc != doc.serial && self.doc_gone(lr.doc) && !primary_down) {
            actions.push(Act::LaneResizeEnd);
        }
        if self.drags.panel_resize.as_ref().is_some_and(|pr| pr.doc != doc.serial && self.doc_gone(pr.doc) && !primary_down) {
            actions.push(Act::PanelEnd);
        }
        // A drag whose record was closed is never applied (not to the record this view shows either): it ends at the
        // release.
        if self.drags.drag_doc.is_some_and(|s| self.doc_gone(s)) && !primary_down && (self.drags.vizir_drag.is_some() || self.drags.comment_drag.is_some() || self.drags.merge_drag.is_some() || matches!(self.drags.rect_zoom, RectZoom::Dragging { .. })) {
            actions.push(Act::DropGoneDrag);
        }
        if let Some(lr) = self.drags.lane_resize.as_ref().filter(|lr| lr.doc == doc.serial) {
            match ui.input(|i| i.pointer.interact_pos()).filter(|_| primary_down) {
                // Nothing changes until the pointer has moved past the slack (a click is no drag).
                Some(pos) if lr.engaged || (pos.y - lr.start_y).abs() >= slack => actions.push(Act::LaneHeight(lr.lanes.clone(), ((lr.start_h + pos.y - lr.start_y) / crate::dpi::kz()).max(lr.min_h))),
                Some(_) => {}
                None => {
                    if !lr.engaged {
                        actions.push(Act::GripClick(lr.press, lr.shift, lr.ctrl, Some(lr.lanes.clone())));
                    }
                    actions.push(Act::LaneResizeEnd);
                }
            }
        }
        if let Some(pr) = self.drags.panel_resize.as_ref().filter(|pr| pr.doc == doc.serial) {
            match ui.input(|i| i.pointer.interact_pos()).filter(|_| primary_down) {
                Some(pos) if pr.engaged || (pos.x - pr.start_x).abs() >= slack => actions.push(Act::PanelWidth(crate::lanesize::dragged_panel_width(pr.start_w, pos.x - pr.start_x, full.width()))),
                Some(_) => {}
                None => {
                    if !pr.engaged {
                        actions.push(Act::GripClick(pr.press, pr.shift, pr.ctrl, None));
                    }
                    actions.push(Act::PanelEnd);
                }
            }
        }
        border_press.is_some() || edge_press.is_some()
    }

    /// A press in the view, on no grip: the selection and the toggles in the stats panel; in the plot a visor, a comment,
    /// a pasted lane, a placement tool, the rectangle zoom, a visor's new place.
    pub(super) fn press_input(&self, inp: &LaneInput, grip_pressed: bool, actions: &mut Vec<Act>) {
        let LaneInput { lv, resp, menu_busy, hot, shift, ctrl, pressed_l, pressed_r, press_pos, .. } = *inp;
        let LaneFrame { doc, ref rows, ref tops, ref ranges, .. } = lv.fr;
        let geo = lv.fr.geo();
        if !menu_busy && (pressed_l || pressed_r) && !grip_pressed {
            if let Some(pos) = press_pos.filter(|p| inp.in_view(*p) && resp.hovered()) {
                match hit_test(pos, &geo) {
                    Hit::Axis | Hit::Below => actions.push(Act::ClearSelection),
                    Hit::Stats(row) => {
                        if self.drags.rect_zoom != RectZoom::Off {
                            actions.push(Act::RectZoom(RectZoom::Off));
                        }
                        let how = if pressed_r {
                            SelClick::Right
                        } else if shift && ctrl {
                            SelClick::CtrlShift
                        } else if shift {
                            SelClick::Shift
                        } else if ctrl {
                            SelClick::Ctrl
                        } else {
                            SelClick::Plain
                        };
                        let toggle = (pressed_l && !pressed_r).then(|| inp.marker_hit(pos)).flatten();
                        match (row, toggle) {
                            (Some(_), Some((members, t))) => actions.push(Act::LaneMarker(members, t)),
                            // One of several selected rows may be the start of a drag of them all.
                            (Some(k), None) if how == SelClick::Plain && inp.primary_down && several_selected(doc, rows, k) => actions.push(Act::PressRow(Some((k, pos)))),
                            (Some(k), None) => actions.push(Act::Select(k, how)),
                            (None, _) if !(ctrl || pressed_r) => actions.push(Act::ClearSelection),
                            (None, _) => {}
                        }
                    }
                    Hit::Plot => {
                        let k = lv.sample_at(pos.x);
                        if let Some(id) = inp.axis_at(pos.y).filter(|_| pressed_r) {
                            // An added time axis' menu opens over its whole row: the press selects it, as in the stats
                            // panel, and moves no visor.
                            actions.push(Act::Select(ChanKey::Axis(id), SelClick::Right));
                        } else if pressed_l && inp.v_hit(pos.x).is_some() {
                            actions.push(Act::Drag(VizDrag::V(inp.v_hit(pos.x).unwrap())));
                        } else if pressed_l && inp.h_hit(pos.y).is_some() {
                            actions.push(Act::Drag(VizDrag::H(inp.h_hit(pos.y).unwrap())));
                        } else if let Some(part) = lv.part_at(pos).filter(|_| pressed_l) {
                            // An unlocked element's part under the pointer: drag
                            // the selected element (whatever the text flag); before a pending lane.
                            if let Some(ci) = hot {
                                actions.push(Act::CommentDrag(ci, part));
                            }
                        } else if pressed_l && inp.pending_at(pos.y) {
                            // A pending pasted lane: drag it in time (mode 6).
                            actions.push(Act::MergeDrag(Some((pos.x, doc.merge_offset))));
                        } else if doc.comment_mode != 0 && (!pressed_l || hot.is_some()) {
                            // A tool is armed: any other press does nothing.
                        } else if doc.comment_mode != 0 {
                            // Placement tools (LMB, nothing selected):
                            // a moment in one click; a level line on an analog
                            // lane and an area on any lane are dragged out from
                            // the press.
                            use crate::comments::{Comment, CommentKind};
                            let lane = rows.iter().zip(tops).position(|(r, &t)| pos.y >= t && pos.y < t + r.h);
                            match doc.comment_mode {
                                1 => actions.push(Act::PlaceComment(Comment::new(CommentKind::Moment { pos: k }), false)),
                                2 => {
                                    if let Some((chan, value)) = level_lane_at(doc, pos.y, &geo, ranges) {
                                        actions.push(Act::PlaceComment(Comment::new(CommentKind::Level { chan, value, from: k, to: k }), true));
                                    }
                                }
                                _ => {
                                    if let Some(li) = lane.filter(|&li| rows[li].key.is_channel()) {
                                        let key = rows[li].key;
                                        actions.push(Act::PlaceComment(Comment::new(CommentKind::Area { chan_from: key, chan_to: key, from: k, to: k }), true));
                                    }
                                }
                            }
                        } else if shift {
                            let j = usize::from(pressed_r);
                            if let Some((ch, v, on)) = inp.h_place(j, pos, self.bind_visors) {
                                actions.extend([Act::SetH(j, ch, v), Act::Snapped(on)]);
                            }
                        } else if pressed_l && self.drags.rect_zoom == RectZoom::Armed {
                            // The rectangle zoom armed: the press on an analog lane starts the
                            // rectangle (mode 8).
                            if let Some((chan, _)) = analog_at(pos.y, &geo, ranges) {
                                actions.push(Act::RectZoom(RectZoom::Dragging { chan, x: pos.x, y0: pos.y, y1: pos.y }));
                            }
                        } else if hot.is_none() {
                            // No visor under a selected element.
                            let v = usize::from(pressed_r);
                            let (k, on) = inp.v_place(v, pos.x);
                            actions.extend([Act::PlaceV(v, k), Act::Snapped(on)]);
                        }
                    }
                }
            }
        }
    }

    /// The pointer drags of the plot: the rectangle zoom (its rubber line is painted here, over everything), a pasted
    /// lane in time, a comment, a visor.
    pub(super) fn drag_input(&self, ui: &egui::Ui, painter: &egui::Painter, inp: &LaneInput, actions: &mut Vec<Act>) {
        let LaneInput { lv, own, .. } = *inp;
        let client = lv.client;
        let LaneFrame { doc, f, left, right: plot_right, plot_bottom, ref rows, ref tops, ref ranges, .. } = lv.fr;
        let lw = g::line_w();
        if let (RectZoom::Dragging { chan, x, y0, .. }, Some(pos), true) = (self.drags.rect_zoom, ui.input(|i| i.pointer.interact_pos()), own) {
            if let Some(li) = rows.iter().position(|r| r.has(Lane::Analog(chan))) {
                let (top, h) = (tops[li], rows[li].h);
                // The end stays on the lane (top..top + h − 1).
                let y1 = pos.y.clamp(top, top + h - 1.0);
                if ui.input(|i| i.pointer.primary_down()) {
                    actions.push(Act::RectZoom(RectZoom::Dragging { chan, x, y0, y1 }));
                    // The rubber line with ±5 px end ticks.
                    let st = Stroke::new(lw, Color32::BLACK);
                    let tick = crate::dpi::zs(5.0);
                    painter.px_vline(g::px_at(x, lw), y0.min(y1)..=y0.max(y1), st);
                    painter.px_hline(x - tick..=x + tick, g::px_at(y0, lw), st);
                    painter.px_hline(x - tick..=x + tick, g::px_at(y1, lw), st);
                } else {
                    let (a, b) = (((y0.min(y1) - top) / h) as f64, ((y0.max(y1) - top) / h) as f64);
                    actions.push(Act::WindowZoom(chan, a, b));
                }
            }
        }
        if let (Some((x0, off0)), Some(pos), true) = (self.drags.merge_drag, ui.input(|i| i.pointer.interact_pos()), own) {
            if ui.input(|i| i.pointer.primary_down()) {
                let px_per_s = g::px_per_sample() * f * doc.osc.sample_rate.max(1.0);
                actions.push(Act::MergeOffset(off0 + f64::from(pos.x - x0) / px_per_s));
            } else {
                actions.push(Act::MergeDrag(None));
            }
        }
        if let (Some((ci, part)), Some(pos), true) = (self.drags.comment_drag, ui.input(|i| i.pointer.interact_pos()), own) {
            if ui.input(|i| i.pointer.primary_down()) {
                let k = lv.sample_at(pos.x.clamp(left, plot_right.max(left)));
                let under = rows.iter().zip(tops).position(|(r, &t)| pos.y >= t && pos.y < t + r.h && r.key.is_channel()).map(|li| {
                    let v = analog_kind(doc, rows[li].key).then(|| g::y_value(pos.y, tops[li], rows[li].h, ranges[li].0, ranges[li].1));
                    (rows[li].key, v)
                });
                actions.push(Act::MoveComment(ci, part, k, under));
            } else {
                actions.push(Act::EndCommentDrag);
            }
        }
        if let (Some(drag), Some(pos), true) = (self.drags.vizir_drag, ui.input(|i| i.pointer.interact_pos()), own) {
            if ui.input(|i| i.pointer.primary_down()) {
                // A visor taken and not moved does not jump: it may have been put beside a change or a peak on purpose.
                let still = self.drags.vizir_from.is_some_and(|at| within_click(pos, at));
                if !still && self.drags.vizir_from.is_some() {
                    actions.push(Act::VizirLeft);
                }
                match drag {
                    VizDrag::V(v) => {
                        let (k, on) = inp.v_place(v, pos.x.clamp(left, plot_right.max(left)));
                        if !(still && on.is_some()) {
                            actions.extend([Act::MoveV(v, k), Act::Snapped(on)]);
                        }
                    }
                    VizDrag::H(_) if still && self.bind_visors => {}
                    VizDrag::H(j) => {
                        let at = Pos2::new(pos.x, pos.y.clamp(client.top(), (plot_bottom - 1.0).max(client.top())));
                        if let Some((ch, v, on)) = inp.h_place(j, at, self.bind_visors) {
                            actions.extend([Act::SetH(j, ch, v), Act::Snapped(on)]);
                        }
                    }
                }
            } else {
                actions.push(Act::EndDrag);
            }
        }
    }

    /// The double click (a grip's reset, a comment's editor, a name's rename) and the right click (the menus).
    pub(super) fn click_input(&self, inp: &LaneInput, name_rects: &[(usize, Rect)], actions: &mut Vec<Act>) {
        let LaneInput { lv, resp, menu_busy, hot, now_t, dbl_delay, .. } = *inp;
        let LaneFrame { doc, left, ref rows, .. } = lv.fr;
        let geo = lv.fr.geo();
        if !menu_busy && resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                // A double click on a lane's border / the panel's edge gives the default height / width back.
                // The first click of the pair has already changed the selection: the grip click kept what it resizes.
                let kept = self.drags.last_grip.as_ref().filter(|g| g.pairs(pos, now_t, doc.serial, dbl_delay));
                let on_grip = if let Some(g) = kept {
                    actions.push(match &g.lanes {
                        Some(lanes) => Act::LaneReset(lanes.clone()),
                        None => Act::PanelReset,
                    });
                    true
                } else if let Some(li) = inp.border_of(pos) {
                    actions.push(Act::LaneReset(doc.resize_targets(&rows[li].members)));
                    true
                } else if inp.edge_of(pos) {
                    actions.push(Act::PanelReset);
                    true
                } else {
                    false
                };
                match hit_test(pos, &geo) {
                    // The selected element, right of the stats.
                    Hit::Plot | Hit::Axis if pos.x >= left && hot.is_some() && !on_grip => actions.push(Act::EditComment(hot.unwrap_or_default())),
                    // Double-click on an analog name badge: inline rename.
                    // Only on the painted name (not on the value or the panel's edge in the same row).
                    Hit::Stats(Some(Lane::Analog(i))) if !on_grip && name_rects.iter().any(|(k, r)| *k == i && r.contains(pos)) => actions.push(Act::Rename(i)),
                    _ => {}
                }
            }
        }
        // (A press that selected a stretch of time, or would have, opens no menu.)
        let time = inp.time_press.is_some() || self.drags.time_zoom.as_ref().is_some_and(|z| z.of(doc));
        if !menu_busy && resp.secondary_clicked() && !time {
            if let Some(pos) = resp.interact_pointer_pos() {
                match hit_test(pos, &geo) {
                    Hit::Axis => actions.push(Act::OpenMenu(pos, LaneMenuKind::TimeAxis)),
                    Hit::Below => {}
                    Hit::Stats(_) | Hit::Plot if inp.axis_at(pos.y).is_some() => actions.extend(inp.axis_at(pos.y).map(|id| Act::OpenMenu(pos, LaneMenuKind::Axis(id)))),
                    Hit::Stats(_) => actions.push(Act::OpenMenu(pos, LaneMenuKind::Channels)),
                    Hit::Plot => {
                        if let Some(idx) = hot {
                            actions.push(Act::OpenMenu(pos, LaneMenuKind::Comment(idx)));
                        }
                    }
                }
            }
        }
    }

    /// Stats-panel drag: a pointer move over the panel with
    /// LMB held, no Ctrl / RMB, no drag mode and selected rows
    /// arms a drag, which starts once the pointer
    /// leaves the 2 px rectangle around where it was, or after 200 ms with
    /// the button held; a release, another press or Esc cancels it (a
    /// later move arms it again). The payload is taken at the move; one in the
    /// frame of the press would take what was selected before it.
    ///
    /// `arm` and `drag_doc` are the app's `drags.stats_drag_arm` and `drags.drag_doc`, handed in apart because `inp`
    /// keeps the documents borrowed; the field `stats_drag_arm` is empty during the call.
    pub(super) fn stats_drag_input(&self, ui: &egui::Ui, inp: &LaneInput, grip_pressed: bool, arm: &mut Option<(Pos2, f64, ChanDrag)>, drag_doc: &mut Option<u64>) {
        let LaneInput { lv, resp, menu_busy, ctrl, primary_down: l_down, latest: now, released, now_t: t, own, .. } = *inp;
        let LaneFrame { doc, left, .. } = lv.fr;
        let (ctx, serial) = (ui.ctx(), doc.serial);
        let (r_down, origin, moved, esc) = ui.input(|i| {
            let p = &i.pointer;
            (p.secondary_down(), p.press_origin(), p.delta() != Vec2::ZERO, i.key_pressed(egui::Key::Escape))
        });
        if arm.is_some() && !(own || self.drags.drag_doc.is_some_and(|s| self.doc_gone(s))) {
            // Armed in another tab group's view: that view's.
        } else if !l_down || r_down || esc || egui::DragAndDrop::has_any_payload(ctx) {
            // A release that comes after the 200 ms with the button held
            // (a slow frame: the move that armed and the release in
            // consecutive frames) finds the loop's drag already started:
            // it drops.
            if let Some((_, t0, drag)) = arm.take().filter(|_| released && !r_down && !esc && !egui::DragAndDrop::has_any_payload(ctx)) {
                if t - t0 > DRAG_DELAY {
                    egui::DragAndDrop::set_payload(ctx, drag);
                }
            }
        } else if let Some((a, t0, drag)) = arm.take() {
            let p = now.unwrap_or(a);
            let (dx, dy) = ((p.x - a.x).floor(), (p.y - a.y).floor());
            let slack = crate::dpi::zs(2.0);
            if !(-slack..slack).contains(&dx) || !(-slack..slack).contains(&dy) || t - t0 > DRAG_DELAY {
                egui::DragAndDrop::set_payload(ctx, drag);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(DRAG_DELAY - (t - t0) + 0.001));
                *arm = Some((a, t0, drag));
            }
        } else if moved && !inp.pressed_l && !ctrl && !menu_busy && self.drags.rename_edit.is_none() && resp.is_pointer_button_down_on() && self.drags.lane_resize.is_none() && self.drags.panel_resize.is_none() && !grip_pressed {
            let mode0 = self.drags.vizir_drag.is_none() && self.drags.comment_drag.is_none() && self.drags.merge_drag.is_none() && !matches!(self.drags.rect_zoom, RectZoom::Dragging { .. });
            if let (Some(o), Some(p)) = (origin, now) {
                // Every selected row goes, pasted analog lanes too; a pasted digital one never.
                let sel: Vec<ChanKey> = doc
                    .selected_analog()
                    .into_iter()
                    .map(ChanKey::Analog)
                    .chain(doc.selected_computed().into_iter().filter(|&j| !doc.pending_digital(j)).map(ChanKey::Computed))
                    .chain(doc.selection.iter().copied().filter(|k| matches!(k, ChanKey::Digital(_) | ChanKey::Axis(_))))
                    .collect();
                if mode0 && inp.in_view(o) && p.x < left && !sel.is_empty() && inp.marker_hit(o).is_none() {
                    // (One begun in the plot has pressed no row.)
                    let row = inp.lv.fr.rows.iter().zip(&inp.lv.fr.tops).filter(|_| o.x < left).find(|(r, &t)| o.y >= t && o.y < t + r.h).map(|(r, _)| r.key);
                    *arm = Some((p, t, ChanDrag { from: row.map(|k| (k, o)), ..ChanDrag::of(sel, serial) }));
                    *drag_doc = Some(serial);
                }
            }
        }
    }

    /// The end of a plain press on one of several selected rows ([`PressedRow`]): the pointer taken away from it, or another
    /// button, leaves them selected; else that row is selected alone once the button is up, however long it was held.
    pub(super) fn pressed_row_input(&self, ctx: &egui::Context, inp: &LaneInput, actions: &mut Vec<Act>) {
        let Some(PressedRow { doc: serial, row: k, at, seen }) = self.drags.pressed_row else { return };
        let doc = inp.lv.fr.doc;
        if serial != doc.serial && !self.doc_gone(serial) {
            return;
        }
        // (A view that was away meanwhile, behind another tab, has not seen the release.)
        let away = ctx.cumulative_pass_nr() > seen + 1;
        if away || serial != doc.serial || inp.latest.is_some_and(|p| !within_click(p, at)) || ctx.input(|i| i.pointer.secondary_down()) {
            actions.push(Act::PressRow(None));
        } else if !inp.primary_down {
            actions.push(Act::PressRow(None));
            if inp.lv.fr.rows.iter().any(|r| r.key == k) {
                actions.push(Act::Select(k, SelClick::Plain));
            }
        }
    }

    /// Drop on the lanes: x is ignored; near a border the dragged rows move there (`lanesize`; with a discrete channel or
    /// of axes alone anywhere, and on a discrete row); else the analog-kind lane under y, unless it is one of the dragged
    /// channels, joins them; a pasted one is refused by the combine's enable
    /// check: `msg-combine-units`.
    /// The window under the pointer takes the drop, not the lane under
    /// it: a floating or slid-out pane's window over the view (its
    /// caption, tab strip, toolbar; a diagram of it takes the drop as a
    /// pane's) leaves the lane out.
    ///
    /// Returns the drag's cursor when the pointer is over this view.
    pub(super) fn drop_input(&self, ctx: &egui::Context, inp: &LaneInput, code: Option<u16>, actions: &mut Vec<Act>) -> Option<egui::CursorIcon> {
        let LaneInput { lv, resp, shift, ctrl, latest: now, released, .. } = *inp;
        let LaneFrame { doc, plot_bottom, ruler_bottom, ref rows, ref tops, .. } = lv.fr;
        let serial = doc.serial;
        let panes = self.pane_keys();
        // An outside diagram window over the view is one too (#156).
        let cover = self.outside_cover(ctx);
        let over_float = |p: Pos2| ctx.layer_id_at(p).is_some_and(|l| crate::views::is_pane_window_layer(l, &panes)) || cover.iter().any(|r| r.contains(p));
        if released && !self.slots.modal_up {
            if let Some(p) = now.filter(|p| inp.in_view(*p) && p.y < ruler_bottom && !over_float(*p)) {
                if egui::DragAndDrop::has_payload_of_type::<ChanDrag>(ctx) {
                    if let Some(drag) = egui::DragAndDrop::take_payload::<ChanDrag>(ctx) {
                        // On an analog lane's middle: combine; near a border: move there (`lanesize`).
                        let zone = drag.zone(doc, rows, tops, p);
                        let lane = match zone {
                            Some(crate::lanesize::DropZone::Lane(li)) if p.y < plot_bottom => Some(rows[li].key),
                            _ => None,
                        };
                        if let (Some(crate::lanesize::DropZone::Between(slot)), true) = (zone, drag.doc == serial) {
                            actions.push(Act::MoveLanes(drag.row_keys(), slot));
                        }
                        // Another record's view: nothing (#74); the payload
                        // holds channel numbers of the record it began in.
                        let target = lane.filter(|_| drag.doc == serial).filter(|k| match k {
                            Lane::Digital(_) | Lane::Axis(_) => false,
                            Lane::Computed(j) if doc.pending_digital(*j) => false,
                            _ => !drag.keys().contains(k),
                        });
                        if let Some(target) = target {
                            actions.push(Act::DropCombine(drag.keys(), target));
                        }
                    }
                }
            }
        }
        // The cursor over the view (#73): the move-drop one over the view
        // window of the record the drag began in, "copy" with Ctrl inside
        // the auto-scroll band, "no-drop" over another
        // record's view and under a window lying over it.
        if let (Some(_), Some(drag)) = (now.filter(|p| resp.rect.contains(*p) && !over_float(*p)), egui::DragAndDrop::payload::<ChanDrag>(ctx)) {
            return Some(if drag.doc != serial {
                egui::CursorIcon::NoDrop
            } else if ctrl && code.is_some() {
                // Ctrl+Shift in the band would ask for a link, which
                // the drag does not allow: no-drop.
                if shift { egui::CursorIcon::NoDrop } else { egui::CursorIcon::Copy }
            } else {
                MOVE_DROP_CURSOR
            });
        }
        None
    }

    /// Keys (the view's WM_KEYDOWN — so in the main window only
    /// while the view has the focus, and never with Alt, a WM_SYSKEYDOWN):
    /// ←/→ move В1 (Ctrl: В2) a sample, ↑/↓ move ГВ1 (Ctrl: ГВ2) a pixel;
    /// the setter shows the visor. → stops at N − 1, the last sample
    /// (not N, a sample past the data).
    pub(super) fn key_input(&self, ui: &egui::Ui, inp: &LaneInput, outside_keys: Vec<(egui::Key, egui::Modifiers)>, actions: &mut Vec<Act>) {
        let LaneInput { lv, menu_busy, hrows, viz, .. } = *inp;
        let LaneView { ref fr, client, visible, hmax, .. } = *lv;
        let LaneFrame { doc, f, first, n, left, right: plot_right, ref vranges, .. } = *fr;
        let geo = fr.geo();
        let view_keys = self.chrome.copy_focus == crate::app::CopyFocus::View && !ui.ctx().wants_keyboard_input();
        let popup_up = self.dock.pane_menu.is_some() || self.diag.menu.is_some();
        if (view_keys || !outside_keys.is_empty()) && self.mdi.view_in_front && !menu_busy && !popup_up && self.drags.rename_edit.is_none() && !self.slots.modal_up {
            use egui::Key::{ArrowDown, ArrowLeft, ArrowRight};
            let mut keys = outside_keys;
            if view_keys {
                keys.extend(visor_key_presses(ui.ctx()));
            }
            let mut cur = [None::<i64>; 2];
            // The view follows the visor like a text caret (#425): one step past the edge it left, the visor on the
            // last whole column / the first drawn one (the sample on `first` itself is not drawn, the painter's quirk).
            let mut first_k = first;
            let mut y = hrows;
            // The way the last key moved it (down: `true`).
            let mut moved_h = [None::<bool>; 2];
            for (k, km) in keys {
                let vk = usize::from(km.ctrl);
                match k {
                    ArrowLeft | ArrowRight => {
                        let c = cur[vk].unwrap_or(viz[vk].0 as i64) + if k == ArrowRight { 1 } else { -1 };
                        let c = c.clamp(0, n.max(1) as i64 - 1);
                        cur[vk] = Some(c);
                        let vis = visible.max(1);
                        // Drawn where `vizir_x` puts a column right of the panel's edge (at 1 sample a pixel or more
                        // that is the sample after `first`; with more samples to a pixel, a few after it).
                        let (lw, ww) = (left - client.left(), plot_right - client.left());
                        let drawn = |fst: i64, s: i64| g::vizir_x(s.max(0) as usize, fst.max(0) as usize, n, f, lw, ww) > lw;
                        if c > first_k as i64 + vis as i64 {
                            first_k = (c - vis as i64).clamp(0, hmax as i64) as usize;
                        } else if c <= first_k as i64 || !drawn(first_k as i64, c) {
                            // Left of the view (or under the panel): the visor on the first column that is drawn;
                            // at the record's start there is none, the visor sits on the first column.
                            let d = (1..=vis as i64).take_while(|&d| c - d >= 0).find(|&d| drawn(c - d, c));
                            // Never to the right of where it was (a visor near the record's start stays in view).
                            first_k = d.map_or(0, |d| (c - d).clamp(0, hmax as i64) as usize).min(first_k);
                        }
                    }
                    _ => {
                        // y ∓ 1, ↑ clamped at the view's top; a ГВ never
                        // placed has y = −1, so either key puts
                        // it at the top.
                        y[vk] = Some(match y[vk] {
                            Some(hy) if k == ArrowDown => hy + 1.0,
                            Some(hy) => (hy - 1.0).max(client.top()),
                            None => client.top(),
                        });
                        moved_h[vk] = Some(k == ArrowDown);
                    }
                }
            }
            if first_k != first {
                actions.push(Act::SetFirst(first_k));
            }
            for vk in 0..2 {
                if let Some(c) = cur[vk] {
                    actions.push(Act::MoveV(vk, c as usize));
                }
                if let (Some(y), Some(down)) = (y[vk], moved_h[vk]) {
                    if let Some((ch, v)) = hviz_step(doc, y, down, client.top(), &geo, vranges) {
                        actions.push(Act::SetH(vk, ch, v));
                    }
                }
            }
        }
    }

    /// Cursor shapes (WM_SETCURSOR, anywhere on the view): the
    /// hand for a merge drag or a pending lane wins; then the visor /
    /// comment resize cursors; then the rectangle-zoom arrow.
    pub(super) fn view_cursor(&self, ui: &egui::Ui, inp: &LaneInput) {
        let LaneInput { lv, hover, .. } = *inp;
        let client = lv.client;
        if self.drags.time_zoom.as_ref().is_some_and(|z| z.live) {
            return;
        }
        if self.drags.lane_resize.is_some() || hover.is_some_and(|p| client.contains(p) && inp.border_of(p).is_some()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        } else if self.drags.panel_resize.is_some() || hover.is_some_and(|p| client.contains(p) && inp.edge_of(p)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else if let Some(pos) = hover.filter(|p| client.contains(*p)) {
            let icon = if self.drags.merge_drag.is_some() || inp.pending_at(pos.y) {
                Some(egui::CursorIcon::Grab)
            } else if matches!(self.drags.vizir_drag, Some(VizDrag::V(_))) || inp.v_hit(pos.x).is_some() || lv.part_at(pos).is_some_and(|p| p != 4) {
                Some(egui::CursorIcon::ResizeHorizontal)
            } else if matches!(self.drags.vizir_drag, Some(VizDrag::H(_))) || inp.h_hit(pos.y).is_some() || lv.part_at(pos) == Some(4) {
                Some(egui::CursorIcon::ResizeVertical)
            } else if self.drags.rect_zoom != RectZoom::Off {
                Some(egui::CursorIcon::ResizeNorth)
            } else {
                None
            };
            if let Some(i) = icon {
                ui.ctx().set_cursor_icon(i);
            }
        }
    }

    /// The inline channel-rename edit over the name badge:
    /// Enter commits and Esc cancels; a left, right or middle
    /// press anywhere in the view outside the edit commits (as the view's
    /// PreTranslateMessage would) — losing the focus otherwise (the
    /// ribbon, another window) leaves it open; a
    /// name in use is refused with [`crate::chandlg::MSG_NAME_TAKEN`].
    pub(super) fn rename_ui(&mut self, ui: &mut egui::Ui, ai: usize, at: Option<Rect>) {
        let Some((i, mut text)) = self.drags.rename_edit.take() else { return };
        self.drags.rename_seen = ui.ctx().cumulative_pass_nr();
        let mut done: Option<bool> = None;
        let view = ui.max_rect();
        let opened = egui::Id::new(("fv_rename_opened", i));
        // The name has left the view (scrolled out, or the lane gone): the edit is committed, as by a press elsewhere.
        let Some(at) = at else {
            self.drags.rename_doc = None;
            ui.data_mut(|d| d.remove::<bool>(opened));
            edit_keys_disarm(ui, opened);
            self.finish_rename(ai, i, &text, true);
            return;
        };
        let mut edit_rect = at;
        egui::Area::new(egui::Id::new("fv_rename").with(i)).order(egui::Order::Foreground).fixed_pos(at.min).show(ui.ctx(), |ui| {
            let out = egui::TextEdit::singleline(&mut text).font(crate::laneheader::metrics().font).desired_width(at.width().max(crate::dpi::zs(120.0))).show(ui);
            let r = out.response.clone();
            edit_rect = r.rect;
            // The edit takes the focus when it opens, not again, with the whole name selected (as Explorer's F2):
            // typing replaces it.
            if ui.data(|d| d.get_temp::<bool>(opened).is_none()) {
                r.request_focus();
                // A fresh state (no undo history of an earlier rename of this channel number, in any record).
                let mut state = egui::text_edit::TextEditState::default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
                state.store(ui.ctx(), r.id);
                ui.data_mut(|d| d.insert_temp(opened, true));
            }
            let keys = r.has_focus() || r.lost_focus();
            if edit_key_at_release(ui, opened, egui::Key::Escape, keys) {
                done = Some(false);
            } else if edit_key_at_release(ui, opened, egui::Key::Enter, keys) {
                done = Some(true);
            }
        });
        let press = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        if done.is_none() && press.is_some_and(|p| view.contains(p) && !edit_rect.contains(p)) {
            done = Some(true);
        }
        if done.is_some() {
            ui.data_mut(|d| d.remove::<bool>(opened));
            edit_keys_disarm(ui, opened);
        }
        match done {
            None => self.drags.rename_edit = Some((i, text)),
            Some(commit) => {
                self.drags.rename_doc = None;
                self.finish_rename(ai, i, &text, commit);
            }
        }
    }

    /// An inline edit whose document's view is no longer drawn (its tab was switched away, or the record closed) would
    /// stay open invisibly and block the other views' arrow keys and channel drags. Every other view settles it: the
    /// edit is committed, as by a press elsewhere (its record gone: dropped). The owner's view runs the edit every
    /// frame, so an edit not run for a whole frame has lost its view.
    pub(super) fn settle_orphan_edits(&mut self, ctx: &egui::Context, serial: u64) {
        let now = ctx.cumulative_pass_nr();
        if self.drags.level_seen == u64::MAX {
            // Just opened from a menu: the first frame counts as seen.
            self.drags.level_seen = now;
        }
        if let (Some(owner), true) = (self.drags.rename_doc, self.drags.rename_edit.is_some()) {
            if owner != serial && now > self.drags.rename_seen + 1 {
                let (i, text) = self.drags.rename_edit.take().unwrap_or_default();
                self.drags.rename_doc = None;
                ctx.data_mut(|d| d.remove::<bool>(egui::Id::new(("fv_rename_opened", i))));
                if let Some(ai) = self.docs.iter().position(|d| d.serial == owner) {
                    self.finish_rename(ai, i, &text, true);
                }
            }
        }
        if let (Some(owner), true) = (self.drags.level_doc, self.drags.level_edit.is_some()) {
            if owner != serial && now > self.drags.level_seen + 1 {
                let (_, text) = self.drags.level_edit.take().unwrap_or_default();
                self.drags.level_doc = None;
                if let Some(ai) = self.docs.iter().position(|d| d.serial == owner) {
                    self.finish_level(ai, &text);
                }
            }
        }
    }

    /// The end of an inline rename: Esc (`commit` false) or the commit.
    pub(crate) fn finish_rename(&mut self, ai: usize, i: usize, text: &str, commit: bool) {
        if !commit {
            // Esc reaches the rename's common tail: the refresh, no modified mark.
            self.refresh_blocks();
            return;
        }
        // The text as typed (no trim) is the alias,
        // refused when another channel has it as its name or its
        // file's (case-sensitive) with the `chan-name-taken` box
        // (MB_OK); an empty one shows the file's name again;
        // the document is marked modified
        // either way.
        if let Err(why) = self.rename_channel(ai, ChanKey::Analog(i), text) {
            self.dlg.push_alert(tr(why));
        }
        self.docs[ai].set.modified = true;
        // The rename ends in the refresh-all.
        self.refresh_blocks();
    }

    pub(super) fn open_comment_editor(&mut self, ai: usize, idx: usize) {
        if let Some(c) = self.docs.get(ai).and_then(|d| d.comments.get(idx)) {
            self.slots.comment_edit = Some(CommentEdit { idx, text: c.text.clone() });
        }
    }

    /// «Змінити рівень»: an edit over the level line pre-filled
    /// with `%.2f`. The commit (the level branch of the inline edit's commit)
    /// on Enter or a press elsewhere: `_wtof` of the text, stored only if the
    /// element selected NOW is a level whose channel resolves and the value
    /// lies within the channel's whole-record [min, max] — else dropped —;
    /// the document is marked modified either way. Esc just closes.
    pub(super) fn level_edit_ui(&mut self, ui: &mut egui::Ui, ai: usize, at: Option<Rect>) {
        let Some((i, mut text)) = self.drags.level_edit.take() else { return };
        self.drags.level_seen = ui.ctx().cumulative_pass_nr();
        // The level line has no place in the view (scrolled or zoomed out of it): committed, never dropped silently.
        let Some(at) = at else {
            edit_keys_disarm(ui, egui::Id::new(("fv_level_edit_keys", i)));
            self.drags.level_doc = None;
            self.finish_level(ai, &text);
            return;
        };
        let mut done: Option<bool> = None;
        let area = egui::Area::new(egui::Id::new("fv_level_edit").with(i)).order(egui::Order::Foreground).fixed_pos(at.min).show(ui.ctx(), |ui| {
            // A plain white field with a (100) line at its left, right and
            // bottom.
            use crate::oscgeom::PixelLines;
            let (r, _) = ui.allocate_exact_size(at.size(), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 0.0, Color32::WHITE);
            let w = g::line_w();
            let ink = egui::Stroke::new(w, Color32::from_gray(100));
            p.px_hline(r.x_range(), g::px_at(r.bottom() - w, w), ink);
            p.px_vline(g::px_at(r.left(), w), r.y_range(), ink);
            p.px_vline(g::px_at(r.right() - w, w), r.y_range(), ink);
            let field = Rect::from_min_max(r.min + Vec2::new(crate::dpi::zs(2.0), 0.0), r.max - Vec2::new(crate::dpi::zs(2.0), w));
            let r = egui::TextEdit::singleline(&mut text).frame(false).font(comment_font()).text_color(Color32::BLACK).margin(egui::Margin::ZERO).desired_width(field.width()).show(&mut ui.new_child(egui::UiBuilder::new().max_rect(field))).response;
            r.request_focus();
            // As the rename edit, at the key-up (the level edit: Enter held, the edit
            // stays; let go, it commits; Esc likewise).
            if edit_key_at_release(ui, egui::Id::new(("fv_level_edit_keys", i)), egui::Key::Escape, true) {
                done = Some(false);
            } else if edit_key_at_release(ui, egui::Id::new(("fv_level_edit_keys", i)), egui::Key::Enter, true) {
                done = Some(true);
            }
        });
        let pressed_out = ui.input(|inp| inp.pointer.any_pressed() && inp.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p)));
        if done.is_none() && pressed_out {
            done = Some(true);
        }
        if done.is_some() {
            edit_keys_disarm(ui, egui::Id::new(("fv_level_edit_keys", i)));
        }
        match done {
            None => self.drags.level_edit = Some((i, text)),
            Some(false) => {}
            Some(true) => {
                self.drags.level_doc = None;
                self.finish_level(ai, &text);
            }
        }
    }

    /// The level edit's commit.
    pub(super) fn finish_level(&mut self, ai: usize, text: &str) {
        let v = crate::chandlg::wtof(text);
        let d = &mut self.docs[ai];
        let target = d.comment_hot;
        let range = target.and_then(|t| d.comments.get(t)).and_then(|c| match c.kind {
            crate::comments::CommentKind::Level { chan, .. } => level_range(d, chan),
            _ => None,
        });
        if let (Some(t), Some((lo, hi))) = (target, range) {
            if (lo..=hi).contains(&v) {
                if let crate::comments::CommentKind::Level { value, .. } = &mut d.comments[t].kind {
                    *value = v;
                }
            }
        }
        d.set.modified = true;
    }
}

/// The visor keys pressed this pass in `ctx`'s window (the view's own, or an outside diagram window's): ←/→/↑/↓,
/// each press a WM_KEYDOWN with the modifiers it came with (several in one slow frame each move; Ctrl may be up
/// again by the frame's end), never with Alt (a WM_SYSKEYDOWN).
pub fn visor_key_presses(ctx: &egui::Context) -> Vec<(egui::Key, egui::Modifiers)> {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp};
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key: k @ (ArrowLeft | ArrowRight | ArrowUp | ArrowDown), pressed: true, modifiers, .. } if !modifiers.alt => Some((*k, *modifiers)),
                _ => None,
            })
            .collect()
    })
}

/// The edit `id` closed: its keys no longer wait for a release.
fn edit_keys_disarm(ui: &egui::Ui, id: egui::Id) {
    ui.data_mut(|d| {
        for key in [egui::Key::Enter, egui::Key::Escape] {
            d.remove::<bool>(id.with(("fv_key_armed", key)));
        }
    });
}

/// An inline edit's Enter and Esc act when the key is let go, not when it
/// goes down (the rename edit commits on Enter and cancels on Esc at
/// WM_KEYUP; a press while the edit listens arms the
/// key). `id` names the edit's state.
fn edit_key_at_release(ui: &egui::Ui, id: egui::Id, key: egui::Key, listening: bool) -> bool {
    let armed_id = id.with(("fv_key_armed", key));
    let (pressed, released) = ui.input(|i| (i.key_pressed(key), i.events.iter().any(|e| matches!(e, egui::Event::Key { key: k, pressed: false, .. } if *k == key))));
    let armed = ui.data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false) || (pressed && listening);
    if armed && released {
        ui.data_mut(|d| d.remove::<bool>(armed_id));
        return true;
    }
    ui.data_mut(|d| d.insert_temp(armed_id, armed));
    false
}
