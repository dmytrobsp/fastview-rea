//! A diagram window's toolbar: drop-downs, a separator, toggles and fields, with labels in a window and icons alone in a
//! docked pane. What does not fit the width goes to the next row ([`flow`]); nothing is cut off.
//!
//! The owner lists its [`Item`]s; [`height`] tells how high they come out before anything is laid out; [`show`] paints
//! them and gives back the click. A field (a number the owner edits in place) is only a room: its rectangle comes back
//! in [`Bar::fields`], in the items' order.

use super::icons::Icon;
use crate::dpi::{font, s};
use crate::oscgeom::PixelLines;
use crate::theme;
use crate::widgets::face::{button_face, chevron, FaceState};
use crate::widgets::text::{cut_in, font_w, label, mono_bold, Piece};
use eframe::egui::{self, pos2, vec2, Rect, Sense, Stroke};

/// A button's height, the room between two rows, and the widest label.
const BUTTON_H: f32 = 28.0;
const ROW_GAP: f32 = 6.0;
const LABEL_MOST: f32 = 160.0;

/// What a drop-down's label says after its name: the current choice.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Choice {
    Words(String),
    /// A channel.
    Name(String),
}

impl Choice {
    fn text(&self) -> &str {
        match self {
            Choice::Words(t) | Choice::Name(t) => t,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    /// Drops a list: a chevron at its end.
    Drop,
    /// Checked or not.
    Toggle(bool),
}

pub(crate) struct Button<'a, A> {
    pub icon: Icon<'a>,
    /// Its name: the label in a window, the tooltip's title.
    pub name: String,
    pub choice: Option<Choice>,
    /// The tooltip's sentence.
    pub tip: String,
    pub kind: Kind,
    pub enabled: bool,
    pub act: A,
}

pub(crate) enum Item<'a, A> {
    Button(Button<'a, A>),
    /// A line between two groups.
    Sep,
    /// A room of this width (points at 100 %) for the owner's own widget.
    #[allow(dead_code)] // the frequency diagram's number fields
    Field(f32),
    /// What follows stands at the right end.
    #[allow(dead_code)] // the planes' characteristics toggle
    Spring,
}

/// What the toolbar gives back.
pub(crate) struct Bar<A> {
    pub rect: Rect,
    /// The button clicked: what it does, and where it is.
    pub clicked: Option<(A, Rect)>,
    /// Where the button of the open list is.
    pub open_at: Option<Rect>,
    #[allow(dead_code)] // the frequency diagram's number fields
    pub fields: Vec<Rect>,
}

/// A piece of the row for [`flow`]: a box of a width, a separator, the spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    Box(f32),
    Sep,
    Spring,
}

/// Lays `parts` in rows of `room`: (row, x) of each, `None` for a separator at a row's end (it goes) and for the spring;
/// and the number of rows. `gap` stands between two boxes, `sep` on both sides of a separator's line. A box wider than
/// the room has a row of its own.
pub(crate) fn flow(parts: &[Part], room: f32, gap: f32, sep: f32) -> (Vec<Option<(usize, f32)>>, usize) {
    let mut out: Vec<Option<(usize, f32)>> = vec![None; parts.len()];
    let (mut row, mut end) = (0, 0.0f32);
    let mut line: Option<usize> = None;
    let mut spring: Option<usize> = None;
    for (k, part) in parts.iter().enumerate() {
        match *part {
            Part::Sep => line = (end > 0.0).then_some(k),
            Part::Spring => spring = Some(k),
            Part::Box(w) => {
                let lead = if end == 0.0 { 0.0 } else if line.is_some() { 2.0 * sep } else { gap };
                if end > 0.0 && end + lead + w > room {
                    (row, end, line) = (row + 1, 0.0, None);
                }
                if let Some(l) = line.take() {
                    out[l] = Some((row, end + sep));
                    end += 2.0 * sep;
                } else if end > 0.0 {
                    end += gap;
                }
                out[k] = Some((row, end));
                end += w;
            }
        }
    }
    // The spring takes the free end of the last row, for the boxes after it there.
    if let Some(k) = spring {
        let free = (room - end).max(0.0);
        for at in out.iter_mut().skip(k).flatten().filter(|at| at.0 == row) {
            at.1 += free;
        }
    }
    (out, row + 1)
}

/// The sizes of a toolbar with labels (`wide`) or without: the margin along and across the rows; the room between
/// buttons; the room each side of a separator.
fn sizes(wide: bool) -> (f32, f32, f32, f32) {
    if wide {
        (s(12.0), s(10.0), s(8.0), s(12.0))
    } else {
        (s(12.0), s(8.0), s(6.0), s(10.0))
    }
}

fn label_font() -> f32 {
    font(12.5)
}

