//! The ribbon's content as data (design `docs/design/2026-12-09-castor-layout.md` §1, §2 and `layout.png`): the five
//! groups, every button with its kind, face, command and place (at 100 %, measured from the drawing), the width each
//! narrow-window step needs and the plan for a given width. No drawing and no egui state here: `ribbon.rs` paints and
//! wires what this file lists.
//!
//! Places are in design points at 100 %: a group's items are placed from the group's left edge, the buttons' band
//! starts [`BAND_TOP`] under the ribbon's top, the small buttons stand on three rows. The groups follow each other
//! with the gaps the drawing has, and a 1 pt vertical separator in the middle of each gap but the last.

use crate::app::{Command, Pane, ValueMode};
use crate::chansel::ChanFlag;
use crate::icons::RibbonIcon;
use crate::lanecmd::HideKind;

/// A big button's size (icon 56 in a 66 box, the label under it).
pub const BIG: (f32, f32) = (82.0, 95.0);
/// A small button's side.
pub const SMALL: f32 = 28.0;
/// The slider's size (button 13).
pub const SLIDER: (f32, f32) = (28.0, 61.0);
/// The drop-down's size (button 35).
pub const DROP: (f32, f32) = (64.0, 28.0);
/// The top of the buttons' band under the ribbon's top edge.
pub const BAND_TOP: f32 = 19.0;
/// The three rows of small buttons from the band's top: 28 high, 95 in all like a big button.
pub const ROWS: [f32; 3] = [0.0, 33.5, 67.0];
/// The separators' extent under the ribbon's top edge.
pub const SEP_Y: (f32, f32) = (13.0, 123.0);
/// The captions' vertical centre under the ribbon's top edge.
pub const CAPTION_Y: f32 = 128.0;
/// Where the first group starts and the room after the last.
pub const LEFT_PAD: f32 = 21.0;
pub const RIGHT_PAD: f32 = 15.0;
/// The gap between two icon-only buttons of a narrow step.
pub const NARROW_GAP: f32 = 10.0;

/// What kind a button is (design §2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Big,
    Small,
    Slider,
    Drop,
}

/// What a button's face shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Face {
    /// An icon from the set.
    Icon(RibbonIcon),
    /// A text label (a language key; its size and width are the registered slot `face`).
    Text(&'static str),
    /// «Kст»: the first letter, the rest as small offset text.
    Ratio(&'static str),
    /// The two-position slider of button 13.
    Slider,
    /// The scale drop-down of button 35.
    Scale,
}

/// What a button does.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Run a command.
    Cmd(Command),
    /// Open the application menu (button 1).
    File,
    /// Primary / secondary values (button 13): a click flips them.
    Values,
    /// The scale drop-down (button 35): a click opens the menu of scales.
    Scale,
    /// A function that is not built yet: a disabled placeholder.
    Later,
}

/// One button.
#[derive(Clone, Debug)]
pub struct Spec {
    /// The number in the design's drawing.
    pub n: u8,
    pub kind: Kind,
    pub face: Face,
    /// A big button's label (a language key), also its tooltip's name when it is icon-only.
    pub label: Option<&'static str>,
    pub act: Act,
    /// The tooltip's id: `tip-<id>-title` and `tip-<id>-desc` in the language files.
    pub tip: &'static str,
    /// Left, top, width, height from the group's left edge and the band's top.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Spec {
    /// The key of the tooltip's title.
    pub fn tip_title(&self) -> String {
        format!("tip-{}-title", self.tip)
    }
    /// The key of the tooltip's sentence.
    pub fn tip_desc(&self) -> String {
        format!("tip-{}-desc", self.tip)
    }
    /// A not yet built function.
    pub fn is_later(&self) -> bool {
        self.act == Act::Later
    }
}

