//! The groups [`App`](super::App)'s fields are kept in, each with the values the program starts with (its `Default`).
//! What fits no group (the documents, the library, the settings, a dialog family's own state) is a field of `App`.

use super::{ChanKey, ColorTarget, CommentEdit, CopyFocus, PaneId, PaneMap};
use eframe::egui;

/// What the last frame drew and where, in points: hit tests, the copy pictures, the printing and the tests read it.
/// Nothing here is a setting or is saved.
pub struct FrameGeo {
    /// Screen pixels per point, for pictures at the screen's resolution.
    pub ppp: f32,

    // the oscillogram view
    /// Width of the oscillogram view at the last layout (for the whole-record fit).
    pub view_width: f32,
    /// The channel panel's width at the last layout.
    pub view_left: f32,
    /// The oscillogram view's rect and its client part (without the scroll
    /// bars) as last drawn — the size of copy's picture.
    pub view_rects: Option<(egui::Rect, egui::Rect)>,

    // the diagrams' panes
    /// The frame client: the edge markers' rect.
    pub dock_client: egui::Rect,
    /// Each docked group's pane rect this frame (by the group's own unit).
    pub dock_rects: PaneMap<egui::Rect>,
    /// What each docked or slid-out group's width holds of the growth for the characteristics' panel this frame.
    pub grown: PaneMap<crate::docking::Grown>,
    /// Each slid-out group's pane rect this frame.
    pub dock_areas: PaneMap<egui::Rect>,
    /// For each pinned (auto-hidden) group, the rect of the edge strip that holds its buttons.
    pub dock_strips: PaneMap<egui::Rect>,
    /// What each pinned group's strip buttons saw this frame.
    pub strip_hits: PaneMap<crate::views::StripHit>,
    /// The width / height of the strips on the left, right, top and bottom
    /// edges this frame (0: none): the ribbon, bars and status row make
    /// room for them.
    pub strip_inset: [f32; 4],
    /// Each slid-out group's divider rect.
    pub dock_dividers: PaneMap<egui::Rect>,
    /// The diagram windows (the canvas, without toolbar or property grid)
    /// as last drawn.
    pub pane_canvas: Vec<(PaneId, egui::Rect)>,
    /// The circle / differential property grids as last drawn, by pane.
    pub pane_grid: Vec<(PaneId, egui::Rect)>,
    /// Each slid-out group's diagram windows and grids in `pane_canvas` /
    /// `pane_grid`: [canvas from, to, grid from, to] (drawn last).
    pub slid_ranges: PaneMap<[usize; 4]>,
    /// The diagram windows that take a channel drop (the circle's: its grid
    /// and diagram, not its toolbar), as last drawn.
    pub drop_targets: Vec<(PaneId, egui::Rect)>,
    /// Each diagram window's rect as it was last drawn, kept while its pane
    /// is hidden (a hidden window keeps its size; copy of a focused hidden
    /// diagram takes its picture).
    pub canvas_memo: Vec<(PaneId, egui::Rect)>,
    /// The diagram tab strips' tabs this frame.
    pub pane_tab_rects: Vec<(PaneId, egui::Rect)>,

    // the document area
    /// The area the groups were last laid out in.
    pub mdi_area: egui::Rect,
    /// Each group's window (with its edge) as last laid out.
    pub mdi_wins: Vec<egui::Rect>,
    /// What each group's documents get (its window less its edge) as last
    /// laid out; the press that activates a group is tested against them
    /// before anything is drawn.
    pub mdi_rects: Vec<egui::Rect>,
    /// Each group's tab strip as last drawn.
    pub mdi_strips: Vec<egui::Rect>,
    /// The document tabs this frame, in strip order.
    pub doc_tab_rects: Vec<egui::Rect>,
    /// The records (`Doc::serial`) whose tabs this frame show the dot of unsaved changes.
    pub dotted: Vec<u64>,
    /// The ✕ of the record tabs as last drawn, by record (`Doc::serial`).
    pub tab_crosses: Vec<(u64, egui::Rect)>,
    /// Each document group's ▾ button as last drawn.
    pub list_buttons: Vec<egui::Rect>,