/// A button's label: its name, and the choice cut to what [`LABEL_MOST`] leaves.
fn label_of<A>(ctx: &egui::Context, b: &Button<A>) -> (String, Option<Choice>) {
    let Some(c) = &b.choice else { return (b.name.clone(), None) };
    let head = format!("{}: ", b.name);
    let size = label_font();
    let room = s(LABEL_MOST) - font_w(ctx, &head, &egui::FontId::proportional(size));
    let choice = match c {
        Choice::Name(t) => Choice::Name(cut_in(ctx, t, &mono_bold(ctx, size), room).0),
        Choice::Words(t) => Choice::Words(cut_in(ctx, t, &egui::FontId::proportional(size), room).0),
    };
    (head, Some(choice))
}

fn galley<A>(ctx: &egui::Context, b: &Button<A>, ink: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let (head, choice) = label_of(ctx, b);
    let mut pieces = vec![Piece::Words(&head)];
    match &choice {
        Some(Choice::Words(t)) => pieces.push(Piece::Words(t)),
        Some(Choice::Name(t)) => pieces.push(Piece::Name(t)),
        None => {}
    }
    label(ctx, &pieces, label_font(), ink)
}

fn part<A>(ctx: &egui::Context, wide: bool, item: &Item<A>) -> Part {
    match item {
        Item::Sep => Part::Sep,
        Item::Spring => Part::Spring,
        Item::Field(w) => Part::Box(s(*w)),
        Item::Button(b) => {
            let drop = b.kind == Kind::Drop;
            Part::Box(match (wide, drop) {
                (true, _) => (s(31.0) + galley(ctx, b, theme::TEXT).size().x + s(if drop { 28.0 } else { 9.0 })).ceil(),
                (false, true) => s(40.0),
                (false, false) => s(BUTTON_H),
            })
        }
    }
}

/// The items' parts, their places and the number of rows in a toolbar `width` wide.
type Laid = (Vec<Part>, Vec<Option<(usize, f32)>>, usize);

fn layout<A>(ctx: &egui::Context, wide: bool, items: &[Item<A>], width: f32) -> Laid {
    let (mx, _, gap, sep) = sizes(wide);
    let parts: Vec<Part> = items.iter().map(|i| part(ctx, wide, i)).collect();
    let (at, rows) = flow(&parts, width - 2.0 * mx, gap, sep);
    (parts, at, rows)
}

/// The height of a toolbar of `items` in `width`: 48 with labels, 44 without, more when it wraps; and its line.
pub(crate) fn height<A>(ctx: &egui::Context, wide: bool, items: &[Item<A>], width: f32) -> f32 {
    let rows = layout(ctx, wide, items, width).2;
    2.0 * sizes(wide).1 + rows as f32 * s(BUTTON_H) + (rows - 1) as f32 * s(ROW_GAP) + 1.0
}