/// One group: its buttons, its width, its caption and the gap after it.
#[derive(Clone, Debug)]
pub struct Group {
    pub items: Vec<Spec>,
    pub width: f32,
    /// The caption's key (the groups File and Analysis have none).
    pub caption: Option<&'static str>,
    /// The caption's centre as a span `(from, to)` from the group's left edge.
    pub caption_span: (f32, f32),
    /// The label of the group collapsed into one drop-down (key, slot id) and the icon on it.
    pub collapsed: (&'static str, &'static str, RibbonIcon),
    /// The gap to the next group and where the separator lies in it.
    pub gap: Option<(f32, f32)>,
}

fn at(n: u8, kind: Kind, face: Face, act: Act, tip: &'static str, x: f32, y: f32) -> Spec {
    let (w, h) = match kind {
        Kind::Big => BIG,
        Kind::Small => (SMALL, SMALL),
        Kind::Slider => SLIDER,
        Kind::Drop => DROP,
    };
    Spec { n, kind, face, label: None, act, tip, x, y, w, h }
}

fn big(n: u8, icon: RibbonIcon, label: &'static str, act: Act, tip: &'static str, x: f32) -> Spec {
    Spec { label: Some(label), ..at(n, Kind::Big, Face::Icon(icon), act, tip, x, 0.0) }
}

fn icon(n: u8, icon: RibbonIcon, act: Act, tip: &'static str, x: f32, row: usize) -> Spec {
    at(n, Kind::Small, Face::Icon(icon), act, tip, x, ROWS[row])
}

fn text(n: u8, key: &'static str, act: Act, tip: &'static str, x: f32, row: usize) -> Spec {
    at(n, Kind::Small, Face::Text(key), act, tip, x, ROWS[row])
}

fn cmd(c: Command) -> Act {
    Act::Cmd(c)
}

/// The big buttons that become small icon-only ones in a narrow window (5–9 and 38), as the spec of their small
/// form at `x`.
fn shrunk(mut s: Spec, x: f32) -> Spec {
    s.kind = Kind::Small;
    s.x = x;
    s.y = (BIG.1 - SMALL) / 2.0;
    s.w = SMALL;
    s.h = SMALL;
    s
}

