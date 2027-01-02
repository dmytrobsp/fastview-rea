//! «Показати все» (#699): the view in which everything drawn on a plane is in sight.

use super::{cell_px, nice_up, plane_scale, reach, split, zoom_scale, Fit, PlaneView, ZOOM_MAX};

/// The room left at each edge of the plane, as a part of its width and height.
pub const MARGIN: f64 = 0.06;

/// A box on a plane in the units of a scale: left, bottom, right, top.
pub type Reach = [f64; 4];

/// The box of two.
pub fn both(a: Reach, b: Reach) -> Reach {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// The box of everything in cells, `upc` units of each scale a cell.
fn in_cells(of: &[Option<Reach>; 2], upc: [f64; 2]) -> Option<Reach> {
    (0..2).filter_map(|k| of[k].map(|b| b.map(|v| v / upc[k]))).reduce(both)
}

/// The round value nearest to `v` (one significant digit), by their ratio.
fn nice_near(v: f64) -> f64 {
    let up = nice_up(v);
    let p = 10f64.powf(up.log10().floor());
    let d = (up / p).round();
    let down = if d > 1.0 { (d - 1.0) * p } else { 0.9 * p };
    if up / v <= v / down { up } else { down }
}

/// The round values from a third of `v` to three times as much.
fn nice_about(v: f64) -> impl Iterator<Item = f64> {
    let e = v.log10().floor() as i32;
    let at = |d: i32, e: i32| if e < 0 { f64::from(d) / 10f64.powi(-e) } else { f64::from(d) * 10f64.powi(e) };
    (e - 1..=e + 1).flat_map(move |e| (1..=9).map(move |d| at(d, e))).filter(move |n| (v / 3.0..=v * 3.0).contains(n))
}

impl PlaneView {
    /// Brings everything drawn into sight: `of` is its box on each scale (Ω, power; none where nothing is drawn), `max` the
    /// extents the scales go by, `w` × `h` the plot, `spans` the pan spans, `least` the least margin in points, for what is
    /// drawn round a point. False, and nothing done, when there is nothing to show.
    ///
    /// One factor for both axes, smaller or larger than now: the box of it all is in the middle, its larger side (against
    /// the plot) takes all but the margin ([`MARGIN`]). The view goes by what is drawn and by the plot alone, not by the view
    /// before, so a second time changes nothing. It is as a zoom rectangle would leave it ([`Fit`]), but that a cell
    /// keeps a round value: of the round values for each scale that go together by the rule of every view
    /// (`nice_up(max / cells)`, `max` the farthest of what is drawn), those are taken that change the cell's usual size
    /// least, and the cell is made that large ([`PlaneView::cell`]).
    ///
    /// What has no extent — a point, or one so small beside its distance from the origin that no zoom up to [`ZOOM_MAX`]
    /// would show it — is in the middle at the scale of the whole plane.
    pub fn show_all(&mut self, of: [Option<Reach>; 2], max: [f64; 2], (w, h): (i32, i32), spans: (i32, i32), least: f64) -> bool {
        let whole = plane_scale(w, h, 1.0, max).upc;
        let of = [0, 1].map(|k| of[k].filter(|b| whole[k] > 0.0 && b.iter().all(|v| v.is_finite())));
        let usual = f64::from(cell_px());
        let room = [w, h].map(|s| (f64::from(s) - 2.0 * (MARGIN * f64::from(s)).max(least)).max(1.0));
        // The cell in which the box `b`, in cells, takes the room.
        let cell = |b: Reach| (room[0] / (b[2] - b[0])).min(room[1] / (b[3] - b[1]));
        let far = [0, 1].map(|k| of[k].map(|b| b.iter().fold(0.0f64, |m, v| m.max(v.abs()))).filter(|m| *m > 0.0).unwrap_or(max[k]));
        let Some(unit) = in_cells(&of, far) else { return false };
        // As many cells as there are from the origin to the farthest when each has its usual size.
        let cells = cell(unit) / usual;
        let round = (cells.is_finite() && cells > 0.0).then(|| {
            let of_scale = |k: usize| {
                nice_about(far[k] / cells).map(move |n| {
                    let mut upc = [0.0; 2];
                    upc[k] = n;
                    // (A hair less, or a whole number of steps would round up to the next.)
                    upc[1 - k] = nice_up(far[1 - k] / (far[k] / n) * (1.0 - 1e-9));
                    upc
                })
            };
            let all = (0..2).filter(|&k| of[k].is_some()).flat_map(of_scale);
            let sized = all.filter_map(|upc| Some((upc, cell(in_cells(&of, upc)?) / usual)));
            sized.min_by(|a, b| a.1.ln().abs().total_cmp(&b.1.ln().abs()))
        });
        let middle = |upc: [f64; 2]| in_cells(&of, upc).map_or([0.0; 2], |b| [-(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
        let need = |at: [f64; 2]| reach(spans.0, at[0]).max(reach(spans.1, at[1]));
        let (upc, size) = round.flatten().filter(|(upc, _)| need(middle(*upc)) <= ZOOM_MAX).unwrap_or((whole, 1.0));
        let (at, k) = (middle(upc), zoom_scale([0, 1].map(|k| if of[k].is_some() { 1.0 } else { 0.0 })));
        let mag = size * whole[k] / upc[k];
        let (pans, sub) = split(at);
        self.z = mag.max(need(at)).min(ZOOM_MAX);
        [self.ox, self.oy] = pans;
        self.fit = Some(Fit { upc: [0, 1].map(|k| if of[k].is_some() { upc[k] } else { 0.0 }), mag, sub });
        self.cell = Some(size);
        (self.thumb, self.initial_pending) = ([None; 2], false);
        true
    }

    /// Gives a cell of the scale `f` a round value again after a step of the zoom from a view of [`PlaneView::show_all`];
    /// gives back what a cell of before is in those of now.
    pub(super) fn round_cell(&mut self, f: &mut Fit) -> f64 {
        let Some(was) = self.cell else { return 1.0 };
        let (usual, k) = (f.upc.map(|u| u / was), zoom_scale(f.upc));
        let now = nice_near(usual[k]) / usual[k];
        f.upc = usual.map(|u| u * now);
        f.upc[k] = nice_near(usual[k]);
        self.cell = Some(now);
        was / now
    }
}

#[cfg(test)]
#[path = "fit_tests.rs"]
mod tests;
