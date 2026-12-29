//! The tree view of the dialogs (`win_tree`).

use super::dialog::{dlg_font, outline, tab_stop, under_message, StopKind};
use crate::theme::{ACCENT, BORDER, LINE, MUTED, SUNKEN, TEXT, WINDOW};
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};

/// One visible row of a TreeView.
pub struct TreeRow {
    pub depth: usize,
    pub label: String,
    pub has_children: bool,
    pub expanded: bool,
    pub selected: bool,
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
/// this frame. The tree is a control of the program's common focus (`id` is
/// its id in egui's memory): Tab, Shift+Tab and a press inside give it the
/// focus, and with `start_focused` it has it as its dialog opens. Without
/// the focus the selection is `sunken` behind `text`, as
/// TVS_SHOWSELALWAYS draws it (the finder's tree on opening).
/// `sel_always` (TVS_SHOWSELALWAYS): the selection stays marked, grey,
/// without the focus; else it is not marked then.
#[allow(clippy::too_many_arguments)]
pub fn win_tree(ui: &mut egui::Ui, r: Rect, id: egui::Id, rows: &[TreeRow], lines_at_root: bool, top_row: Option<usize>, start_focused: bool, sel_always: bool, icon: &mut dyn FnMut(&egui::Painter, Rect, usize)) -> TreeEvents {
    let mut ev = TreeEvents::default();
    let focused = tree_focus(ui, r, id, start_focused);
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
        for dy in ui.input(|i| super::input::wheel_deltas(&i.events)) {
            off -= dy.signum() * 3.0 * rh;
        }
    }
    let sb = crate::dpi::s(17.0);
    let content = if max_off > 0.0 { Rect::from_min_max(inner.min, Pos2::new(inner.right() - sb, inner.bottom())) } else { inner };
    if max_off > 0.0 {
        let bar = Rect::from_min_max(Pos2::new(content.right(), inner.top()), inner.max);
        if let Some(v) = super::scrollbar::scrollbar(ui, bar, false, off, max_off, page, rh, page, 0.0) {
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

/// The tree's focus: egui's own, on the whole rectangle `r` as `id`, so that a scrolling dialog finds it to bring it
/// into view and a press elsewhere takes it, as from any control. Returns whether it shows the focus.
fn tree_focus(ui: &mut egui::Ui, r: Rect, id: egui::Id, start_focused: bool) -> bool {
    // Under the rows, which keep their clicks.
    ui.interact(r, id, egui::Sense::focusable_noninteractive());
    tab_stop(ui, id, StopKind::Other);
    // A press of any button inside.
    let press = ui.input(|i| i.pointer.any_pressed().then(|| super::input::press_pos(i)).flatten());
    if press.is_some_and(|p| r.contains(p) && ui.clip_rect().contains(p) && ui.ctx().layer_id_at(p) == Some(ui.layer_id())) {
        ui.memory_mut(|m| m.request_focus(id));
    }
    // As the dialog opens: the tree was not drawn in the pass before.
    let pass = ui.ctx().cumulative_pass_nr();
    let shown = id.with("fv_tree_shown");
    let opening = ui.data(|d| d.get_temp::<u64>(shown)).is_none_or(|last| last + 1 < pass);
    ui.data_mut(|d| d.insert_temp(shown, pass));
    if start_focused && opening {
        // The control it takes the focus from (the button of the dialog under it) is its owner's to restore.
        if let Some(prev) = ui.memory(|m| m.focused()) {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_focus_took"), Some(prev)));
        }
        ui.memory_mut(|m| m.request_focus(id));
    }
    // Under a message box the focus is the box's.
    ui.memory(|m| m.has_focus(id)) && !under_message(ui.ctx())
}

/// A TreeView's row: 16 px, the font's height + 3 at > 100 % (19 / 22).
pub fn tree_row_h() -> f32 {
    (crate::dpi::base_units().1 as f32 + 3.0).max(16.0)
}
