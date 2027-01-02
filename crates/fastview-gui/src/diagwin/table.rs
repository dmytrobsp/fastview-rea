//! The tables of a diagram window: a header that stays, whole rows under it, a slim slider for the rows that do not fit.
//! Where they go is worked out first ([`stack`], [`columns`]), then they are painted and followed there ([`show`]).
//!
//! A number's column is as wide as a fixed widest text ([`Col::widest`]), never as the numbers of the moment, so nothing
//! jumps while a visor moves. In a narrow table the names give way first, down to «…»; only then are numbers cut, the
//! last column the last.

use super::{Look, Sample};
use crate::dpi::{font, s};
use crate::i18n::tr;
use crate::oscgeom::PixelLines;
use crate::theme;
use crate::widgets::slimbar::{slim_bar, slim_w, wheel_first};
use crate::widgets::text::{bold_id, cut_in, font_w, mono_bold, mono_italic, number_in};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Stroke, Vec2};

/// The most rows a table of a docked pane shows.
pub(crate) const DOCKED_ROWS: usize = 4;
/// A header's height, its rule included.
const HEAD: f32 = 30.0;
/// The room between the rows and the slider.
const GUTTER_GAP: f32 = 6.0;
/// The room at a row's ends, a name's place after a sample, and the room between two columns.
const PAD: f32 = 2.0;
const NAME_X: f32 = 34.0;
const COL_GAP: f32 = 10.0;

/// A table's place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slot {
    /// Which of the tables given.
    pub table: usize,
    /// Its header and the rows it shows.
    pub rect: Rect,
    pub shown: usize,
    pub total: usize,
}

/// The tables' places: the ones without rows, and the ones without room, have none.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Placed {
    pub slots: Vec<Slot>,
    /// One of them scrolls: all leave the slider's room free, so their columns stay in line.
    pub gutter: bool,
    /// The end of the last row, the margin under it included.
    pub bottom: f32,
}

impl Placed {
    fn of(slots: Vec<Slot>, top: f32, foot: f32) -> Placed {
        Placed { gutter: slots.iter().any(|s| s.shown < s.total), bottom: slots.iter().map(|s| s.rect.bottom() + foot).fold(top, f32::max), slots }
    }

    pub fn moved(mut self, by: Vec2) -> Placed {
        for s in &mut self.slots {
            s.rect = s.rect.translate(by);
        }
        self.bottom += by.y;
        self
    }
}

/// How many of `rows` each table shows when `room` rows fit in all: an equal share each, and what one leaves goes to the
/// others; none more than `cap`.
pub(crate) fn shares(rows: &[usize], room: usize, cap: Option<usize>) -> Vec<usize> {
    let want: Vec<usize> = rows.iter().map(|&r| r.min(cap.unwrap_or(r))).collect();
    let mut out = vec![0; rows.len()];
    let mut left = room;
    // A row at a time to each table that lacks one: the shares come out equal, the first ahead by one.
    while left > 0 && out.iter().zip(&want).any(|(o, w)| o < w) {
        for (o, w) in out.iter_mut().zip(&want) {
            if left > 0 && *o < *w {
                *o += 1;
                left -= 1;
            }
        }
    }
    out
}

/// Tables of `rows` rows under each other in `area`. Every one keeps a row at least; when they have no room for that the
/// last go.
pub(crate) fn stack(rows: &[usize], area: Rect, look: &Look, cap: Option<usize>) -> Placed {
    let mut some: Vec<usize> = (0..rows.len()).filter(|&k| rows[k] > 0).collect();
    let left = area.left() + look.side;
    let width = area.width() - 2.0 * look.side;
    while !some.is_empty() {
        let heads = look.top + some.len() as f32 * s(HEAD) + (some.len() - 1) as f32 * look.between + look.foot;
        let room = ((area.height() - heads) / look.row + 1e-3).floor().max(0.0) as usize;
        if room < some.len() || width <= 0.0 {
            some.pop();
            continue;
        }
        let shown = shares(&some.iter().map(|&k| rows[k]).collect::<Vec<_>>(), room, cap);
        let mut y = area.top() + look.top;
        let slots = some
            .iter()
            .zip(shown)
            .map(|(&k, n)| {
                let rect = Rect::from_min_size(pos2(left, y), vec2(width, s(HEAD) + n as f32 * look.row));
                y = rect.bottom() + look.between;
                Slot { table: k, rect, shown: n, total: rows[k] }
            })
            .collect();
        return Placed::of(slots, area.top(), look.foot);
    }
    Placed::of(Vec::new(), area.top(), 0.0)
}

