//! Diagram windows outside the main window (#156; docs/design/2026-12-14-floating-diagrams.md, "The outside
//! window (Windows)").
//!
//! On Windows a diagram group that floats is a native window of its own ([`Place::Outside`]): an immediate egui
//! viewport shown from the main window's pass, a full window (#423: not owned, its own taskbar button grouped with
//! the program's, minimised, maximised and snapped on its own, under the main window when that is activated, closed
//! with the program), with the system's title bar only, white whatever the Windows theme. A double click on that
//! title bar docks it back where it was docked; its ✕ (and Alt+F4) closes its front diagram as the diagram's ✕ does (#426). Where outside windows are not made (Linux,
//! macOS, an embedded viewport, a window that could not be made) a floating group stays in a window drawn inside the
//! main one ([`Place::Floating`]).
//!
//! The window's messages that matter are turned into [`Ev`] by a pure reading ([`react`]) in the window's subclass,
//! queued, and applied by the main window's next pass ([`App::outside_events`]): a state machine tested headless.
//!
//! Dragging (unit outside-drag): a caption drag (or a pulled-out tab) floats the group in the main window while the
//! pointer is inside it and takes it outside when the pointer leaves the main window's client; the window then
//! follows the pointer until the button-up, which the main window gets (it holds the mouse). Dragged back by its
//! title bar (the system's move loop, [`move_message`]), the smart-docking markers show over the main window in
//! small windows of their own above the dragged one ([`Look`]), and the loop ending on one docks the group there.
//! The drop is one pure function of the pointer, the markers and Ctrl ([`drop_at`]) for both drags.
//!
//! Clone switches (environment, read once; see docs/agents/windows-testing.md): `FV_OUTSIDE_LOG=<file>` a trace,
//! `FV_OUTSIDE_BENCH=1` continuous repaint, `FV_OUTSIDE_FAIL=1` the first creation refused, `FV_OUTSIDE_STRESS=n`
//! window recreation cycles.

// Off Windows the window side is stubs: the messages, the dock-back event and the dialog owner have no reader.
#![cfg_attr(not(windows), allow(dead_code))]

use super::DockView;
use crate::app::{App, Command, PaneId};
use crate::docking::{Drop, Place};
#[cfg(windows)]
use crate::widgets::dialog::FLASH;
use eframe::egui;

/// What an outside window asks of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ev {
    /// A double click on its title bar: dock the group back where it was docked last.
    DockBack,
    /// Its ✕ or Alt+F4 (WM_CLOSE): the front diagram closes ([`App::close_diagram`]).
    Close,
    /// Its title bar dragged onto a marker over the main window: the group docks by that drop on that docked group
    /// (beside it, into it) or on a frame edge.
    Dock(Drop, Option<PaneId>),
    /// Pressed while disabled with our own dialog up and CASTOR already in front (#433): the dialog's caption calls
    /// for attention ([`crate::dialogs::call_attention`]).
    Attention,
}

impl Ev {
    /// The event once diagram `gone` has closed ([`PaneId::renumbered`]): a target that closed is no target.
    fn renumbered(self, gone: PaneId) -> Ev {
        match self {
            Ev::Dock(d, t) => Ev::Dock(d, t.and_then(|t| t.renumbered(gone))),
            e => e,
        }
    }
}

/// The Win32 messages the subclass reads (winuser.h).
pub mod msg {
    pub const WM_CLOSE: u32 = 0x0010;
    pub const WM_SETTINGCHANGE: u32 = 0x001A;
    pub const WM_THEMECHANGED: u32 = 0x031A;
    pub const WM_NCDESTROY: u32 = 0x0082;
    pub const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
    pub const WM_SETCURSOR: u32 = 0x0020;
    /// `WM_NCLBUTTONDBLCLK`'s hit-test code for the title bar.
    pub const HTCAPTION: usize = 2;
    /// `WM_SETCURSOR`'s hit-test code (lParam's low word) over a disabled window.
    pub const HTERROR: i16 = -2;
    /// The mouse messages (`WM_SETCURSOR`'s lParam high word) of a button going down: left, right, middle and X, in
    /// the client and on the frame.
    pub const BUTTON_DOWNS: [u16; 8] = [0x0201, 0x0204, 0x0207, 0x020B, 0x00A1, 0x00A4, 0x00A7, 0x00AB];
}

/// What the subclass does with a message of an outside window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Reaction {
    /// The event queued for the main window's next pass.
    pub event: Option<Ev>,
    /// The window's own handling is skipped (no docking-back double click maximising it, no destruction on
    /// WM_CLOSE).
    pub swallow: bool,
    /// The window goes: the subclass is removed.
    pub unhook: bool,
    /// The system's theme or settings changed (winit gives the window the theme's title bar again): the title bar
    /// is made light again after the window's own handling ([`TITLE_BAR`]).
    pub restyle: bool,
    /// A button pressed on the window while it is disabled (a dialog is up, decision 10): the dialog comes forward
    /// ([`dialog_forward`], #433). The window's own handling still runs (the system's beep).
    pub forward: bool,
    /// The primary button pressed on the title bar of a window that is not maximised: the system's move loop may
    /// start, and Windows' snap is left out of it while the main window touches a screen edge ([`snap_off`], #432).
    pub title_press: bool,
}

/// How the dialog that disabled the outside windows comes forward on a click on one of them (#433), as Windows
/// brings forward the dialog of a disabled window that owns it: `foreground` the dialog's window (the main window's
/// last active popup: a system dialog it owns, or the main window itself with a dialog of ours in it) already has
/// the foreground, the main window is `minimised` or not, the dialog is `ours` (drawn in the main window) or a system
/// one. Not in front (or minimised): it is restored and activated; in front: a system dialog's title bar flashes,
/// our dialog's caption calls for attention (the main window has no system title bar to flash).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forward {
    Activate,
    Flash,
    Attention,
}

pub fn dialog_forward(foreground: bool, minimised: bool, ours: bool) -> Forward {
    match (foreground && !minimised, ours) {
        (false, _) => Forward::Activate,
        (true, false) => Forward::Flash,
        (true, true) => Forward::Attention,
    }
}

/// The outside window's title bar, white whatever the Windows theme (#423): DWM's attributes set on it, by number
/// and value — DWMWA_USE_IMMERSIVE_DARK_MODE off (Windows 10 20H1 on) and DWMWA_CAPTION_COLOR white (Windows 11; a
/// COLORREF). A system without one refuses it, harmlessly.
pub const TITLE_BAR: [(u32, u32); 2] = [(20, 0), (35, 0x00FF_FFFF)];

/// The subclass's reading of message `m` with `wparam` and `lparam`, the window being maximised (`zoomed`) or not.
/// The activation is not passed on: the main window's caption is drawn inactive while an outside window has the
/// focus, as Windows draws it (#423, replacing decision 5).
pub fn react(m: u32, wparam: usize, lparam: isize, zoomed: bool) -> Reaction {
    match m {
        // A press on the disabled window (#433): the system's hit test says HTERROR, the mouse message a button down.
        msg::WM_SETCURSOR if lparam as u16 as i16 == msg::HTERROR && msg::BUTTON_DOWNS.contains(&((lparam as usize >> 16) as u16)) => Reaction { forward: true, ..Reaction::default() },
        // A press on the title bar starts the system's move loop (#432); a maximised window's is the system's own
        // (a drag restores it).
        msg::WM_NCLBUTTONDOWN if wparam == msg::HTCAPTION && !zoomed => Reaction { title_press: true, ..Reaction::default() },
        // A maximised window's title bar double click is the system's: it restores the window (#423).
        msg::WM_NCLBUTTONDBLCLK if wparam == msg::HTCAPTION && !zoomed => Reaction { event: Some(Ev::DockBack), swallow: true, ..Reaction::default() },
        // The ✕, Alt+F4 and the system menu's Close all arrive as WM_CLOSE.
        msg::WM_CLOSE => Reaction { event: Some(Ev::Close), swallow: true, ..Reaction::default() },
        msg::WM_NCDESTROY => Reaction { unhook: true, ..Reaction::default() },
        msg::WM_SETTINGCHANGE | msg::WM_THEMECHANGED => Reaction { restyle: true, ..Reaction::default() },
        _ => Reaction::default(),
    }
}

/// What the smart-docking markers are laid over, in the main window's points: the edge markers' frame (the main
/// client with its 8-point ring), the frame client an outer edge drop docks along, the document area (an inner edge
/// drop, and the five-way group over it) and the docked groups' pane rects (the dragged group is not among them).
/// The in-window caption drag and an outside window's move loop read the same scene (#156).
#[derive(Debug, Clone, PartialEq)]
pub struct DropScene {
    pub frame: egui::Rect,
    pub client: egui::Rect,
    pub docs: egui::Rect,
    pub targets: Vec<(PaneId, egui::Rect)>,
    /// The targets grown for the characteristics' panel, each at its own width: a drop left or right of one ends the
    /// growth, so its place and its size are worked out in this.
    pub ungrown: Vec<(PaneId, egui::Rect)>,
    /// How deep each outside window's group (by the window's token) was last docked: a drop docks it so again.
    pub last: Vec<(u64, crate::docking::LastDocked)>,
}

impl Default for DropScene {
    fn default() -> Self {
        DropScene { frame: egui::Rect::NOTHING, client: egui::Rect::NOTHING, docs: egui::Rect::NOTHING, targets: Vec::new(), ungrown: Vec::new(), last: Vec::new() }
    }
}

impl DropScene {
    /// The docked group under `p` and its pane rect.
    pub fn target_at(&self, p: egui::Pos2) -> Option<(PaneId, egui::Rect)> {
        self.targets.iter().copied().find(|(_, r)| r.contains(p))
    }

    /// The markers with the pointer at `p`: the four edge markers, and the five-way group over the docked group
    /// under the pointer (its centre tabs into it) or, over the document area, the one docking innermost.
    pub fn markers(&self, p: Option<egui::Pos2>) -> Vec<(egui::Rect, Drop)> {
        let mut m: Vec<(egui::Rect, Drop)> = crate::docking::edge_markers(self.frame).to_vec();
        match (p.and_then(|p| self.target_at(p)), p) {
            (Some((_, h)), _) => m.extend(crate::docking::five_way(h, true)),
            (None, Some(p)) if self.docs.contains(p) => m.extend(crate::docking::five_way(self.docs, false)),
            _ => {}
        }
        m
    }

    /// The area a drop's docked size is taken from ([`crate::docking::dock_extent`]): the frame client along an
    /// outer edge, the target pane beside it, else the document area.
    pub fn area(&self, d: Drop, host: Option<egui::Rect>) -> egui::Rect {
        match (d, host) {
            (Drop::Edge(_, true), _) => self.client,
            (Drop::Beside(e), Some(h)) => self.beside(e, h),
            _ => self.docs,
        }
    }

    /// The target pane `host` as a drop at its side `e` finds it.
    fn beside(&self, e: crate::docking::Edge, host: egui::Rect) -> egui::Rect {
        let own = |u: PaneId| self.ungrown.iter().find(|g| g.0 == u).map(|g| g.1);
        self.targets.iter().find(|t| e.vertical() && t.1 == host).and_then(|t| own(t.0)).unwrap_or(host)
    }

    /// The drop preview (where the group would dock) of `d` for a group of size `fsize`: along a frame edge (outer),
    /// the document area (inner) or beside a pane as thick as the drop makes it ([`crate::docking::dock_extent`]), into a pane the pane less a tab strip, and the tab (40 px, 10 px in).
    pub fn preview(&self, d: Drop, host: Option<egui::Rect>, fsize: egui::Vec2) -> Vec<egui::Rect> {
        use crate::docking::Edge;
        let along = |r: egui::Rect, e: Edge, x: f32| match e {
            Edge::Left => egui::Rect::from_min_max(r.min, egui::pos2(r.left() + x, r.bottom())),
            Edge::Right => egui::Rect::from_min_max(egui::pos2(r.right() - x, r.top()), r.max),
            Edge::Top => egui::Rect::from_min_max(r.min, egui::pos2(r.right(), r.top() + x)),
            Edge::Bottom => egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - x), r.max),
        };
        match (d, host) {
            (Drop::Edge(e, _), _) => {
                let area = self.area(d, host);
                vec![along(area, e, crate::docking::dock_extent(d, fsize, area))]
            }
            (Drop::Beside(e), Some(h)) => {
                let h = self.beside(e, h);
                vec![along(h, e, crate::docking::dock_extent(d, fsize, h))]
            }
            (Drop::Tab, Some(h)) => {
                let strip = crate::dpi::measured(20.0, 26.0, 30.0);
                let body = egui::Rect::from_min_max(h.min, egui::pos2(h.right(), h.bottom() - strip));
                let tab = egui::Rect::from_min_size(egui::pos2(h.left() + crate::dpi::s(10.0), h.bottom() - strip), egui::vec2(crate::dpi::s(40.0).min(h.width() - crate::dpi::s(14.0)), strip));
                vec![body, tab]
            }
            _ => Vec::new(),
        }
    }
}

/// The drop decision: the marker under the pointer `p` ([`crate::docking::hit_marker`]), none with Ctrl held (then
/// nothing docks: the window just moves).
pub fn drop_at(markers: &[(egui::Rect, Drop)], p: egui::Pos2, ctrl: bool) -> Option<Drop> {
    if ctrl {
        None
    } else {
        crate::docking::hit_marker(markers, p)
    }
}

/// An outside window's own move loop (its title bar dragged; WM_ENTERSIZEMOVE … WM_EXITSIZEMOVE), as the subclass
/// reads it: the pointer where it began (screen pixels), the window's rect then and as the last WM_MOVING proposed
/// it. Until the pointer has passed the drag distance it is a click: no markers, never a dock (the title bar's
/// double click runs a loop of no length first).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveLoop {
    start: egui::Pos2,
    rect0: egui::Rect,
    last: Option<egui::Rect>,
    dragged: bool,
}

impl MoveLoop {
    pub fn enter(pointer: egui::Pos2, rect: egui::Rect) -> MoveLoop {
        MoveLoop { start: pointer, rect0: rect, last: None, dragged: false }
    }

    /// A WM_MOVING with the pointer at `pointer` and the window proposed at `rect`; `reach` the drag distance in
    /// pixels. True once the pointer has passed it (the markers show from then on).
    pub fn moving(&mut self, pointer: egui::Pos2, rect: egui::Rect, reach: f32) -> bool {
        let d = pointer - self.start;
        self.dragged |= d.x.abs() > reach || d.y.abs() > reach;
        self.last = Some(rect);
        self.dragged
    }

    /// The markers show.
    pub fn dragged(&self) -> bool {
        self.dragged
    }

    /// The loop ended with the window at `rect`: whether it was a drag that may dock — not a click, not a move
    /// cancelled by Esc (the window back where it began though it was moved).
    pub fn ends_a_drag(&self, rect: egui::Rect) -> bool {
        let cancelled = rect == self.rect0 && self.last.is_some_and(|l| l != self.rect0);
        self.dragged && !cancelled
    }
}

/// What one of the markers' own windows shows (#156: over the main window an outside window is dragged above it, so
/// its markers are small topmost windows of their own that never take the activation; not owned,
/// #423: owned by the main window they brought it up over the dragged window).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    /// A marker (hot or not), drawn as the in-window `dock_marker`.
    Marker(Drop, bool),
    /// A part of the drop preview: a translucent accent fill with an accent frame.
    Preview,
}

/// The markers' windows for markers `markers` with `hot` the one under the pointer `pos`, and the drop preview
/// `preview`: the preview first, the markers above it (the order the windows are stacked in).
pub fn overlay_list(markers: &[(egui::Rect, Drop)], hot: Option<Drop>, pos: Option<egui::Pos2>, preview: &[egui::Rect]) -> Vec<(egui::Rect, Look)> {
    let mut v: Vec<(egui::Rect, Look)> = preview.iter().map(|r| (*r, Look::Preview)).collect();
    v.extend(markers.iter().map(|&(r, d)| (r, Look::Marker(d, hot == Some(d) && pos.is_some_and(|p| r.contains(p))))));
    v
}

/// A rect in the main window's points as screen pixels: `origin` the main client's corner on the screen, `ppp` the
/// main window's pixels per point.
pub fn to_px(r: egui::Rect, origin: egui::Pos2, ppp: f32) -> egui::Rect {
    egui::Rect::from_min_max((origin + r.min.to_vec2() * ppp).round(), (origin + r.max.to_vec2() * ppp).round())
}

/// A point on the screen (pixels) in the main window's points.
pub fn to_points(p: egui::Pos2, origin: egui::Pos2, ppp: f32) -> egui::Pos2 {
    ((p - origin) / ppp.max(0.01)).to_pos2()
}

/// The premultiplied BGRA pixels (`0xAARRGGBB`, rows top down) of a marker window `w` × `h` pixels showing `look`
/// at `ppp` pixels per point: the in-window `dock_marker` (a white rounded box with a border outline, `checked` with
/// an `accent` one while hot, the `accent` triangle pointing to its edge, the centre a small pane) or a preview part
/// (`accent` at 24 % with a 2-point `accent` frame). Edges are smoothed by 4 × 4 samples.
pub fn overlay_pixels(look: Look, w: usize, h: usize, ppp: f32) -> Vec<u32> {
    use crate::theme::{ACCENT, BORDER, CHECKED, WINDOW};
    let s = |v: f32| crate::dpi::s(v) * ppp;
    let argb = |c: egui::Color32| (u32::from(c.a()) << 24) | (u32::from(c.r()) << 16) | (u32::from(c.g()) << 8) | u32::from(c.b());
    let mut px = vec![0u32; w * h];
    match look {
        Look::Preview => {
            let (fill, frame) = (argb(ACCENT.gamma_multiply(0.24)), argb(ACCENT));
            let b = s(2.0).round().max(1.0) as usize;
            for y in 0..h {
                for x in 0..w {
                    let edge = x < b || y < b || x + b >= w || y + b >= h;
                    px[y * w + x] = if edge { frame } else { fill };
                }
            }
        }
        Look::Marker(d, on) => {
            use crate::docking::Edge;
            let r = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32)).shrink(s(2.0));
            let rad = crate::theme::RADIUS * ppp;
            let line = ppp.max(1.0);
            // The signed distance to the rounded box (negative inside).
            let sd = |x: f32, y: f32, r: egui::Rect, rad: f32| {
                let c = r.center();
                let (qx, qy) = ((x - c.x).abs() - (r.width() / 2.0 - rad), (y - c.y).abs() - (r.height() / 2.0 - rad));
                (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - rad
            };
            let (c, tri_h, gap) = (r.center(), s(5.0), s(7.0));
            let edge = match d {
                Drop::Edge(e, _) | Drop::Beside(e) => Some(e),
                Drop::Tab => None,
            };
            let tri = edge.map(|e| match e {
                Edge::Top => [egui::pos2(c.x - tri_h, r.bottom() - gap), egui::pos2(c.x + tri_h, r.bottom() - gap), egui::pos2(c.x, r.bottom() - gap - tri_h)],
                Edge::Bottom => [egui::pos2(c.x - tri_h, r.top() + gap), egui::pos2(c.x + tri_h, r.top() + gap), egui::pos2(c.x, r.top() + gap + tri_h)],
                Edge::Left => [egui::pos2(r.right() - gap, c.y - tri_h), egui::pos2(r.right() - gap, c.y + tri_h), egui::pos2(r.right() - gap - tri_h, c.y)],
                Edge::Right => [egui::pos2(r.left() + gap, c.y - tri_h), egui::pos2(r.left() + gap, c.y + tri_h), egui::pos2(r.left() + gap + tri_h, c.y)],
            });
            let in_tri = |t: &[egui::Pos2; 3], x: f32, y: f32| {
                let side = |a: egui::Pos2, b: egui::Pos2| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
                let (d0, d1, d2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
                (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
            };
            // The centre's small pane: a window outline with a title band.
            let pane = egui::Rect::from_center_size(c, egui::vec2(s(16.0), s(14.0)));
            let band = egui::Rect::from_min_size(pane.min, egui::vec2(s(16.0), s(3.0)));
            let (fill, outline) = if on { (CHECKED, ACCENT) } else { (WINDOW, BORDER) };
            const N: usize = 4;
            for y in 0..h {
                for x in 0..w {
                    let mut acc = [0.0f32; 4];
                    for sy in 0..N {
                        for sx in 0..N {
                            let (fx, fy) = (x as f32 + (sx as f32 + 0.5) / N as f32, y as f32 + (sy as f32 + 0.5) / N as f32);
                            let dist = sd(fx, fy, r, rad);
                            if dist > 0.0 {
                                continue;
                            }
                            let mut col = if dist > -line { outline } else { fill };
                            if let Some(t) = &tri {
                                if in_tri(t, fx, fy) {
                                    col = ACCENT;
                                }
                            } else if pane.contains(egui::pos2(fx, fy)) {
                                let inner = pane.shrink(line);
                                col = if band.contains(egui::pos2(fx, fy)) || !inner.contains(egui::pos2(fx, fy)) { ACCENT } else { WINDOW };
                            }
                            let c = [f32::from(col.r()), f32::from(col.g()), f32::from(col.b()), 255.0];
                            for k in 0..4 {
                                acc[k] += c[k];
                            }
                        }
                    }
                    let n = (N * N) as f32;
                    // Premultiplied: the samples outside the box add nothing.
                    let [r8, g8, b8, a8] = acc.map(|v| (v / n).round().clamp(0.0, 255.0) as u32);
                    px[y * w + x] = (a8 << 24) | (r8 << 16) | (g8 << 8) | b8;
                }
            }
        }
    }
    px
}

/// A message of an outside window's move loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveMsg {
    /// WM_ENTERSIZEMOVE, the window at that rect (screen pixels).
    Enter(egui::Rect),
    /// WM_MOVING, the window proposed at that rect.
    Moving(egui::Rect),
    /// WM_EXITSIZEMOVE, the window where it ended.
    Exit(egui::Rect),
}

/// What the move loop is read against: the main window's markers' scene, its client corner on the screen
/// (pixels), its pixels per point and the moved window's client size (points: the floating size of the drop).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MoveView {
    pub scene: DropScene,
    pub origin: egui::Pos2,
    pub ppp: f32,
    pub fsize: egui::Vec2,
    /// How deep the window's group was last docked.
    pub last: Option<crate::docking::LastDocked>,
}

/// What a move-loop message does: the markers' windows to show (screen pixels; empty hides them, None leaves them)
/// and the event for the main window's next pass (the dock).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MoveOut {
    pub overlay: Option<Vec<(egui::Rect, Look)>>,
    pub event: Option<Ev>,
}

/// The move loop's state machine: `state` the loop under way, `m` its message with the pointer at `pointer`
/// (screen pixels, `GetCursorPos`) and Ctrl held or not (`GetAsyncKeyState`). Once the pointer has passed the drag
/// distance the markers show over the main window, the one under the pointer hot with its preview; the loop ending
/// over a marker docks the group there (none with Ctrl, a click, or a move given up by Esc).
pub fn move_message(state: &mut Option<MoveLoop>, m: MoveMsg, pointer: egui::Pos2, ctrl: bool, view: &MoveView) -> MoveOut {
    let p = to_points(pointer, view.origin, view.ppp);
    let decide = |at: egui::Pos2| {
        let markers = view.scene.markers(Some(at));
        let hot = drop_at(&markers, at, ctrl);
        (markers, hot, view.scene.target_at(at))
    };
    match m {
        MoveMsg::Enter(rect) => {
            *state = Some(MoveLoop::enter(pointer, rect));
            MoveOut::default()
        }
        MoveMsg::Moving(rect) => {
            let reach = crate::dpi::s(crate::docking::DRAG_PX) * view.ppp;
            let Some(st) = state.as_mut() else { return MoveOut::default() };
            if !st.moving(pointer, rect, reach) {
                return MoveOut::default();
            }
            let (markers, hot, host) = decide(p);
            let preview = hot.map(|d| view.scene.preview(d, host.map(|h| h.1), crate::docking::drop_size(d, view.fsize, view.last))).unwrap_or_default();
            let list = overlay_list(&markers, hot, Some(p), &preview).into_iter().map(|(r, l)| (to_px(r, view.origin, view.ppp), l)).collect();
            MoveOut { overlay: Some(list), event: None }
        }
        MoveMsg::Exit(rect) => {
            let Some(st) = state.take() else { return MoveOut::default() };
            let event = if st.ends_a_drag(rect) {
                let (_, hot, host) = decide(p);
                hot.map(|d| Ev::Dock(d, host.map(|h| h.0)))
            } else {
                None
            };
            MoveOut { overlay: st.dragged().then(Vec::new), event }
        }
    }
}

/// An outside window's visible rect on the screen (points): its client and, above it, its title bar — not the
/// invisible resize border Windows 10 / 11 keep around the left, right and bottom inside the outer rect.
pub fn visible_rect(outer: Option<egui::Rect>, client: Option<egui::Rect>) -> Option<egui::Rect> {
    match (outer, client) {
        (Some(o), Some(c)) => Some(egui::Rect::from_min_max(egui::pos2(c.left(), o.top().min(c.top())), c.max)),
        (o, c) => c.or(o),
    }
}

/// How long the button must have seemed up (or the capture or the focus lost) before a drag ends without its
/// release: the release itself may still be on its way to the main window.
pub const DRAG_LOST_S: f64 = 0.25;

