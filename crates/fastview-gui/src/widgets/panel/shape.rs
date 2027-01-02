//! A menu and its open submenu as one shape (the maintainer, 2026-12-31): the submenu stands at the menu's side, edge to
//! edge, its top at its row or at the menu's top; one outline goes round both, a thin line is between them, and nothing
//! overlaps. On the left where the right has no room.

use crate::dpi::s;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Pos2, Rect, Shape, Stroke, Vec2};

/// The outline's radius, at its outer corners and in the corners between the two.
pub(crate) fn radius() -> f32 {
    s(7.0)
}

/// The side of the menu its submenu is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Right,
    Left,
}

/// Where a menu with submenus up to `widest` wide begins, its own width `w`, opened at `x`: inside `bounds`, and with room
/// for the widest submenu on one of its sides where the two fit in `bounds` at all.
pub(crate) fn menu_x(x: f32, w: f32, widest: f32, bounds: Rect) -> f32 {
    let x = x.min(bounds.right() - w).max(bounds.left());
    if widest == 0.0 || x + w + widest <= bounds.right() || x - widest >= bounds.left() {
        return x;
    }
    (bounds.right() - w - widest).max(bounds.left())
}

/// The places of a menu and its submenu. A ground reaches over its rows' rectangle by less than two corners' radii where
/// that makes the two end on one line: a step smaller than that has no room for its corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Joined {
    /// The submenu's rows are laid out in this, from its top.
    pub sub: Rect,
    pub menu_ground: Rect,
    pub sub_ground: Rect,
    pub side: Side,
    /// The window is too narrow for both: the submenu lies over the menu, a box of its own.
    pub over: bool,
}

/// Places a submenu of `size` at the side of `menu` for a row whose top edge wants it at `y`, whole inside `bounds`.
pub(crate) fn place_sub(menu: Rect, y: f32, size: Vec2, bounds: Rect) -> Joined {
    let (right, left) = (bounds.right() - menu.right(), menu.left() - bounds.left());
    let side = if size.x <= right || size.x > left && right >= left { Side::Right } else { Side::Left };
    let over = size.x > right.max(left);
    let x = match side {
        Side::Right => menu.right().min(bounds.right() - size.x).max(bounds.left()),
        Side::Left => (menu.left() - size.x).max(bounds.left()),
    };
    let step = 2.0 * radius();
    let near = |a: f32, b: f32| (a - b).abs() < step;
    let lowest = (bounds.bottom() - size.y).max(bounds.top());
    let mut top = y.min(lowest).max(bounds.top());
    if near(top, menu.top()) && menu.top() <= lowest {
        top = menu.top();
    }
    // Its foot on the menu's, when that leaves its top where it has room for its corners.
    let to_foot = menu.bottom() - size.y;
    if near(top + size.y, menu.bottom()) && (bounds.top()..=lowest).contains(&to_foot) && (to_foot == menu.top() || !near(to_foot, menu.top())) {
        top = to_foot;
    }
    let sub = Rect::from_min_size(pos2(x, top), size);
    let (mut menu_ground, mut sub_ground) = (menu, sub);
    if over {
        return Joined { sub, menu_ground, sub_ground, side, over };
    }
    if near(sub.top(), menu.top()) {
        let t = sub.top().min(menu.top());
        (menu_ground.min.y, sub_ground.min.y) = (t, t);
    }
    if near(sub.bottom(), menu.bottom()) {
        let b = sub.bottom().max(menu.bottom());
        (menu_ground.max.y, sub_ground.max.y) = (b, b);
    }
    Joined { sub, menu_ground, sub_ground, side, over }
}

/// The corners of the one shape `menu` and the submenu's ground beside it make, clockwise from the upper left, each edge
/// `by` in from the rectangles'.
fn corners(menu: Rect, sub: Option<(Rect, Side)>, by: f32) -> Vec<Pos2> {
    let mut c = match sub {
        None => vec![menu.left_top(), menu.right_top(), menu.right_bottom(), menu.left_bottom()],
        Some((sub, side)) => {
            let (l, r) = if side == Side::Right { (menu, sub) } else { (sub, menu) };
            // The edge they share. Where the left one goes on alone its edge is the shape's, where the right one does, that one's.
            let x = l.right();
            vec![l.left_top(), pos2(x, l.top()), pos2(x, r.top()), r.right_top(), r.right_bottom(), pos2(x, r.bottom()), pos2(x, l.bottom()), l.left_bottom()]
        }
    };
    c.dedup();
    // A point between two edges that go the same way is no corner.
    let n = c.len();
    let turn = |k: usize| {
        let (a, b, d) = (c[(k + n - 1) % n], c[k], c[(k + 1) % n]);
        !(a.x == b.x && b.x == d.x || a.y == b.y && b.y == d.y)
    };
    let c: Vec<Pos2> = (0..n).filter(|&k| turn(k)).map(|k| c[k]).collect();
    let n = c.len();
    let way = |k: usize| (c[(k + 1) % n] - c[k % n]).normalized();
    // Clockwise with y down: inside is to the right of the way.
    let inward = |d: Vec2| vec2(-d.y, d.x);
    (0..n).map(|k| c[k] + (inward(way(k + n - 1)) + inward(way(k))) * by).collect()
}