/// The groups at a window width step: `narrow` makes buttons 5–9 and 38 small icon-only buttons (design §1, step 1).
pub fn groups(narrow: bool) -> Vec<Group> {
    use RibbonIcon as I;
    // 1–4
    let file = Group {
        items: vec![
            big(1, I::File, "ribbon-group-file", Act::File, "file", 0.0),
            icon(2, I::Undo, cmd(Command::Undo), "undo", 94.0, 0),
            icon(3, I::Redo, cmd(Command::Redo), "redo", 94.0, 1),
            icon(4, I::Save, cmd(Command::Save), "save", 94.0, 2),
        ],
        width: 122.0,
        caption: None,
        caption_span: (0.0, 122.0),
        collapsed: ("ribbon-group-file", "button", I::File),
        gap: Some((19.0, 8.5)),
    };
    // 5–8
    let mut diagrams = vec![
        big(5, I::VectorDiagram, "ribbon-label-vector", cmd(Command::TogglePane(Pane::Vector)), "vector", 0.0),
        big(6, I::FrequencyDiagram, "ribbon-label-frequency", cmd(Command::TogglePane(Pane::Frequency)), "frequency", 94.0),
        big(7, I::RxDiagram, "ribbon-label-rx", cmd(Command::TogglePane(Pane::Circle)), "rx", 188.0),
        big(8, I::DifferentialDiagram, "ribbon-label-differential", cmd(Command::TogglePane(Pane::Differential)), "differential", 281.0),
    ];
    let mut diagrams_w = 363.0;
    if narrow {
        for (k, s) in diagrams.iter_mut().enumerate() {
            *s = shrunk(s.clone(), k as f32 * (SMALL + NARROW_GAP));
        }
        diagrams_w = 4.0 * SMALL + 3.0 * NARROW_GAP;
    }
    let diagrams = Group {
        items: diagrams,
        width: diagrams_w,
        caption: Some("ribbon-group-diagrams"),
        caption_span: (0.0, diagrams_w),
        collapsed: ("ribbon-group-diagrams", "collapsed", I::VectorDiagram),
        gap: Some((24.0, 12.0)),
    };
    // 9–37: the shrunken channels button pulls every column 54 to the left.
    let dx = if narrow { -54.0 } else { 0.0 };
    let channels = big(9, I::Channels, "ribbon-label-channels", cmd(Command::ChannelsDialog), "channels", 0.0);
    let channels = if narrow { shrunk(channels, 0.0) } else { channels };
    let mut slider = at(13, Kind::Slider, Face::Slider, Act::Values, "values", 127.0 + dx, ROWS[0]);
    slider.h = SLIDER.1;
    let view_items = vec![
        channels,
        text(10, "ribbon-hide-analog", cmd(Command::HideLanes(HideKind::Analog)), "hide-analog", 92.0 + dx, 0),
        text(11, "ribbon-hide-discrete", cmd(Command::HideLanes(HideKind::Digital)), "hide-discrete", 92.0 + dx, 1),
        text(12, "ribbon-hide-unchanged", cmd(Command::HideLanes(HideKind::Unchanged)), "hide-unchanged", 92.0 + dx, 2),
        slider,
        at(14, Kind::Small, Face::Ratio("ribbon-ratio"), cmd(Command::Coefficients), "ratio", 127.0 + dx, ROWS[2]),
        text(15, "ribbon-instant-values", cmd(Command::SetValueMode(ValueMode::Instant)), "instant", 177.0 + dx, 0),
        text(16, "ribbon-rms-mode", cmd(Command::SetValueMode(ValueMode::Rms)), "rms-mode", 177.0 + dx, 1),
        text(17, "ribbon-dft", Act::Later, "dft", 177.0 + dx, 2),
        text(18, "ribbon-minmax", cmd(Command::StatsRow(0)), "minmax", 213.0 + dx, 0),
        text(19, "ribbon-rms-row", cmd(Command::StatsRow(1)), "rms-row", 213.0 + dx, 1),
        text(20, "ribbon-h1", cmd(Command::StatsRow(2)), "h1", 213.0 + dx, 2),
        text(21, "ribbon-remove-dc", cmd(Command::ToggleFlag(ChanFlag::RemoveDc)), "remove-dc", 250.0 + dx, 0),
        text(22, "ribbon-invert", cmd(Command::ToggleFlag(ChanFlag::Invert)), "invert", 250.0 + dx, 1),
        text(23, "ribbon-lim", Act::Later, "lim", 250.0 + dx, 2),
        icon(24, I::VerticalVisor(1), cmd(Command::ToggleVizir(0)), "visor-v1", 303.0 + dx, 0),
        icon(25, I::VerticalVisor(2), cmd(Command::ToggleVizir(1)), "visor-v2", 303.0 + dx, 1),
        icon(26, I::VerticalVisor(3), cmd(Command::ToggleVizir(2)), "visor-v3", 303.0 + dx, 2),
        icon(27, I::HorizontalVisor(1), cmd(Command::ToggleVizir(3)), "visor-h1", 339.0 + dx, 0),
        icon(28, I::HorizontalVisor(2), cmd(Command::ToggleVizir(4)), "visor-h2", 339.0 + dx, 1),
        icon(29, I::BindVisors, Act::Later, "bind", 339.0 + dx, 2),
        icon(30, I::IntervalMark, cmd(Command::CommentMode(3)), "interval", 379.0 + dx, 0),
        icon(31, I::TimeMark, cmd(Command::CommentMode(1)), "time-mark", 379.0 + dx, 1),
        icon(32, I::TextMark, Act::Later, "text-mark", 379.0 + dx, 2),
        icon(33, I::VerticalZoomIn, cmd(Command::ZoomY(true)), "zoom-v-in", 429.0 + dx, 0),
        icon(34, I::HorizontalZoomIn, cmd(Command::ZoomX(true)), "zoom-h-in", 429.0 + dx, 1),
        at(35, Kind::Drop, Face::Scale, Act::Scale, "scale", 429.0 + dx, ROWS[2]),
        icon(36, I::VerticalZoomOut, cmd(Command::ZoomY(false)), "zoom-v-out", 465.0 + dx, 0),
        icon(37, I::HorizontalZoomOut, cmd(Command::ZoomX(false)), "zoom-h-out", 465.0 + dx, 1),
    ];
    let view_w = 493.0 + dx;
    let view = Group {
        items: view_items,
        width: view_w,
        caption: Some("ribbon-group-view"),
        caption_span: (92.0 + dx, view_w + 17.5),
        collapsed: ("ribbon-group-view", "caption", I::Channels),
        gap: Some((35.0, 17.5)),
    };
    // 38–41
    let create = big(38, I::Create, "ribbon-label-create", cmd(Command::QuickAnalysis), "create", 0.0);
    let (create, col, editing_w) = if narrow { (shrunk(create, 0.0), SMALL + 17.0, SMALL + 17.0 + SMALL) } else { (create, 99.0, 127.0) };
    let editing = Group {
        items: vec![
            create,
            icon(39, I::Copy, cmd(Command::Copy), "copy", col, 0),
            icon(40, I::Paste, cmd(Command::Paste), "paste", col, 1),
            icon(41, I::Sync, Act::Later, "sync", col, 2),
        ],
        width: editing_w,
        caption: Some("ribbon-group-editing"),
        caption_span: (0.0, editing_w),
        collapsed: ("ribbon-group-editing", "collapsed", I::Create),
        gap: Some((34.0, 17.0)),
    };
    // 42
    let analysis = Group {
        items: vec![big(42, I::ProtectionAnalysis, "ribbon-group-analysis", Act::Later, "analysis", 0.0)],
        width: BIG.0,
        caption: None,
        caption_span: (0.0, BIG.0),
        collapsed: ("ribbon-group-analysis", "button", I::ProtectionAnalysis),
        gap: None,
    };
    vec![file, diagrams, view, editing, analysis]
}