/// How far from a monitor's left, right or top edge (pixels at 100 %, grown with the main window's display scale) the
/// main window's client edge counts as touching it (#432): Windows 11 shows its edge snap preview once the pointer is
/// within about 72 px of the edge and keeps it until the pointer is back beyond about 120 px (measured on a clone,
/// Windows 11 24H2 at 100 %); the edge markers lie up to 44 px inside the client. 150 px leaves a margin over both.
pub const SNAP_MARGIN: f32 = 150.0;

/// Whether Windows' snap is left out of an outside window's drag starting now (#432): while the main window touches
/// a screen edge its edge markers lie in Windows' snap zone, and both previews would show at once. The main window
/// touches one when it is maximised, or when its client (`client`, screen pixels) has its left, right or top edge
/// within [`SNAP_MARGIN`] × `scale` of the same edge of the monitor at that edge (`monitor_at` the middle of the
/// edge: a main window across two monitors is judged at each edge by the monitor there; screen pixels; the foot has
/// no snap zone). A minimised main window shows no markers: snap stays. Windows decides whether a drag snaps when
/// the move loop starts, so this holds for the whole drag, on whichever monitor it goes; Win+arrows snap as always.
pub fn snap_off(client: egui::Rect, monitor_at: impl Fn(egui::Pos2) -> egui::Rect, maximised: bool, minimised: bool, scale: f32) -> bool {
    if minimised {
        return false;
    }
    let m = SNAP_MARGIN * scale;
    let (left, right, top) = (monitor_at(client.left_center()), monitor_at(client.right_center()), monitor_at(client.center_top()));
    maximised || (client.left() - left.left()).abs() < m || (right.right() - client.right()).abs() < m || (client.top() - top.top()).abs() < m
}

/// A caption drag (or a tab pulled out) whose pointer `p` (main window's points) has left the main window's client
/// `screen` goes outside — never from a maximised main window, which a drag cannot leave (decision 21).
pub fn leaves_main(p: egui::Pos2, screen: egui::Rect, maximised: bool) -> bool {
    !maximised && !screen.contains(p)
}

/// Disabling the outside windows while one of them is active leaves the keyboard nowhere (a disabled window takes
/// no keys): the main window, where the dialog is, is activated first.
pub fn activate_main_first(disable: bool, outside_active: bool) -> bool {
    disable && outside_active
}

/// Whether the main window is raised above the outside windows (without activation, #423): on a click in it (a
/// release without a drag, any button: a button-down that starts a drag — channels dragged onto an outside diagram
/// over the main window — raises nothing), or when a dialog (ours or a system one) comes up. An outside window is
/// made without activation over the active main window, where a click alone would not raise the main window above
/// it; a key does not raise it (the visor keys may be pressed while an outside diagram over the main window is
/// watched).
pub fn raise_main(any_outside: bool, clicked: bool, disabling: bool) -> bool {
    any_outside && (clicked || disabling)
}

/// `FV_OUTSIDE_LOG`'s file: none when unset, empty or `0` (`setx FV_OUTSIDE_LOG 0` turns it off, as the other
/// switches).
pub fn log_switch(v: Option<std::ffi::OsString>) -> Option<std::ffi::OsString> {
    v.filter(|v| !v.is_empty() && v != "0")
}

/// The key presses egui-winit turns into copy / paste events ([`crate::winkeys::key_kind`]: Ctrl+V, Ctrl+Insert,
/// Shift+Insert), counted per window since that window's last pass: each window's pass takes its own.
#[derive(Debug, Clone)]
pub struct KeyCounts<K> {
    per: Vec<(K, [u8; 3])>,
}

impl<K> Default for KeyCounts<K> {
    fn default() -> Self {
        KeyCounts { per: Vec::new() }
    }
}

impl<K: PartialEq + Copy> KeyCounts<K> {
    /// A press of `kind` in window `w`.
    pub fn note(&mut self, w: K, kind: usize) {
        let i = match self.per.iter().position(|(x, _)| *x == w) {
            Some(i) => i,
            None => {
                self.per.push((w, [0; 3]));
                self.per.len() - 1
            }
        };
        if let Some(c) = self.per[i].1.get_mut(kind) {
            *c = c.saturating_add(1);
        }
    }

    /// Window `w`'s presses since its last pass (then none).
    pub fn take(&mut self, w: K) -> [u8; 3] {
        match self.per.iter().position(|(x, _)| *x == w) {
            Some(i) => self.per.swap_remove(i).1,
            None => [0; 3],
        }
    }
}

/// An outside window's viewport: one per group, by the group's token (a group keeps its window while its own pane
/// changes, a copy heading it removed).
pub fn viewport_id(token: u64) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("fv_outside", token))
}

/// The title of an outside window showing `front`: the diagram's name ([`super::pane_name`], a copy's with its
/// number, decision 14). The system's title bar cuts a long one itself; a title fitted by us would keep the copy's
/// number ([`super::dock_ui::fit_pane_name`]).
pub fn window_title(front: PaneId) -> String {
    super::pane_name(front)
}

/// One outside window's per-frame lists as its last pass drew them, in its own points, and its client's corner on
/// the screen (points): a press in the main window never matches them. The channel drop onto an outside diagram
/// (unit outside-drag) reads `drop_targets` here with the screen pointer.
#[derive(Debug, Clone, Default)]
pub struct WinLists {
    pub head: Option<PaneId>,
    pub client: Option<egui::Rect>,
    /// The window's outer rect on the screen (points): over it nothing of the main window takes a drop.
    pub outer: Option<egui::Rect>,
    pub canvas: Vec<(PaneId, egui::Rect)>,
    pub grid: Vec<(PaneId, egui::Rect)>,
    pub drop_targets: Vec<(PaneId, egui::Rect)>,
    pub tabs: Vec<(PaneId, egui::Rect)>,
    pub drag_cursor: Option<egui::CursorIcon>,
}

/// An outside group as last shown: its window's token, its own pane and its panes.
#[derive(Debug, Clone)]
struct Group {
    token: u64,
    head: PaneId,
    members: Vec<PaneId>,
}

/// Tests: stand-ins for real outside windows, each group's passes run in a context of its own with the events
/// and the window information given, nested in the main window's pass as a native window's are.
#[cfg(test)]
#[derive(Default)]
pub struct StandIn {
    pub windows: Vec<(PaneId, egui::Context, Vec<egui::Event>, egui::ViewportInfo)>,
    /// The main window's information, as the windows' passes see it.
    pub main: egui::ViewportInfo,
}

/// The program's state of its outside windows.
#[derive(Default)]
pub struct Outside {
    /// A window could not be made: outside windows are off for the run.
    pub failed: bool,
    /// Tests: outside windows "made" where viewports are embedded (the embedded fallback draws them).
    #[cfg(test)]
    pub forced: bool,
    #[cfg(test)]
    pub child: Option<StandIn>,
    /// Tests: the stand-in windows' noted presses.
    #[cfg(test)]
    pub test_keys: KeyCounts<PaneId>,
    /// The group whose outside window's pass runs now (its own pane); None in the main window's pass.
    pub drawing: Option<PaneId>,
    /// The groups shown in real outside windows in this pass, and in the last.
    shown: Vec<PaneId>,
    shown_before: Vec<PaneId>,
    /// The outside groups and their windows' tokens; the tokens given out so far.
    groups: Vec<Group>,
    tokens: u64,
    /// Each group's window as made (by token): the builder's snapshot at creation, only its title kept current (a
    /// changed builder would recreate the window or fight the system's move).
    builders: Vec<(u64, egui::ViewportBuilder)>,
    /// Events for the next pass (the subclass's go through [`win::take_events`]).
    queued: Vec<(PaneId, Ev)>,
    /// Each outside window's lists as last drawn.
    pub lists: Vec<WinLists>,
    /// A diagram menu's dismissing press is being swallowed in this outside window.
    eat_in: Option<PaneId>,
    /// The outside windows are disabled (a dialog of ours or a system dialog is up, decision 10).
    disabled: bool,
    /// Outside windows were made in the last pass (a first outside window opens over its docked rect).
    on: bool,
    /// The first pass has been: a group restored floating has docked (decision 19).
    started: bool,
    /// The group a caption drag took outside while the button is still held: its window follows the pointer.
    pub drag_out: Option<PaneId>,
    /// The group a drag began floating and its recent floating rect before (given back when the drag ends where it
    /// began: the drag's own rect is no place the group was).
    drag_from: Option<(PaneId, Option<egui::Rect>)>,
    /// The markers' scene as the last main-window pass laid it out (an outside window's move loop reads it).
    scene: DropScene,
    /// Tests: the markers' windows as last shown by the drag (the main window's points).
    #[cfg(test)]
    pub overlay: Vec<(egui::Rect, Look)>,
    /// Tests: the outside window under the pointer (Windows' hit test), by its group's own pane.
    #[cfg(test)]
    pub under: Option<PaneId>,
    /// Tests: the mouse as Windows has it says the drag is over (the button up, the capture gone).
    #[cfg(test)]
    pub input_lost: bool,
    /// Since when a drag's input has seemed lost ([`DRAG_LOST_S`]).
    lost_since: Option<f64>,
    /// How many times the main window was raised above the outside windows ([`raise_main`]).
    pub raised: u32,
    /// The groups whose windows are to come forward at their next pass ([`Outside::bring_forward`]).
    raise: Vec<PaneId>,
    /// Tests: the groups whose windows came forward, in order.
    #[cfg(test)]
    pub brought: Vec<PaneId>,
    /// The visor keys pressed in the outside windows in this pass, each with its modifiers: the active record's
    /// view takes them later in the pass as its own (decision 8, [`crate::lanes::visor_key_presses`]).
    pub visor_keys: Vec<(egui::Key, egui::Modifiers)>,
}

impl Outside {
    /// Queue `ev` for group `head`'s window (applied by the next pass).
    pub fn push(&mut self, head: PaneId, ev: Ev) {
        self.queued.push((head, ev));
    }

    /// The group of the outside window `unit`'s group shows in this pass, if it does.
    fn window_of(&self, docks: &crate::docking::Docks, unit: PaneId) -> Option<PaneId> {
        if !docks.ids().any(|u| u == unit) {
            return None;
        }
        let head = docks.host(unit);
        self.shown.contains(&head).then_some(head)
    }

    /// Group `head`'s window token: its own, or that of the group its panes were in (a copy heading it removed,
    /// the group handed to another pane), or a new one.
    fn claim(&mut self, head: PaneId, members: &[PaneId], claimed: &[u64]) -> u64 {
        let found = self.groups.iter().position(|g| g.head == head && !claimed.contains(&g.token)).or_else(|| self.groups.iter().position(|g| !claimed.contains(&g.token) && g.members.iter().any(|m| members.contains(m))));
        match found {
            Some(i) => {
                (self.groups[i].head, self.groups[i].members) = (head, members.to_vec());
                self.groups[i].token
            }
            None => {
                self.tokens += 1;
                self.groups.push(Group { token: self.tokens, head, members: members.to_vec() });
                self.tokens
            }
        }
    }

    fn token_of(&self, head: PaneId) -> Option<u64> {
        self.groups.iter().find(|g| g.head == head).map(|g| g.token)
    }

    fn head_of(&self, token: u64) -> Option<PaneId> {
        self.groups.iter().find(|g| g.token == token).map(|g| g.head)
    }

    /// A diagram was added to group `head` (#434): when the group lives in an outside window, that window comes
    /// forward at its next pass — restored if it is minimised and put above the main window, without taking the
    /// focus — so the new diagram is seen. A group docked, floating or auto-hidden in the main window needs nothing
    /// (an auto-hidden one slides out by itself).
    pub(crate) fn bring_forward(&mut self, head: PaneId, place: Place) {
        if place == Place::Outside && !self.raise.contains(&head) {
            self.raise.push(head);
        }
    }

    /// Diagram `gone` has closed and its type's later diagrams moved down one number (#426): every pane named here
    /// follows its diagram, so each window keeps its own group (its token, its place on the screen). A group that
    /// `gone` headed is named by another of its panes; a group of `gone` alone goes, and its window with it.
    pub(crate) fn renumber(&mut self, gone: PaneId) {
        let f = |p: PaneId| p.renumbered(gone);
        let list = |v: &mut Vec<PaneId>| *v = v.iter().filter_map(|&p| f(p)).collect();
        let rects = |v: &mut Vec<(PaneId, egui::Rect)>| *v = v.iter().filter_map(|&(p, r)| f(p).map(|q| (q, r))).collect();
        for g in &mut self.groups {
            g.members = g.members.iter().filter_map(|&p| f(p)).collect();
            g.head = f(g.head).or_else(|| g.members.first().copied()).unwrap_or(g.head);
        }
        self.groups.retain(|g| !g.members.is_empty());
        list(&mut self.shown);
        list(&mut self.shown_before);
        list(&mut self.raise);
        self.queued = self.queued.iter().filter_map(|(p, ev)| f(*p).map(|q| (q, ev.renumbered(gone)))).collect();
        for l in &mut self.lists {
            l.head = l.head.and_then(f);
            rects(&mut l.canvas);
            rects(&mut l.grid);
            rects(&mut l.drop_targets);
            rects(&mut l.tabs);
        }
        self.lists.retain(|l| l.head.is_some());
        rects(&mut self.scene.targets);
        self.drawing = self.drawing.and_then(f);
        self.eat_in = self.eat_in.and_then(f);
        self.drag_out = self.drag_out.and_then(f);
        self.drag_from = self.drag_from.and_then(|(p, r)| f(p).map(|q| (q, r)));
        #[cfg(test)]
        {
            self.under = self.under.and_then(f);
            self.test_keys.per = self.test_keys.per.iter().filter_map(|&(p, k)| f(p).map(|q| (q, k))).collect();
            if let Some(c) = self.child.as_mut() {
                for w in &mut c.windows {
                    w.0 = f(w.0).unwrap_or(w.0);
                }
            }
        }
    }
}

impl App {
    /// Outside windows are made: on Windows, with a native main window, unless one failed to be made this run.
    fn outside_available(&self, ctx: &egui::Context) -> bool {
        if self.outside.failed {
            return false;
        }
        #[cfg(test)]
        if self.outside.forced {
            return true;
        }
        cfg!(windows) && !ctx.embed_viewports() && win::main_known()
    }

    /// The start of the main window's pass, before the groups are laid out: the outside windows' events; a click
    /// raises the main window above the windows shown so far (one this click makes comes above it, #423).
    pub(super) fn outside_begin_pass(&mut self, ctx: &egui::Context) {
        self.outside.shown_before = std::mem::take(&mut self.outside.shown);
        self.outside.visor_keys.clear();
        if raise_main(!self.outside.shown_before.is_empty(), ctx.input(|i| i.pointer.any_click()), false) {
            self.outside_raise_main();
        }
        self.outside_events(ctx);
        self.outside_stress(ctx);
    }

    /// `FV_OUTSIDE_STRESS=n` (a clone's check of window recreation): every sixth pass the vector group goes out or
    /// back, n times each way, then, outside, its diagrams are hidden and shown n times by the pane toggle command
    /// (`TogglePane`, kept for this and the tests; the ribbon's buttons are `DiagramButton`),
    /// the language switched each time (the title follows by command, nothing recreates). The process's handles,
    /// USER / GDI objects and private bytes are logged before and after.
    fn outside_stress(&mut self, ctx: &egui::Context) {
        let Some(n) = win::stress() else { return };
        if self.chrome.splash_until.is_some() {
            return;
        }
        win::set_ctx(ctx);
        let Some(k) = win::stress_step(4 * n + 1) else { return };
        ctx.request_repaint();
        if k == 0 {
            win::log(&format!("stress: before: {}", win::resources()));
        }
        let head = self.dock.docks.host(PaneId::VECTOR);
        if k <= 2 * n {
            if self.dock.docks[head].place == Place::Docked {
                self.dock_leave(head);
            }
            self.dock.docks[head].double_click(Self::float_origin(ctx));
        } else {
            self.dispatch(Command::TogglePane(crate::app::Pane::Vector));
            self.dispatch(Command::TogglePane(crate::app::Pane::Circle));
            let lang = if crate::i18n::language() == "uk" { "en" } else { "uk" };
            crate::i18n::set_language(lang);
        }
        if k + 1 == 2 * n || k == 4 * n {
            win::log(&format!("stress: step {k} of {}, vector group {:?}", 4 * n, self.dock.docks[head].place));
        }
        if k == 4 * n {
            win::log(&format!("stress: after: {}", win::resources()));
        }
    }

    /// Before the floating groups are drawn: a group that floats goes outside where outside windows are made
    /// (decision 3) and back inside where they are not (the fallback). A group being dragged in the window stays a
    /// float while the drag lasts (it goes outside when the pointer leaves the main window, `outside_drag_out`, and
    /// back where it was when it ends inside on no marker, `outside_drag_ended`). In the first pass a group restored floating docks where outside windows are made:
    /// nothing outside is remembered (decision 19; an old workspace or one stored after a failed creation).
    pub(super) fn outside_places(&mut self, ctx: &egui::Context) {
        let on = self.outside_available(ctx);
        let first = !std::mem::replace(&mut self.outside.started, true);
        self.outside.on = on;
        let dragged = self.dock.drag.map(|d| d.0);
        for u in self.dock.docks.ids().collect::<Vec<_>>() {
            let d = &mut self.dock.docks[u];
            match d.place {
                Place::Floating if on && first => d.place = Place::Docked,
                Place::Floating if on && dragged != Some(u) => d.place = Place::Outside,
                Place::Outside if !on => d.place = Place::Floating,
                _ => {}
            }
        }
    }

    /// Where a docked group (or a tab of it) goes outside the first time, with no recent floating rect: the window's
    /// client from where the pane was under its caption, its frame around, at the first size of a diagram's window
    /// ([`crate::diagwin::first_window`]; in the main window's points, the window's outer corner from the main client's).
    /// None where outside windows are not made, or with a recent rect (kept).
    pub(super) fn outside_first_rect(&self, ctx: &egui::Context, group: PaneId, pane: PaneId) -> Option<egui::Rect> {
        if !self.outside.on || self.dock.docks[pane].float_rect.is_some() {
            return None;
        }
        let r = self.geo.dock_rects.at(group)?;
        let inset = win::frame_insets() / self.geo.ppp.max(0.01);
        let corner = r.min + egui::vec2(0.0, crate::docking::pane_caption_h()) - inset;
        Some(self.outside_first_window(ctx, corner, inset))
    }

    fn outside_first_window(&self, ctx: &egui::Context, corner: egui::Pos2, inset: egui::Vec2) -> egui::Rect {
        crate::diagwin::first_window(corner, crate::popmenu::work_area(ctx, corner), inset)
    }

    /// The outside windows' visible rects ([`visible_rect`]) in the main window's points (this pass's main window):
    /// the main window's pointer over one of them is over that window, not over what of the main window lies under
    /// it. None in an outside window's own pass.
    pub fn outside_cover(&self, ctx: &egui::Context) -> Vec<egui::Rect> {
        let Some(main) = ctx.input(|i| i.viewport().inner_rect) else { return Vec::new() };
        if self.outside.drawing.is_some() {
            return Vec::new();
        }
        self.outside.lists.iter().filter_map(|l| visible_rect(l.outer, l.client)).map(|r| r.translate(-main.min.to_vec2())).collect()
    }

    /// The outside window under the pointer, by its group's own pane: the one Windows' hit test finds (the top one
    /// where windows overlap, none where another program's or the main window is on top). Tests: the stand-in
    /// named by `Outside::under`.
    fn outside_under(&self) -> Option<PaneId> {
        #[cfg(test)]
        return self.outside.under;
        #[cfg(not(test))]
        win::window_under_pointer().and_then(|t| self.outside.head_of(t))
    }

    /// The main window's pointer `p` lies over an outside window (a lane or a docked diagram under it takes no
    /// channel drop).
    pub fn over_outside(&self, ctx: &egui::Context, p: egui::Pos2) -> bool {
        self.outside_cover(ctx).iter().any(|r| r.contains(p))
    }

    /// Decision 9: channels dragged from the oscillogram (the main window holds the mouse) over an outside window,
    /// the pointer read in screen points: its diagram under the pointer takes them at the release as a docked one
    /// does, and the drag's cursor says so meanwhile.
    pub(super) fn outside_channel_drop(&mut self, ctx: &egui::Context) {
        if egui::DragAndDrop::payload::<crate::lanes::ChanDrag>(ctx).is_none() {
            return;
        }
        let (Some(main), Some(p), released) = ctx.input(|i| (i.viewport().inner_rect, i.pointer.latest_pos(), i.pointer.primary_released())) else { return };
        let at = main.min + p.to_vec2();
        // The window under the pointer (overlapping outside windows: the top one), not the first in drawing order.
        let Some(head) = self.outside_under() else { return };
        let Some(l) = self.outside.lists.iter().find(|l| l.head == Some(head)) else { return };
        let Some(client) = l.client else { return };
        let Some(pane) = l.drop_targets.iter().rev().find(|(_, r)| r.translate(client.min.to_vec2()).contains(at)).map(|x| x.0) else { return };
        let Some(drag) = egui::DragAndDrop::payload::<crate::lanes::ChanDrag>(ctx) else { return };
        // Another record's channel numbers mean nothing here (#74).
        let mine = drag.has_channels() && self.active_doc().is_some_and(|d| d.serial == drag.doc);
        self.drag_cursor = Some(if mine { crate::lanes::MOVE_DROP_CURSOR } else { egui::CursorIcon::NoDrop });
        if !released || !mine || self.slots.modal_up {
            return;
        }
        if let Some(drag) = egui::DragAndDrop::take_payload::<crate::lanes::ChanDrag>(ctx) {
            win::log(&format!("channels dropped on {pane:?} outside"));
            self.drop_channels(&drag.keys(), pane);
        }
    }

    /// The markers' scene of this pass, `moving` (the dragged group) left out of the docked targets.
    pub(crate) fn drop_scene(&self, ctx: &egui::Context, moving: Option<PaneId>) -> DropScene {
        let targets: Vec<(PaneId, egui::Rect)> = self.dock.docks.ids().filter(|&t| Some(t) != moving && self.dock.docks[t].place == Place::Docked).filter_map(|t| self.geo.dock_rects.at(t).map(|r| (t, r))).collect();
        let ungrown = targets
            .iter()
            .filter_map(|&(t, r)| {
                let by = self.geo.grown.at(t).filter(|g| g.now > 0.0)?.now;
                // It grew towards the documents.
                Some((t, if self.dock.docks.edge(t) == crate::docking::Edge::Left { r.with_max_x(r.right() - by) } else { r.with_min_x(r.left() + by) }))
            })
            .collect();
        let last = self.outside.shown.iter().filter_map(|&h| Some((self.outside.token_of(h)?, self.dock.docks[h].last_docked?))).collect();
        DropScene { frame: ctx.screen_rect().expand(8.0), client: self.geo.dock_client, docs: ctx.available_rect(), targets, ungrown, last }
    }

    /// After the groups are laid out: the markers' scene kept for the outside windows' move loops (read by their
    /// subclass, and when their dock is applied); the markers a drag showed are taken down once it is over.
    pub(super) fn outside_publish(&mut self, ctx: &egui::Context) {
        self.outside.scene = self.drop_scene(ctx, None);
        if !self.outside.shown.is_empty() {
            win::publish(&self.outside.scene, ctx.pixels_per_point());
        }
        if self.dock.drag.is_none() {
            (self.outside.drag_out, self.outside.drag_from, self.outside.lost_since) = (None, None, None);
            win::overlay_from_drag_off();
        }
    }

    /// A caption drag (where outside windows are made) whose button egui still holds must end anyway: a dialog of
    /// ours or a system dialog came up, or — for [`DRAG_LOST_S`] — the main window lost the focus (Alt+Tab, another
    /// program in front), or Windows has the button up or the capture elsewhere (released over another program's
    /// window). Without this the markers' topmost windows would stay over other programs, and an outside window
    /// would follow the pointer with no button held.
    pub(super) fn outside_drag_lost(&mut self, ctx: &egui::Context) -> bool {
        if !self.outside.on || self.dock.drag_hold {
            return false;
        }
        if self.slots.modal_up || self.slots.sysdlg.is_some() {
            return true;
        }
        let focus = ctx.input(|i| i.viewport().focused == Some(false));
        #[cfg(test)]
        let input = self.outside.input_lost;
        #[cfg(not(test))]
        let input = win::drag_input_lost();
        if !(focus || input) {
            self.outside.lost_since = None;
            return false;
        }
        let now = ctx.input(|i| i.time);
        let since = *self.outside.lost_since.get_or_insert(now);
        ctx.request_repaint();
        now - since >= DRAG_LOST_S
    }

    /// The drag of `unit` ends as a release on no marker though egui still holds the button
    /// ([`App::outside_drag_lost`]): the group goes where such a release takes it, the markers go, its window no
    /// longer follows the pointer. (egui's stale button starts no new drag: the caption it was pressed on went when
    /// the group came off, and egui forgets a press whose widget is gone — the test checks it.)
    pub(super) fn outside_drag_abort(&mut self, ctx: &egui::Context, unit: PaneId) {
        win::log(&format!("drag of {unit:?} ended without its release"));
        self.outside_drag_ended(unit);
        self.outside_markers(ctx, &[], None, None, &[]);
        (self.dock.drag, self.outside.lost_since) = (None, None);
    }