    // the ribbon, the bars
    /// The elements the ribbon's keytips sit on, as last drawn.
    pub kt_rects: Vec<(crate::keytips::Target, egui::Rect, bool)>,
    /// The frame's own windows that take the copy focus when pressed (the
    /// enabled combo boxes and buttons of the merge bar, the document
    /// tabs' ▾ button) this frame: `CopyFocus::Other`.
    pub focus_other: Vec<egui::Rect>,
    /// The ribbon and the status bar as last drawn (the status bar last): a press on
    /// them leaves the keyboard focus where it was.
    pub keep_focus_rects: Vec<egui::Rect>,
    /// The size grip's box while a normal window draws it (a press there resizes: south-east).
    pub status_grip: Option<egui::Rect>,
}

impl Default for FrameGeo {
    fn default() -> Self {
        FrameGeo {
            ppp: 1.0,
            view_width: 1000.0,
            view_left: crate::lanes::LEFT_W_DEFAULT,
            view_rects: None,
            dock_client: egui::Rect::NOTHING,
            dock_rects: PaneMap::new(),
            grown: PaneMap::new(),
            dock_areas: PaneMap::new(),
            dock_strips: PaneMap::new(),
            strip_hits: PaneMap::new(),
            strip_inset: [0.0; 4],
            dock_dividers: PaneMap::new(),
            pane_canvas: Vec::new(),
            pane_grid: Vec::new(),
            slid_ranges: PaneMap::new(),
            drop_targets: Vec::new(),
            canvas_memo: Vec::new(),
            pane_tab_rects: Vec::new(),
            mdi_area: egui::Rect::NOTHING,
            mdi_wins: Vec::new(),
            mdi_rects: Vec::new(),
            mdi_strips: Vec::new(),
            doc_tab_rects: Vec::new(),
            dotted: Vec::new(),
            tab_crosses: Vec::new(),
            list_buttons: Vec::new(),
            kt_rects: Vec::new(),
            focus_other: Vec::new(),
            keep_focus_rects: Vec::new(),
            status_grip: None,
        }
    }
}

/// The pointer drags under way in a record's view and its in-place edits.
#[derive(Default)]
pub struct ViewDrags {
    /// The comment being created or dragged and its part.
    pub comment_drag: Option<(usize, crate::comments::Part)>,
    /// The visor being dragged.
    pub vizir_drag: Option<crate::lanes::VizDrag>,
    /// Where the visor being dragged was taken, until the pointer has left that place.
    pub vizir_from: Option<egui::Pos2>,
    /// What the visor just put or moved by the mouse stands on, while the button is down.
    pub snapped: Option<crate::lanes::Snapped>,
    /// A lane-height drag under way (`lanesize`).
    pub lane_resize: Option<crate::lanesize::LaneResize>,
    /// A panel-width drag under way (`lanesize`).
    pub panel_resize: Option<crate::lanesize::PanelResize>,
    /// The stretch of time being selected by Ctrl + the right button.
    pub time_zoom: Option<crate::lanes::TimeZoom>,
    /// A pending lane being dragged in time: start x and start offset.
    pub merge_drag: Option<(f32, f64)>,
    /// A stats-panel drag waiting to start (on a move past the slack, or once
    /// the button is held past the drag delay): where the pointer was, when,
    /// and the channels.
    pub stats_drag_arm: Option<(egui::Pos2, f64, crate::lanes::ChanDrag)>,
    /// A plain press on one of several selected rows, the button still down (#640).
    pub pressed_row: Option<PressedRow>,
    /// The document (`Doc::serial`) whose view started the pointer drag under way (a visor, a comment, a pasted
    /// lane in time, the channel drag's arming): with several tab groups every group's view is
    /// drawn each frame, and only that document's view follows the drag. `None`: any view (as set by tests).
    pub drag_doc: Option<u64>,
    /// A channel drag in the view's 11 px scroll inset: its scroll code
    /// (vertical part high, horizontal low) and when the delay last
    /// restarted or it last scrolled.
    pub drag_scroll: Option<(u16, f64)>,
    /// The last grip click, for the double click after it.
    pub last_grip: Option<crate::lanesize::LastGrip>,
    /// Inline rename of a channel (a double click on its name, the channel menu's «Перейменувати…»).
    pub rename_edit: Option<(ChanKey, String)>,
    /// Which opening of the rename it is: each has a field of its own, which takes the focus when it is first shown.
    pub rename_serial: u64,
    /// Its channel's own number, when it is a computed one ([`super::Computed::seq`]): the list of these may change meanwhile.
    pub rename_seq: Option<u64>,
    /// The rename was opened by the menu and its name is not in view yet.
    pub rename_scroll: bool,
    /// The serial of the document whose view opened `rename_edit` (only that view shows and commits it); `None` for an
    /// edit not opened by a view, which belongs to the active document's.
    pub rename_doc: Option<u64>,
    /// The egui frame in which the owner's view last ran the rename (see `settle_orphan_edits`).
    pub rename_seen: u64,
    /// «Змінити рівень»: the level line being edited in place.
    pub level_edit: Option<(usize, String)>,
    /// `rename_doc` of `level_edit`.
    pub level_doc: Option<u64>,
    /// `rename_seen` of `level_edit`.
    pub level_seen: u64,
}