/// Tables of `rows` rows beside each other in `area`, each with a column of its own.
pub(crate) fn columns(rows: &[usize], area: Rect, look: &Look, cap: Option<usize>) -> Placed {
    let some: Vec<usize> = (0..rows.len()).filter(|&k| rows[k] > 0).collect();
    let w = area.width() / some.len().max(1) as f32;
    let (mut slots, mut bottom) = (Vec::new(), area.top());
    for (n, &k) in some.iter().enumerate() {
        let col = Rect::from_min_size(pos2((area.left() + n as f32 * w).round(), area.top()), vec2(w.floor(), area.height()));
        let one = stack(&[rows[k]], col, look, cap);
        bottom = one.bottom.max(bottom);
        slots.extend(one.slots.into_iter().map(|s| Slot { table: k, ..s }));
    }
    Placed { bottom, ..Placed::of(slots, area.top(), 0.0) }
}

/// A column of numbers, at the right of the names.
#[derive(Clone, Debug, Default)]
pub(crate) struct Col {
    /// Its heading, if it has one.
    pub head: String,
    /// The widest text it holds: a fixed sample, not one of its numbers.
    pub widest: String,
    /// Its numbers in the paler ink.
    pub muted: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub sample: Sample,
    /// The channel's name, or whatever the row is of.
    pub name: String,
    /// One text a column; an empty one is left out.
    pub cells: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Table {
    /// Tells it from the window's other tables: its slider keeps its place under it.
    pub key: &'static str,
    pub title: String,
    /// The channel the table is of, after its title: its name in its colour.
    pub of: Option<(String, Color32)>,
    /// The scale at the header's right end, its name and its value («I макс», «5.0 А»), in black italics; empty for none.
    pub scale: [String; 2],
    pub cols: Vec<Col>,
    pub rows: Vec<Row>,
    /// The rows' names are numbers: never cut, the columns give way to them.
    pub numbered: bool,
}

/// A row's columns: where the names end, and each number's (right edge, room).
#[derive(Clone, Debug, PartialEq)]
struct Cells {
    names_end: f32,
    numbers: Vec<(f32, f32)>,
}

/// The columns of `widths` in the row `left..right`; `least` is the least room of the sample and a name.
fn cells(left: f32, right: f32, widths: &[f32], least: f32, gap: f32) -> Cells {
    let floor = left + least;
    let mut x = right;
    let mut numbers = Vec::new();
    for w in widths.iter().rev() {
        numbers.push((x, w.min(x - floor - gap).max(0.0)));
        x -= w + gap;
    }
    numbers.reverse();
    Cells { names_end: x.max(floor), numbers }
}

/// A magnitude in a table: with the SI prefix that `of` takes (the value itself, or the largest of the values it is read
/// with, so that they share one), five digits at most, so that every one fits the same column. «—» for what is no number.
pub(crate) fn value_text(v: f64, of: f64, unit: &fvb_core::units::Shown) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    let number = |x: f64| {
        if x.abs() >= 1e5 {
            format!("{x:.2e}")
        } else if x.abs() >= 9.9995 {
            format!("{x:.2}")
        } else {
            format!("{x:.3}")
        }
    };
    let (scaled, u) = fvb_core::views::si_shown(of, unit, &tr, number);
    let x = if of == v { scaled } else if of == 0.0 || !of.is_finite() { v } else { v * (scaled / of) };
    format!("{} {u}", number(x)).trim_end().to_string()
}

/// The widest [`value_text`] of values in these units: by the units alone.
pub(crate) fn widest_value<'a>(units: impl Iterator<Item = &'a fvb_core::units::Shown>) -> String {
    let widest = |unit| {
        // The longest prefix, where the unit takes one.
        let (x, u) = fvb_core::views::si_scaled(1e-6, unit, &tr);
        if x == 1e-6 { format!("99999.99 {u}") } else { format!("999.99 {u}") }
    };
    units.map(widest).max_by_key(|t| t.chars().count()).unwrap_or_default()
}