    /// A caption drag (or a pulled-out tab) of group `unit`, floating in the main window while the button is held:
    /// when the pointer `pos` leaves the main window's client the group goes outside with the pointer `grab` from
    /// its window's corner (the main window keeps the mouse capture winit took at the press: its passes go on
    /// reading the pointer, and the button-up ends the drag). Where outside windows are not made, or the main
    /// window is maximised (decision 21), it stays a float in the window.
    pub(super) fn outside_drag_out(&mut self, ctx: &egui::Context, unit: PaneId, grab: egui::Vec2, pos: Option<egui::Pos2>) {
        if !self.outside.on || self.dock.docks[unit].place != Place::Floating {
            return;
        }
        let Some(p) = pos else { return };
        let maximised = ctx.input(|i| i.viewport().maximized == Some(true));
        if !leaves_main(p, ctx.screen_rect(), maximised) {
            return;
        }
        // Out for the first time (no recent floating rect before this drag): the first size of a diagram's window, its
        // corner still under the pointer.
        let first = self.outside.drag_from.is_some_and(|(u, before)| u == unit && before.is_none());
        let size = if first {
            let inset = win::frame_insets() / self.geo.ppp.max(0.01);
            self.outside_first_window(ctx, p - grab, inset).size()
        } else {
            self.dock.docks[unit].float_rect.map_or(self.dock.docks[unit].create_size(), |r| r.size())
        };
        let d = &mut self.dock.docks[unit];
        d.float_rect = Some(egui::Rect::from_min_size(p - grab, size));
        d.place = Place::Outside;
        self.outside.drag_out = Some(unit);
        win::log(&format!("drag out {unit:?} at {p:?}"));
    }

    /// While the button is held, the window a drag took outside follows the pointer: its corner at the screen
    /// pointer (`GetCursorPos`, not egui's converted points) less the grab (#156, mixed display scales).
    pub(super) fn outside_follow(&mut self, ctx: &egui::Context, unit: PaneId, grab: egui::Vec2) {
        if self.outside.drag_out != Some(unit) || self.dock.docks[unit].place != Place::Outside {
            return;
        }
        if let Some(t) = self.outside.token_of(unit) {
            win::follow(t, grab * ctx.pixels_per_point());
        }
    }

    /// A drag of group `unit` floated it (a caption drag past the drag distance, a tab pulled out); `before` its
    /// recent floating rect until then.
    pub(super) fn outside_drag_began(&mut self, unit: PaneId, before: Option<egui::Rect>) {
        self.outside.drag_from = Some((unit, before));
    }

    /// A drag released over no marker: where outside windows are made, a group that never left the main window
    /// is back where it was (docked, or a tab of its group: its place there is kept while it floats), with the
    /// recent floating rect it had (a later double click opens its window there, or over its docked rect); one
    /// that left it stays an outside window. Elsewhere it floats where it was dropped.
    pub(super) fn outside_drag_ended(&mut self, unit: PaneId) {
        self.outside.drag_out = None;
        let from = self.outside.drag_from.take();
        if self.outside.on && self.dock.docks[unit].place == Place::Floating {
            self.dock.docks[unit].place = Place::Docked;
            if let Some((u, before)) = from.filter(|f| f.0 == unit) {
                self.dock.docks[u].float_rect = before;
            }
        }
    }

    /// The size a drop of group `unit` docks it at ([`crate::docking::dock_extent`]): its floating window's, but as deep as
    /// it was last docked ([`crate::docking::drop_size`]).
    pub(super) fn outside_drop_size(&self, unit: PaneId, drop: Drop) -> egui::Vec2 {
        let d = &self.dock.docks[unit];
        crate::docking::drop_size(drop, d.float_rect.map_or(d.create_size(), |r| r.size()), d.last_docked)
    }

    /// The markers of a drag that took its group outside, over the main window, in windows of their own above the
    /// dragged one (none: taken down).
    pub(super) fn outside_markers(&mut self, ctx: &egui::Context, markers: &[(egui::Rect, Drop)], hot: Option<Drop>, pos: Option<egui::Pos2>, preview: &[egui::Rect]) {
        let list = overlay_list(markers, hot, pos, preview);
        win::overlay_from_drag(&list, ctx.pixels_per_point());
        #[cfg(test)]
        {
            self.outside.overlay = list;
        }
    }

    /// The queued events of the outside windows. While a dialog is up they stay where they are (decision 10: they
    /// are disabled then; an event already queued is dropped).
    pub fn outside_events(&mut self, ctx: &egui::Context) {
        let mut evs = std::mem::take(&mut self.outside.queued);
        evs.extend(win::take_events().into_iter().filter_map(|(t, ev)| self.outside.head_of(t).map(|h| (h, ev))));
        for (head, ev) in evs {
            win::log(&format!("event {head:?} {ev:?} modal={}", self.slots.modal_up));
            // The only event meant for while a dialog is up (#433).
            if ev == Ev::Attention {
                crate::dialogs::call_attention(ctx);
                continue;
            }
            if self.slots.modal_up || !self.dock.docks.ids().any(|u| u == head) || self.dock.docks[head].place != Place::Outside {
                continue;
            }
            match ev {
                Ev::DockBack => self.dock.docks[head].double_click(egui::Pos2::ZERO),
                // The docked ✕'s command (`caption_acts`): the front diagram closes (#426).
                Ev::Close => {
                    let Some(front) = self.panes.front(self.dock.docks.members(head)) else { continue };
                    self.close_diagram(ctx, front);
                }
                // Dragged back by its title bar onto a marker: docked there as an in-window drag's drop (a target no
                // longer docked: it stays outside).
                Ev::Dock(d, target) => {
                    let target = target.filter(|&t| t != head && self.dock.docks.ids().any(|u| u == t) && self.dock.docks[t].place == Place::Docked);
                    let host = target.and_then(|t| self.outside.scene.targets.iter().find(|x| x.0 == t).map(|x| x.1));
                    let fsize = self.outside_drop_size(head, d);
                    let area = self.outside.scene.area(d, host);
                    let front = self.panes.front(self.dock.docks.members(head));
                    self.dock.docks.drop_on(head, d, target, crate::docking::dock_extent(d, fsize, area));
                    if let (Drop::Tab, Some(p), Place::Docked) = (d, front, self.dock.docks[head].place) {
                        self.dispatch(Command::ActivatePane(p));
                    }
                    ctx.request_repaint();
                }
                Ev::Attention => {}
            }
        }
    }

    /// The window builder of group `head` at its creation: its recent floating rect placed from the main window's
    /// client corner (the outer corner there, the client that large), not activated; a full window (#423): its own
    /// taskbar button with the program's icon, minimise and maximise buttons.
    fn outside_builder(&self, ctx: &egui::Context, head: PaneId, title: String) -> egui::ViewportBuilder {
        let r = self.dock.docks[head].float_at(Self::float_origin(ctx));
        let corner = ctx.input(|i| i.viewport().inner_rect).map_or(egui::Pos2::ZERO, |c| c.min);
        let least = egui::vec2(crate::dpi::s(200.0), crate::dpi::s(150.0));
        egui::ViewportBuilder::default()
            .with_title(title)
            .with_position(corner + r.min.to_vec2())
            .with_inner_size(r.size().max(least))
            .with_min_inner_size(least)
            .with_icon(crate::app_icon())
            .with_active(false)
    }

    /// An outside group: its window shown for this pass (made in the first). Embedded (no native windows: the
    /// software runner, tests) it is drawn as an in-window float; a window that cannot be made switches outside
    /// windows off for the run and the group floats in the window in this same pass.
    pub(super) fn outside_unit(&mut self, ctx: &egui::Context, v: DockView) {
        let head = v.unit;
        let members: Vec<PaneId> = self.dock.docks.members(head).collect();
        let claimed: Vec<u64> = self.outside.shown.iter().filter_map(|h| self.outside.token_of(*h)).collect();
        let token = self.outside.claim(head, &members, &claimed);
        let id = viewport_id(token);
        let title = window_title(v.front);
        let builder = match self.outside.builders.iter_mut().find(|(t, _)| *t == token) {
            Some((_, b)) => {
                // The title follows the front pane (egui sends it as a title command; nothing recreates).
                if b.title.as_deref() != Some(title.as_str()) {
                    b.title = Some(title);
                }
                b.clone()
            }
            None => {
                let b = self.outside_builder(ctx, head, title);
                self.outside.builders.push((token, b.clone()));
                b
            }
        };
        let raise = self.outside.raise.iter().position(|&h| h == head).map(|i| self.outside.raise.remove(i)).is_some();
        #[cfg(test)]
        if self.outside.child.is_some() {
            self.stand_in_pass(ctx, v, id, &builder);
            if raise {
                self.outside.brought.push(head);
            }
            return;
        }
        win::set_ctx(ctx);
        let creating = !ctx.embed_viewports() && !win::known(token);
        let before = creating.then(win::top_levels);
        let mut class = None;
        let t0 = win::now_ms();
        let shown = {
            let mut show = || {
                ctx.show_viewport_immediate(id, builder.clone(), |cctx, c| {
                    win::entered();
                    class = Some(c);
                    if c != egui::ViewportClass::Embedded {
                        self.outside.shown.push(head);
                        self.outside_pass(cctx, v.clone());
                    }
                })
            };
            if creating {
                win::guarded(&mut show)
            } else {
                show();
                true
            }
        };
        win::child_time(win::now_ms() - t0);
        if !shown {
            win::log(&format!("creation failed for {head:?}: outside windows off, the group floats in the window"));
            win::watch_after_failure();
            // eframe tries the window again after this pass and shows it, unowned, for a frame (a Close sent to it
            // is dropped: it has no window yet when the pass's commands are applied — seen on a clone). Tried again
            // here instead, its window (if made now) is hidden at once; the next pass does not show the viewport,
            // and eframe removes it.
            let before = win::top_levels();
            let _ = win::guarded(&mut || ctx.show_viewport_immediate(id, builder.clone(), |_, _| win::entered()));
            win::hide_new(&before);
            self.outside.failed = true;
            self.outside.shown.retain(|h| *h != head);
            self.outside.builders.clear();
            self.dock.docks[head].place = Place::Floating;
            self.floating_unit(ctx, v);
            return;
        }
        match class {
            Some(egui::ViewportClass::Embedded) | None => {
                self.outside.builders.retain(|(t, _)| *t != token);
                self.floating_unit(ctx, v);
            }
            Some(_) => {
                if let Some(before) = before {
                    win::adopt(token, &before);
                }
                if raise {
                    win::bring_forward(token);
                }
            }
        }
    }

    /// Tests: group `v`'s pass in its stand-in window's context (made at its first pass), with the events and the
    /// window information given for it.
    #[cfg(test)]
    fn stand_in_pass(&mut self, ctx: &egui::Context, v: DockView, id: egui::ViewportId, builder: &egui::ViewportBuilder) {
        let head = v.unit;
        let Some(s) = self.outside.child.as_mut() else { return };
        if !s.windows.iter().any(|w| w.0 == head) {
            s.windows.push((head, egui::Context::default(), Vec::new(), egui::ViewportInfo::default()));
        }
        let main = s.main.clone();
        let w = s.windows.iter_mut().find(|w| w.0 == head).expect("just made");
        let (c, events) = (w.1.clone(), std::mem::take(&mut w.2));
        let info = w.3.clone();
        w.3.events.clear();
        let size = info.inner_rect.map_or(builder.inner_size.unwrap_or(egui::vec2(500.0, 500.0)), |r| r.size());
        let mut raw = egui::RawInput { viewport_id: id, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(ctx.input(|i| i.time)), events, ..Default::default() };
        raw.viewports.insert(id, info);
        raw.viewports.insert(egui::ViewportId::ROOT, main);
        self.outside.shown.push(head);
        let _ = c.run(raw, |c| self.outside_pass(c, v.clone()));
    }

    /// The presses noted for group `head`'s window since its last pass.
    fn outside_keys(&mut self, head: PaneId) -> [u8; 3] {
        #[cfg(test)]
        if self.outside.child.is_some() {
            return self.outside.test_keys.take(head);
        }
        self.outside.token_of(head).map_or([0; 3], win::take_keys)
    }

    /// One pass of group `v`'s outside window, in its own context: the window's place read back, the program's
    /// keys on its input (decision 8), the group's body, the menus opened in it (decision 7) and the copy focus a
    /// press in it gives. Its per-frame lists are its own: the main window's are put aside meanwhile.
    fn outside_pass(&mut self, cctx: &egui::Context, v: DockView) {
        let head = v.unit;
        // The ✕ and Alt+F4 reach the subclass first; a close request that still arrives is the same.
        if cctx.input(|i| i.viewport().close_requested()) {
            cctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.outside.push(head, Ev::Close);
        }
        // Where the system moved or sized it, in the main window's points from its client corner (not while the
        // main window is minimised: its corner is off the screen then; nor while the window itself is minimised or
        // maximised, #423: its restored place is the one kept).
        let (outer, inner, main, main_min, focused, aside) = cctx.input(|i| {
            let m = i.raw.viewports.get(&egui::ViewportId::ROOT);
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, m.and_then(|m| m.inner_rect), m.and_then(|m| m.minimized), v.focused, v.minimized == Some(true) || v.maximized == Some(true))
        });
        if let (Some(o), Some(n), Some(m), false, false) = (outer, inner, main, main_min.unwrap_or(false), aside) {
            self.dock.docks[head].float_rect = Some(egui::Rect::from_min_size(o.min - m.min.to_vec2(), n.size()));
        }
        // A click or a key acts after the pass that drew it: one more pass shows the state it left.
        if cctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { .. } | egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Paste(_)))) {
            cctx.request_repaint();
        }
        // The window's own key corrections (the main window's `winkeys::filter`, on this window's own presses),
        // handed straight to its shortcuts (egui's data is shared by every window).
        let counts = self.outside_keys(head);
        let edit = cctx.wants_keyboard_input();
        let kept = cctx.input_mut(|i| crate::winkeys::correct(&mut i.events, counts, edit));
        self.record_keys(cctx, !self.slots.modal_up && self.print.preview.is_none());
        if !self.slots.modal_up && self.print.preview.is_none() {
            self.handle_keys_with(cctx, kept);
            // The visor keys go to the active record's view, as if it had the focus (decision 8): not while a text
            // field or a circle / differential property grid has it.
            if !edit && !matches!(self.chrome.copy_focus, crate::app::CopyFocus::Grid(_)) {
                self.outside.visor_keys.extend(crate::lanes::visor_key_presses(cctx));
            }
        }
        let root_lists = self.take_lists();
        self.outside.drawing = Some(head);
        let pal = crate::theme::palette();
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.window)).show(cctx, |ui| {
            self.unit_body(ui, v.clone());
        });
        // A menu of this window closes when the window loses the focus (a press in the main window or elsewhere).
        if focused == Some(false) {
            self.outside_close_menus(&[head]);
        }
        self.pane_menu_frame(cctx);
        if self.outside_diag_menu_here() {
            self.diagram_popup(cctx);
            if self.diag.menu_eat {
                self.outside.eat_in = Some(head);
            } else if self.outside.eat_in == Some(head) {
                self.outside.eat_in = None;
            }
        }
        self.outside_copy_focus(cctx, &v);
        if win::logging() {
            let evs: Vec<String> = cctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::PointerButton { button, pressed, .. } => Some(format!("{button:?}{}", if *pressed { "+" } else { "-" })),
                        egui::Event::Key { key, pressed: true, .. } => Some(format!("{key:?}")),
                        egui::Event::Copy => Some("Copy".into()),
                        egui::Event::Paste(_) => Some("Paste".into()),
                        _ => None,
                    })
                    .collect()
            });
            if !evs.is_empty() {
                win::log(&format!("pass {head:?}: {evs:?} focused={focused:?} menu={:?} pane_menu={:?} focus={:?}", self.diag.menu.map(|m| m.pane), self.dock.pane_menu.map(|m| m.0), self.chrome.copy_focus));
            }
        }
        self.outside.drawing = None;
        let mut mine = self.take_lists();
        self.put_lists(root_lists);
        (mine.head, mine.client, mine.outer) = (Some(head), inner, outer);
        // Copy's picture of a focused diagram takes its window's size as last drawn.
        for &(p, r) in &mine.canvas {
            match self.geo.canvas_memo.iter_mut().find(|(q, _)| *q == p) {
                Some(m) => m.1 = r,
                None => self.geo.canvas_memo.push((p, r)),
            }
        }
        self.outside.lists.retain(|l| l.head != Some(head));
        self.outside.lists.push(mine);
    }

    /// The pane menu, the diagram menu and the lists of blocks of the windows of groups `heads` close.
    fn outside_close_menus(&mut self, heads: &[PaneId]) {
        let in_group = |app: &App, p: PaneId| app.dock.docks.ids().any(|u| u == p) && heads.contains(&app.dock.docks.host(p));
        if self.dock.pane_menu.is_some_and(|m| in_group(self, m.0)) {
            self.dock.pane_menu = None;
        }
        if self.diag.menu.is_some_and(|m| in_group(self, m.pane)) {
            self.diag.menu = None;
        }
        for p in self.dock.docks.ids().filter(|&p| in_group(self, p)).collect::<Vec<_>>() {
            self.insts[p].block_list = None;
        }
    }

    /// A press in an outside window: on a diagram's window that diagram takes the copy focus, on a property grid
    /// its pane; elsewhere (the tab strip, a toolbar) it stays where it is, as in a floating window. A menu or a
    /// combo box's list takes none.
    fn outside_copy_focus(&mut self, cctx: &egui::Context, v: &DockView) {
        if self.slots.modal_up {
            return;
        }
        let Some(p) = cctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None }) else { return };
        if cctx.layer_id_at(p).is_some_and(|l| l.order >= egui::Order::Foreground) {
            return;
        }
        if let Some(&(pane, _)) = self.geo.pane_canvas.iter().rev().find(|(_, r)| r.contains(p)) {
            self.chrome.copy_focus = crate::app::CopyFocus::Diagram(pane);
        } else if self.geo.pane_grid.iter().any(|(_, r)| r.contains(p)) {
            self.chrome.copy_focus = crate::app::CopyFocus::Grid(v.front);
        }
    }

    /// The per-frame lists of the window whose pass runs, taken out (left empty).
    fn take_lists(&mut self) -> WinLists {
        WinLists {
            head: None,
            client: None,
            outer: None,
            canvas: std::mem::take(&mut self.geo.pane_canvas),
            grid: std::mem::take(&mut self.geo.pane_grid),
            drop_targets: std::mem::take(&mut self.geo.drop_targets),
            tabs: std::mem::take(&mut self.geo.pane_tab_rects),
            drag_cursor: self.drag_cursor.take(),
        }
    }

    fn put_lists(&mut self, l: WinLists) {
        (self.geo.pane_canvas, self.geo.pane_grid, self.geo.drop_targets, self.geo.pane_tab_rects, self.drag_cursor) = (l.canvas, l.grid, l.drop_targets, l.tabs, l.drag_cursor);
    }

    /// After the main window's copy-focus pass: the outside windows' diagram windows and grids join the main
    /// window's lists (printing reads a diagram window's live size there).
    pub fn outside_lists_join(&mut self) {
        for l in &self.outside.lists {
            self.geo.pane_canvas.extend(l.canvas.iter().copied());
            self.geo.pane_grid.extend(l.grid.iter().copied());
        }
    }

    /// The pane menu of `unit`'s group is drawn in this pass: an outside window's in its own pass, every other in
    /// the main window's.
    pub(super) fn outside_menu_here(&self, unit: PaneId) -> bool {
        self.outside.window_of(&self.dock.docks, unit) == self.outside.drawing
    }

    /// The diagram menu (and the press that closed one) belongs to the window whose pass runs.
    pub(crate) fn outside_diag_menu_here(&self) -> bool {
        match self.diag.menu {
            Some(m) => self.outside.window_of(&self.dock.docks, m.pane) == self.outside.drawing,
            None if self.diag.menu_eat => self.outside.eat_in.filter(|h| self.outside.shown.contains(h)) == self.outside.drawing,
            None => true,
        }
    }

    /// After the floating groups: the windows of groups no longer shown outside are gone (eframe destroys a
    /// viewport not shown in a pass) with their builders, lists and menus (a menu of a window docked back would be
    /// drawn in the main window at that window's coordinates); the windows are disabled while a dialog is up
    /// (decision 10).
    pub(super) fn outside_end_pass(&mut self, ctx: &egui::Context) {
        let shown = self.outside.shown.clone();
        let gone: Vec<PaneId> = self.outside.shown_before.iter().copied().filter(|h| !shown.contains(h)).collect();
        if !gone.is_empty() {
            self.outside_close_menus(&gone);
        }
        self.outside.groups.retain(|g| shown.contains(&g.head));
        // A window to bring forward whose group is no longer outside: nothing to do.
        let docks = &self.dock.docks;
        self.outside.raise.retain(|h| docks.ids().any(|u| u == *h) && docks[*h].place == Place::Outside);
        let tokens: Vec<u64> = self.outside.groups.iter().map(|g| g.token).collect();
        self.outside.builders.retain(|(t, _)| tokens.contains(t));
        self.outside.lists.retain(|l| l.head.is_some_and(|h| shown.contains(&h)));
        if self.outside.eat_in.is_some_and(|h| !shown.contains(&h)) {
            self.outside.eat_in = None;
        }
        win::prune(&tokens);
        self.outside_sync_enabled();
        win::end_frame(ctx, shown.len());
    }

    /// The outside windows disabled while a dialog of ours is up, a system dialog is pending or the main window is
    /// disabled (a system dialog it owns: the print window, the page setup), enabled otherwise; the main window
    /// activated first when one of them has the keyboard (the dialog is in the main window). Also at the end of the
    /// frame: a system dialog asked for after the floating groups runs right after it.
    pub fn outside_sync_enabled(&mut self) {
        let disable = self.slots.modal_up || self.slots.sysdlg.is_some() || win::main_disabled();
        if raise_main(!self.outside.shown.is_empty(), false, disable && !self.outside.disabled) {
            self.outside_raise_main();
        }
        if disable != self.outside.disabled || !self.outside.shown.is_empty() {
            win::enable_all(!disable);
        }
        self.outside.disabled = disable;
    }

    fn outside_raise_main(&mut self) {
        self.outside.raised += 1;
        win::raise_main();
    }
}

/// The window a system dialog is owned by: the main window when `active` is an outside window (decision 10), else
/// `active` itself.
pub fn dialog_owner(active: isize) -> isize {
    win::dialog_owner(active)
}

/// The outside window that viewport `vp` draws (its handle), if it is one (a popup menu's work area, #436).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn viewport_window(vp: egui::ViewportId) -> Option<isize> {
    win::viewport_window(vp)
}

#[cfg(windows)]
mod win {
    //! The Win32 side: finding an outside window (a full window, not owned by the main one, #423), its title bar,
    //! its subclass, enabling.