/// A plain press on one of several selected rows, which is selected alone when the button goes up without a drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PressedRow {
    /// The document (`Doc::serial`).
    pub doc: u64,
    pub row: ChanKey,
    /// Where the press was.
    pub at: egui::Pos2,
    /// The egui frame in which the document's view was last drawn.
    pub seen: u64,
}

impl ViewDrags {
    /// Is a pointer drag begun in a record's view under way (a grip, a visor, a comment, a stretch of time, a
    /// pasted lane in time, the channel drag's arming)? Every field is named, so that a new one is decided on here.
    pub fn under_way(&self) -> bool {
        self.time_zoom.as_ref().is_some_and(|z| z.live) || self.left_under_way()
    }

    /// [`Self::under_way`] of the left button's drags: all but the stretch of time.
    pub fn left_under_way(&self) -> bool {
        let ViewDrags {
            comment_drag,
            vizir_drag,
            lane_resize,
            panel_resize,
            merge_drag,
            stats_drag_arm,
            // A press, which the drag's arming follows; the right button's drag; what goes with a drag, the scrolling of a channel drag under way (egui's own drag), the in-place edits.
            pressed_row: _,
            time_zoom: _,
            vizir_from: _,
            snapped: _,
            drag_doc: _,
            drag_scroll: _,
            last_grip: _,
            rename_edit: _,
            rename_serial: _,
            rename_seq: _,
            rename_scroll: _,
            rename_doc: _,
            rename_seen: _,
            level_edit: _,
            level_doc: _,
            level_seen: _,
        } = self;
        lane_resize.is_some()
            || panel_resize.is_some()
            || vizir_drag.is_some()
            || comment_drag.is_some()
            || merge_drag.is_some()
            || stats_drag_arm.is_some()
    }
}

/// The docking of the diagrams' panes: where each one is, and what the pointer does with it.
pub struct DockUi {
    /// Each pane's unit: its place, group and size.
    pub docks: crate::docking::Docks,
    /// The diagram tabs' order (a tab dragged over another swaps with it).
    pub tab_order: Vec<PaneId>,
    /// A group being dragged after it detached, with the pointer's grab offset in its rect.
    pub drag: Option<(PaneId, egui::Vec2)>,
    /// Keeps a smart-docking drag going without a held button (the
    /// `window_dump` state `dockmarkers`).
    pub drag_hold: bool,
    /// Whether each slid-out group's divider is being dragged.
    pub divider_drag: PaneMap<bool>,
    /// The pane menu open on a caption: the unit, the
    /// pane shown in it, another shown tab of its group, the popup.
    pub pane_menu: Option<(PaneId, PaneId, Option<PaneId>, crate::popmenu::PopMenu)>,
}