/// Paints the tables at their places and follows their sliders and the wheel. `uid` is the diagram's own number
/// ([`crate::diaginst::DiagramInst::uid`]).
pub(crate) fn show(ui: &egui::Ui, uid: u64, placed: &Placed, tables: &[Table], look: &Look) {
    for slot in &placed.slots {
        let t = &tables[slot.table];
        one(ui, egui::Id::new(("fv_diag_table", uid, t.key)), slot, placed.gutter, t, look);
    }
}

fn one(ui: &egui::Ui, id: egui::Id, slot: &Slot, gutter: bool, t: &Table, look: &Look) {
    let (r, ctx) = (slot.rect, ui.ctx());
    let p = ui.painter_at(r.expand(1.0));
    let rule = r.top() + s(HEAD) - 1.0;
    // Which rows show: the wheel over the table, then the slider.
    let last = slot.total - slot.shown;
    let mut first = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(last);
    let right = if gutter { r.right() - slim_w() - s(GUTTER_GAP) } else { r.right() };
    if last > 0 {
        first = wheel_first(ui, id.with("wheel"), r, first, slot.shown, slot.total, 1).unwrap_or(first);
        let track = Rect::from_min_max(pos2(r.right() - slim_w(), rule + s(3.0)), pos2(r.right(), r.bottom() - 1.0));
        first = slim_bar(ui, id.with("bar"), track, first, slot.shown, slot.total).unwrap_or(first);
    }
    ui.data_mut(|d| d.insert_temp(id, first));

    let (bold, mono, head) = (mono_bold(ctx, look.text), FontId::monospace(look.text), FontId::proportional(font(12.0)));
    let widths: Vec<f32> = t.cols.iter().map(|c| font_w(ctx, &c.widest, &mono).max(font_w(ctx, &c.head, &head)).ceil()).collect();
    let gap = s(COL_GAP);
    let name_x = r.left() + if t.rows.iter().any(|r| r.sample != Sample::None) { s(NAME_X) } else { s(PAD) };
    let least = if t.numbered { t.rows.iter().map(|r| font_w(ctx, &r.name, &bold)).fold(0.0, f32::max) } else { font_w(ctx, "…", &bold) };
    let c = cells(name_x, right - s(PAD), &widths, least.ceil(), gap);

    // The header.
    let cy = (rule - s(16.0)).round();
    let title = p.text(pos2(r.left(), cy), Align2::LEFT_CENTER, &t.title, bold_id(ctx, font(13.0)), theme::TEXT);
    if t.scale.iter().any(|t| !t.is_empty()) {
        let f = mono_italic(ctx, font(12.0));
        let text = scale_in(ctx, &t.scale, &f, r.right() - title.right() - gap);
        p.text(pos2(r.right(), cy), Align2::RIGHT_CENTER, text, f, theme::SCALE_TEXT);
    }
    if let Some((name, color)) = &t.of {
        let f = mono_bold(ctx, font(13.0));
        let (x, end) = (title.right() + gap, t.cols.iter().zip(&c.numbers).find(|(col, _)| !col.head.is_empty()).map_or(r.right(), |(col, (edge, room))| edge - font_w(ctx, &col.head, &head).min(*room) - gap));
        let (text, cut) = cut_in(ctx, name, &f, end - x);
        let at = p.text(pos2(x, cy), Align2::LEFT_CENTER, text, f, *color);
        if cut {
            let resp = ui.interact(at, id.with("of"), egui::Sense::hover());
            crate::tips::pointer_tip(ui, &resp, "", name, false);
        }
    }
    for (col, (edge, room)) in t.cols.iter().zip(&c.numbers).filter(|(col, _)| !col.head.is_empty()) {
        p.text(pos2(*edge, cy), Align2::RIGHT_CENTER, cut_in(ctx, &col.head, &head, *room).0, head.clone(), theme::MUTED);
    }
    p.px_hline(r.x_range(), rule, Stroke::new(1.0f32, theme::LINE));

    // The rows.
    for (k, row) in t.rows.iter().skip(first).take(slot.shown).enumerate() {
        let top = r.top() + s(HEAD) + k as f32 * look.row;
        let cy = top + (look.row / 2.0).floor();
        row.sample.paint(&p, pos2(r.left() + s(PAD), cy));
        let (name, cut) = cut_in(ctx, &row.name, &bold, c.names_end - name_x);
        p.text(pos2(name_x, cy), Align2::LEFT_CENTER, name, bold.clone(), theme::TEXT);
        if cut {
            let cell = Rect::from_min_max(pos2(r.left(), top), pos2(c.names_end, top + look.row));
            let resp = ui.interact(cell, id.with(("name", first + k)), egui::Sense::hover());
            crate::tips::pointer_tip(ui, &resp, "", &row.name, false);
        }
        for (n, ((text, (edge, room)), col)) in row.cells.iter().zip(&c.numbers).zip(&t.cols).enumerate().filter(|(_, ((t, _), _))| !t.is_empty()) {
            let (shown, cut) = number_in(ctx, text, &mono, *room);
            p.text(pos2(*edge, cy), Align2::RIGHT_CENTER, shown, mono.clone(), if col.muted { theme::MUTED } else { theme::TEXT });
            if cut {
                let cell = Rect::from_min_max(pos2(*edge - *room, top), pos2(*edge, top + look.row));
                let resp = ui.interact(cell, id.with(("value", first + k, n)), egui::Sense::hover());
                crate::tips::pointer_tip(ui, &resp, "", text, false);
            }
        }
        p.px_hline(r.left()..=right, top + look.row - 1.0, Stroke::new(1.0f32, theme::BORDER));
    }
}

