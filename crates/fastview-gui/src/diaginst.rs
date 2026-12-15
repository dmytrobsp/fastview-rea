//! One diagram's own state (#156). Every diagram pane — the first of its type and each copy — has a
//! [`DiagramInst`]: its view (zoom and pan, what its last paint measured, its toolbar) and its type's options.
//!
//! The first diagram of a type belongs to the record, as before copies existed: its options follow the active
//! record's settings (`track_settings`).

use crate::app::{App, Pane, PaneId};
use crate::diagram::PlaneView;
use crate::diagram_ui::PlaneGeom;
use eframe::egui::Rect;

/// A diagram's options (each type reads its own; the others are kept unused).
#[derive(Debug, Clone, PartialEq)]
pub struct DiagOpts {
    /// The vector diagram (MENU 355): angles in radians, directions only, the values table, the angle reference
    /// channel (none: absolute angles).
    pub vec_radians: bool,
    pub vec_direction_only: bool,
    pub vec_show_values: bool,
    pub vec_angle_ref: Option<String>,
    /// The circle diagram: the readout at cursor 1 (0 none, 1 Re ± jIm, 2 |·|∠), only the samples between the
    /// cursors (SightsOnly), the reset characteristics shown (ShowOffCharacteristics).
    pub circle_readout: u8,
    pub circle_between_cursors: bool,
    pub circle_show_reset: bool,
    /// The differential diagram (`Diff Chart`): SightsOnly, ShowOffCharacteristics (on), ViewChannelType.
    pub diff_between: bool,
    pub diff_show_reset: bool,
    pub diff_values: bool,
    /// The frequency diagram: periods in the window, the harmonics, percent labels, percent of the true RMS
    /// instead of the fundamental.
    pub freq_periods: usize,
    pub freq_harmonics: usize,
    pub freq_percent: bool,
    pub freq_use_rms: bool,
}

impl Default for DiagOpts {
    fn default() -> Self {
        DiagOpts {
            vec_radians: false,
            vec_direction_only: false,
            vec_show_values: true,
            vec_angle_ref: None,
            circle_readout: 0,
            circle_between_cursors: false,
            circle_show_reset: true,
            diff_between: false,
            diff_show_reset: true,
            diff_values: false,
            freq_periods: 1,
            freq_harmonics: 10,
            // `Frequency Chart/ShowPersents` 0 = percent (`0x46f470`).
            freq_percent: true,
            freq_use_rms: false,
        }
    }
}

/// One diagram's own state.
#[derive(Clone)]
pub struct DiagramInst {
    pub opts: DiagOpts,
    /// The circle / differential plane's zoom and pan.
    pub view: PlaneView,
    /// What the plane's last paint measured, for the toolbar's zoom / pan commands (which the original also checks
    /// against the current layout).
    pub geom: Option<PlaneGeom>,
    /// The pane's toolbar as last drawn: a wheel over a plane's reaches the plane (the pane's window procedure
    /// `0x436220` posts every WM_MOUSEWHEEL on to its diagram window; the toolbar has no wheel handler, so Windows
    /// hands its wheel to the pane).
    pub toolbar: Option<Rect>,
    /// The world rectangle the plane showed last frame; open polypoints are closed against it
    /// (`fvb_core::geom::evaluate_in_view`).
    pub char_view: Option<fvb_core::geom::View>,
}

impl DiagramInst {
    /// A diagram of type `kind` as the program starts it.
    pub fn new(kind: Pane) -> DiagramInst {
        // The differential window pans to the lower left once after its first paint (ctor flag `+0x4c0`).
        let view = PlaneView { initial_pending: kind == Pane::Differential, ..Default::default() };
        DiagramInst { opts: DiagOpts::default(), view, geom: None, toolbar: None, char_view: None }
    }
}

impl App {
    /// Diagram `p`'s options.
    pub fn opts(&self, p: PaneId) -> &DiagOpts {
        &self.insts[p].opts
    }

    pub fn opts_mut(&mut self, p: PaneId) -> &mut DiagOpts {
        &mut self.insts[p].opts
    }
}