    use super::{react, Ev, KeyCounts};
    use eframe::egui;
    use std::cell::{Cell, RefCell};
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetActiveWindow, IsWindowEnabled, SetActiveWindow};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;

    /// The subclass's id.
    const SUBCLASS: usize = 0x0F56;

    thread_local! {
        /// Each outside window by its group's token.
        static WINS: RefCell<Vec<(u64, isize)>> = const { RefCell::new(Vec::new()) };
        /// Tokens whose window was shown but not found (not looked for again).
        static NOT_FOUND: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
        /// The subclass's events, by window.
        static EVENTS: RefCell<Vec<(isize, Ev)>> = const { RefCell::new(Vec::new()) };
        /// The key presses egui-winit turns into copy / paste events, by window, since its last pass.
        static KEYS: RefCell<KeyCounts<isize>> = RefCell::new(KeyCounts::default());
        /// The context to wake the main window by.
        static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
        /// A guarded creation's panic is expected (egui's "the user callback was never called"): not printed.
        static QUIET: Cell<bool> = const { Cell::new(false) };
        /// The guarded call reached the window's pass.
        static ENTERED: Cell<bool> = const { Cell::new(false) };
        static T0: std::time::Instant = std::time::Instant::now();
        static FRAMES: RefCell<Frames> = RefCell::new(Frames::default());
        /// Main-window passes still to list the thread's windows in after a failed creation (the log).
        static AFTER_FAIL: Cell<u32> = const { Cell::new(0) };
    }

    /// With `FV_OUTSIDE_LOG`: the next passes list egui's windows (does eframe's own retry leave one shown?).
    pub fn watch_after_failure() {
        AFTER_FAIL.with(|a| a.set(4));
    }

    pub fn main() -> HWND {
        crate::minsize::frame().unwrap_or(std::ptr::null_mut())
    }

    pub fn main_known() -> bool {
        crate::minsize::frame().is_some()
    }

    /// The main window is disabled (a system dialog it owns is up).
    pub fn main_disabled() -> bool {
        // SAFETY: a plain query of our own window.
        crate::minsize::frame().is_some_and(|h| unsafe { IsWindowEnabled(h) } == 0)
    }

    pub fn set_ctx(ctx: &egui::Context) {
        CTX.with(|c| {
            if c.borrow().is_none() {
                *c.borrow_mut() = Some(ctx.clone());
            }
        });
    }

    fn repaint_main() {
        CTX.with(|c| {
            if let Some(c) = c.borrow().as_ref() {
                c.request_repaint_of(egui::ViewportId::ROOT);
            }
        });
    }

    fn hwnd_of(token: u64) -> Option<isize> {
        WINS.with(|w| w.borrow().iter().find(|(t, _)| *t == token).map(|(_, x)| *x))
    }

    /// The window of `token` is known and alive (or was looked for and not found: not looked for again).
    pub fn known(token: u64) -> bool {
        // SAFETY: a plain query; a stale handle answers false.
        hwnd_of(token).is_some_and(|h| unsafe { wm::IsWindow(h as HWND) } != 0) || NOT_FOUND.with(|n| n.borrow().contains(&token))
    }

    /// The thread's top-level windows.
    pub fn top_levels() -> Vec<isize> {
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            // SAFETY: `l` is the vector below, alive during the call.
            let v = unsafe { &mut *(l as *mut Vec<isize>) };
            v.push(h as isize);
            1
        }
        let mut v: Vec<isize> = Vec::new();
        // SAFETY: the callback writes only into the local vector, during the call.
        unsafe {
            wm::EnumThreadWindows(GetCurrentThreadId(), Some(each), &mut v as *mut Vec<isize> as LPARAM);
        }
        v
    }

    fn class_of(h: isize) -> String {
        let mut buf = [0u16; 64];
        // SAFETY: a local buffer of the given length.
        let n = unsafe { wm::GetClassNameW(h as HWND, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn describe(h: isize) -> String {
        // SAFETY: plain queries of a window of this thread.
        let (s, x, o) = unsafe { (wm::GetWindowLongW(h as HWND, wm::GWL_STYLE) as u32, wm::GetWindowLongW(h as HWND, wm::GWL_EXSTYLE) as u32, wm::GetWindow(h as HWND, wm::GW_OWNER) as isize) };
        format!("hwnd={h:X} style={s:08X} ex={x:08X} owner={o:X} appwindow={}", x & wm::WS_EX_APPWINDOW != 0)
    }

    /// The title bar made light (#423, [`super::TITLE_BAR`]); `DwmSetWindowAttribute` resolved at run time, as
    /// the DPI calls are (a system without it, or without an attribute, keeps its own title bar).
    fn light_title_bar(h: isize) {
        type F = unsafe extern "system" fn(HWND, u32, *const core::ffi::c_void, u32) -> i32;
        static SET: std::sync::OnceLock<Option<F>> = std::sync::OnceLock::new();
        let set = *SET.get_or_init(|| {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
            // SAFETY: NUL-terminated names; a loaded module stays loaded; the documented signature.
            unsafe {
                let m = LoadLibraryA(c"dwmapi.dll".as_ptr().cast());
                if m.is_null() {
                    return None;
                }
                GetProcAddress(m, c"DwmSetWindowAttribute".as_ptr().cast()).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f))
            }
        });
        let Some(set) = set else { return };
        for (attr, value) in super::TITLE_BAR {
            // SAFETY: a window of this thread; a 4-byte value, its size given.
            let hr = unsafe { set(h as HWND, attr, &value as *const u32 as *const core::ffi::c_void, 4) };
            if hr != 0 {
                log(&format!("title bar attribute {attr}: {hr:#X}"));
            }
        }
    }

    /// The window token's first show made: the one top-level window of egui's class that was not there `before`;
    /// its title bar made light and subclassed (not owned, #423: a full window). Not found (it never was: eframe
    /// makes it during the show), it is not looked for again.
    pub fn adopt(token: u64, before: &[isize]) {
        let new: Vec<isize> = top_levels().into_iter().filter(|h| !before.contains(h) && class_of(*h) == "Window Class").collect();
        let Some(&h) = new.first() else {
            log(&format!("made window {token}: no new window found"));
            NOT_FOUND.with(|n| n.borrow_mut().push(token));
            return;
        };
        log(&format!("made window {token}: {}", describe(h)));
        WINS.with(|w| {
            let mut w = w.borrow_mut();
            w.retain(|(x, _)| *x != token);
            w.push((token, h));
        });
        light_title_bar(h);
        // SAFETY: our window, on its thread; the procedure lives as long as the program.
        unsafe {
            SetWindowSubclass(h as HWND, Some(proc_), SUBCLASS, 0);
        }
    }

    /// The windows of egui's class made since `before`: hidden (a failed creation's retry).
    pub fn hide_new(before: &[isize]) {
        for h in top_levels().into_iter().filter(|h| !before.contains(h) && class_of(*h) == "Window Class") {
            // SAFETY: a window of this thread.
            unsafe {
                wm::ShowWindow(h as HWND, wm::SW_HIDE);
            }
            log(&format!("hidden after the failure: {}", describe(h)));
        }
    }

    /// The windows of groups not shown this pass are gone (eframe destroys them after the pass).
    pub fn prune(shown: &[u64]) {
        WINS.with(|w| w.borrow_mut().retain(|(t, _)| shown.contains(t)));
        NOT_FOUND.with(|n| n.borrow_mut().retain(|t| shown.contains(t)));
    }

    /// Every outside window enabled or not; disabled while one of them is active, the main window is activated
    /// first, so the dialog there gets the keyboard ([`super::activate_main_first`]).
    pub fn enable_all(on: bool) {
        if super::activate_main_first(!on, outside_active()) {
            let main = main();
            if !main.is_null() {
                // SAFETY: our own main window, on this thread (the active window is ours, so this is allowed).
                unsafe {
                    SetActiveWindow(main);
                }
                log("the main window activated before the outside windows are disabled");
            }
        }
        WINS.with(|w| {
            for &(_, h) in w.borrow().iter() {
                // SAFETY: a window of this thread (a stale handle fails quietly).
                unsafe {
                    if (IsWindowEnabled(h as HWND) != 0) != on {
                        EnableWindow(h as HWND, i32::from(on));
                    }
                }
            }
        });
    }

    /// Outside window `token` forward, not activated (#434): restored when minimised (to its last size and place),
    /// then above the main window.
    pub fn bring_forward(token: u64) {
        let Some(h) = hwnd_of(token) else { return };
        // SAFETY: our own outside window; its show state and its place in the z-order change, the focus does not.
        unsafe {
            if wm::IsIconic(h as HWND) != 0 {
                wm::ShowWindow(h as HWND, wm::SW_SHOWNOACTIVATE);
            }
            wm::SetWindowPos(h as HWND, wm::HWND_TOP, 0, 0, 0, 0, wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE);
        }
    }

    /// The main window above the outside windows, not activated (its owned windows, the system dialogs, with it).
    pub fn raise_main() {
        let main = main();
        if !main.is_null() {
            // SAFETY: our own main window; only its place in the z-order changes.
            unsafe {
                wm::SetWindowPos(main, wm::HWND_TOP, 0, 0, 0, 0, wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE);
            }
        }
    }

    fn is_outside(h: isize) -> bool {
        h != 0 && WINS.with(|w| w.borrow().iter().any(|&(_, x)| x == h))
    }

    pub fn outside_active() -> bool {
        // SAFETY: a plain query.
        is_outside(unsafe { GetActiveWindow() } as isize)
    }

    pub fn dialog_owner(active: isize) -> isize {
        let main = main() as isize;
        if is_outside(active) && main != 0 {
            main
        } else {
            active
        }
    }

    pub fn viewport_window(vp: egui::ViewportId) -> Option<isize> {
        WINS.with(|w| w.borrow().iter().find(|(t, _)| super::viewport_id(*t) == vp).map(|(_, h)| *h))
    }

    pub fn take_events() -> Vec<(u64, Ev)> {
        let evs = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
        evs.into_iter().filter_map(|(h, ev)| WINS.with(|w| w.borrow().iter().find(|(_, x)| *x == h).map(|(t, _)| (*t, ev)))).collect()
    }

    /// The presses noted in the window of `token` since its last pass.
    pub fn take_keys(token: u64) -> [u8; 3] {
        hwnd_of(token).map_or([0; 3], |h| KEYS.with(|k| k.borrow_mut().take(h)))
    }

    /// The outer frame an outside window has around its client, left and top, in pixels at the main window's
    /// scale (the style winit gives a decorated, resizable window: caption, system menu, sizing border).
    pub fn frame_insets() -> egui::Vec2 {
        let main = main();
        let mut r = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: plain queries into a local RECT.
        let ok = unsafe {
            let dpi = if main.is_null() { 96 } else { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(main) };
            windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r, wm::WS_CAPTION | wm::WS_SYSMENU | wm::WS_THICKFRAME, 0, 0, dpi.max(96)) != 0
        };
        if ok {
            egui::vec2(-r.left as f32, -r.top as f32)
        } else {
            egui::Vec2::ZERO
        }
    }

    /// The process's handles, USER and GDI objects and private bytes (the stress's before / after).
    pub fn resources() -> String {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS, GR_USEROBJECTS};
        // SAFETY: queries of our own process into locals.
        unsafe {
            let p = GetCurrentProcess();
            let mut handles = 0u32;
            GetProcessHandleCount(p, &mut handles);
            let mut mem: windows_sys::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            mem.cb = std::mem::size_of_val(&mem) as u32;
            windows_sys::Win32::System::ProcessStatus::K32GetProcessMemoryInfo(p, &mut mem as *mut _ as *mut _, mem.cb);
            format!("handles {handles}, USER {}, GDI {}, private {} KB", GetGuiResources(p, GR_USEROBJECTS), GetGuiResources(p, GR_GDIOBJECTS), mem.PrivateUsage / 1024)
        }
    }

    // ---- Dragging back: the move loop of an outside window and the markers' windows ----

    /// What a markers' window shows now (screen pixels; None: hidden).
    type Shown = Option<(egui::Rect, super::Look)>;

    thread_local! {
        /// The main window's markers' scene and pixels per point, as its last pass laid them out.
        static SCENE: RefCell<(super::DropScene, f32)> = RefCell::new((super::DropScene::default(), 1.0));
        /// The move loop under way (one at a time: the system's loop is modal).
        static MOVE: RefCell<Option<super::MoveLoop>> = const { RefCell::new(None) };
        /// The markers' windows (made once, reused) and what each shows now (None: hidden).
        static OVERLAY: RefCell<Vec<(isize, Shown)>> = const { RefCell::new(Vec::new()) };
        /// The markers' windows show a caption drag's markers (not a move loop's).
        static BY_DRAG: Cell<bool> = const { Cell::new(false) };
    }

    pub fn publish(scene: &super::DropScene, ppp: f32) {
        SCENE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                *s = (scene.clone(), ppp);
            }
        });
    }

    /// The main window's client corner on the screen (pixels).
    fn origin() -> egui::Pos2 {
        let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        let main = main();
        if !main.is_null() {
            // SAFETY: our own window, into a local POINT.
            unsafe {
                windows_sys::Win32::Graphics::Gdi::ClientToScreen(main, &mut p);
            }
        }
        egui::pos2(p.x as f32, p.y as f32)
    }

    fn cursor() -> egui::Pos2 {
        let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        // SAFETY: into a local POINT.
        unsafe {
            wm::GetCursorPos(&mut p);
        }
        egui::pos2(p.x as f32, p.y as f32)
    }

    fn ctrl_held() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
        // SAFETY: a plain query.
        unsafe { GetAsyncKeyState(i32::from(VK_CONTROL)) < 0 }
    }

    fn rect_of(r: &windows_sys::Win32::Foundation::RECT) -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(r.left as f32, r.top as f32), egui::pos2(r.right as f32, r.bottom as f32))
    }

    fn window_rect(h: HWND) -> egui::Rect {
        let mut r = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a plain query into a local RECT.
        unsafe {
            wm::GetWindowRect(h, &mut r);
        }
        rect_of(&r)
    }

    /// The outside window under the pointer by Windows' hit test (its top-level window), as its token; none when
    /// the window there is not one of them. (Tests stub it: `Outside::under`.)
    #[cfg_attr(test, allow(dead_code))]
    pub fn window_under_pointer() -> Option<u64> {
        let p = cursor();
        // SAFETY: plain queries.
        let root = unsafe {
            let h = wm::WindowFromPoint(windows_sys::Win32::Foundation::POINT { x: p.x as i32, y: p.y as i32 });
            if h.is_null() {
                return None;
            }
            wm::GetAncestor(h, wm::GA_ROOT) as isize
        };
        WINS.with(|w| w.borrow().iter().find(|(_, x)| *x == root).map(|(t, _)| *t))
    }

    /// Windows says a drag of the main window is over: the primary button (the right one with the buttons
    /// swapped) is up, or the main window no longer holds the capture. (Tests stub it: `Outside::input_lost`.)
    #[cfg_attr(test, allow(dead_code))]
    pub fn drag_input_lost() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetCapture, VK_LBUTTON, VK_RBUTTON};
        let main = main();
        if main.is_null() {
            return false;
        }
        // SAFETY: plain queries.
        unsafe {
            let vk = if wm::GetSystemMetrics(wm::SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
            GetAsyncKeyState(i32::from(vk)) >= 0 || GetCapture() != main
        }
    }

    /// The window of `token` moved so that its corner is at the screen pointer less `grab` (pixels).
    pub fn follow(token: u64, grab: egui::Vec2) {
        let Some(h) = hwnd_of(token) else { return };
        let at = cursor() - grab;
        // SAFETY: a window of this thread; only its place changes.
        unsafe {
            wm::SetWindowPos(h as HWND, std::ptr::null_mut(), at.x.round() as i32, at.y.round() as i32, 0, 0, wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
        }
    }

    /// A caption drag's markers (the main window's points) in their windows.
    pub fn overlay_from_drag(list: &[(egui::Rect, super::Look)], ppp: f32) {
        // A minimised main window has its client off the screen: no markers then.
        // SAFETY: a plain query of our own window.
        let list = if !main().is_null() && unsafe { wm::IsIconic(main()) } != 0 { &[] } else { list };
        let o = origin();
        let px: Vec<(egui::Rect, super::Look)> = list.iter().map(|&(r, l)| (super::to_px(r, o, ppp), l)).collect();
        BY_DRAG.with(|b| b.set(!px.is_empty()));
        overlay(&px, ppp);
    }

    /// The caption drag is over: its markers' windows hidden (a move loop's stay).
    pub fn overlay_from_drag_off() {
        if BY_DRAG.with(|b| b.replace(false)) {
            overlay(&[], 1.0);
        }
    }

    unsafe extern "system" fn overlay_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // The pointer passes through (the dragged window keeps it).
        if m == wm::WM_NCHITTEST {
            return wm::HTTRANSPARENT as LRESULT;
        }
        // SAFETY: the default handling of our own window's message.
        unsafe { wm::DefWindowProcW(h, m, w, l) }
    }

    /// Whether markers' windows may be made: only while a main window of ours is there, and never in a test (the
    /// tests run on a real desktop: nothing of ours may show there).
    pub fn overlay_allowed(main: HWND) -> bool {
        !cfg!(test) && !main.is_null()
    }

    /// A new markers' window: a topmost, layered tool window that never takes the activation or the pointer (none
    /// without a main window, none in a test: 0). Not owned (#423): a topmost window owned by the main window brings
    /// the main window up with it, over the outside window being dragged (seen on a clone).
    fn overlay_window() -> isize {
        if !overlay_allowed(main()) {
            return 0;
        }
        static CLASS: std::sync::Once = std::sync::Once::new();
        let class: Vec<u16> = "CastorDockMarker\0".encode_utf16().collect();
        // SAFETY: a class registered once with a static procedure; a window of this thread.
        unsafe {
            let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            CLASS.call_once(|| {
                let wc = wm::WNDCLASSW { style: 0, lpfnWndProc: Some(overlay_proc), cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: std::ptr::null_mut(), hCursor: std::ptr::null_mut(), hbrBackground: std::ptr::null_mut(), lpszMenuName: std::ptr::null(), lpszClassName: class.as_ptr() };
                wm::RegisterClassW(&wc);
            });
            let ex = wm::WS_EX_LAYERED | wm::WS_EX_TRANSPARENT | wm::WS_EX_TOPMOST | wm::WS_EX_NOACTIVATE | wm::WS_EX_TOOLWINDOW;
            wm::CreateWindowExW(ex, class.as_ptr(), std::ptr::null(), wm::WS_POPUP, 0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null()) as isize
        }
    }

    /// The pixels of `look` into layered window `h` at `r` (screen pixels).
    fn paint(h: isize, r: egui::Rect, look: super::Look, ppp: f32) {
        use windows_sys::Win32::Foundation::{POINT, SIZE};
        use windows_sys::Win32::Graphics::Gdi as gdi;
        let (w, ht) = (r.width().round().max(1.0) as usize, r.height().round().max(1.0) as usize);
        let px = super::overlay_pixels(look, w, ht, ppp);
        // SAFETY: a DIB section of exactly w × ht 32-bit pixels, filled from `px` of that length, selected into a
        // memory DC for the one call and freed after it.
        unsafe {
            let screen = gdi::GetDC(std::ptr::null_mut());
            let mem = gdi::CreateCompatibleDC(screen);
            let mut bmi: gdi::BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<gdi::BITMAPINFOHEADER>() as u32;
            (bmi.bmiHeader.biWidth, bmi.bmiHeader.biHeight, bmi.bmiHeader.biPlanes, bmi.bmiHeader.biBitCount) = (w as i32, -(ht as i32), 1, 32);
            bmi.bmiHeader.biCompression = gdi::BI_RGB;
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let dib = gdi::CreateDIBSection(mem, &bmi, gdi::DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if !dib.is_null() && !bits.is_null() {
                std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
                let old = gdi::SelectObject(mem, dib);
                let blend = gdi::BLENDFUNCTION { BlendOp: gdi::AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: gdi::AC_SRC_ALPHA as u8 };
                let (at, size, src) = (POINT { x: r.min.x.round() as i32, y: r.min.y.round() as i32 }, SIZE { cx: w as i32, cy: ht as i32 }, POINT { x: 0, y: 0 });
                wm::UpdateLayeredWindow(h as HWND, screen, &at, &size, mem, &src, 0, &blend, wm::ULW_ALPHA);
                gdi::SelectObject(mem, old);
            }
            // The section is freed on every path it was made on (also without its bits).
            if !dib.is_null() {
                gdi::DeleteObject(dib);
            }
            gdi::DeleteDC(mem);
            gdi::ReleaseDC(std::ptr::null_mut(), screen);
        }
    }

    /// The markers' windows show `list` (screen pixels, bottom to top); the others are hidden. A window is painted
    /// again only when what it shows changes.
    fn overlay(list: &[(egui::Rect, super::Look)], ppp: f32) {
        // Nothing without a main window to own the markers (and nothing in a test).
        if !overlay_allowed(main()) {
            return;
        }
        OVERLAY.with(|o| {
            // Called from a window procedure, where a panic would end the program: a re-entry is skipped.
            let Ok(mut o) = o.try_borrow_mut() else { return };
            // Taken down: the windows are destroyed, not hidden (a hidden owned window was shown again by the system
            // when its owner was restored; seen on a clone after Win+D during a drag, when they were owned).
            if list.is_empty() {
                for (h, _) in o.drain(..) {
                    // SAFETY: our own window, on this thread.
                    unsafe {
                        wm::DestroyWindow(h as HWND);
                    }
                }
                return;
            }
            while o.len() < list.len() {
                let h = overlay_window();
                if h == 0 {
                    break;
                }
                o.push((h, None));
            }
            let mut changed = false;
            for (i, (h, now)) in o.iter_mut().enumerate() {
                let want = list.get(i).copied();
                if *now == want {
                    continue;
                }
                changed = true;
                match want {
                    Some((r, look)) => paint(*h, r, look, ppp),
                    None => {
                        // SAFETY: our own window.
                        unsafe {
                            wm::ShowWindow(*h as HWND, wm::SW_HIDE);
                        }
                    }
                }
                *now = want;
            }
            // Shown without activation, each above the ones before it (the preview under the markers).
            if changed {
                for (h, _) in o.iter().filter(|(_, now)| now.is_some()) {
                    // SAFETY: our own window.
                    unsafe {
                        wm::SetWindowPos(*h as HWND, wm::HWND_TOPMOST, 0, 0, 0, 0, wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE | wm::SWP_SHOWWINDOW);
                    }
                }
            }
        });
    }

    /// A move-loop message of outside window `hwnd`, read against the main window's last scene: the markers'
    /// windows and the dock event ([`super::move_message`]).
    fn move_loop(hwnd: HWND, msg: super::MoveMsg) {
        let Some((scene, ppp)) = SCENE.with(|s| s.try_borrow().ok().map(|s| s.clone())) else { return };
        let mut c = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a plain query into a local RECT.
        unsafe {
            wm::GetClientRect(hwnd, &mut c);
        }
        let fsize = egui::vec2((c.right - c.left) as f32, (c.bottom - c.top) as f32) / ppp.max(0.01);
        let last = scene.last.iter().find(|(t, _)| hwnd_of(*t) == Some(hwnd as isize)).map(|l| l.1);
        let view = super::MoveView { scene, origin: origin(), ppp, fsize, last };
        let (p, ctrl) = (cursor(), ctrl_held());
        // (In the window procedure: a re-entry is skipped rather than a panic that would end the program.)
        let Some(out) = MOVE.with(|m| m.try_borrow_mut().ok().map(|mut m| super::move_message(&mut m, msg, p, ctrl, &view))) else { return };
        if let Some(list) = out.overlay {
            BY_DRAG.with(|b| b.set(false));
            overlay(&list, ppp);
        }
        if let Some(ev) = out.event {
            log(&format!("move loop ends on a marker: {ev:?}"));
            EVENTS.with(|e| e.borrow_mut().push((hwnd as isize, ev)));
        }
        repaint_main();
    }

    /// A press on outside window `hwnd` while it is disabled (#433): the dialog up in the main window comes forward
    /// ([`super::dialog_forward`]) — the main window's last active popup (a system dialog it owns, else the main
    /// window with our dialog in it), restored if minimised and activated; already in front, a system dialog's title
    /// bar flashes and our dialog's caption calls for attention (in the main window's next pass).
    fn dialog_forward(hwnd: HWND) {
        let main = main();
        // SAFETY: plain queries of our own windows.
        if main.is_null() || unsafe { IsWindowEnabled(hwnd) } != 0 {
            return;
        }
        // SAFETY: our own main window and the popup it owns (or itself); its show state, its place and the
        // activation change, as a click on a disabled owner changes them.
        unsafe {
            let popup = wm::GetLastActivePopup(main);
            let popup = if popup.is_null() { main } else { popup };
            let minimised = wm::IsIconic(main) != 0;
            match super::dialog_forward(wm::GetForegroundWindow() == popup, minimised, popup == main) {
                super::Forward::Activate => {
                    if minimised {
                        wm::ShowWindow(main, wm::SW_RESTORE);
                    }
                    let ok = wm::SetForegroundWindow(popup) != 0;
                    log(&format!("dialog forward: {} activated: {ok}", describe(popup as isize)));
                }
                super::Forward::Flash => {
                    raise_main();
                    let (count, ms) = super::FLASH;
                    let fi = wm::FLASHWINFO { cbSize: std::mem::size_of::<wm::FLASHWINFO>() as u32, hwnd: popup, dwFlags: wm::FLASHW_CAPTION, uCount: count, dwTimeout: ms };
                    wm::FlashWindowEx(&fi);
                    log(&format!("dialog forward: {} flashed", describe(popup as isize)));
                }
                super::Forward::Attention => {
                    raise_main();
                    EVENTS.with(|e| e.borrow_mut().push((hwnd as isize, Ev::Attention)));
                    repaint_main();
                    log(&format!("dialog forward: {} our dialog calls for attention", describe(popup as isize)));
                }
            }
        }
    }

    /// [`super::snap_off`] for the main window as it is now (its client and monitor in screen pixels, its scale).
    fn snap_off_now() -> bool {
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        let main = main();
        if main.is_null() {
            return false;
        }
        // SAFETY: plain queries of our own main window into locals.
        unsafe {
            let mut c = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
            wm::GetClientRect(main, &mut c);
            let o = origin();
            let client = egui::Rect::from_min_size(o, egui::vec2((c.right - c.left) as f32, (c.bottom - c.top) as f32));
            // The monitor at a point of an edge (the nearest one); none known: nothing counts as near.
            let monitor_at = |p: egui::Pos2| {
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                let at = windows_sys::Win32::Foundation::POINT { x: p.x.round() as i32, y: p.y.round() as i32 };
                if GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
                    return egui::Rect::EVERYTHING;
                }
                rect_of(&mi.rcMonitor)
            };
            let scale = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(main).max(96) as f32 / 96.0;
            super::snap_off(client, monitor_at, wm::IsZoomed(main) != 0, wm::IsIconic(main) != 0, scale)
        }
    }

    /// Gives an outside window its maximise box back when dropped: after the move loop, however it ended (a drop,
    /// Esc, a loop that never started), or never if the window went meanwhile.
    struct MaxBoxBack(HWND);

    impl Drop for MaxBoxBack {
        fn drop(&mut self) {
            // SAFETY: a style bit of our own window, if it still exists.
            unsafe {
                if wm::IsWindow(self.0) != 0 {
                    let st = wm::GetWindowLongW(self.0, wm::GWL_STYLE) as u32;
                    wm::SetWindowLongW(self.0, wm::GWL_STYLE, (st | wm::WS_MAXIMIZEBOX) as i32);
                }
            }
        }
    }

    /// The title bar press `m` of outside window `hwnd` handled with its maximise box taken away (#432): Windows
    /// starts the move loop without its snap (the box greys out meanwhile); the box comes back when the loop returns.
    fn without_snap(hwnd: HWND, m: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: a style bit of our own window; the press handled as it came (the move loop runs inside).
        unsafe {
            let st = wm::GetWindowLongW(hwnd, wm::GWL_STYLE) as u32;
            if st & wm::WS_MAXIMIZEBOX == 0 {
                return DefSubclassProc(hwnd, m, wparam, lparam);
            }
            log("a drag without Windows' snap: the main window touches a screen edge");
            wm::SetWindowLongW(hwnd, wm::GWL_STYLE, (st & !wm::WS_MAXIMIZEBOX) as i32);
            let _back = MaxBoxBack(hwnd);
            DefSubclassProc(hwnd, m, wparam, lparam)
        }
    }

    unsafe extern "system" fn proc_(hwnd: HWND, m: u32, wparam: WPARAM, lparam: LPARAM, id: usize, _data: usize) -> LRESULT {
        match m {
            wm::WM_ENTERSIZEMOVE => move_loop(hwnd, super::MoveMsg::Enter(window_rect(hwnd))),
            // SAFETY: WM_MOVING's lParam is the proposed window RECT.
            wm::WM_MOVING if lparam != 0 => move_loop(hwnd, super::MoveMsg::Moving(rect_of(unsafe { &*(lparam as *const windows_sys::Win32::Foundation::RECT) }))),
            wm::WM_EXITSIZEMOVE => move_loop(hwnd, super::MoveMsg::Exit(window_rect(hwnd))),
            _ => {}
        }
        if m == wm::WM_KEYDOWN || m == wm::WM_SYSKEYDOWN {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
            // SAFETY: plain queries of this thread's key state.
            let held = |vk: u16| unsafe { GetKeyState(vk as i32) } < 0;
            if let Some(k) = crate::winkeys::key_kind(wparam as u32, lparam & (1 << 30) != 0, held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU)) {
                KEYS.with(|c| c.borrow_mut().note(hwnd as isize, k));
            }
        }
        // SAFETY: a plain query of this window.
        let r = react(m, wparam, lparam, unsafe { wm::IsZoomed(hwnd) } != 0);
        if r.forward {
            dialog_forward(hwnd);
        }
        if let Some(ev) = r.event {
            EVENTS.with(|e| e.borrow_mut().push((hwnd as isize, ev)));
            repaint_main();
        }
        if r.swallow {
            return 0;
        }
        if r.title_press && snap_off_now() {
            return without_snap(hwnd, m, wparam, lparam);
        }
        if r.unhook {
            // A window gone during its own move loop takes its markers down.
            if MOVE.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.take())).is_some() {
                overlay(&[], 1.0);
            }
            WINS.with(|w| w.borrow_mut().retain(|&(_, x)| x != hwnd as isize));
            KEYS.with(|k| k.borrow_mut().take(hwnd as isize));
            // SAFETY: the subclass set in `adopt`, on this window.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(proc_), id);
            }
        }
        // SAFETY: the next procedure in the chain, with the message as it came.
        let out = unsafe { DefSubclassProc(hwnd, m, wparam, lparam) };
        if r.restyle {
            light_title_bar(hwnd as isize);
        }
        out
    }

    /// The guarded call reached the window's pass: a panic from now on is a real one.
    pub fn entered() {
        QUIET.with(|q| q.set(false));
        ENTERED.with(|e| e.set(true));
    }

    /// `show` (the first `show_viewport_immediate` of a window) under a guard: when the window cannot be made egui
    /// panics before the pass ("the user callback was never called"); that panic is caught, unprinted, and
    /// answered false. A panic inside the pass goes on as it would.
    pub fn guarded(show: &mut dyn FnMut()) -> bool {
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            let prev = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                // Only egui's own answer to a window that was not made is unprinted (any panic before the pass is
                // still taken as a failed creation, but printed as it would be).
                if QUIET.with(Cell::get) && info.payload_as_str().is_some_and(|m| m.contains("callback was never called")) {
                    log(&format!("window not made: {info}"));
                } else {
                    prev(info);
                }
            }));
        });
        let fail = fail_armed();
        QUIET.with(|q| q.set(true));
        ENTERED.with(|e| e.set(false));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(show));
        QUIET.with(|q| q.set(false));
        if fail {
            fail_disarm();
        }
        match r {
            Ok(()) => true,
            Err(_) if !ENTERED.with(Cell::get) => false,
            Err(p) => std::panic::resume_unwind(p),
        }
    }

    // ---- FV_OUTSIDE_FAIL=1 (a clone's test of the guard): the first outside window's creation is refused ----

    thread_local! {
        static HOOKED: Cell<isize> = const { Cell::new(0) };
        static FAIL_DONE: Cell<bool> = const { Cell::new(false) };
    }

    unsafe extern "system" fn cbt(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == wm::HCBT_CREATEWND as i32 {
            return 1;
        }
        // SAFETY: the hook chain's next, with the call as it came.
        unsafe { wm::CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    fn fail_armed() -> bool {
        if !switches().fail || FAIL_DONE.with(|d| d.replace(true)) {
            return false;
        }
        // SAFETY: a hook of this thread, removed by `fail_disarm`.
        let h = unsafe { wm::SetWindowsHookExW(wm::WH_CBT, Some(cbt), std::ptr::null_mut(), GetCurrentThreadId()) };
        HOOKED.with(|k| k.set(h as isize));
        log("FV_OUTSIDE_FAIL: window creation refused");
        !h.is_null()
    }

    fn fail_disarm() {
        let h = HOOKED.with(|k| k.replace(0));
        if h != 0 {
            // SAFETY: the hook set above.
            unsafe {
                wm::UnhookWindowsHookEx(h as _);
            }
        }
    }

    // ---- FV_OUTSIDE_LOG=<file>: a clone run's trace (creation, events, frame times) ----

    pub fn now_ms() -> f64 {
        T0.with(|t| t.elapsed().as_secs_f64() * 1000.0)
    }

    /// The clone switches, read once.
    struct Switches {
        log: Option<std::ffi::OsString>,
        bench: bool,
        fail: bool,
        stress: Option<u32>,
    }

    fn switches() -> &'static Switches {
        static S: std::sync::OnceLock<Switches> = std::sync::OnceLock::new();
        S.get_or_init(|| Switches {
            log: super::log_switch(std::env::var_os("FV_OUTSIDE_LOG")),
            bench: std::env::var("FV_OUTSIDE_BENCH").as_deref() == Ok("1"),
            fail: std::env::var("FV_OUTSIDE_FAIL").as_deref() == Ok("1"),
            stress: std::env::var("FV_OUTSIDE_STRESS").ok().and_then(|v| v.parse().ok()).filter(|&n| n > 0),
        })
    }

    pub fn logging() -> bool {
        switches().log.is_some()
    }

    pub fn stress() -> Option<u32> {
        switches().stress
    }

    /// The stress's step now, every sixth pass (none in between and after `steps`).
    pub fn stress_step(steps: u32) -> Option<u32> {
        thread_local!(static AT: Cell<(u32, u32)> = const { Cell::new((0, 0)) });
        AT.with(|a| {
            let (tick, done) = a.get();
            if done >= steps {
                return None;
            }
            let step = (tick % 6 == 5).then_some(done);
            a.set((tick + 1, done + u32::from(step.is_some())));
            if step.is_none() {
                CTX.with(|c| {
                    if let Some(c) = c.borrow().as_ref() {
                        c.request_repaint();
                    }
                });
            }
            step
        })
    }

    pub fn log(text: &str) {
        let Some(p) = switches().log.as_ref() else { return };
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{:10.1} {text}", now_ms());
        }
    }

    #[derive(Default)]
    struct Frames {
        last: Option<f64>,
        since: f64,
        /// (interval between main-window passes, the outside windows' passes in it)
        samples: Vec<(f64, f64)>,
        child: f64,
        windows: usize,
    }

    pub fn child_time(ms: f64) {
        FRAMES.with(|f| f.borrow_mut().child += ms);
    }

    /// The end of a main-window pass: with `FV_OUTSIDE_LOG` the frame times are summed up every 5 s
    /// (`FV_OUTSIDE_BENCH=1`: repainting continuously, so they measure the frame itself).
    pub fn end_frame(ctx: &egui::Context, windows: usize) {
        if !logging() {
            return;
        }
        if AFTER_FAIL.with(|a| a.get()) > 0 {
            AFTER_FAIL.with(|a| a.set(a.get() - 1));
            for h in top_levels().into_iter().filter(|h| class_of(*h) == "Window Class") {
                // SAFETY: a plain query.
                let vis = unsafe { wm::IsWindowVisible(h as HWND) } != 0;
                log(&format!("after the failure: {} visible={vis}", describe(h)));
            }
        }
        if switches().bench {
            ctx.request_repaint();
        }
        let t = now_ms();
        let line = FRAMES.with(|f| {
            let mut f = f.borrow_mut();
            let child = std::mem::take(&mut f.child);
            if let Some(l) = f.last {
                f.samples.push((t - l, child));
            }
            f.last = Some(t);
            if f.windows != windows || t - f.since >= 5000.0 {
                let mut iv: Vec<f64> = f.samples.iter().map(|s| s.0).collect();
                iv.sort_by(f64::total_cmp);
                let pct = |p: f64| iv.get(((iv.len().max(1) - 1) as f64 * p).round() as usize).copied().unwrap_or(0.0);
                let ch = f.samples.iter().map(|s| s.1).sum::<f64>() / f.samples.len().max(1) as f64;
                let causes: Vec<String> = ctx.repaint_causes().iter().map(|c| c.to_string()).collect();
                let line = format!("frames: {} in {:.0} ms, outside windows {}, interval p50 {:.2} p95 {:.2} max {:.2} ms, outside passes mean {ch:.2} ms, repaint causes {causes:?}", f.samples.len(), t - f.since, f.windows, pct(0.5), pct(0.95), iv.last().copied().unwrap_or(0.0));
                (f.since, f.windows) = (t, windows);
                f.samples.clear();
                Some(line)
            } else {
                None
            }
        });
        if let Some(l) = line {
            log(&l);
        }
    }
}