/// A scale in the room `width`: its value never cut in the middle but with fewer digits, then «…» ([`number_in`], #703); «…» for
/// all of it where not even that fits beside the name.
fn scale_in(ctx: &egui::Context, [name, value]: &[String; 2], font: &FontId, width: f32) -> String {
    let name = format!("{name} ");
    let value = number_in(ctx, value, font, width - font_w(ctx, &name, font)).0;
    if value.is_empty() { cut_in(ctx, "…", font, width).0 } else { name + &value }
}

#[cfg(test)]
mod tests {
    use super::super::Arrangement;
    use super::*;

    #[test]
    fn what_one_table_leaves_goes_to_the_other() {
        for (rows, room, cap, want) in [
            (&[3usize, 6][..], 20, None, &[3usize, 6][..]),
            (&[9, 9], 10, None, &[5, 5]),
            (&[9, 9], 11, None, &[6, 5]),
            (&[2, 9], 10, None, &[2, 8]),
            (&[9, 1], 10, None, &[9, 1]),
            (&[9, 1], 8, None, &[7, 1]),
            (&[9, 9], 20, Some(4), &[4, 4]),
            (&[9, 2], 20, Some(4), &[4, 2]),
            (&[0, 5], 3, None, &[0, 3]),
            (&[5, 5, 1], 7, None, &[3, 3, 1]),
            (&[5, 5], 0, None, &[0, 0]),
        ] {
            assert_eq!(shares(rows, room, cap), want, "{rows:?} in {room}, cap {cap:?}");
        }
    }

    fn placed(rows: &[usize], h: f32, arr: Arrangement, cap: Option<usize>) -> Placed {
        stack(rows, Rect::from_min_size(pos2(0.0, 0.0), vec2(340.0, h)), &Look::of(arr), cap)
    }

    /// 1, 4, 5 and 24 channels in both arrangements: which rows show, and who has a slider.
    #[test]
    fn the_rows_shown_of_1_4_5_and_24_channels() {
        // The window's panel in a 720 high window.
        let window = |rows: &[usize]| {
            let p = placed(rows, 671.0, Arrangement::Window, None);
            (p.slots.iter().map(|s| s.shown).collect::<Vec<_>>(), p.gutter)
        };
        assert_eq!(window(&[1, 4]), (vec![1, 4], false));
        assert_eq!(window(&[5, 5]), (vec![5, 5], false));
        assert_eq!(window(&[24, 1]), (vec![17, 1], true));
        assert_eq!(window(&[24, 24]), (vec![9, 9], true));
        assert_eq!(window(&[0, 24]), (vec![20], true), "a table without channels is not there");
        assert_eq!(window(&[0, 0]), (vec![], false));
        let docked = |rows: &[usize]| {
            let p = placed(rows, 500.0, Arrangement::Below, Some(DOCKED_ROWS));
            (p.slots.iter().map(|s| s.shown).collect::<Vec<_>>(), p.gutter)
        };
        assert_eq!(docked(&[1, 4]), (vec![1, 4], false));
        assert_eq!(docked(&[5, 4]), (vec![4, 4], true));
        assert_eq!(docked(&[24, 24]), (vec![4, 4], true));
    }