/// `corners` rounded by `radius`.
fn rounded(corners: &[Pos2], radius: f32) -> Vec<Pos2> {
    const PARTS: usize = 8;
    let n = corners.len();
    let mut out = Vec::with_capacity(n * (PARTS + 1));
    for k in 0..n {
        let (a, b, d) = (corners[(k + n - 1) % n], corners[k], corners[(k + 1) % n]);
        let (into, from) = ((b - a).normalized(), (d - b).normalized());
        let r = radius.min(a.distance(b) / 2.0).min(b.distance(d) / 2.0);
        let c = b - into * r + from * r;
        for p in 0..=PARTS {
            let (sin, cos) = (p as f32 / PARTS as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
            out.push(c - from * r * cos + into * r * sin);
        }
    }
    out.dedup_by(|a, b| a.distance(*b) < 1e-3);
    out
}

/// `line` filled. Across it goes once in and once out at every height, as a menu with its submenu beside it does; egui
/// fills only convex shapes.
fn filled(line: &[Pos2], color: egui::Color32) -> Shape {
    let n = line.len();
    let mut ys: Vec<f32> = line.iter().map(|p| p.y).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let mut mesh = egui::Mesh::default();
    for w in ys.windows(2) {
        let mid = (w[0] + w[1]) / 2.0;
        // Where the edges that cross this strip are at its top and its foot.
        let mut at: Vec<[f32; 2]> = (0..n)
            .map(|k| (line[k], line[(k + 1) % n]))
            .filter(|(a, b)| a.y.min(b.y) < mid && a.y.max(b.y) > mid)
            .map(|(a, b)| [w[0], w[1]].map(|y| a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y)).clamp(0.0, 1.0)))
            .collect();
        at.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
        let (Some(l), Some(r)) = (at.first(), at.last()) else { continue };
        let first = mesh.vertices.len() as u32;
        for (x, y) in [(l[0], w[0]), (r[0], w[0]), (r[1], w[1]), (l[1], w[1])] {
            mesh.colored_vertex(pos2(x, y), color);
        }
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    Shape::mesh(mesh)
}