#[cfg(not(windows))]
mod win {
    //! No outside windows off Windows (decision 20): the groups float inside the main window.

    use super::Ev;
    use eframe::egui;

    pub fn main_known() -> bool {
        false
    }
    pub fn publish(_: &super::DropScene, _: f32) {}
    #[cfg_attr(test, allow(dead_code))]
    pub fn window_under_pointer() -> Option<u64> {
        None
    }
    #[cfg_attr(test, allow(dead_code))]
    pub fn drag_input_lost() -> bool {
        false
    }
    pub fn follow(_: u64, _: egui::Vec2) {}
    pub fn overlay_from_drag(_: &[(egui::Rect, super::Look)], _: f32) {}
    pub fn overlay_from_drag_off() {}
    pub fn main_disabled() -> bool {
        false
    }
    pub fn set_ctx(_: &egui::Context) {}
    pub fn known(_: u64) -> bool {
        false
    }
    pub fn top_levels() -> Vec<isize> {
        Vec::new()
    }
    pub fn adopt(_: u64, _: &[isize]) {}
    pub fn hide_new(_: &[isize]) {}
    pub fn prune(_: &[u64]) {}
    pub fn enable_all(_: bool) {}
    pub fn raise_main() {}
    pub fn bring_forward(_: u64) {}
    pub fn outside_active() -> bool {
        false
    }
    pub fn dialog_owner(active: isize) -> isize {
        active
    }
    pub fn viewport_window(_: egui::ViewportId) -> Option<isize> {
        None
    }
    pub fn take_events() -> Vec<(u64, Ev)> {
        Vec::new()
    }
    pub fn take_keys(_: u64) -> [u8; 3] {
        [0; 3]
    }
    pub fn frame_insets() -> egui::Vec2 {
        egui::Vec2::ZERO
    }
    pub fn resources() -> String {
        String::new()
    }
    pub fn entered() {}
    pub fn guarded(show: &mut dyn FnMut()) -> bool {
        show();
        true
    }
    pub fn now_ms() -> f64 {
        0.0
    }
    pub fn watch_after_failure() {}
    pub fn log(_: &str) {}
    pub fn logging() -> bool {
        false
    }
    pub fn stress() -> Option<u32> {
        None
    }
    pub fn stress_step(_: u32) -> Option<u32> {
        None
    }
    pub fn child_time(_: f64) {}
    pub fn end_frame(_: &egui::Context, _: usize) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{CopyFocus, Pane};
    use crate::docking::Docks;
    use crate::testkit::{self, demo_app, event, Harness};
    use egui::{Pos2, Rect, Vec2};

    /// The main window's frame, and the window's information (its screen rect, maximised).
    struct Window {
        main: egui::ViewportInfo,
    }

    impl testkit::Frame for Window {
        fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
            app.frame_ui(ctx);
        }