    /// Whole rows only: the end of the rows and the foot stay in the area, and a table without room for a row goes.
    #[test]
    fn whole_rows_stay_inside() {
        for h in (0..700).step_by(7) {
            for arr in [Arrangement::Window, Arrangement::Below] {
                let p = placed(&[24, 24], h as f32, arr, None);
                let look = Look::of(arr);
                assert!(p.slots.iter().all(|s| s.shown > 0) && (p.slots.is_empty() || p.bottom <= h as f32 + 0.01), "{h} {arr:?}: {p:?}");
                for w in p.slots.windows(2) {
                    assert!(w[0].rect.bottom() + look.between <= w[1].rect.top() + 0.01);
                }
            }
        }
        assert_eq!(placed(&[24, 24], 80.0, Arrangement::Below, None).slots.len(), 1, "the first stays longest");
    }

    /// The texts of one table in a panel `w` wide, with the left edge of each.
    fn texts(w: f32, values: [&str; 2]) -> Vec<(String, f32, f32)> {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let col = |widest: &str| Col { widest: widest.into(), ..Default::default() };
        let row = Row { sample: Sample::Arrow { color: Color32::RED, dashed: true }, name: "A channel with a long name".into(), cells: values.map(String::from).to_vec() };
        let t = Table { key: "t", title: "T".into(), of: None, scale: Default::default(), cols: vec![col("999.99 кА"), col("-180.00°")], rows: vec![row], numbered: false };
        let look = Look::of(Arrangement::Below);
        let mut out = Vec::new();
        for _ in 0..2 {
            let shapes = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show(ui, 1, &stack(&[1], Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 200.0)), &look, None), std::slice::from_ref(&t), &look));
            });
            out = shapes.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_owned(), t.pos.x, t.pos.x + t.galley.size().x)) } else { None }).collect();
        }
        out
    }

    /// In a narrow table the name goes down to «…» before a number is cut; then the last column is cut last.
    #[test]
    fn a_narrow_table_cuts_the_names_before_the_numbers() {
        let mut stages = Vec::new();
        for w in (60..=460).rev() {
            let t = texts(w as f32, ["100.35 кА", "-118.60°"]);
            let (name, value, angle) = (&t[1], &t[2], &t[3]);
            assert!(name.2 <= value.1 + 0.01 || value.0.is_empty(), "{w}: {t:?}");
            assert!(value.2 <= angle.1 + 0.01 || angle.0.is_empty(), "{w}: {t:?}");
            let whole = [name.0 == "A channel with a long name", name.0 != "…", value.0 == "100.35 кА", angle.0 == "-118.60°"];
            if stages.last() != Some(&whole) {
                stages.push(whole);
            }
        }
        assert_eq!(stages[0], [true; 4]);
        assert!(stages.contains(&[false, true, true, true]) && stages.contains(&[false, false, true, true]) && stages.contains(&[false, false, false, true]), "{stages:?}");
        assert!(stages.iter().all(|s| (s[2] || !s[1]) && (s[3] || !s[2])), "a number cut before its turn: {stages:?}");
    }

    /// #703: in a narrow header the scale has fewer digits, then «…», and never a part of its number; its name goes last.
    #[test]
    fn a_narrow_header_never_cuts_the_scales_number() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let f = mono_italic(ctx, 12.0);
            for (value, want) in [
                ("150.0 кВ", vec!["U макс 150.0 кВ", "U макс 150 кВ", "U макс …", "…", ""]),
                ("1234.5 ПВ", vec!["U макс 1234.5 ПВ", "U макс 1234 ПВ", "U макс …", "…", ""]),
                ("—", vec!["U макс —", "…", ""]),
            ] {
                let mut stages: Vec<String> = Vec::new();
                for w in (0..200).rev() {
                    let t = scale_in(ctx, &["U макс".into(), value.into()], &f, w as f32);
                    assert!(font_w(ctx, &t, &f) <= w as f32 + 0.01, "{w}: {t}");
                    if stages.last() != Some(&t) {
                        stages.push(t);
                    }
                }
                assert_eq!(stages, want);
            }
        });
    }

    /// The numbers of the moment move nothing: the name's cut and each column's right edge stay.
    #[test]
    fn the_columns_do_not_follow_the_values() {
        for w in [200.0, 260.0, 320.0] {
            let (a, b) = (texts(w, ["1.000 А", "0.00°"]), texts(w, ["999.99 кА", "-179.99°"]));
            assert_eq!(a[1], b[1], "the name at {w}");
            for k in [2, 3] {
                assert!((a[k].2 - b[k].2).abs() < 1.0, "column {k} at {w}: {a:?} {b:?}");
            }
        }
    }

    /// The numbers fit their fixed column whatever they are; values read together share the prefix of the largest.
    #[test]
    fn a_magnitude_fits_its_column() {
        let _g = crate::i18n::isolate();
        let same = |v: f64, unit: &fvb_core::units::Shown| value_text(v, v, unit);
        for unit in ["A", "V", "nom", ""] {
            let shown = fvb_core::units::Shown::file(unit, false);
            let widest = widest_value([&shown].into_iter());
            for v in [0.0, 1e-9, 0.00123, 0.21, 3.84, 9.9996, 0.999_998, 58.1, 100.35, 999.99, 999.999_6, 999_999.0, 12_345.6, 9.9e5, 7.7e8] {
                for t in [same(v, &shown), value_text(v / 7.0, v, &shown), value_text(0.0, v, &shown)] {
                    assert!(t.chars().count() <= widest.chars().count(), "{v} {unit}: {t} in {widest}");
                }
            }
        }
        assert_eq!((same(3.84, &"A".into()), same(100.351, &"V".into()), same(0.0, &"".into())), ("3.840 А".into(), "100.35 В".into(), "0.000".into()));
        // What rounds to 1000 has the next prefix, the values read with it too; the last prefix stays.
        assert_eq!([0.999_998, -0.999_998, 999.99, 999.999_6, 1e18].map(|v| same(v, &"A".into())), ["1.000 А", "-1.000 А", "999.99 А", "1.000 кА", "1000.00 ПА"]);
        assert_eq!([0.5, 0.999_998].map(|v| value_text(v, 0.999_998, &"A".into())), ["0.500 А", "1.000 А"]);
        let together = |v: f64| value_text(v, 3.84, &"A".into());
        assert_eq!((together(0.015), together(1e-14), together(f64::NAN)), ("0.015 А".into(), "0.000 А".into(), "—".into()));
        assert_eq!(value_text(12.5, 57_735.0, &"V".into()), "0.013 кВ");
    }

    /// A table of one channel: its name after the title, in its colour, cut before a column's heading.
    #[test]
    fn a_table_of_one_channel_names_it() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let look = Look::of(Arrangement::Window);
        let row = Row { sample: Sample::None, name: "1".into(), cells: vec!["100.0 %".into()] };
        for (name, whole) in [("IA", true), ("A channel with a very long name of its own", false)] {
            let t = Table { key: "t", title: "Title".into(), of: Some((name.into(), Color32::RED)), scale: Default::default(), cols: vec![Col { head: "Head".into(), widest: "100.0 %".into(), muted: true }], rows: vec![row.clone()], numbered: false };
            let shapes = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show(ui, 1, &stack(&[1], Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 200.0)), &look, None), std::slice::from_ref(&t), &look));
            });
            let texts: Vec<(String, f32, f32, Color32)> = shapes.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_owned(), t.pos.x, t.pos.x + t.galley.size().x, t.galley.job.sections[0].format.color)) } else { None }).collect();
            let of = texts.iter().find(|t| t.3 == Color32::RED).expect("the channel's name");
            let (title, head, cell) = (&texts[0], texts.iter().find(|t| t.0 == "Head").unwrap(), texts.iter().find(|t| t.0 == "100.0 %").unwrap());
            assert_eq!(of.0 == name, whole, "{texts:?}");
            assert!(title.2 < of.1 && of.2 < head.1, "{texts:?}");
            assert_eq!(cell.3, theme::MUTED);
        }
    }
}