/// The ground of a menu and of its open submenu on a screen of `ppp` device pixels a point: a pale shadow, white, one
/// outline of whole pixels round both, which are the shape's own outermost ones (as [`crate::outline`]'s boxes have it),
/// and the thin line between them.
pub(crate) fn joined(ppp: f32, menu: Rect, sub: Option<(Rect, Side)>) -> Shape {
    let px = |v: f32| (v * ppp).round() / ppp;
    let on_pixels = |r: Rect| Rect::from_min_max(pos2(px(r.min.x), px(r.min.y)), pos2(px(r.max.x), px(r.max.y)));
    let (menu, sub) = (on_pixels(menu), sub.map(|(r, side)| (on_pixels(r), side)));
    let pen = ppp.round().max(1.0) / ppp;
    let line = rounded(&corners(menu, sub, pen / 2.0), radius() - pen / 2.0);
    let drop = Vec2::splat(px(s(3.0)));
    let shadow: Vec<Pos2> = rounded(&corners(menu, sub, 0.0), radius()).into_iter().map(|p| p + drop).collect();
    let mut shapes = vec![filled(&shadow, egui::Color32::from_black_alpha(20)), filled(&line, theme::WINDOW)];
    if let Some((sub, side)) = sub {
        // On the menu's own last pixels, and short of both ends of the common edge.
        let x = if side == Side::Right { menu.right() - pen / 2.0 } else { menu.left() + pen / 2.0 };
        let (top, foot) = (menu.top().max(sub.top()) + s(10.0), menu.bottom().min(sub.bottom()) - s(10.0));
        if foot > top {
            shapes.push(Shape::line_segment([pos2(x, px(top)), pos2(x, px(foot))], Stroke::new(pen, theme::BORDER)));
        }
    }
    shapes.push(Shape::closed_line(line, Stroke::new(pen, theme::LINE)));
    Shape::Vec(shapes)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The one outline of `shape` ([`joined`]), its corner points.
    pub fn outline(shape: &Shape) -> Option<Vec<Pos2>> {
        match shape {
            Shape::Vec(v) => v.iter().find_map(outline),
            Shape::Path(p) if p.closed && p.stroke.color == egui::epaint::ColorMode::Solid(theme::LINE) => Some(p.points.clone()),
            _ => None,
        }
    }

    fn inside(line: &[Pos2], p: Pos2) -> bool {
        let n = line.len();
        (0..n).filter(|&k| {
            let (a, b) = (line[k], line[(k + 1) % n]);
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y)
        })
        .count() % 2 == 1
    }

    /// What is wrong with the outline `line` of a menu and its submenu, drawn at `ppp`: it is in `bounds`, its straight
    /// edges are on whole pixels, no corner is turned twice, and what it goes round is the two and nothing else.
    pub fn fault(ppp: f32, line: &[Pos2], menu: Rect, sub: Option<Rect>, bounds: Rect) -> Option<String> {
        let pen = ppp.round().max(1.0) / ppp;
        if let Some(p) = line.iter().find(|p| !bounds.shrink(pen / 2.0 - 0.02).contains(**p)) {
            return Some(format!("{p:?} is outside"));
        }
        let n = line.len();
        let mut turned = 0.0;
        for k in 0..n {
            let (a, b, c) = (line[k], line[(k + 1) % n], line[(k + 2) % n]);
            for v in [(a.x == b.x).then_some(a.x), (a.y == b.y).then_some(a.y)].into_iter().flatten() {
                let edge = (v - pen / 2.0) * ppp;
                if a.distance(b) > 3.0 && (edge - edge.round()).abs() > 0.02 {
                    return Some(format!("{a:?} - {b:?} is between pixels"));
                }
            }
            let (u, v) = (b - a, c - b);
            let by = (u.x * v.y - u.y * v.x).atan2(u.dot(v));
            if by.abs() > 1.0 {
                return Some(format!("a sharp corner at {b:?}"));
            }
            turned += by;
        }
        if (turned - std::f32::consts::TAU).abs() > 0.05 {
            return Some(format!("it turns by {turned}"));
        }
        // The corners' arcs leave the edges by less than 0.3 of a radius.
        let soft = 0.3 * radius() + 2.0;
        let all = sub.map_or(menu, |s| menu.union(s)).expand(6.0);
        let (cols, rows) = (24, 24);
        for i in 0..=cols {
            for j in 0..=rows {
                let p = pos2(egui::lerp(all.x_range(), i as f32 / cols as f32), egui::lerp(all.y_range(), j as f32 / rows as f32));
                let deep = |r: Rect| r.shrink(soft).contains(p);
                let near = |r: Rect| r.expand(soft).contains(p);
                if (deep(menu) || sub.is_some_and(deep)) && !inside(line, p) {
                    return Some(format!("{p:?} is not in it"));
                }
                if !near(menu) && !sub.is_some_and(near) && inside(line, p) {
                    return Some(format!("{p:?} is in it"));
                }
            }
        }
        None
    }

    /// Menus and submenus of many sizes at many places on screens of several sizes and scales: whole on the screen, beside
    /// each other without an overlap, the submenu at its row or as near as there is room, one clean outline round both.
    #[test]
    fn a_submenu_continues_its_menu_wherever_there_is_room() {
        let (mut faults, mut sides, mut seen) = (Vec::new(), [0; 2], 0);
        for (dpi, ppp) in [(96, 1.0f32), (120, 1.0), (144, 1.0), (192, 1.0), (96, 1.25), (96, 1.5), (96, 1.75), (96, 2.0)] {
            crate::dpi::with_dpi(dpi, || {
                let px = |v: f32| (v * ppp).round() / ppp;
                for screen in [vec2(700.0, 420.0), vec2(1280.0, 800.0), vec2(1000.0, 260.0)] {
                    let bounds = Rect::from_min_size(pos2(0.0, 0.0), screen);
                    for (w, h) in [(200.0, 120.0), (250.0, 246.0), (310.0, 700.0)] {
                        for size in [vec2(120.0, 66.0), vec2(262.0, 93.0), vec2(200.0, 240.0), vec2(180.0, 255.0), vec2(300.0, 900.0)] {
                            let size = vec2(px(s(size.x)), px(s(size.y).min(screen.y)));
                            let menu_size = vec2(px(s(w)), px(s(h).min(screen.y)));
                            if menu_size.x + size.x > screen.x {
                                continue;
                            }
                            for (fx, fy) in (0..40).map(|k| ((k % 8) as f32 / 7.0, (k / 8) as f32 / 4.0)) {
                                let at = pos2(px(menu_x(fx * screen.x, menu_size.x, size.x, bounds)), px(fy * (screen.y - menu_size.y)));
                                let menu = Rect::from_min_size(at, menu_size);
                                for row in 0..12 {
                                    let y = px(menu.top() + s(6.0) + row as f32 / 11.0 * (menu.height() - s(39.0)) - s(11.0));
                                    let j = place_sub(menu, y, size, bounds);
                                    seen += 1;
                                    sides[j.side as usize] += 1;
                                    let name = format!("dpi {dpi}, ppp {ppp}, {menu:?}, submenu {size:?} at {y}");
                                    let beside = if j.side == Side::Right { (j.sub.left() - menu.right()).abs() } else { (j.sub.right() - menu.left()).abs() };
                                    let moved = (j.sub.top() - y).abs() - (y + size.y - bounds.bottom()).max(bounds.top() - y).max(0.0);
                                    if j.over || beside > 0.01 || !bounds.expand(0.01).contains_rect(j.sub) || moved > 4.0 * radius() {
                                        faults.push(format!("{name}: {j:?}"));
                                        continue;
                                    }
                                    let line = outline(&joined(ppp, j.menu_ground, Some((j.sub_ground, j.side)))).expect("an outline");
                                    faults.extend(fault(ppp, &line, j.menu_ground, Some(j.sub_ground), bounds).map(|f| format!("{name}: {f}")));
                                }
                            }
                        }
                    }
                }
            });
        }
        assert!(faults.is_empty(), "{} of {seen}: {}", faults.len(), faults.iter().take(6).cloned().collect::<Vec<_>>().join("\n"));
        assert!(sides.iter().all(|&n| n > 500), "{sides:?}");
    }

    /// A window with no room for the two beside each other: the submenu is whole, over the menu, a box of its own.
    #[test]
    fn a_submenu_lies_over_its_menu_only_where_nothing_else_is_left() {
        let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0));
        for x in [0.0, 70.0, 150.0] {
            let j = place_sub(Rect::from_min_size(pos2(menu_x(x, 250.0, 262.0, bounds), 20.0), vec2(250.0, 246.0)), 60.0, vec2(262.0, 93.0), bounds);
            assert!(j.over && bounds.contains_rect(j.sub) && j.sub_ground == j.sub, "{j:?}");
        }
    }

    /// The pixels: white inside, the outline without a gap, its straight edges one pixel of its colour, the shadow outside.
    #[test]
    fn the_outline_has_no_gap() {
        for ppp in [1.0f32, 1.25, 1.5, 2.0] {
            let menu = Rect::from_min_max(pos2(60.0, 10.0), pos2(140.0, 130.0));
            for (sub, side) in [
                (Rect::from_min_max(pos2(140.0, 40.0), pos2(200.0, 90.0)), Side::Right),
                (Rect::from_min_max(pos2(140.0, 10.0), pos2(200.0, 150.0)), Side::Right),
                (Rect::from_min_max(pos2(8.0, 70.0), pos2(60.0, 130.0)), Side::Left),
            ] {
                let back = egui::Color32::from_rgb(0, 90, 200);
                let canvas = crate::raster::render(vec2(220.0, 170.0), ppp, None, |ctx| {
                    let p = ctx.layer_painter(egui::LayerId::background());
                    p.rect_filled(ctx.screen_rect(), 0.0, back);
                    p.add(joined(ppp, menu, Some((sub, side))));
                });
                // From a white pixel inside over white pixels: the outline keeps them in.
                let white = |x: usize, y: usize| canvas.get(x, y)[..3].iter().all(|&v| v > 245);
                let at = |v: f32| (v * ppp) as usize;
                let (mut todo, mut reached) = (vec![(at(menu.center().x), at(menu.top() + 20.0))], std::collections::HashSet::new());
                while let Some((x, y)) = todo.pop() {
                    if !white(x, y) || !reached.insert((x, y)) {
                        continue;
                    }
                    assert!(x > 0 && y > 0 && x + 1 < canvas.w && y + 1 < canvas.h, "ppp {ppp}, {sub:?}: a gap");
                    todo.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]);
                }
                let inner = ((menu.area() + sub.area()) * ppp * ppp) as usize;
                assert!(reached.len() > inner * 9 / 10 && reached.len() < inner, "ppp {ppp}: {} of {inner}", reached.len());
                // Across the submenu's upper edge: the ground, the whole outline, white.
                let x = at(sub.center().x);
                let (top, pen) = ((sub.top() * ppp).round() as usize, ppp.round() as usize);
                let col = |y: usize| canvas.get(x, y);
                assert!(!white(x, top - 1) && (0..pen).all(|k| col(top + k)[0].abs_diff(0xB3) <= 2) && white(x, top + pen), "ppp {ppp}, {sub:?}: {:?}", (top - 1..top + pen + 1).map(col).collect::<Vec<_>>());
            }
        }
    }
}