        fn input(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            raw.viewports.insert(egui::ViewportId::ROOT, self.main.clone());
        }
    }

    /// The main window (1320 × 860) with the demo record and the docking tests' layout: the vector, circle and
    /// differential diagrams tabbed on the right, the frequency one below them.
    type W = Harness<Window>;

    impl W {
        fn over(app: App) -> W {
            Harness::of(app, Vec2::new(1320.0, 860.0), Window { main: Default::default() })
        }

        /// `forced`: outside windows are made (embedded, they show as in-window floats); `child`: a stand-in
        /// context runs the outside window's passes as a native window's.
        fn new(forced: bool, child: bool) -> W {
            let mut app = demo_app();
            app.dock.docks = Docks::one_group();
            app.outside.forced = forced;
            if child {
                app.outside.child = Some(StandIn::default());
            }
            let mut w = W::over(app);
            w.idle(3);
            w
        }

        /// The vector group's outside window's next pass gets `events`.
        fn child(&mut self, events: Vec<egui::Event>) {
            self.child_of(PaneId::VECTOR, events);
        }

        /// Group `head`'s outside window's next pass gets `events` (then a main-window pass runs).
        fn child_of(&mut self, head: PaneId, events: Vec<egui::Event>) {
            self.stand_in(head).2 = events;
            self.frame(vec![]);
        }

        /// Group `head`'s stand-in window (it has shown).
        fn stand_in(&mut self, head: PaneId) -> &mut (PaneId, egui::Context, Vec<egui::Event>, egui::ViewportInfo) {
            self.app.outside.child.as_mut().expect("stand-ins").windows.iter_mut().find(|w| w.0 == head).expect("the group's window has shown")
        }

        /// A diagram window's rect in group `head`'s outside window, as last drawn.
        fn canvas(&self, head: PaneId, pane: PaneId) -> Rect {
            self.app.outside.lists.iter().find(|l| l.head == Some(head)).and_then(|l| l.canvas.iter().find(|(p, _)| *p == pane)).expect("drawn outside").1
        }

        /// The primary button pressed on the caption of the docked group `head` (where it is returned).
        fn press_caption(&mut self, head: PaneId) -> Pos2 {
            let r = self.app.geo.dock_rects.at(head).expect("docked");
            let at = Pos2::new(r.left() + 60.0, r.top() + 8.0);
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![event::primary(at, true)]);
            at
        }

        /// The primary button pressed on the tab of `pane` in its group's strip.
        fn press_tab(&mut self, pane: PaneId) -> Pos2 {
            let at = self.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == pane).map(|(_, r)| r.center()).expect("the tab");
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![event::primary(at, true)]);
            at
        }

        /// The pointer to `to` in four steps (the button as it is).
        fn move_to(&mut self, to: Pos2) {
            let from = self.ctx.input(|i| i.pointer.latest_pos()).unwrap_or(to);
            for k in 1..=4 {
                self.frame(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 4.0))]);
            }
        }

        /// The «Канали» list of the vector diagram outside, opened by its toolbar's first button (press and release in
        /// one pass).
        fn open_list(&mut self) {
            let bar = self.app.insts[PaneId::VECTOR].toolbar.expect("the toolbar");
            let at = bar.left_top() + egui::vec2(30.0, 24.0);
            self.child(click(at, egui::PointerButton::Primary));
            self.child(vec![]);
            assert_eq!(self.app.open_list(PaneId::VECTOR), Some(crate::diagwin::ListId::Channels));
        }

        fn release(&mut self, at: Pos2) {
            self.frame(vec![event::primary(at, false)]);
            self.idle(2);
        }

        /// A double click on the caption of the docked group `head`.
        fn double_click_caption(&mut self, head: PaneId) {
            let r = self.app.geo.dock_rects.at(head).expect("docked");
            let at = Pos2::new(r.left() + 60.0, r.top() + 8.0);
            self.frame(vec![egui::Event::PointerMoved(at)]);
            for _ in 0..2 {
                self.frame(vec![event::primary(at, true), event::primary(at, false)]);
            }
            self.idle(2);
        }
    }

    fn click(at: Pos2, button: egui::PointerButton) -> Vec<egui::Event> {
        vec![egui::Event::PointerMoved(at), event::button(at, button, true), event::button(at, button, false)]
    }

    fn front(app: &App, head: PaneId) -> Option<PaneId> {
        app.panes.front(app.dock.docks.members(head))
    }

    /// The subclass's reading of the window's messages: the title bar's double click docks back (on a maximised
    /// window it is the system's: it restores it, #423) and the ✕ / Alt+F4 (both WM_CLOSE) closes, neither
    /// reaching the window's own handling; a double click in the client is the diagram's own; the activation is
    /// the window's own (#423: the main window's caption goes inactive, as Windows draws it).
    #[test]
    fn the_window_messages_the_program_reads() {
        let r = react(msg::WM_NCLBUTTONDBLCLK, msg::HTCAPTION, 0, false);
        assert_eq!((r.event, r.swallow), (Some(Ev::DockBack), true));
        assert_eq!(react(msg::WM_NCLBUTTONDBLCLK, msg::HTCAPTION, 0, true), Reaction::default(), "maximised: the system restores it");
        assert_eq!(react(msg::WM_NCLBUTTONDBLCLK, 1, 0, false), Reaction::default(), "not on the title bar");
        let r = react(msg::WM_CLOSE, 0, 0, false);
        assert_eq!((r.event, r.swallow), (Some(Ev::Close), true));
        // The title bar's activation message (0x0086), either way: nothing of ours, the main window is not told.
        for w in [0, 1] {
            assert_eq!(react(0x0086, w, 0, false), Reaction::default(), "the activation is the window's own");
        }
        assert!(react(msg::WM_NCDESTROY, 0, 0, false).unhook);
        assert_eq!(react(0x0200, 0, 0, false), Reaction::default(), "a mouse move");
        // #432: a press on a restored window's title bar may start the move loop; a maximised window's, or one
        // elsewhere on the frame, does not concern us.
        assert_eq!(react(msg::WM_NCLBUTTONDOWN, msg::HTCAPTION, 0, false), Reaction { title_press: true, ..Reaction::default() });
        assert_eq!(react(msg::WM_NCLBUTTONDOWN, msg::HTCAPTION, 0, true), Reaction::default(), "maximised");
        assert_eq!(react(msg::WM_NCLBUTTONDOWN, 10, 0, false), Reaction::default(), "the left sizing border");
        // #423: a theme or settings change makes the title bar light again, after the window's own handling.
        for m in [msg::WM_SETTINGCHANGE, msg::WM_THEMECHANGED] {
            assert_eq!(react(m, 0, 0, false), Reaction { restyle: true, ..Reaction::default() });
        }
    }

    /// #432: Windows' snap is left out of an outside window's drag while the main window touches a screen edge
    /// (maximised, or its client's left, right or top edge within the margin of its monitor's, grown with the scale),
    /// and kept otherwise: the main window away from the edges, only its foot near the taskbar, or minimised.
    #[test]
    fn windows_snap_is_off_for_a_drag_while_the_main_window_touches_a_screen_edge() {
        let mon = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1920.0, 1080.0));
        let one = |_: Pos2| mon;
        let at = |l: f32, t: f32, r: f32, b: f32| Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b));
        let away = at(300.0, 200.0, 1500.0, 900.0);
        assert!(snap_off(at(0.0, 23.0, 1920.0, 1032.0), one, true, false, 1.0), "maximised");
        // Maximised counts as touching whatever the geometry says (here beside wide taskbars on three sides).
        let framed = at(200.0, 160.0, 1720.0, 1040.0);
        assert!(!snap_off(framed, one, false, false, 1.0));
        assert!(snap_off(framed, one, true, false, 1.0), "maximised");
        assert!(!snap_off(away, one, false, false, 1.0), "away from the edges: Windows' snap as always");
        assert!(snap_off(at(8.0, 200.0, 1000.0, 900.0), one, false, false, 1.0), "flush left");
        assert!(snap_off(at(800.0, 200.0, 1912.0, 900.0), one, false, false, 1.0), "flush right");
        assert!(snap_off(at(300.0, 31.0, 1500.0, 900.0), one, false, false, 1.0), "at the top");
        assert!(snap_off(at(-40.0, 200.0, 1000.0, 900.0), one, false, false, 1.0), "a little beyond the left edge");
        assert!(!snap_off(at(-700.0, 200.0, 1000.0, 900.0), one, false, false, 1.0), "far beyond it: its marker is off the screen");
        assert!(!snap_off(at(300.0, 200.0, 1500.0, 1040.0), one, false, false, 1.0), "only its foot near the taskbar");
        assert!(!snap_off(at(0.0, 0.0, 1920.0, 1032.0), one, true, true, 1.0), "minimised: no markers");
        // The margin grows with the main window's scale: 200 px in is outside it at 100 %, inside it at 150 %.
        let in200 = at(200.0, 200.0, 1500.0, 900.0);
        assert!(!snap_off(in200, one, false, false, 1.0));
        assert!(snap_off(in200, one, false, false, 1.5));
        // A second monitor to the right: its own edges count.
        let mon2 = Rect::from_min_max(Pos2::new(1920.0, 0.0), Pos2::new(3840.0, 1080.0));
        let one2 = |_: Pos2| mon2;
        assert!(snap_off(at(1930.0, 300.0, 3000.0, 900.0), one2, false, false, 1.0));
        assert!(!snap_off(at(2300.0, 300.0, 3400.0, 900.0), one2, false, false, 1.0));
        // A main window across two monitors (a narrow second one to the right): each edge is judged by the monitor
        // at it — its right edge near the second monitor's right edge counts, though most of it is on the first.
        let narrow = Rect::from_min_max(Pos2::new(1920.0, 0.0), Pos2::new(2880.0, 1080.0));
        let two = |p: Pos2| if p.x < 1920.0 { mon } else { narrow };
        let across = at(500.0, 300.0, 2850.0, 900.0);
        assert!(snap_off(across, two, false, false, 1.0), "the right edge, on the second monitor");
        assert!(!snap_off(across, one, false, false, 1.0), "judged by the first monitor alone it would not count");
        assert!(!snap_off(at(500.0, 300.0, 2600.0, 900.0), two, false, false, 1.0), "away from both monitors' edges");
    }

    /// #433: a button pressed on a disabled outside window (the system's WM_SETCURSOR with HTERROR and a button-down
    /// message) brings the dialog forward, the window's own handling still running; the pointer merely over it, or
    /// a press on an enabled window, does nothing of the kind.
    #[test]
    fn a_press_on_a_disabled_outside_window_brings_the_dialog_forward() {
        let set_cursor = |hit: i16, mouse: u16| react(msg::WM_SETCURSOR, 0, ((mouse as u32) << 16 | hit as u16 as u32) as isize, false);
        for mouse in [0x0201, 0x0204, 0x0207, 0x020B, 0x00A1, 0x00A4, 0x00A7, 0x00AB] {
            assert_eq!(set_cursor(msg::HTERROR, mouse), Reaction { forward: true, ..Reaction::default() }, "{mouse:#06X} on the disabled window");
        }
        assert_eq!(set_cursor(msg::HTERROR, 0x0200), Reaction::default(), "the pointer moving over it");
        assert_eq!(set_cursor(msg::HTERROR, 0x0202), Reaction::default(), "a button going up");
        assert_eq!(set_cursor(1, 0x0201), Reaction::default(), "a press in an enabled window's client");
        assert_eq!(set_cursor(msg::HTCAPTION as i16, 0x0201), Reaction::default(), "on an enabled window's title bar");
        // The dialog: activated when another window is in front (or the main window is minimised), flashed when it
        // already is in front.
        for ours in [false, true] {
            assert_eq!(dialog_forward(false, false, ours), Forward::Activate);
            assert_eq!(dialog_forward(true, true, ours), Forward::Activate, "minimised: restored");
            assert_eq!(dialog_forward(false, true, ours), Forward::Activate);
        }
        // In front: a system dialog's title bar flashes; our dialog (drawn in the main window, whose title bar is
        // our own) calls for attention in its caption.
        assert_eq!(dialog_forward(true, false, false), Forward::Flash);
        assert_eq!(dialog_forward(true, false, true), Forward::Attention);
    }

    /// #423: an outside window is a full window — its own taskbar button with the program's icon, minimise and
    /// maximise buttons — and its title bar is white: dark mode off, the caption colour white.
    #[test]
    fn an_outside_window_is_a_full_window_with_a_white_title_bar() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        let b = w.app.outside.builders.first().map(|(_, b)| b.clone()).expect("the window's builder");
        assert_ne!(b.taskbar, Some(false), "its own taskbar button");
        assert_ne!(b.minimize_button, Some(false), "a minimise button");
        assert_ne!(b.maximize_button, Some(false), "a maximise button");
        assert!(b.icon.is_some(), "the program's icon on its button");
        assert_eq!(b.active, Some(false), "not activated when made");
        assert_eq!(TITLE_BAR, [(20, 0), (35, 0x00FF_FFFF)], "DWMWA_USE_IMMERSIVE_DARK_MODE off, DWMWA_CAPTION_COLOR white");
    }

    #[test]
    fn a_copys_window_title_carries_its_number() {
        // (`pane_name`'s check: the first's name is its type's, a copy's has its number.)
        assert_eq!(window_title(PaneId::VECTOR), crate::i18n::tr("pane-title-vector"));
        assert_eq!(window_title(PaneId { kind: Pane::Vector, n: 1 }), format!("{} 2", crate::i18n::tr("pane-title-vector")));
    }

    /// Decision 2 / 3: a double click on a docked diagram's caption takes its group outside (embedded here: it
    /// is drawn as an in-window float); a double click on the outside window's title bar docks it back where it
    /// was docked.
    #[test]
    fn a_double_click_takes_a_group_out_and_its_title_bar_docks_it_back() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside);
        let spot = w.app.dock.docks[PaneId::VECTOR].spot;
        assert!(w.app.geo.dock_rects.at(PaneId::VECTOR).is_none(), "no longer docked");
        let float = w.ctx.memory(|m| m.area_rect(super::super::floating_pane_id(w.app.insts[PaneId::VECTOR].uid)));
        assert!(float.is_some(), "the embedded fallback: an in-window float");
        w.app.outside.push(PaneId::VECTOR, Ev::DockBack);
        w.idle(2);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::VECTOR].spot), (Place::Docked, spot), "back where it docked");
        assert!(w.app.geo.dock_rects.at(PaneId::VECTOR).is_some());
    }

    /// Decision 4, #426: the ✕ (or Alt+F4) of an outside window closes its front diagram as the diagram's ✕ does: the
    /// type's only diagram hides — the next tab comes to the front, the window stays — and one of several goes.
    #[test]
    fn the_close_button_closes_the_front_diagram() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        let shown = front(&w.app, PaneId::VECTOR).expect("a front tab");
        w.app.outside.push(PaneId::VECTOR, Ev::Close);
        w.idle(2);
        assert!(!w.app.panes.visible(shown), "hidden");
        assert!(w.app.dock.docks.ids().any(|u| u == shown), "the first of a type stays (hidden)");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "the group's next tab keeps the window");
        assert_ne!(front(&w.app, PaneId::VECTOR), Some(shown));
        // A copy of the frequency diagram, in front of its group, outside.
        let copy = w.app.add_copy(Pane::Frequency);
        w.idle(1);
        let head = w.app.dock.docks.host(copy);
        w.app.dock.docks[head].double_click(Pos2::new(200.0, 200.0));
        w.idle(2);
        assert_eq!((w.app.dock.docks[head].place, front(&w.app, head)), (Place::Outside, Some(copy)));
        w.app.outside.push(head, Ev::Close);
        w.idle(1);
        assert!(!w.app.panes.visible(copy), "hidden at once");
        w.idle(3);
        assert!(!w.app.dock.docks.ids().any(|u| u == copy) && w.app.insts.get(copy).is_none(), "the copy is gone (RemoveDiagram, once the frame is over)");
    }

    /// Decision 10: while a dialog of ours is up the outside windows stay where they are (and are disabled): what
    /// they asked meanwhile is dropped.
    #[test]
    fn outside_windows_stay_put_while_a_dialog_is_up() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        let shown = front(&w.app, PaneId::VECTOR).expect("a front tab");
        w.app.slots.color_dialog = Some(egui::Color32::RED);
        w.idle(2);
        assert!(w.app.slots.modal_up);
        w.app.outside.push(PaneId::VECTOR, Ev::DockBack);
        w.app.outside.push(PaneId::VECTOR, Ev::Close);
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside);
        assert!(w.app.panes.visible(shown));
        w.app.slots.color_dialog = None;
        w.idle(3);
        assert!(!w.app.slots.modal_up);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "nothing replayed after the dialog");
        assert!(w.app.panes.visible(shown));
    }

    /// #433: a press on a disabled outside window with our dialog up and in front makes the dialog's caption call for
    /// attention in the main window's next pass, though every other event of an outside window waits while a dialog
    /// is up.
    #[test]
    fn our_dialog_calls_for_attention_from_a_press_on_a_disabled_outside_window() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        w.app.slots.color_dialog = Some(egui::Color32::RED);
        w.idle(2);
        assert!(w.app.slots.modal_up);
        let key = crate::dialogs::attention_key();
        assert_eq!(w.ctx.data(|d| d.get_temp::<f64>(key)), None);
        w.app.outside.push(PaneId::VECTOR, Ev::Attention);
        w.idle(1);
        let since = w.ctx.data(|d| d.get_temp::<f64>(key)).expect("attention asked");
        assert!(since > 0.0 && crate::dialogs::attention_dim(w.ctx.input(|i| i.time) - since).is_some(), "under way");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "nothing else done");
    }

    /// Decision 19: an outside window is never stored; the workspace keeps the place it docks back to.
    #[test]
    fn an_outside_window_is_never_saved() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside);
        let mut v = std::collections::HashMap::new();
        w.app.dock.docks.store_all(&mut v);
        assert_eq!(v.get("Workspace/Vector/Place").map(String::as_str), Some("docked"));
        let mut back = Docks::one_group();
        back.restore_all(&v);
        assert_eq!((back[PaneId::VECTOR].place, back[PaneId::VECTOR].spot), (Place::Docked, w.app.dock.docks[PaneId::VECTOR].spot));
    }

    /// Decision 20 and the creation guard: where outside windows are not made a group floats in the main window,
    /// and a window that could not be made brings an outside group back inside in the same pass, at its rect.
    #[test]
    fn without_outside_windows_a_group_floats_in_the_window() {
        let mut w = W::new(false, false);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "no outside windows: an in-window float");
        w.app.outside.forced = true;
        w.idle(1);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "made where they can be");
        let rect = w.app.dock.docks[PaneId::VECTOR].float_rect;
        w.app.outside.failed = true;
        w.idle(1);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::VECTOR].float_rect), (Place::Floating, rect));
        assert!(w.ctx.memory(|m| m.area_rect(super::super::floating_pane_id(w.app.insts[PaneId::VECTOR].uid))).is_some());
    }

    fn arrow(k: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        event::key_mod(k, modifiers)
    }

    /// The vector group outside, its diagram clicked (the copy focus), the record's view at 1 sample to 25 px from
    /// its start with В1 and В2 shown at `v1` / `v2`.
    fn outside_diagram_focused(v1: usize, v2: usize) -> W {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        let canvas = w.canvas(PaneId::VECTOR, PaneId::VECTOR);
        w.child(click(canvas.center(), egui::PointerButton::Primary));
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        let d = w.app.active_doc_mut().unwrap();
        (d.xscale, d.first, d.main_cursor, d.aux_cursor, d.v_shown, d.v1_placed) = (Some(1.0), 0, v1, v2, [true, true, false], true);
        w.idle(2);
        w
    }

    /// Decision 8: with an outside diagram window focused the visor keys act on the active record's view exactly as
    /// with the view focused — В1 a sample per →, the view following it a step past its right edge (#425), Ctrl+→
    /// for В2 — and raise no window (#423). Before, they did nothing there.
    #[test]
    fn the_visor_keys_act_on_the_view_from_an_outside_window() {
        let none = egui::Modifiers::NONE;
        let mut out = outside_diagram_focused(3, 6);
        // The same with the view focused, the group outside as well (the same view's width).
        let mut view = outside_diagram_focused(3, 6);
        view.app.chrome.copy_focus = CopyFocus::View;
        let raised = out.app.outside.raised;
        let at = |w: &W| (w.app.active_doc().unwrap().main_cursor, w.app.active_doc().unwrap().first);
        let mut scrolled = false;
        for step in 0..80 {
            let before = at(&out);
            out.child(vec![arrow(egui::Key::ArrowRight, none)]);
            view.frame(vec![arrow(egui::Key::ArrowRight, none)]);
            assert_eq!(at(&out).0, before.0 + 1, "step {step}: one sample");
            assert_eq!(at(&out), at(&view), "step {step}: as the view's own key");
            scrolled |= at(&out).1 != before.1;
        }
        assert!(scrolled && at(&out).1 > 0, "the view followed the visor past its edge");
        assert_eq!(out.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "the diagram keeps the focus");
        let v2 = out.app.active_doc().unwrap().aux_cursor;
        out.child(vec![arrow(egui::Key::ArrowRight, egui::Modifiers::CTRL)]);
        assert_eq!(out.app.active_doc().unwrap().aux_cursor, v2 + 1, "Ctrl+→: В2");
        out.child(vec![arrow(egui::Key::ArrowLeft, egui::Modifiers::ALT)]);
        assert_eq!(out.app.active_doc().unwrap().main_cursor, at(&view).0, "Alt+← is a WM_SYSKEYDOWN");
        assert_eq!(out.app.outside.raised, raised, "a key raises no window");
    }

    /// Ctrl+Tab in an outside window (#647): the next record, also out of a field there, which loses the focus with what was
    /// typed; the visor keys then go to that record. Nothing with a menu of that window open, or one of the main window.
    #[test]
    fn ctrl_tab_in_an_outside_window_changes_the_record() {
        let tab = |mods| vec![event::key_mod(egui::Key::Tab, mods)];
        let (next, back) = (egui::Modifiers::CTRL, egui::Modifiers { shift: true, ..egui::Modifiers::CTRL });
        let mut w = outside_diagram_focused(3, 6);
        w.app.dispatch(Command::Demo);
        w.app.dispatch(Command::ActivateDoc(0));
        w.idle(3);
        let canvas = w.canvas(PaneId::VECTOR, PaneId::VECTOR);
        w.child(click(canvas.center(), egui::PointerButton::Primary));
        w.child(tab(next));
        w.idle(1);
        assert_eq!((w.app.active, w.app.chrome.copy_focus), (Some(1), CopyFocus::View));
        let d = w.app.active_doc_mut().unwrap();
        (d.xscale, d.first, d.main_cursor, d.v_shown, d.v1_placed) = (Some(1.0), 0, 3, [true, true, false], true);
        w.child(vec![arrow(egui::Key::ArrowRight, egui::Modifiers::NONE)]);
        assert_eq!(w.app.docs[1].main_cursor, 4, "the keys go to its view");
        // Out of a text field of the window.
        let field = egui::Id::new("a text field");
        w.stand_in(PaneId::VECTOR).1.memory_mut(|m| m.request_focus(field));
        w.child(tab(back));
        assert_eq!(w.app.active, Some(0));
        assert_eq!(w.stand_in(PaneId::VECTOR).1.memory(|m| m.focused()), None);
        // A list of a diagram's toolbar open in the window; then the list of records open in the main one.
        w.app.panes.activate(PaneId::CIRCLE);
        w.idle(2);
        let button = w.app.insts[PaneId::CIRCLE].toolbar.expect("the circle diagram").left_top() + egui::vec2(30.0, 20.0);
        w.child(click(button, egui::PointerButton::Primary));
        w.child(vec![]);
        assert!(w.app.open_list(PaneId::CIRCLE).is_some(), "the list is open");
        w.child(tab(next));
        assert!(w.app.active == Some(0) && w.app.open_list(PaneId::CIRCLE).is_some(), "a list of the window");
        w.child(vec![event::key(egui::Key::Escape)]);
        w.idle(3);
        assert!(w.app.open_list(PaneId::CIRCLE).is_none());
        let list = w.app.geo.list_buttons[0].center();
        w.frame(click(list, egui::PointerButton::Primary));
        w.idle(1);
        assert!(w.app.mdi.doc_list_open);
        w.child(tab(next));
        assert!(w.app.active == Some(0) && w.app.mdi.doc_list_open, "a list of the main window");
    }

    /// Review of final-fixes-2, Minor 4: a text field (any focused widget) in the outside window keeps the arrows;
    /// with two tab groups the keys from an outside window move the active group's record only.
    #[test]
    fn outside_visor_keys_stop_at_a_text_field_and_reach_the_active_group_only() {
        let none = egui::Modifiers::NONE;
        let mut w = outside_diagram_focused(3, 6);
        w.stand_in(PaneId::VECTOR).1.memory_mut(|m| m.request_focus(egui::Id::new("a text field")));
        w.child(vec![arrow(egui::Key::ArrowRight, none)]);
        assert_eq!(w.app.active_doc().unwrap().main_cursor, 3, "a text field has the focus");
        w.stand_in(PaneId::VECTOR).1.memory_mut(|m| m.surrender_focus(egui::Id::new("a text field")));
        w.child(vec![arrow(egui::Key::ArrowRight, none)]);
        assert_eq!(w.app.active_doc().unwrap().main_cursor, 4, "no text field: the view's key");
        // Two tab groups, the demo record in each.
        w.app.dispatch(Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        let a = w.app.active.expect("an active record");
        let o = 1 - a;
        assert_ne!(w.app.docs[a].mdi_group, w.app.docs[o].mdi_group);
        let d = &mut w.app.docs[o];
        (d.xscale, d.first, d.main_cursor, d.v_shown, d.v1_placed) = (Some(1.0), 0, 3, [true, true, false], true);
        w.idle(2);
        let (ca, other) = (w.app.docs[a].main_cursor, (w.app.docs[o].main_cursor, w.app.docs[o].first));
        w.app.chrome.copy_focus = CopyFocus::Diagram(PaneId::VECTOR);
        for _ in 0..5 {
            w.child(vec![arrow(egui::Key::ArrowRight, none)]);
        }
        assert_eq!(w.app.docs[a].main_cursor, ca + 5, "the active group's record");
        assert_eq!((w.app.docs[o].main_cursor, w.app.docs[o].first), other, "the other group's record stays");
    }

    /// The visor keys from an outside window stop at a property grid with the focus there; a docked diagram with the
    /// focus takes none (the view's own key handling only).
    #[test]
    fn a_focused_grid_outside_or_a_docked_diagram_takes_no_visor_key() {
        let none = egui::Modifiers::NONE;
        let mut w = outside_diagram_focused(3, 6);
        w.app.chrome.copy_focus = CopyFocus::Grid(PaneId::CIRCLE);
        w.child(vec![arrow(egui::Key::ArrowRight, none)]);
        assert_eq!(w.app.active_doc().unwrap().main_cursor, 3, "a property grid's focus");
        w.app.outside.push(PaneId::VECTOR, Ev::DockBack);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked);
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("docked, drawn").1;
        w.frame(click(canvas.center(), egui::PointerButton::Primary));
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        w.frame(vec![arrow(egui::Key::ArrowRight, none)]);
        w.idle(1);
        assert_eq!(w.app.active_doc().unwrap().main_cursor, 3, "a docked diagram's focus");
        w.app.chrome.copy_focus = CopyFocus::View;
        w.frame(vec![arrow(egui::Key::ArrowRight, none)]);
        assert_eq!(w.app.active_doc().unwrap().main_cursor, 4, "the view's own");
    }

    /// Decision 8: the program's shortcuts run on an outside window's input (Ctrl+C as egui-winit sends it).
    #[test]
    fn the_program_keys_run_on_an_outside_windows_input() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.outside.shown, vec![PaneId::VECTOR], "in its own window");
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        let canvas = w.canvas(PaneId::VECTOR, PaneId::VECTOR);
        w.child(click(canvas.center(), egui::PointerButton::Primary));
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        assert_eq!(w.app.clip.picture(), None);
        // (Copy is enabled with a channel selected, as the accelerator's update rule asks.)
        w.app.active_doc_mut().unwrap().selection.insert(crate::app::ChanKey::Analog(0));
        w.child(vec![egui::Event::Copy]);
        let content = w.app.insts[PaneId::VECTOR].content.expect("drawn");
        assert_eq!(w.app.clip.picture(), Some((content.width().round() as usize, content.height().round() as usize)), "Ctrl+C in the outside window copies its diagram's picture");
    }

    /// The per-frame lists are per window: a press in the main window where an outside window's diagram lies
    /// (in that window's points) does not focus it; a press in the outside window does.
    #[test]
    fn a_press_in_the_main_window_never_matches_an_outside_windows_rects() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        let lists = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).expect("the window's lists").clone();
        let canvas = lists.canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram's window").1;
        w.app.chrome.copy_focus = CopyFocus::Pane(PaneId::FREQUENCY);
        w.frame(click(canvas.center(), egui::PointerButton::Primary));
        w.idle(1);
        assert_ne!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "a press in the main window");
        w.child(click(canvas.center(), egui::PointerButton::Primary));
        w.idle(1);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "a press in the outside window");
    }

    /// Decision 7: a diagram's list opened in an outside window is drawn in that window, not in the main one.
    #[test]
    fn a_list_opened_in_an_outside_window_is_drawn_there() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        w.open_list();
        let id = crate::popmenu::area_id("fv_diag_menu", w.app.diag.serial);
        let child = w.stand_in(PaneId::VECTOR).1.clone();
        assert!(child.memory(|mm| mm.area_rect(id)).is_some() && w.ctx.memory(|mm| mm.area_rect(id)).is_none(), "in the outside window alone");
        w.idle(2);
        assert!(w.app.open_list(PaneId::VECTOR).is_some(), "the main window's passes leave it open");
        // Its arrow keys are its own: no visor of the view moves.
        w.app.panes.activate(PaneId::VECTOR);
        let before = w.app.docs[0].main_cursor;
        for k in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowUp] {
            w.child(vec![event::key(k)]);
        }
        w.idle(1);
        assert_eq!((w.app.docs[0].main_cursor, w.app.diag.menu.and_then(|m| m.pm.hot)), (before, Some(0)));
    }

    /// Important 1: each window's noted presses are its own pass's: B's are never taken by A's pass.
    #[test]
    fn key_counts_are_taken_per_window() {
        let mut k: KeyCounts<u32> = KeyCounts::default();
        k.note(2, 0);
        k.note(2, 1);
        k.note(2, 1);
        assert_eq!(k.take(1), [0; 3], "window A: nothing noted");
        assert_eq!(k.take(2), [1, 2, 0], "window B: its own");
        assert_eq!(k.take(2), [0; 3], "taken once");
        k.note(1, 2);
        assert_eq!((k.take(2), k.take(1)), ([0; 3], [0, 0, 1]));
    }

    /// Two windows outside, B (the frequency diagram) with the keyboard: its Ctrl+Insert (Event::Copy as
    /// egui-winit sends it) is dropped by B's own correction — never a program Copy — though A's pass runs first;
    /// with the press counted for B's window only, and a Ctrl+V with text on the clipboard pastes once.
    #[test]
    fn two_windows_each_correct_their_own_keys() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.double_click_caption(PaneId::FREQUENCY);
        w.idle(2);
        assert_eq!(w.app.outside.shown, vec![PaneId::VECTOR, PaneId::FREQUENCY], "A then B, in the views' order");
        w.app.active_doc_mut().unwrap().selection.insert(crate::app::ChanKey::Analog(0));
        w.app.chrome.copy_focus = CopyFocus::View;
        w.app.outside.test_keys.note(PaneId::FREQUENCY, 1);
        w.child_of(PaneId::FREQUENCY, vec![egui::Event::Copy]);
        assert!(!w.app.clip.available(), "Ctrl+Insert in B: no program copy");
        w.child_of(PaneId::FREQUENCY, vec![egui::Event::Copy]);
        assert!(w.app.clip.available(), "Ctrl+C in B copies");
        let pending = |w: &W| w.app.active_doc().unwrap().pending.len();
        w.app.outside.test_keys.note(PaneId::FREQUENCY, 0);
        w.child_of(PaneId::FREQUENCY, vec![egui::Event::Paste("x".into())]);
        w.idle(1);
        assert_eq!(pending(&w), 1, "Ctrl+V in B pastes once");
        assert_eq!(w.app.outside.test_keys.take(PaneId::FREQUENCY), [0; 3], "B's pass took B's press");
    }

    /// Important 2 / decision 19: a group stored floating (an old workspace, or one stored after a failed
    /// creation) docks in the first pass where outside windows are made; where they are not it floats as stored.
    #[test]
    fn a_restored_floating_group_docks_where_outside_windows_are_made() {
        let mut stored = Docks::one_group();
        stored[PaneId::VECTOR].double_click(Pos2::new(40.0, 60.0));
        let mut v = std::collections::HashMap::new();
        stored.store_all(&mut v);
        for forced in [true, false] {
            let mut app = demo_app();
            app.dock.docks = Docks::one_group();
            app.dock.docks.restore_all(&v);
            assert_eq!(app.dock.docks[PaneId::VECTOR].place, Place::Floating, "restored as stored");
            app.outside.forced = forced;
            let mut w = W::over(app);
            w.idle(2);
            let want = if forced { Place::Docked } else { Place::Floating };
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, want, "outside windows made: {forced}");
        }
    }

    /// Important 3: with no recent floating rect a group goes outside from its own docked place — the
    /// corner of its client where the pane was under its caption — at the first size of a diagram's window; with one (it was outside before) the window opens there.
    #[test]
    fn a_first_outside_window_opens_over_its_docked_rect() {
        let mut w = W::new(true, false);
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].float_rect, None);
        let docked = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked");
        w.double_click_caption(PaneId::FREQUENCY);
        let cap = crate::docking::pane_caption_h();
        let inset = win::frame_insets() / w.app.geo.ppp;
        let r = w.app.dock.docks[PaneId::FREQUENCY].float_rect.expect("its rect");
        assert_eq!(r.min, docked.min + egui::vec2(0.0, cap) - inset, "its client where the pane was");
        assert_eq!(r.size(), egui::vec2(1080.0, 720.0), "the first size of a diagram's window");
        // Back, then out again: the recent rect, as it was.
        let moved = r.translate(egui::vec2(33.0, 21.0));
        w.app.dock.docks[PaneId::FREQUENCY].float_rect = Some(moved);
        w.app.outside.push(PaneId::FREQUENCY, Ev::DockBack);
        w.idle(2);
        w.double_click_caption(PaneId::FREQUENCY);
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].float_rect, Some(moved));
    }

    /// Important 4: a press and its release in one pass of an outside window (its input waits for the main
    /// window's next frame): the list opened by a toolbar's button stays open (the opening press is not a press outside
    /// it), and a property grid's row takes the press.
    #[test]
    fn a_click_in_one_outside_pass_is_not_lost() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        let both = |at: Pos2, b: egui::PointerButton| vec![event::button(at, b, true), event::button(at, b, false)];
        // A toolbar's first button (the channels' list).
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        w.open_list();
        w.child(vec![event::key(egui::Key::Escape)]);
        w.idle(1);
        // The characteristics (the circle diagram in front), right click: nothing; a left click: the grid's focus.
        w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        w.idle(2);
        let grid = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).and_then(|l| l.grid.first().map(|g| g.1)).expect("the grid");
        let row = egui::pos2(grid.left() + 60.0, grid.bottom() - 20.0);
        w.child(vec![egui::Event::PointerMoved(row)]);
        w.child(both(row, egui::PointerButton::Secondary));
        w.child(vec![]);
        assert!(w.app.dock.pane_menu.is_none() && w.app.diag.menu.is_none(), "a right click opens nothing");
        w.app.chrome.copy_focus = CopyFocus::View;
        w.child(both(row, egui::PointerButton::Primary));
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE), "the grid row's press");
    }

    /// #423: a double click toggles only when both clicks land on the same tab: two quick clicks on different tabs
    /// of an outside window (or of a docked group) are two clicks; two on one tab dock that pane back alone.
    #[test]
    fn a_double_click_needs_both_clicks_on_the_same_tab() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.idle(2);
        let tab = |w: &W, p: PaneId| w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).and_then(|l| l.tabs.iter().find(|t| t.0 == p)).expect("the tab").1.center();
        let together = |w: &W| [PaneId::CIRCLE, PaneId::DIFFERENTIAL].iter().all(|&p| w.app.dock.docks.host(p) == PaneId::VECTOR) && w.app.dock.docks[PaneId::VECTOR].place == Place::Outside;
        assert!(together(&w));
        let (a, b) = (tab(&w, PaneId::CIRCLE), tab(&w, PaneId::DIFFERENTIAL));
        w.child(click(a, egui::PointerButton::Primary));
        w.child(click(b, egui::PointerButton::Primary));
        w.idle(3);
        assert!(together(&w), "two clicks on different tabs dock nothing back");
        assert_eq!(front(&w.app, PaneId::VECTOR), Some(PaneId::DIFFERENTIAL), "the second click brought its tab to the front");
        // Past the double-click time; then two clicks on one tab.
        w.idle(12);
        let b = tab(&w, PaneId::DIFFERENTIAL);
        w.child(click(b, egui::PointerButton::Primary));
        w.child(click(b, egui::PointerButton::Primary));
        w.idle(3);
        assert_eq!((w.app.dock.docks[PaneId::DIFFERENTIAL].place, w.app.dock.docks[PaneId::VECTOR].place), (Place::Docked, Place::Outside), "the double-clicked tab docks back alone");
        // The main window: two quick clicks on different tabs of a docked group float nothing.
        let mut w = W::new(true, false);
        let tab = |w: &W, p: PaneId| w.app.geo.pane_tab_rects.iter().find(|t| t.0 == p).expect("the tab").1.center();
        let (a, b) = (tab(&w, PaneId::CIRCLE), tab(&w, PaneId::VECTOR));
        w.frame(click(a, egui::PointerButton::Primary));
        w.frame(click(b, egui::PointerButton::Primary));
        w.idle(3);
        assert!([PaneId::VECTOR, PaneId::CIRCLE].iter().all(|&p| w.app.dock.docks[p].place == Place::Docked), "two clicks on different tabs float nothing");
        // A click on a tab, one elsewhere, one on the tab: no double click either.
        w.idle(12);
        let a = tab(&w, PaneId::CIRCLE);
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1.center();
        w.frame(click(a, egui::PointerButton::Primary));
        w.frame(click(canvas, egui::PointerButton::Primary));
        w.frame(click(a, egui::PointerButton::Primary));
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked, "a click between them");
        // Another button's click between them breaks it too.
        w.idle(12);
        let a = tab(&w, PaneId::CIRCLE);
        w.frame(click(a, egui::PointerButton::Primary));
        w.frame(click(canvas, egui::PointerButton::Middle));
        w.frame(click(a, egui::PointerButton::Primary));
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked, "a middle click between them");
        w.idle(12);
        let a = tab(&w, PaneId::CIRCLE);
        w.frame(click(a, egui::PointerButton::Primary));
        w.frame(click(a, egui::PointerButton::Primary));
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Outside, "two on one tab take it out");
    }

    /// #423: with an outside window shown, a click in the main window or a dialog coming up raises the main window
    /// above it (an outside window is made without activation over the active main window); a key, an idle pass or
    /// a button-down that starts a drag (channels dragged onto an outside diagram over the main window) does not, nor
    /// anything without an outside window.
    #[test]
    fn a_click_or_a_dialog_raises_the_main_window_above_the_outside_ones() {
        assert!(raise_main(true, true, false) && raise_main(true, false, true));
        assert!(!raise_main(false, true, true), "no outside window");
        assert!(!raise_main(true, false, false));
        let mut w = W::new(true, true);
        w.idle(2);
        let at = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1.center();
        w.frame(click(at, egui::PointerButton::Primary));
        assert_eq!(w.app.outside.raised, 0, "no outside window: nothing raised");
        w.double_click_caption(PaneId::VECTOR);
        let r0 = w.app.outside.raised;
        assert_eq!(r0, 0, "the click that makes the window raises nothing (the new window comes above)");
        w.idle(3);
        w.frame(vec![event::key(egui::Key::ArrowRight)]);
        assert_eq!(w.app.outside.raised, r0, "idle passes and a key raise nothing");
        w.frame(click(at, egui::PointerButton::Primary));
        assert_eq!(w.app.outside.raised, r0 + 1, "a click in the main window");
        // A button-down that starts a drag, the drag and its release: nothing raised.
        w.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        w.move_to(at + Vec2::new(60.0, 40.0));
        w.release(at + Vec2::new(60.0, 40.0));
        assert_eq!(w.app.outside.raised, r0 + 1, "a drag raises nothing");
        w.frame(click(at, egui::PointerButton::Secondary));
        assert_eq!(w.app.outside.raised, r0 + 2, "a right click raises too");
        w.frame(vec![event::key(egui::Key::Escape)]);
        w.idle(2);
        w.app.slots.color_dialog = Some(egui::Color32::RED);
        w.idle(3);
        assert!(w.app.slots.modal_up);
        assert_eq!(w.app.outside.raised, r0 + 3, "a dialog coming up, once");
    }

    /// Important 5: disabling the outside windows while one of them has the keyboard activates the main window
    /// first (the dialog is there); otherwise the activation stays where it is.
    #[test]
    fn the_main_window_is_activated_before_an_active_outside_window_is_disabled() {
        assert!(activate_main_first(true, true));
        assert!(!activate_main_first(true, false), "the main window active already");
        assert!(!activate_main_first(false, true), "enabling");
    }

    /// The window's place read back from the system (the outer corner from the main client's, the client size),
    /// not while the main window is minimised; a close request is the ✕; a menu of the window closes when the
    /// window loses the focus.
    #[test]
    fn an_outside_windows_place_close_and_focus_loss() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(1);
        let rect = |a: [f32; 4]| Some(Rect::from_min_max(Pos2::new(a[0], a[1]), Pos2::new(a[2], a[3])));
        w.app.outside.child.as_mut().unwrap().main.inner_rect = rect([10.0, 20.0, 1290.0, 880.0]);
        {
            let info = &mut w.stand_in(PaneId::VECTOR).3;
            (info.outer_rect, info.inner_rect) = (rect([100.0, 50.0, 616.0, 589.0]), rect([108.0, 81.0, 608.0, 581.0]));
        }
        w.idle(1);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(Rect::from_min_size(Pos2::new(90.0, 30.0), egui::vec2(500.0, 500.0))));
        w.app.outside.child.as_mut().unwrap().main.minimized = Some(true);
        w.stand_in(PaneId::VECTOR).3.outer_rect = rect([-32000.0, -32000.0, -31840.0, -31972.0]);
        w.idle(1);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.min), Some(Pos2::new(90.0, 30.0)), "kept while minimised");
        w.app.outside.child.as_mut().unwrap().main.minimized = Some(false);
        // #423: the window minimised or maximised on its own keeps its restored place.
        for (min, max, outer) in [(true, false, [-32000.0, -32000.0, -31840.0, -31972.0]), (false, true, [-8.0, -8.0, 1288.0, 768.0])] {
            let info = &mut w.stand_in(PaneId::VECTOR).3;
            (info.minimized, info.maximized, info.outer_rect) = (Some(min), Some(max), rect(outer));
            w.idle(1);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.min), Some(Pos2::new(90.0, 30.0)), "kept while the window is minimised ({min}) or maximised ({max})");
        }
        {
            let info = &mut w.stand_in(PaneId::VECTOR).3;
            (info.minimized, info.maximized) = (Some(false), Some(false));
        }
        w.stand_in(PaneId::VECTOR).3.outer_rect = rect([100.0, 50.0, 616.0, 589.0]);
        // A menu, then the window loses the focus.
        w.open_list();
        w.stand_in(PaneId::VECTOR).3.focused = Some(false);
        w.idle(1);
        assert!(w.app.diag.menu.is_none(), "closed with the focus gone");
        // A close request: the front diagram hides.
        w.stand_in(PaneId::VECTOR).3.events.push(egui::ViewportEvent::Close);
        w.idle(2);
        assert!(!w.app.panes.visible(PaneId::VECTOR));
    }

    /// In a window of its own too no characteristic is open at the start: a row per name at the side panel's top. One is
    /// opened there by its chevron.
    #[test]
    fn the_characteristics_start_closed_outside() {
        use crate::widgets::property_grid::grid_scroll_id;
        for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
            let mut w = W::new(true, true);
            w.double_click_caption(PaneId::VECTOR);
            w.app.dispatch(Command::ActivatePane(p));
            w.app.plane_mut(p).block_idx = 1;
            w.app.ensure_block_state(p);
            w.idle(3);
            let counts: Vec<usize> = w.app.plane(p).library.blocks[1].characteristics.iter().map(|c| c.parameters.len()).collect();
            let id = grid_scroll_id(w.app.insts[p].uid);
            let rows = |w: &mut W| w.stand_in(PaneId::VECTOR).1.data(|d| d.get_temp::<(usize, usize)>(id)).expect("drawn").1;
            assert!(counts.len() >= 2 && counts[0] > 0 && w.app.outside.lists.iter().any(|l| l.grid.iter().any(|g| g.0 == p)), "{p:?}: in its window");
            assert_eq!(rows(&mut w), counts.len(), "{p:?}");
            let grid = w.app.outside.lists.iter().find_map(|l| l.grid.iter().find(|g| g.0 == p)).expect("the grid").1;
            let r = crate::diagwin::chars::places(grid, true, 0).1;
            let at = Pos2::new(r.left() + 6.0, r.center().y);
            w.child(vec![egui::Event::PointerMoved(at)]);
            w.child(vec![event::primary(at, true)]);
            w.child(vec![event::primary(at, false)]);
            w.idle(2);
            assert_eq!(rows(&mut w), counts.len() + counts[0], "{p:?}: the first opened");
        }
    }

    /// The list of the characteristics' blocks closes as a menu does: when its window loses the focus, and when it goes.
    #[test]
    fn the_blocks_list_closes_with_its_windows_focus() {
        for lost in [true, false] {
            let mut w = W::new(true, true);
            w.double_click_caption(PaneId::VECTOR);
            w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
            w.idle(2);
            let grid = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).and_then(|l| l.grid.first().map(|g| g.1)).expect("the grid");
            let at = crate::diagwin::chars::places(grid, true, 0).0.center();
            w.child(vec![egui::Event::PointerMoved(at)]);
            w.child(vec![event::primary(at, true), event::primary(at, false)]);
            w.child(vec![]);
            assert!(w.app.insts[PaneId::CIRCLE].block_list.is_some(), "open");
            if lost {
                w.stand_in(PaneId::VECTOR).3.focused = Some(false);
            } else {
                w.app.outside.push(PaneId::VECTOR, Ev::DockBack);
            }
            w.idle(1);
            assert!(w.app.insts[PaneId::CIRCLE].block_list.is_none(), "focus lost: {lost}");
        }
    }

    /// A menu open in an outside window closes when the window goes (docked back by its title bar, which egui
    /// does not see as a press).
    #[test]
    fn a_windows_menu_closes_when_the_window_docks_back() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(1);
        w.open_list();
        w.app.outside.push(PaneId::VECTOR, Ev::DockBack);
        w.idle(1);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked);
        assert!(w.app.diag.menu.is_none());
    }

    /// A copy heading an outside group removed (its ✕): the group, handed to its next tab, keeps its window.
    #[test]
    fn a_group_keeps_its_window_when_its_heading_copy_goes() {
        let mut w = W::new(true, true);
        let (c1, c2) = (w.app.add_copy(Pane::Frequency), w.app.add_copy(Pane::Frequency));
        w.idle(1);
        // The first frequency diagram floats alone; its tabs stay docked under the first copy.
        let rect = Rect::from_min_size(Pos2::new(100.0, 100.0), egui::vec2(300.0, 200.0));
        w.app.dock.docks.float_tab(PaneId::FREQUENCY, PaneId::FREQUENCY, c1, rect);
        w.app.dispatch(Command::ActivatePane(c1));
        w.idle(1);
        assert_eq!(w.app.dock.docks.host(c2), c1);
        w.app.dock.docks[c1].double_click(Pos2::new(100.0, 100.0));
        w.idle(2);
        assert_eq!(w.app.dock.docks[c1].place, Place::Outside);
        let token = w.app.outside.token_of(c1).expect("its window");
        let (u1, u2) = (w.app.insts[c1].uid, w.app.insts[c2].uid);
        w.app.outside.push(c1, Ev::Close);
        w.idle(4);
        assert!(w.app.insts.values().all(|i| i.uid != u1), "the copy is gone");
        assert!(!w.app.dock.docks.ids().any(|u| u == c2), "the next one renumbered (#426)");
        assert_eq!(w.app.insts[c1].uid, u2);
        assert_eq!(w.app.dock.docks.host(c1), c1);
        assert_eq!(w.app.outside.token_of(c1), Some(token), "the same window");
    }

    /// #434: a diagram added into a group in an outside window brings that window forward (restored if minimised,
    /// above the main window, the focus left alone: Windows-only calls, not made here) at its next pass, once; a
    /// group docked in the main window asks nothing.
    #[test]
    fn a_new_diagram_brings_its_outside_window_forward() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside);
        w.app.dispatch(Command::AddCopy(Pane::Vector));
        w.idle(2);
        assert_eq!(w.app.outside.brought, [PaneId::VECTOR], "once");
        assert_eq!(w.app.dock.docks.host(PaneId { kind: Pane::Vector, n: 1 }), PaneId::VECTOR);
        w.app.dispatch(Command::AddCopy(Pane::Frequency));
        assert!(w.app.outside.raise.is_empty(), "a docked group asks nothing");
        w.idle(2);
        assert_eq!(w.app.outside.brought, [PaneId::VECTOR]);
        assert!(w.app.outside.raise.is_empty());
    }

    /// #426: a renumber keeps every outside window on its own diagram: №2 and №3, each alone in an outside window;
    /// №2 closes by its window's ✕ — that window goes — and №3, now №2, stays in its own window (the same token,
    /// the same rect), titled with its new number.
    #[test]
    fn outside_windows_follow_a_renumber() {
        let mut w = W::new(true, true);
        let (c1, c2) = (w.app.add_copy(Pane::Frequency), w.app.add_copy(Pane::Frequency));
        w.idle(1);
        let (ra, rb) = (Rect::from_min_size(Pos2::new(100.0, 100.0), egui::vec2(300.0, 200.0)), Rect::from_min_size(Pos2::new(500.0, 150.0), egui::vec2(320.0, 220.0)));
        w.app.dock.docks.float_tab(c2, PaneId::FREQUENCY, c1, rb);
        w.idle(2);
        w.app.dock.docks.float_tab(c1, PaneId::FREQUENCY, PaneId::FREQUENCY, ra);
        w.idle(2);
        assert_eq!((w.app.dock.docks[c1].place, w.app.dock.docks[c2].place), (Place::Outside, Place::Outside));
        let (ta, tb) = (w.app.outside.token_of(c1).expect("№2's window"), w.app.outside.token_of(c2).expect("№3's window"));
        assert_ne!(ta, tb);
        let (u3, float3) = (w.app.insts[c2].uid, w.app.dock.docks[c2].float_rect);
        w.app.outside.push(c1, Ev::Close);
        w.idle(4);
        assert_eq!(w.app.pane_ids(Pane::Frequency), [PaneId::FREQUENCY, c1]);
        assert_eq!(w.app.insts[c1].uid, u3, "№3 is №2");
        assert_eq!((w.app.dock.docks[c1].place, w.app.dock.docks[c1].float_rect), (Place::Outside, float3), "in its own place");
        assert_eq!(w.app.outside.token_of(c1), Some(tb), "in its own window");
        assert!(w.app.outside.head_of(ta).is_none(), "the closed one's window is gone");
        assert_eq!(window_title(c1), format!("{} 2", crate::i18n::tr("pane-title-frequency")));
    }

    /// A right click whose press and release share a pass while a diagram's list is open closes it and opens nothing (as
    /// when they come in two passes), in the main window and in an outside window; a click on the list's button and
    /// another press in one pass leave no list either.
    #[test]
    fn a_one_pass_right_click_with_a_menu_open_closes_it() {
        let sec = egui::PointerButton::Secondary;
        let both = |at: Pos2| vec![egui::Event::PointerMoved(at), event::button(at, sec, true), event::button(at, sec, false)];
        let click = |at: Pos2| vec![egui::Event::PointerMoved(at), event::primary(at, true), event::primary(at, false)];
        let button = |w: &W| w.app.insts[PaneId::CIRCLE].toolbar.expect("the circle diagram").left_top() + egui::vec2(30.0, 20.0);
        for outside in [false, true] {
            // The docked circle diagram, then in a window of its own group.
            let mut w = W::new(outside, outside);
            if outside {
                w.double_click_caption(PaneId::VECTOR);
            }
            w.app.panes.activate(PaneId::CIRCLE);
            w.idle(2);
            let run = |w: &mut W, events: Vec<egui::Event>| if outside { w.child(events) } else { let _ = w.frame(events); };
            let a = button(&w);
            let b = a + egui::vec2(150.0, 300.0);
            run(&mut w, click(a));
            run(&mut w, vec![]);
            assert!(w.app.open_list(PaneId::CIRCLE).is_some(), "outside {outside}: open");
            run(&mut w, both(b));
            run(&mut w, vec![]);
            w.idle(2);
            assert!(w.app.diag.menu.is_none() && w.app.dock.pane_menu.is_none(), "outside {outside}: the one-pass right click closes it");
            let mut events = click(a);
            events.push(event::primary(b, true));
            run(&mut w, events);
            run(&mut w, vec![event::primary(b, false)]);
            run(&mut w, vec![]);
            assert!(w.app.diag.menu.is_none(), "outside {outside}: press, release, press in one pass");
        }
    }

    /// The trace switch is off when unset, empty or `0`.
    #[test]
    fn an_empty_or_zero_log_switch_is_off() {
        assert_eq!(log_switch(None), None);
        assert_eq!(log_switch(Some("".into())), None);
        assert_eq!(log_switch(Some("0".into())), None);
        assert_eq!(log_switch(Some("C:/t/o.log".into())), Some("C:/t/o.log".into()));
    }

    /// The pane tab row in an outside window fits the window (the system sizes it, not its content); drawn as an
    /// in-window float (embedded) the tabs keep their names' widths and the window does not grow pass after pass.
    #[test]
    fn an_outside_windows_tab_row_fits_it_and_nothing_grows() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.idle(1);
        let rect = |a: [f32; 4]| Some(Rect::from_min_max(Pos2::new(a[0], a[1]), Pos2::new(a[2], a[3])));
        w.app.outside.child.as_mut().unwrap().main.inner_rect = rect([0.0, 0.0, 1320.0, 860.0]);
        {
            let info = &mut w.stand_in(PaneId::VECTOR).3;
            (info.outer_rect, info.inner_rect) = (rect([100.0, 50.0, 316.0, 389.0]), rect([108.0, 81.0, 308.0, 381.0]));
        }
        w.idle(3);
        let tabs = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).expect("drawn").tabs.clone();
        assert!(!tabs.is_empty(), "the group's tabs (as many as fit, the front one among them)");
        let right = tabs.iter().map(|(_, r)| r.right()).fold(0.0, f32::max);
        assert!(right <= 200.5, "the row fits the 200-point window: {right}");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.size()), Some(egui::vec2(200.0, 300.0)), "the window's size is the system's");
        // Embedded: an in-window float, its tabs at their names' widths, its size settled.
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        w.idle(3);
        let size = w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.size());
        w.idle(5);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.size()), size, "no growth pass after pass");
    }

    /// A diagram's list open in the main window does not stop a one-pass click on an outside window's toolbar: the list
    /// opens there, as with two passes.
    #[test]
    fn a_one_pass_click_outside_with_a_list_open_in_the_main_window() {
        let mut w = W::new(true, true);
        w.app.dock.docks.float_tab(PaneId::DIFFERENTIAL, PaneId::VECTOR, PaneId::VECTOR, Rect::from_min_size(Pos2::new(100.0, 100.0), egui::vec2(500.0, 500.0)));
        w.app.dock.docks[PaneId::DIFFERENTIAL].place = Place::Outside;
        w.app.panes.activate(PaneId::CIRCLE);
        w.idle(2);
        let pri = egui::PointerButton::Primary;
        let m = w.app.insts[PaneId::CIRCLE].toolbar.expect("the docked circle diagram").left_top() + egui::vec2(30.0, 20.0);
        w.frame(vec![egui::Event::PointerMoved(m), event::button(m, pri, true)]);
        w.frame(vec![event::button(m, pri, false)]);
        w.idle(1);
        assert_eq!(w.app.diag.menu.map(|x| x.pane), Some(PaneId::CIRCLE), "open in the main window");
        let a = w.app.insts[PaneId::DIFFERENTIAL].toolbar.expect("outside").left_top() + egui::vec2(30.0, 20.0);
        w.child_of(PaneId::DIFFERENTIAL, vec![egui::Event::PointerMoved(a)]);
        w.child_of(PaneId::DIFFERENTIAL, vec![event::button(a, pri, true), event::button(a, pri, false)]);
        w.child_of(PaneId::DIFFERENTIAL, vec![]);
        assert_eq!(w.app.diag.menu.map(|x| x.pane), Some(PaneId::DIFFERENTIAL), "moved to the outside window");
    }

    /// A scene of a 1000 × 800 main window: the documents on the left, one docked group (the frequency diagram)
    /// on the right.
    fn scene() -> DropScene {
        let client = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0));
        DropScene { frame: client.expand(8.0), client, docs: Rect::from_min_max(Pos2::new(0.0, 100.0), Pos2::new(600.0, 800.0)), targets: vec![(PaneId::FREQUENCY, Rect::from_min_max(Pos2::new(650.0, 100.0), Pos2::new(1000.0, 800.0)))], ungrown: Vec::new(), last: Vec::new() }
    }

    /// Unit outside-drag: the drop decision is the marker under the pointer — the centre of the five-way group
    /// over a docked group tabs into it, its sides dock beside it, the frame's edge markers on that edge, over the
    /// documents the inner edges — none elsewhere, and none at all with Ctrl held.
    #[test]
    fn the_drop_decision_is_the_marker_under_the_pointer_unless_ctrl_is_held() {
        use crate::docking::Edge;
        let sc = scene();
        let target = sc.targets[0].1;
        let at = |p: Pos2, ctrl: bool| drop_at(&sc.markers(Some(p)), p, ctrl);
        let five = crate::docking::five_way(target, true);
        assert_eq!(at(five[4].0.center(), false), Some(Drop::Tab), "the centre over the docked group");
        assert_eq!(at(five[0].0.center(), false), Some(Drop::Beside(Edge::Left)), "its left side");
        assert_eq!(at(five[4].0.center(), true), None, "Ctrl held: nothing docks");
        let edges = crate::docking::edge_markers(sc.frame);
        assert_eq!(at(edges[0].0.center(), false), Some(Drop::Edge(Edge::Left, true)), "the frame's left edge");
        let inner = crate::docking::five_way(sc.docs, false);
        assert_eq!(at(inner[2].0.center(), false), Some(Drop::Edge(Edge::Top, false)), "the documents' top side");
        assert_eq!(at(Pos2::new(120.0, 700.0), false), None, "over the documents, off the markers");
        assert_eq!(at(Pos2::new(-200.0, 300.0), false), None, "outside the main window");
        // The docked size a drop takes comes from the client, the target, or the documents.
        assert_eq!(sc.area(Drop::Edge(Edge::Left, true), None), sc.client);
        assert_eq!(sc.area(Drop::Beside(Edge::Left), Some(target)), target);
        assert_eq!(sc.area(Drop::Edge(Edge::Top, false), None), sc.docs);
    }

    /// The move loop of an outside window's title bar: a loop that never passes the drag distance (a click, the
    /// double click's first loop) shows no markers and never docks, wherever it ends; past it the markers show
    /// over the main window (in screen pixels, the one under the pointer hot, with its preview), and the loop
    /// ending on a marker docks there — not with Ctrl held, not when Esc gave the move up.
    #[test]
    fn a_move_loop_docks_on_a_marker_only_after_a_real_drag() {
        let view = MoveView { scene: scene(), origin: Pos2::new(200.0, 100.0), ppp: 1.25, fsize: Vec2::new(300.0, 200.0), last: None };
        let px = |p: Pos2| view.origin + p.to_vec2() * view.ppp;
        let centre = crate::docking::five_way(view.scene.targets[0].1, true)[4].0.center();
        let (start, r0, r1) = (Pos2::new(150.0, 40.0), Rect::from_min_size(Pos2::new(100.0, 20.0), Vec2::new(400.0, 300.0)), Rect::from_min_size(Pos2::new(900.0, 300.0), Vec2::new(400.0, 300.0)));
        let mut st = None;
        // A click: under the drag distance (4 points at 125 %: 5 pixels).
        assert_eq!(move_message(&mut st, MoveMsg::Enter(r0), start, false, &view), MoveOut::default());
        assert_eq!(move_message(&mut st, MoveMsg::Moving(r0), start + Vec2::new(5.0, -5.0), false, &view), MoveOut::default(), "within the distance: no markers");
        assert_eq!(move_message(&mut st, MoveMsg::Exit(r0), px(centre), false, &view), MoveOut::default(), "a click never docks");
        assert_eq!(move_message(&mut st, MoveMsg::Enter(r0), start, false, &view), MoveOut::default());
        assert_eq!(move_message(&mut st, MoveMsg::Exit(r0), px(centre), false, &view), MoveOut::default(), "a loop of no length (the double click's first)");
        // A drag onto the centre marker.
        move_message(&mut st, MoveMsg::Enter(r0), start, false, &view);
        let out = move_message(&mut st, MoveMsg::Moving(r1), px(centre), false, &view);
        let list = out.overlay.expect("the markers show");
        let hot: Vec<_> = list.iter().filter(|(_, l)| *l == Look::Marker(Drop::Tab, true)).collect();
        assert_eq!(hot.len(), 1, "the centre is hot: {list:?}");
        assert!(hot[0].0.contains(px(centre)), "in screen pixels");
        assert_eq!(list.iter().filter(|(_, l)| *l == Look::Preview).count(), 2, "the tab preview: the pane and its tab");
        assert_eq!(list.iter().filter(|(_, l)| matches!(l, Look::Marker(..))).count(), 9, "four edges and the five-way group");
        let out = move_message(&mut st, MoveMsg::Exit(r1), px(centre), false, &view);
        assert_eq!(out, MoveOut { overlay: Some(Vec::new()), event: Some(Ev::Dock(Drop::Tab, Some(PaneId::FREQUENCY))) }, "docked there, the markers taken down");
        // Ctrl held: the markers show, none hot, and nothing docks.
        move_message(&mut st, MoveMsg::Enter(r0), start, true, &view);
        let out = move_message(&mut st, MoveMsg::Moving(r1), px(centre), true, &view);
        assert!(out.overlay.expect("shown").iter().all(|(_, l)| !matches!(l, Look::Marker(_, true) | Look::Preview)));
        assert_eq!(move_message(&mut st, MoveMsg::Exit(r1), px(centre), true, &view).event, None, "Ctrl: no dock");
        // Esc: the window back where it began.
        move_message(&mut st, MoveMsg::Enter(r0), start, false, &view);
        move_message(&mut st, MoveMsg::Moving(r1), px(centre), false, &view);
        assert_eq!(move_message(&mut st, MoveMsg::Exit(r0), px(centre), false, &view).event, None, "given up by Esc");
        // Ended on no marker: it stays outside.
        move_message(&mut st, MoveMsg::Enter(r0), start, false, &view);
        move_message(&mut st, MoveMsg::Moving(r1), px(Pos2::new(120.0, 700.0)), false, &view);
        assert_eq!(move_message(&mut st, MoveMsg::Exit(r1), px(Pos2::new(120.0, 700.0)), false, &view).event, None);
    }

    /// The markers' windows look as the in-window markers: a white box with its outline, the accent triangle, hot
    /// in the checked colour, transparent outside the rounded box; the preview the accent at 24 % in an accent
    /// frame (premultiplied BGRA).
    #[test]
    fn the_marker_windows_pixels() {
        use crate::docking::Edge;
        use crate::theme::{ACCENT, CHECKED, WINDOW};
        let argb = |c: egui::Color32| (u32::from(c.a()) << 24) | (u32::from(c.r()) << 16) | (u32::from(c.g()) << 8) | u32::from(c.b());
        let (w, h) = (36usize, 35usize);
        let cold = overlay_pixels(Look::Marker(Drop::Edge(Edge::Left, true), false), w, h, 1.0);
        let hot = overlay_pixels(Look::Marker(Drop::Edge(Edge::Left, true), true), w, h, 1.0);
        assert_eq!(cold[0], 0, "outside the box: transparent");
        assert_eq!(cold[17 * w + 8], argb(WINDOW), "the box");
        assert_eq!(hot[17 * w + 8], argb(CHECKED), "the hot box");
        assert_eq!(cold[17 * w + 26], argb(ACCENT), "the triangle (pointing left)");
        let tab = overlay_pixels(Look::Marker(Drop::Tab, false), 31, 30, 1.0);
        assert_eq!(tab[8 * 31 + 15], argb(ACCENT), "the small pane's title band");
        let pre = overlay_pixels(Look::Preview, 20, 10, 1.0);
        assert_eq!((pre[0], pre[5 * 20 + 10]), (argb(ACCENT), argb(ACCENT.gamma_multiply(0.24))));
    }

    /// Decision 2 (drag out): a caption drag floats the group in the main window while the pointer is inside it;
    /// once the pointer leaves the main window's client the group goes outside at the pointer less the grab, and
    /// follows it while the button is held; the button-up (the main window holds the mouse) leaves it outside.
    #[test]
    fn a_caption_drag_that_leaves_the_main_window_takes_the_group_outside() {
        let windows = win::top_levels().len();
        let mut w = W::new(true, false);
        let at = w.press_caption(PaneId::VECTOR);
        w.move_to(at + Vec2::new(-60.0, 80.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "inside: a float in the main window");
        let grab = w.app.dock.drag.expect("dragged").1;
        let out = Pos2::new(-40.0, 300.0);
        w.move_to(out);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "left the main window: outside");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.size()), Some(egui::vec2(1080.0, 720.0)), "for the first time: the first size");
        assert_eq!(w.app.outside.drag_out, Some(PaneId::VECTOR));
        assert!(!w.app.outside.overlay.is_empty(), "markers recorded");
        assert_eq!(win::top_levels().len(), windows, "while they show: no window of ours made on the desktop the tests run on");
        let further = Pos2::new(-90.0, 330.0);
        w.move_to(further);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.min), Some(further - grab), "the window follows the pointer");
        w.release(further);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.drag, w.app.outside.drag_out), (Place::Outside, None, None), "the button-up ends the drag outside");
        assert!(w.app.outside.overlay.is_empty());
        assert_eq!(win::top_levels().len(), windows, "no window of ours was made on the desktop the tests run on");
    }

    /// The interim rule is gone: a drag that never left the main window and ends on no marker leaves the group
    /// where it was (docked as before); a pane tab pulled out goes back into its group; with Ctrl held a drop on a
    /// marker does not dock either. Where outside windows are not made it stays a float where it was let go.
    #[test]
    fn a_drag_inside_that_ends_on_no_marker_leaves_the_group_where_it_was() {
        let mut w = W::new(true, false);
        let docked = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
        let at = w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(600.0, 600.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        w.release(Pos2::new(600.0, 600.0));
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "back where it was, not outside");
        let back = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked again");
        assert!((back.min - docked.min).length() < 2.0 && (back.size() - docked.size()).length() < 2.0, "{docked:?} → {back:?}");
        let _ = at;
        // A tab pulled out and let go inside.
        w.app.dispatch(Command::ActivatePane(PaneId::VECTOR));
        w.idle(2);
        w.press_tab(PaneId::CIRCLE);
        w.move_to(Pos2::new(600.0, 600.0));
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Floating, "pulled out");
        w.release(Pos2::new(600.0, 600.0));
        assert_eq!((w.app.dock.docks[PaneId::CIRCLE].place, w.app.dock.docks.host(PaneId::CIRCLE)), (Place::Docked, w.app.dock.docks.host(PaneId::VECTOR)), "back in its group");
        // Ctrl held, released on the frequency group's centre marker: back where it was, not tabbed.
        w.held = egui::Modifiers::CTRL;
        w.press_caption(PaneId::VECTOR);
        let centre = crate::docking::five_way(w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked"), true)[4].0.center();
        w.move_to(centre);
        w.release(centre);
        w.held = egui::Modifiers::NONE;
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked);
        assert_ne!(w.app.dock.docks.host(PaneId::VECTOR), w.app.dock.docks.host(PaneId::FREQUENCY), "Ctrl: not tabbed into the frequency group");
        // No outside windows: the float stays where it was let go (as before #156).
        let mut w = W::new(false, false);
        w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(600.0, 600.0));
        w.release(Pos2::new(600.0, 600.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        w.press_caption(PaneId::FREQUENCY);
        w.move_to(Pos2::new(-60.0, 600.0));
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Floating, "no outside windows: the drag cannot take it out");
        w.release(Pos2::new(-60.0, 600.0));
    }

    /// A pane tab pulled out of its group and on out of the main window goes outside alone.
    #[test]
    fn a_tab_dragged_out_of_the_main_window_goes_outside_alone() {
        let mut w = W::new(true, false);
        w.app.dispatch(Command::ActivatePane(PaneId::VECTOR));
        w.idle(2);
        w.press_tab(PaneId::CIRCLE);
        w.move_to(Pos2::new(600.0, 600.0));
        w.move_to(Pos2::new(1400.0, 500.0));
        w.release(Pos2::new(1400.0, 500.0));
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Outside);
        assert_eq!(w.app.dock.docks.host(PaneId::CIRCLE), PaneId::CIRCLE, "alone");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "its group stays");
    }

    /// Decision 21: from a maximised main window a drag cannot leave it — the group stays a float in it and is
    /// back where it was at the release; the double click still takes it outside.
    #[test]
    fn a_maximised_main_window_keeps_the_drag_and_the_double_click_takes_it_out() {
        let mut w = W::new(true, false);
        w.own.main.maximized = Some(true);
        w.idle(1);
        w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(600.0, 600.0));
        w.move_to(Pos2::new(600.0, 900.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "the pointer below the window (the taskbar): still inside");
        w.release(Pos2::new(600.0, 900.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "back where it was");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, None, "with the floating rect it had (none): the drag's is no place it was");
        let docked = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "the double click goes outside");
        let r = w.app.dock.docks[PaneId::VECTOR].float_rect.expect("its window's rect");
        assert!((r.min.y - docked.top()).abs() < 60.0 && (r.min.x - docked.left()).abs() < 60.0, "over its docked rect, not where the drag was let go: {r:?} {docked:?}");
    }

    /// A drag that took its group outside and comes back over the main window shows the markers in their own
    /// windows (above the dragged one; none drawn in the main window) and docks on the one it is released on.
    #[test]
    fn a_drag_back_over_the_main_window_shows_the_markers_windows_and_docks() {
        let windows = win::top_levels().len();
        let mut w = W::new(true, false);
        w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(-40.0, 300.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside);
        let centre = crate::docking::five_way(w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked"), true)[4].0.center();
        w.move_to(centre);
        assert!(w.app.outside.overlay.iter().any(|(r, l)| *l == Look::Marker(Drop::Tab, true) && r.contains(centre)), "the hot centre in its window: {:?}", w.app.outside.overlay);
        assert_eq!(win::top_levels().len(), windows, "while they show: recorded, never made on the desktop the tests run on");
        w.release(centre);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks.host(PaneId::VECTOR)), (Place::Docked, w.app.dock.docks.host(PaneId::FREQUENCY)), "tabbed into the frequency group");
        assert!(w.app.outside.overlay.is_empty(), "the markers taken down");
        assert_eq!(win::top_levels().len(), windows, "the markers' windows were recorded, never made on the desktop the tests run on");
    }

    /// A diagram docked back by a marker after it was outside is as deep as it was last docked, not half the main window
    /// (its window is 1080 wide): by its title bar's move loop, and by a drag inside the main window. One never
    /// docked takes its window's size.
    #[test]
    fn a_diagram_docked_back_is_as_deep_as_it_was() {
        use crate::docking::{Edge, LastDocked, Spot};
        let mut w = W::new(true, true);
        w.app.dock.docks[PaneId::VECTOR].extent = Some(360.0);
        w.app.dock.docks[PaneId::VECTOR].gen += 1;
        w.idle(2);
        assert_eq!(w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked").width(), 360.0);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.width()), Some(1080.0));
        assert_eq!(w.app.outside.scene.last.iter().map(|l| l.1).collect::<Vec<_>>(), [LastDocked { width: true, extent: 360.0 }], "the move loop's preview knows it");
        w.app.outside.push(PaneId::VECTOR, Ev::Dock(Drop::Edge(Edge::Left, true), None));
        w.idle(3);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::VECTOR].extent), (Place::Docked, Some(360.0)), "the title bar's drag");
        // A drag inside the main window, its recent window 1080 wide.
        w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(700.0, 500.0));
        let scene = w.app.outside.scene.clone();
        let right = crate::docking::edge_markers(scene.frame)[1].0.center();
        w.move_to(right);
        w.release(right);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].spot, w.app.dock.docks[PaneId::VECTOR].extent), (Spot::Edge { edge: Edge::Right, outer: true }, Some(360.0)), "a drag inside");
        // At the bottom a width says nothing: the window's height, half the area at most.
        w.double_click_caption(PaneId::VECTOR);
        w.app.outside.push(PaneId::VECTOR, Ev::Dock(Drop::Edge(Edge::Bottom, true), None));
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].extent, Some(scene.client.height() / 2.0));
        // Not docked in this run: its window's width, half the area at most.
        w.double_click_caption(PaneId::VECTOR);
        w.app.dock.docks[PaneId::VECTOR].last_docked = None;
        w.app.outside.push(PaneId::VECTOR, Ev::Dock(Drop::Edge(Edge::Left, true), None));
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].extent, Some(scene.client.width() / 2.0));
    }

    /// #530, review: two groups side by side in one block, each pulled out and docked at the left edge: each is as wide as
    /// it was itself, not as the block (its head's extent is the whole block's).
    #[test]
    fn a_group_of_a_split_block_docks_back_at_its_own_width() {
        use crate::docking::{Edge, Spot};
        for unit in [PaneId::VECTOR, PaneId::FREQUENCY] {
            let mut w = W::new(true, true);
            for (u, spot, extent) in [(PaneId::VECTOR, Spot::Edge { edge: Edge::Right, outer: true }, 620.0), (PaneId::FREQUENCY, Spot::Beside(PaneId::VECTOR, Edge::Right), 300.0)] {
                let d = &mut w.app.dock.docks[u];
                (d.spot, d.extent, d.gen) = (spot, Some(extent), d.gen + 1);
            }
            w.idle(3);
            let own = w.app.geo.dock_rects.at(unit).expect("docked").width();
            assert!((250.0..330.0).contains(&own), "{unit:?} is {own} wide in the block");
            w.double_click_caption(unit);
            w.app.outside.push(unit, Ev::Dock(Drop::Edge(Edge::Left, true), None));
            w.idle(3);
            let back = w.app.geo.dock_rects.at(unit).expect("docked back").width();
            assert!((back - own).abs() <= crate::docking::SLOT_GAP_PX, "{unit:?}: {own} wide, back {back}");
        }
    }

    /// The last docked extent counts for the first drag of a pane too, with outside windows and without them.
    #[test]
    fn a_first_drag_inside_keeps_the_docked_width() {
        use crate::docking::{Edge, Spot};
        for outside in [true, false] {
            let mut w = W::new(outside, false);
            let d = &mut w.app.dock.docks[PaneId::VECTOR];
            (d.extent, d.gen) = (Some(360.0), d.gen + 1);
            w.idle(3);
            w.press_caption(PaneId::VECTOR);
            w.move_to(Pos2::new(700.0, 500.0));
            let left = crate::docking::edge_markers(w.ctx.screen_rect().expand(8.0))[0].0.center();
            w.move_to(left);
            w.release(left);
            assert_eq!((w.app.dock.docks[PaneId::VECTOR].spot, w.app.dock.docks[PaneId::VECTOR].extent), (Spot::Edge { edge: Edge::Left, outer: true }, Some(360.0)), "outside windows: {outside}");
        }
    }

    /// The preview is as deep as the drop will be: half the area at most, on an edge as beside a pane.
    #[test]
    fn the_preview_is_as_deep_as_the_drop() {
        use crate::docking::{dock_extent, Edge};
        let s = scene();
        let host = Some(s.targets[0].1);
        for size in [Vec2::new(300.0, 200.0), Vec2::new(1080.0, 720.0)] {
            for e in Edge::ALL {
                for d in [Drop::Edge(e, true), Drop::Edge(e, false), Drop::Beside(e)] {
                    let r = s.preview(d, host, size)[0];
                    let deep = if e.vertical() { r.width() } else { r.height() };
                    assert_eq!(deep, dock_extent(d, size, s.area(d, host)), "{d:?} {size:?}");
                }
            }
        }
    }

    /// The dock a move loop asks for: into a docked group, on a frame edge; a target no longer docked leaves the
    /// window outside; while a dialog is up nothing happens.
    #[test]
    fn the_move_loops_dock_is_applied_as_a_drop() {
        use crate::docking::{Edge, Spot};
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        w.app.outside.push(PaneId::VECTOR, Ev::Dock(Drop::Tab, Some(PaneId::FREQUENCY)));
        w.idle(2);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::VECTOR].spot), (Place::Docked, Spot::Tab(PaneId::FREQUENCY)));
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        w.app.outside.push(PaneId::VECTOR, Ev::Dock(Drop::Edge(Edge::Left, true), None));
        w.idle(2);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::VECTOR].spot), (Place::Docked, Spot::Edge { edge: Edge::Left, outer: true }));
        // The frequency group outside too: no longer a target.
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::FREQUENCY);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::FREQUENCY].place), (Place::Outside, Place::Outside));
        w.app.outside.push(PaneId::VECTOR, Ev::Dock(Drop::Tab, Some(PaneId::FREQUENCY)));
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "the target is not docked");
        w.app.slots.color_dialog = Some(egui::Color32::RED);
        w.idle(2);
        w.app.outside.push(PaneId::VECTOR, Ev::Dock(Drop::Edge(Edge::Left, true), None));
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "a dialog is up");
    }

    /// Decision 9: channels dragged from the oscillogram over an outside diagram (the main window holds the
    /// mouse; the pointer read in screen points) are added to it at the release — not to the docked diagram the
    /// outside window lies over.
    #[test]
    fn channels_dropped_on_an_outside_diagram_are_added_to_it() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        let target = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).and_then(|l| l.drop_targets.iter().find(|(p, _)| *p == PaneId::VECTOR)).expect("the vector diagram takes drops").1;
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the docked frequency diagram").1;
        // The outside window lies over the docked frequency diagram: its target's centre on that diagram's.
        let main = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(1320.0, 860.0));
        w.own.main.inner_rect = Some(main);
        let size = w.stand_in(PaneId::VECTOR).1.screen_rect().size();
        let inner = Rect::from_min_size(main.min + freq.center().to_vec2() - target.center().to_vec2(), size);
        {
            let info = &mut w.stand_in(PaneId::VECTOR).3;
            (info.inner_rect, info.outer_rect) = (Some(inner), Some(inner.expand2(Vec2::new(8.0, 0.0)).with_min_y(inner.top() - 31.0).with_max_y(inner.bottom() + 8.0)));
        }
        w.idle(2);
        let p = freq.center();
        assert!(w.app.over_outside(&w.ctx, p), "the pointer is over the outside window");
        w.app.outside.under = Some(PaneId::VECTOR);
        let serial = w.app.active_doc().unwrap().serial;
        let flags = |w: &W| (w.app.active_doc().unwrap().chans[0].on_vector, w.app.active_doc().unwrap().chans[0].on_freq);
        assert_eq!(flags(&w), (false, false));
        egui::DragAndDrop::set_payload(&w.ctx, crate::lanes::ChanDrag { chans: vec![0], computed: vec![], axes: vec![], digital: vec![], doc: serial, from: None });
        w.frame(vec![egui::Event::PointerMoved(p)]);
        w.frame(vec![]);
        assert_eq!(crate::lanes::drop_picture(&w.ctx), crate::dragcursor::Drop::Move, "the move-drop cursor over the outside diagram");
        w.frame(vec![event::primary(p, false)]);
        w.idle(1);
        assert_eq!(flags(&w), (true, false), "added to the outside vector diagram, not the frequency one under it");
    }

    /// A channel drag released over an outside window's title bar (no diagram there) that lies over the
    /// oscillogram: the lane under it takes nothing (the window is in the way, as an in-window float is).
    #[test]
    fn a_channel_drop_on_an_outside_windows_title_bar_is_not_a_lanes() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.idle(2);
        let view = w.app.geo.view_rects.expect("the view").1;
        let p = Pos2::new(view.center().x, view.top() + 40.0);
        let main = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(1320.0, 860.0));
        w.own.main.inner_rect = Some(main);
        let size = w.stand_in(PaneId::VECTOR).1.screen_rect().size();
        // The window's client 15 points below the pointer: the pointer on its title bar.
        let inner = Rect::from_min_size(main.min + p.to_vec2() + Vec2::new(-100.0, 15.0), size);
        {
            let info = &mut w.stand_in(PaneId::VECTOR).3;
            (info.inner_rect, info.outer_rect) = (Some(inner), Some(Rect::from_min_max(inner.min - Vec2::new(8.0, 31.0), inner.max + Vec2::new(8.0, 8.0))));
        }
        w.idle(2);
        assert!(w.app.over_outside(&w.ctx, p));
        w.app.active_doc_mut().unwrap().set.modified = false;
        let (serial, selection) = (w.app.active_doc().unwrap().serial, w.app.active_doc().unwrap().selection.clone());
        egui::DragAndDrop::set_payload(&w.ctx, crate::lanes::ChanDrag { chans: vec![1], computed: vec![], axes: vec![], digital: vec![], doc: serial, from: None });
        w.frame(vec![egui::Event::PointerMoved(p)]);
        w.frame(vec![event::primary(p, false)]);
        w.idle(1);
        let d = w.app.active_doc().unwrap();
        assert!(!d.set.modified && d.selection == selection, "no lane took the channel (no combine, no move)");
    }

    /// Important 2 (round 2): two outside windows overlap where the channels are let go: the one Windows finds
    /// under the pointer (the top one) takes them, whatever order the windows were drawn in; over neither of ours
    /// (another window on top) none does.
    #[test]
    fn overlapping_outside_windows_the_one_under_the_pointer_takes_the_channels() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::FREQUENCY);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        assert_eq!(w.app.outside.shown, vec![PaneId::VECTOR, PaneId::FREQUENCY], "the vector window drawn first");
        let main = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(1320.0, 860.0));
        w.own.main.inner_rect = Some(main);
        // Both windows' clients at the same place on the screen: their diagrams overlap.
        let at = Rect::from_min_size(Pos2::new(300.0, 200.0), Vec2::new(400.0, 300.0));
        for head in [PaneId::VECTOR, PaneId::FREQUENCY] {
            let info = &mut w.stand_in(head).3;
            (info.inner_rect, info.outer_rect) = (Some(at), Some(Rect::from_min_max(at.min - Vec2::new(8.0, 31.0), at.max + Vec2::new(8.0, 8.0))));
        }
        w.idle(2);
        let target = |w: &W, head: PaneId| w.app.outside.lists.iter().find(|l| l.head == Some(head)).and_then(|l| l.drop_targets.iter().find(|(p, _)| *p == head)).expect("its diagram takes drops").1;
        let (tv, tf) = (target(&w, PaneId::VECTOR), target(&w, PaneId::FREQUENCY));
        let common = tv.intersect(tf);
        assert!(common.is_positive(), "the diagrams overlap: {tv:?} {tf:?}");
        let p = at.min + common.center().to_vec2() - main.min.to_vec2();
        let serial = w.app.active_doc().unwrap().serial;
        let flags = |w: &W| (w.app.active_doc().unwrap().chans[0].on_vector, w.app.active_doc().unwrap().chans[0].on_freq);
        let drop = |w: &mut W| {
            egui::DragAndDrop::set_payload(&w.ctx, crate::lanes::ChanDrag { chans: vec![0], computed: vec![], axes: vec![], digital: vec![], doc: serial, from: None });
            w.frame(vec![egui::Event::PointerMoved(p)]);
            w.frame(vec![event::primary(p, false)]);
            w.idle(1);
        };
        // Another program's window on top: nothing.
        w.app.outside.under = None;
        drop(&mut w);
        assert_eq!(flags(&w), (false, false), "not one of ours under the pointer");
        // The frequency window on top (drawn second, so not the first found by its rect).
        w.app.outside.under = Some(PaneId::FREQUENCY);
        drop(&mut w);
        assert_eq!(flags(&w), (false, true), "the frequency window is the one under the pointer");
        w.app.outside.under = Some(PaneId::VECTOR);
        drop(&mut w);
        assert_eq!(flags(&w), (true, true), "now the vector window");
    }

    /// Minor 3 (round 2): an outside window covers the main window by its client and its title bar, not by the
    /// invisible resize border around them.
    #[test]
    fn an_outside_windows_visible_rect_leaves_out_the_resize_border() {
        let client = Rect::from_min_max(Pos2::new(108.0, 81.0), Pos2::new(608.0, 581.0));
        let outer = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(616.0, 589.0));
        assert_eq!(visible_rect(Some(outer), Some(client)), Some(Rect::from_min_max(Pos2::new(108.0, 50.0), Pos2::new(608.0, 581.0))));
        assert_eq!(visible_rect(None, Some(client)), Some(client));
        assert_eq!(visible_rect(Some(outer), None), Some(outer));
    }

    /// Important 3 (round 2): a drag whose button is let go where the main window does not hear it (Windows has
    /// the button up or the capture elsewhere, or the main window lost the focus) ends after a moment as a release
    /// on no marker: taken outside, it stays there, its markers go and it no longer follows the pointer; one still
    /// inside is back where it was; egui's stale button starts no new drag. A dialog coming up ends it at once.
    #[test]
    fn a_drag_whose_release_never_comes_ends_as_a_release_on_no_marker() {
        let mut w = W::new(true, false);
        w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(-40.0, 300.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside);
        assert!(!w.app.outside.overlay.is_empty(), "markers shown");
        // The button let go over another program's window: Windows knows, egui does not.
        w.app.outside.input_lost = true;
        w.idle(1);
        assert!(w.app.dock.drag.is_some(), "not at once: the release may still be on its way");
        w.idle(8);
        assert_eq!((w.app.dock.drag, w.app.outside.drag_out), (None, None), "ended");
        assert!(w.app.outside.overlay.is_empty(), "the markers taken down");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside, "it had left: it stays outside");
        let rect = w.app.dock.docks[PaneId::VECTOR].float_rect;
        w.app.outside.input_lost = false;
        // Back over the main window, egui still holding the button: no following, no new drag from a caption.
        let freq = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked");
        w.move_to(Pos2::new(freq.left() + 60.0, freq.top() + 8.0));
        w.move_to(Pos2::new(400.0, 500.0));
        assert_eq!((w.app.dock.drag, w.app.dock.docks[PaneId::VECTOR].float_rect, w.app.dock.docks[PaneId::FREQUENCY].place), (None, rect, Place::Docked), "nothing follows, nothing starts");
        w.release(Pos2::new(400.0, 500.0));
        // The main window loses the focus during a drag still inside it: back where it was.
        let mut w = W::new(true, false);
        w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(600.0, 600.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        w.own.main.focused = Some(false);
        w.idle(8);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.drag), (Place::Docked, None), "focus lost: back where it was");
        w.own.main.focused = Some(true);
        // Back with egui still holding the button pressed on that caption: it does not come off again.
        w.move_to(Pos2::new(620.0, 640.0));
        w.idle(2);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.drag), (Place::Docked, None), "the stale button drags nothing");
        w.release(Pos2::new(620.0, 640.0));
        // A dialog of ours comes up: at once.
        w.press_caption(PaneId::VECTOR);
        w.move_to(Pos2::new(-40.0, 300.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Outside);
        w.app.slots.color_dialog = Some(egui::Color32::RED);
        w.idle(2);
        assert_eq!((w.app.dock.drag, w.app.dock.docks[PaneId::VECTOR].place), (None, Place::Outside), "a dialog ends the drag");
    }
}