impl Default for DockUi {
    fn default() -> Self {
        DockUi {
            // The group on the right edge; the frequency pane below it in the same
            // column (the layout a user's screenshot showed).
            docks: crate::docking::Docks::default(),
            tab_order: PaneId::FIRST.to_vec(),
            drag: None,
            drag_hold: false,
            divider_drag: PaneMap::new(),
            pane_menu: None,
        }
    }
}

/// The document tabs and their groups (`crate::mdi`).
pub struct MdiUi {
    /// The MDI tab groups' widths left to right, the 4 px splitters
    /// between them not counted (`crate::mdi`); fewer than two: one group.
    pub widths: Vec<f32>,
    /// The length along the groups' axis `widths` were fitted to.
    pub len: f32,
    /// The groups side by side (else stacked); with one group the next
    /// split may go either way.
    pub vertical: bool,
    /// A document tab let go off its strip (its document's serial, where).
    pub drop: Option<(u64, egui::Pos2)>,
    /// The record (`Doc::serial`) whose ✕ was pressed in the strip drawn last.
    pub close: Option<u64>,
    /// The strip drawn last made a record the active one.
    pub activated: bool,
    /// The counter behind `Doc::front_stamp`.
    pub front_counter: u64,
    /// A document group's ▾ list was open at the last frame.
    pub doc_list_open: bool,
    /// A menu or a list of the main window was open as the frame began.
    pub menu_open: bool,
    /// How many records on (or back) Ctrl+Tab goes as the frame ends.
    pub steps: i32,
    /// The view being drawn belongs to the active tab group (a group's view takes the keys only then; every other
    /// group's view is drawn with its own front document as the active one, #425). True outside the MDI groups.
    pub view_in_front: bool,
}

impl Default for MdiUi {
    fn default() -> Self {
        MdiUi {
            widths: Vec::new(),
            len: 0.0,
            vertical: true,
            drop: None,
            close: None,
            activated: false,
            front_counter: 0,
            doc_list_open: false,
            menu_open: false,
            steps: 0,
            view_in_front: true,
        }
    }
}

/// The main window round the document area: the ribbon's keytips, the status bar, the toast and the splash, the
/// keyboard focus, the caption and the window's placement.
pub struct Chrome {
    // keytips
    /// Ribbon keytips.
    pub keytips: crate::keytips::Keytips,
    /// The application menu's bar id and button, to open / close it from
    /// the keyboard.
    pub kt_bar: Option<(egui::Id, egui::Rect, egui::Id)>,
    /// The keyboard asked for the application menu: it opens where it is drawn next.
    pub kt_open_menu: bool,

    // the status bar, the toast, the splash
    /// The status bar's fields as last written: none until a document is
    /// active, then whatever the last one showed.
    pub status_fields: Vec<crate::statusbar::StatusField>,
    /// The language `status_fields` were made in.
    pub status_lang: String,
    /// The kinds of status field hidden from the bar's configuration menu
    /// (`statusbar::FieldKind::index`).
    pub status_hidden: [bool; 7],
    /// That menu, open at a point since a pass.
    pub status_menu: Option<(egui::Pos2, u64)>,
    /// The last `status` shown as a toast and when it appeared (ctx time).
    pub toast: (String, f64),
    /// The start-up splash: shown until this time (s).
    pub splash_until: Option<f64>,

    // the focus
    /// Where the keyboard focus is, as far as copy cares.
    pub copy_focus: CopyFocus,
    /// The active document (its serial) the copy focus was last settled
    /// for: a change is an MDI activation, which focuses its view.
    pub focus_doc: Option<u64>,
    /// The frame control (merge bar, ▾) holding egui's keyboard focus at the start of the frame.
    pub key_owner: Option<egui::Id>,
    /// The foreground layers of the last frame (`keep_key_focus`).
    pub fg_prev: Vec<egui::LayerId>,