/// How the ribbon is laid out at a width (design §1 "Narrow windows").
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Buttons 5–9 and 38 are small icon-only buttons (the third step).
    pub narrow: bool,
    /// The groups collapsed into one drop-down each, indexed like [`groups`].
    pub collapsed: [bool; 5],
    /// Step 4: the groups still do not fit, the ribbon scrolls with arrow buttons.
    pub scrolls: bool,
    /// The content's width in this plan.
    pub total: f32,
}

/// The width of a group in a plan.
fn width_of(g: &Group, collapsed: bool) -> f32 {
    if collapsed {
        BIG.0
    } else {
        g.width
    }
}

/// The content's width: the padding, the groups and the gaps between them (a collapsed group is one big drop-down).
pub fn total_width(groups: &[Group], collapsed: &[bool; 5]) -> f32 {
    LEFT_PAD + groups.iter().zip(collapsed).map(|(g, &c)| width_of(g, c) + g.gap.map_or(0.0, |x| x.0)).sum::<f32>() + RIGHT_PAD
}

/// The plan for `avail` (the ribbon's width at 100 %): the first layout that fits, trying the steps in order, and
/// none is taken while the full ribbon fits (the maintainer, 2026-12-11): (1) Diagrams collapses into one drop-down;
/// (2) Editing collapses too (Analysis is one big button already: collapsing it would not narrow it); (3) buttons 5–9
/// and 38 become small, with Diagrams still a drop-down (Editing, small, is narrower than its drop-down and shows
/// again); (4) the ribbon scrolls.
pub fn plan(avail: f32) -> Plan {
    let wide = groups(false);
    let narrow = groups(true);
    let steps: [(bool, [bool; 5]); 4] = [
        (false, [false; 5]),
        (false, [false, true, false, false, false]),
        (false, [false, true, false, true, false]),
        (true, [false, true, false, false, false]),
    ];
    for (small, collapsed) in steps {
        let t = total_width(if small { &narrow } else { &wide }, &collapsed);
        if t <= avail {
            return Plan { narrow: small, collapsed, scrolls: false, total: t };
        }
    }
    let collapsed = steps[3].1;
    Plan { narrow: true, collapsed, scrolls: true, total: total_width(&narrow, &collapsed) }
}