/// Paints the toolbar in `rect` ([`height`] high) and follows it. `open` is what the button of the open list does.
pub(crate) fn show<A: Clone + PartialEq>(ui: &egui::Ui, id: egui::Id, rect: Rect, wide: bool, items: &[Item<A>], open: Option<&A>) -> Bar<A> {
    let ctx = ui.ctx();
    let pal = theme::palette();
    let (mx, my, _, _) = sizes(wide);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme::WINDOW);
    p.px_hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0f32, theme::LINE));
    let (parts, places, _) = layout(ctx, wide, items, rect.width());
    let mut bar = Bar { rect, clicked: None, open_at: None, fields: Vec::new() };
    for (k, item) in items.iter().enumerate() {
        let Some((row, x)) = places[k] else { continue };
        let corner = pos2((rect.left() + mx + x).round(), rect.top() + my + row as f32 * (s(BUTTON_H) + s(ROW_GAP)));
        let Part::Box(w) = parts[k] else {
            p.px_vline(corner.x, corner.y + s(2.0)..=corner.y + s(26.0), Stroke::new(1.0f32, theme::LINE));
            continue;
        };
        let r = Rect::from_min_size(corner, vec2(w, s(BUTTON_H)));
        let Item::Button(b) = item else {
            bar.fields.push(r);
            continue;
        };
        let is_open = open == Some(&b.act);
        let resp = ui.interact(r, id.with(k), if b.enabled { Sense::click() } else { Sense::hover() });
        let state = if b.enabled && (resp.is_pointer_button_down_on() || is_open) {
            FaceState::Pressed
        } else if b.kind == Kind::Toggle(true) {
            FaceState::Checked
        } else if b.enabled && resp.hovered() {
            FaceState::Hot
        } else {
            FaceState::Rest
        };
        button_face(&p, r, &pal, state, !b.enabled);
        let ink = |c| if b.enabled { c } else { pal.disabled() };
        let cell = Rect::from_center_size(pos2(r.left() + s(if wide { 15.5 } else { 14.0 }), r.center().y), egui::Vec2::splat(s(16.0)));
        (b.icon)(&p, cell, ink(pal.icon));
        if wide {
            let g = galley(ctx, b, ink(pal.text));
            p.galley(pos2(r.left() + s(31.0), r.center().y - g.size().y / 2.0), g, ink(pal.text));
        }
        if b.kind == Kind::Drop {
            chevron(&p, pos2(r.right() - s(11.5), r.center().y), s(3.5), 0, Stroke::new(crate::dpi::k() * 1.3, ink(pal.muted)));
        }
        if is_open {
            bar.open_at = Some(r);
        } else {
            // The full name, the choice whole.
            let title = b.choice.as_ref().map_or(b.name.clone(), |c| format!("{}: {}", b.name, c.text()));
            crate::tips::button_tip(ui, &resp, &title, &b.tip);
        }
        if resp.clicked() {
            bar.clicked = Some((b.act.clone(), r));
        }
    }
    bar
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_does_not_fit_goes_to_the_next_row() {
        use Part::{Box, Sep, Spring};
        let parts = [Box(100.0), Box(100.0), Sep, Box(50.0), Box(50.0)];
        // All in one row: 100 + 8 + 100 + 24 + 50 + 8 + 50 = 340.
        let (at, rows) = flow(&parts, 340.0, 8.0, 12.0);
        assert_eq!((at, rows), (vec![Some((0, 0.0)), Some((0, 108.0)), Some((0, 220.0)), Some((0, 232.0)), Some((0, 290.0))], 1));
        // One short of it: the last wraps.
        let (at, rows) = flow(&parts, 339.0, 8.0, 12.0);
        assert_eq!((at[4], rows), (Some((1, 0.0)), 2));
        // The separator at the end of a row goes.
        let (at, rows) = flow(&parts, 230.0, 8.0, 12.0);
        assert_eq!((at[2], at[3], rows), (None, Some((1, 0.0)), 2));
        // A box wider than the room has its own row; nothing is lost.
        let (at, rows) = flow(&parts, 60.0, 8.0, 12.0);
        assert_eq!(rows, 4);
        assert!(at.iter().zip(&parts).all(|(a, p)| a.is_some() != (*p == Sep)));
        // The spring sends the rest of its row to the right end.
        let (at, _) = flow(&[Box(100.0), Spring, Box(28.0)], 300.0, 8.0, 12.0);
        assert_eq!(at[2], Some((0, 272.0)));
        assert_eq!(flow(&[], 100.0, 8.0, 12.0).1, 1, "an empty one is a row high");
    }

    fn items(name: &str) -> Vec<Item<'static, u8>> {
        let b = |k: u8, kind, choice| Item::Button(Button { icon: &super::super::icons::channels, name: name.into(), choice, tip: String::new(), kind, enabled: true, act: k });
        vec![b(0, Kind::Drop, None), b(1, Kind::Drop, Some(Choice::Name("a channel with a very long name of its own".into()))), Item::Sep, b(2, Kind::Toggle(true), None)]
    }

    /// The buttons stay inside the bar and apart at every width and scale; the bar is 48 or 44 high (and its line) until
    /// it wraps.
    #[test]
    fn every_button_is_inside_the_bar_at_every_width() {
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            for wide in [true, false] {
                for width in [240.0, 400.0, 1080.0] {
                    let ctx = egui::Context::default();
                    ctx.set_fonts(crate::app_fonts());
                    let _ = ctx.run(egui::RawInput::default(), |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let items = items("Канали");
                            let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(s(width), height(ctx, wide, &items, s(width))));
                            let seen: Vec<Rect> = (0..3u8).filter_map(|k| show(ui, egui::Id::new(("bar", k)), rect, wide, &items, Some(&k)).open_at).collect();
                            assert_eq!(seen.len(), 3, "all three drawn");
                            assert!(seen.iter().all(|r| rect.contains_rect(*r)), "{seen:?} in {rect:?}");
                            assert!(!seen[0].intersects(seen[1]) && !seen[1].intersects(seen[2]), "{seen:?}");
                            if width == 1080.0 {
                                assert_eq!(rect.height(), 2.0 * s(if wide { 10.0 } else { 8.0 }) + s(28.0) + 1.0);
                            }
                        });
                    });
                }
            }
        }
        crate::dpi::set(96);
    }

    /// A long choice is cut so that the label is about 160 wide at most.
    #[test]
    fn a_long_choice_is_cut() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let items = items("Відлік");
            let Item::Button(b) = &items[1] else { unreachable!() };
            assert!(label_of(ctx, b).1.unwrap().text().ends_with('…'));
            assert!(galley(ctx, b, theme::TEXT).size().x <= 162.0);
        });
    }
}