    // the window
    /// The window has no system decorations and draws its own caption row
    /// (the ribbon's); off in tests and with `FV_SYSTEM_TITLEBAR`.
    pub own_caption: bool,
    /// The window title last sent to the viewport.
    pub window_title: String,
    /// The scale the minimum window size was last sent for.
    pub min_size_ppp: f32,
    /// The saved window placement (device pixels) to send again in the
    /// first frame (`device_pixels`).
    pub placement_px: Option<egui::Rect>,
    /// The frame's last restored (not maximised) rect this session, saved
    /// as the normal placement when the frame closes maximised (GDI's
    /// `rcNormalPosition`).
    pub frame_normal: Option<egui::Rect>,
    /// The frame's place while it was last not minimised, and whether it was maximised: what is saved when it is closed
    /// minimised (#619).
    pub frame_last: Option<(egui::Rect, bool)>,
    /// The program was started minimised: the first frame sends it (`device_pixels`).
    pub minimise: bool,
}

impl Default for Chrome {
    fn default() -> Self {
        Chrome {
            keytips: Default::default(),
            kt_bar: None,
            kt_open_menu: false,
            status_fields: Vec::new(),
            status_lang: String::new(),
            status_hidden: [false; 7],
            status_menu: None,
            toast: (String::new(), f64::NEG_INFINITY),
            splash_until: None,
            copy_focus: CopyFocus::View,
            focus_doc: None,
            key_owner: None,
            fg_prev: Vec::new(),
            own_caption: false,
            window_title: String::new(),
            min_size_ppp: 0.0,
            placement_px: None,
            frame_normal: None,
            frame_last: None,
            minimise: false,
        }
    }
}

/// Which dialogs are open, and the state of the ones without a home of their own. The dialogs of `recdlg` and `chandlg`
/// keep theirs in `App::dlg`, the diagrams' in `App::diag`, the printing's in `App::print`.
pub struct DialogSlots {
    /// A dialog window was up last frame: the dialogs are all modal, so the
    /// main window takes no pointer or key input.
    pub modal_up: bool,
    pub show_about: bool,
    pub show_file_params: bool,
    pub show_channel_map: bool,
    pub show_settings: bool,
    /// The comment whose text is being edited.
    pub comment_edit: Option<CommentEdit>,
    /// «Додати нову формулу» while open.
    pub formula_dlg: Option<crate::formula_dlg::AddFormulaDlg>,
    /// The «Вікна» dialog (the list of open documents), when open.
    pub windows_dlg: Option<crate::windows_dlg::WindowsDlg>,
    /// «Провідник», the modal finder.
    pub finder: Option<crate::finder::Finder>,
    /// The channel colour dialog, initialised from the first
    /// selected channel and applied to every selected channel on OK.
    pub color_dialog: Option<egui::Color32>,
    /// What the open colour dialog colours: the curve or the name's text (design §3.1).
    pub color_target: ColorTarget,
    /// The screen and the mouse capture behind that dialog's «Вибір...» (a test feeds its own).
    pub screen: Box<dyn crate::eyedrop::ScreenSource>,
    /// The system dialog in progress (#190): [`crate::sysdlg`].
    pub sysdlg: Option<crate::sysdlg::Pending>,
}

impl Default for DialogSlots {
    fn default() -> Self {
        DialogSlots {
            modal_up: false,
            show_about: false,
            show_file_params: false,
            show_channel_map: false,
            show_settings: false,
            comment_edit: None,
            formula_dlg: None,
            windows_dlg: None,
            finder: None,
            color_dialog: None,
            color_target: ColorTarget::Curve,
            screen: crate::eyedrop::system(),
            sysdlg: None,
        }
    }
}