/// Where each group starts (its left edge from the ribbon's left edge) in a plan.
pub fn starts(groups: &[Group], collapsed: &[bool; 5]) -> Vec<f32> {
    let mut x = LEFT_PAD;
    groups
        .iter()
        .zip(collapsed)
        .map(|(g, &c)| {
            let at = x;
            x += width_of(g, c) + g.gap.map_or(0.0, |g| g.0);
            at
        })
        .collect()
}

/// The x of each separator (the middle of the gaps) in a plan.
pub fn separators(groups: &[Group], collapsed: &[bool; 5]) -> Vec<f32> {
    let starts = starts(groups, collapsed);
    groups.iter().zip(collapsed).zip(&starts).filter_map(|((g, &c), &x)| g.gap.map(|(_, sep)| x + width_of(g, c) + sep)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wide_layout_is_the_drawings() {
        let g = groups(false);
        let none = [false; 5];
        // The drawing is 1335 wide; the groups start where it puts them.
        assert_eq!(total_width(&g, &none), 1335.0);
        assert_eq!(starts(&g, &none), vec![21.0, 162.0, 549.0, 1077.0, 1238.0]);
        assert_eq!(separators(&g, &none), vec![151.5, 537.0, 1059.5, 1221.0]);
        // 41 buttons plus the slider and the drop-down: numbers 1..=42 once each.
        let mut n: Vec<u8> = g.iter().flat_map(|g| g.items.iter().map(|s| s.n)).collect();
        n.sort();
        assert_eq!(n, (1..=42).collect::<Vec<u8>>());
        let big: Vec<u8> = g.iter().flat_map(|g| g.items.iter().filter(|s| s.kind == Kind::Big).map(|s| s.n)).collect();
        assert_eq!(big, [1, 5, 6, 7, 8, 9, 38, 42]);
    }

    #[test]
    fn the_not_yet_built_buttons_are_placeholders() {
        let later: Vec<u8> = groups(false).iter().flat_map(|g| g.items.iter().filter(|s| s.is_later()).map(|s| s.n)).collect();
        assert_eq!(later, [17, 23, 29, 32, 41, 42]);
    }

    #[test]
    fn the_narrow_steps_come_in_the_maintainers_order() {
        let (w, n) = (groups(false), groups(true));
        let none = [false; 5];
        let diag = [false, true, false, false, false];
        let diag_edit = [false, true, false, true, false];
        // Nothing happens while the full ribbon fits.
        let full = total_width(&w, &none);
        let p = plan(full);
        assert_eq!((p.narrow, p.collapsed, p.scrolls), (false, none, false));
        // Step 1: only Diagrams becomes a drop-down; the buttons stay big (Channels, Create).
        let p = plan(full - 1.0);
        assert_eq!((p.narrow, p.collapsed, p.scrolls), (false, diag, false), "{p:?}");
        let w1 = total_width(&w, &diag);
        assert_eq!(plan(w1).collapsed, diag);
        // Step 2: Editing collapses too.
        let p = plan(w1 - 1.0);
        assert_eq!((p.narrow, p.collapsed, p.scrolls), (false, diag_edit, false), "{p:?}");
        let w2 = total_width(&w, &diag_edit);
        assert_eq!(plan(w2).collapsed, diag_edit);
        // Step 3: the buttons 5-9 and 38 shrink (Editing shows again, narrower than its drop-down).
        let p = plan(w2 - 1.0);
        assert_eq!((p.narrow, p.collapsed, p.scrolls), (true, diag, false), "{p:?}");
        let small: Vec<u8> = n.iter().flat_map(|g| g.items.iter().filter(|s| s.kind == Kind::Small && [5, 6, 7, 8, 9, 38].contains(&s.n)).map(|s| s.n)).collect();
        assert_eq!(small, [5, 6, 7, 8, 9, 38]);
        // Step 4: the ribbon scrolls; the window's minimum is 866.
        let w3 = total_width(&n, &diag);
        assert!(!plan(w3).scrolls);
        let p = plan(w3 - 1.0);
        assert!(p.scrolls && p.narrow && p.collapsed == diag, "{p:?}");
        assert!(plan(866.0).scrolls);
        // Every step is narrower than the one before.
        assert!(full > w1 && w1 > w2 && w2 > w3, "{full} {w1} {w2} {w3}");
    }

    #[test]
    fn items_stay_inside_their_group_and_the_band() {
        for narrow in [false, true] {
            for (i, g) in groups(narrow).iter().enumerate() {
                for s in &g.items {
                    assert!(s.x >= 0.0 && s.x + s.w <= g.width + 0.01, "{} {} in group {}", s.n, narrow, i);
                    assert!(s.y >= 0.0 && s.y + s.h <= BIG.1 + 0.01, "{} {}", s.n, narrow);
                }
            }
        }
    }

    /// Every text the ribbon draws is a key of both shipped languages, and every one in a fixed slot is registered in
    /// the slot registry (which the registry's own test then fits in uk and en at every DPI step); every button has a
    /// tooltip title and, unless it is a placeholder, a sentence.
    #[test]
    fn every_ribbon_text_is_a_registered_key_in_both_languages() {
        let _g = crate::i18n::isolate();
        let registered = |key: &str, slot: &str| crate::i18n::fit::slots_of(key).any(|s| s.id == slot);
        let mut keys: Vec<(String, &str)> = Vec::new();
        for narrow in [false, true] {
            for g in groups(narrow) {
                if let Some(c) = g.caption {
                    keys.push((c.to_owned(), "caption"));
                }
                keys.push((g.collapsed.0.to_owned(), g.collapsed.1));
                for s in &g.items {
                    match s.face {
                        Face::Text(k) | Face::Ratio(k) => keys.push((k.to_owned(), "face")),
                        Face::Slider => {
                            keys.push(("ribbon-primary".into(), "slider"));
                            keys.push(("ribbon-secondary".into(), "slider"));
                        }
                        Face::Icon(_) | Face::Scale => {}
                    }
                    if let Some(l) = s.label {
                        keys.push((l.to_owned(), "button"));
                    }
                }
            }
        }
        for (key, slot) in &keys {
            assert!(registered(key, slot), "{key} ({slot}) is not in the slot registry");
        }
        for lang in ["uk", "en"] {
            crate::i18n::set_language(lang);
            for (key, _) in &keys {
                assert!(crate::i18n::tr_try(key, None).is_some_and(|t| !t.is_empty()), "{key} in {lang}");
            }
            for g in groups(false) {
                for s in &g.items {
                    assert!(crate::i18n::tr_try(&s.tip_title(), None).is_some(), "{} in {lang}", s.tip_title());
                    assert!(s.is_later() || crate::i18n::tr_try(&s.tip_desc(), None).is_some(), "{} in {lang}", s.tip_desc());
                }
            }
            assert!(crate::i18n::tr_try("tooltip-coming-later", None).is_some());
        }
    }

    #[test]
    fn the_tooltip_keys_follow_the_id() {
        let g = groups(false);
        let s = &g[0].items[1];
        assert_eq!((s.tip_title().as_str(), s.tip_desc().as_str()), ("tip-undo-title", "tip-undo-desc"));
    }
}
