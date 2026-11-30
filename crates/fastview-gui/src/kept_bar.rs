//! #258: which dialog commands drop the Shift+wheel bar position, and when. The original's views refresh
//! (UpdateAllViews, `0x45ac60`) sets the horizontal bar from the first sample again, so the position the wheel
//! left (L9.434) goes exactly where a command's handler reaches it: not when the dialog opens, and — by the
//! command — at its OK, inside the dialog, always, or never. One test per command; each stands the marker in
//! `Doc::hscroll_pos` (the lanes' own tests cover how the wheel sets it).

use crate::app::{App, Command, Doc};
use eframe::egui::{self, Event, Key, Pos2, Rect, Vec2};

/// The marker position: `(first, visible, n, pos, view height)`, nothing a wheel step would match.
const MARK: (usize, usize, usize, usize, i64) = (0, 10, 100, 500, 700);

struct H {
    ctx: egui::Context,
    app: App,
    t: f64,
}

impl H {
    fn new() -> H {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let mut h = H { ctx: egui::Context::default(), app, t: 0.0 };
        // The comment command wants a `.cfg` record.
        h.doc().path = Some(std::path::PathBuf::from("kept.cfg"));
        h.mark();
        h
    }

    fn doc(&mut self) -> &mut Doc {
        self.app.active_doc_mut().unwrap()
    }

    fn mark(&mut self) {
        self.doc().hscroll_pos = Some(MARK);
    }

    fn kept(&mut self) -> bool {
        self.doc().hscroll_pos == Some(MARK)
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.t += 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 1000.0))), time: Some(self.t), events, ..Default::default() };
        let app = &mut self.app;
        let _ = self.ctx.run(raw, |ctx| {
            app.dialogs_ui(ctx);
            app.print_windows(ctx);
        });
    }

    fn settle(&mut self) {
        for _ in 0..8 {
            self.frame(vec![]);
        }
    }

    fn key(&mut self, key: Key) {
        self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        self.settle();
    }

    fn click(&mut self, pos: Pos2) {
        let ev = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        // Past the double-click delay.
        for _ in 0..7 {
            self.frame(vec![]);
        }
    }

    /// Opens `cmd`, lets its window settle: the position is still there.
    fn open(&mut self, cmd: Command) {
        self.app.dispatch(cmd);
        self.settle();
        assert!(self.kept(), "kept while the dialog is up");
    }
}

fn ground(app: &mut App) {
    let st = &mut app.active_doc_mut().unwrap().omp.params;
    st.method = fvb_core::omp_params::GROUNDED;
    let st = &mut st.stations[0];
    st.inom = "100".into();
    for (f, n) in [(&mut st.ia, "Ia"), (&mut st.ib, "Ib"), (&mut st.ic, "Ic"), (&mut st.ua, "Ua"), (&mut st.ub, "Ub"), (&mut st.uc, "Uc")] {
        *f = n.into();
    }
    st.sections.push(fvb_core::omp_params::SectionParams { length: "50".into(), r1: "0.1".into(), x1: "0.4".into(), r0: "0.3".into(), x0: "1.2".into(), ..Default::default() });
}

/// «Параметры страницы» (`0x448a90`) is the application's: no document is refreshed, OK or Cancel.
#[test]
fn page_setup_keeps_the_position() {
    for key in [Key::Escape, Key::Enter] {
        let mut h = H::new();
        h.open(Command::PageSetup);
        assert!(h.app.print.setup_dlg.is_some(), "the dialog is up");
        h.key(key);
        assert!(h.app.print.setup_dlg.is_none(), "{key:?} closed it");
        assert!(h.kept(), "{key:?}: kept after the dialog");
    }
}

/// «Настройки» (`0x448ec0`, DIALOG 510): the application's settings, no refresh.
#[test]
fn settings_keep_the_position() {
    for key in [Key::Escape, Key::Enter] {
        let mut h = H::new();
        h.app.persist = false;
        h.open(Command::Settings);
        assert!(h.app.show_settings, "the dialog is up");
        h.key(key);
        assert!(!h.app.show_settings, "{key:?} closed it");
        assert!(h.kept(), "{key:?}: kept after the dialog");
    }
}

/// «Комментарии» (`0x44c2e0`): the `.set`'s text and the modified mark only.
#[test]
fn comments_keep_the_position() {
    let mut h = H::new();
    h.open(Command::HdrComment);
    assert!(h.app.dlg.hdr_edit.is_some(), "the dialog is up");
    h.key(Key::Escape);
    assert!(h.app.dlg.hdr_edit.is_none() && h.kept(), "Cancel: kept");
    // OK: the default button takes the focus off the edit with Tab.
    let mut h = H::new();
    h.open(Command::HdrComment);
    h.doc().set.modified = false;
    h.key(Key::Tab);
    h.key(Key::Enter);
    assert!(h.app.dlg.hdr_edit.is_none(), "OK closed the dialog");
    assert!(h.doc().set.modified, "it was OK: the record is marked");
    assert!(h.kept(), "OK: kept after the dialog");
}

/// The extras' «Роли каналов» window has no original and touches no view.
#[test]
fn the_channel_roles_window_keeps_the_position() {
    let mut h = H::new();
    h.open(Command::ChannelMap);
    assert!(h.app.show_channel_map);
    h.app.show_channel_map = false;
    h.settle();
    assert!(h.kept());
}

/// «Быстрый анализ» (`0x4543a0`): UpdateAllViews only when the sheet is accepted.
#[test]
fn quick_analysis_drops_the_position_only_when_accepted() {
    let mut h = H::new();
    h.open(Command::QuickAnalysis);
    assert!(h.app.quick_open, "the sheet is up");
    h.key(Key::Escape);
    assert!(!h.app.quick_open && h.kept(), "Отмена: kept");
    let mut h = H::new();
    h.open(Command::QuickAnalysis);
    h.app.quick_calc();
    assert!(!h.app.quick_open);
    assert!(!h.kept(), "«Рассчитать»: dropped");
}

/// «Параметры» of the ОМП (`0x454240`): OK runs the analysis (`0x4a00b0`, UpdateAllViews at its end) unless a pasted
/// lane is pending; Cancel does nothing; a run that fails shows its box and refreshes nothing.
#[test]
fn omp_parameters_drop_the_position_with_the_run() {
    let mut h = H::new();
    h.open(Command::OmpParams);
    assert!(h.app.omp_ui.dialog.is_some(), "the dialog is up");
    h.key(Key::Escape);
    assert!(h.app.omp_ui.dialog.is_none() && h.kept(), "Cancel: kept");
    // OK with the parameters not filled in: the run reports message 349 and refreshes nothing.
    let mut h = H::new();
    h.open(Command::OmpParams);
    h.key(Key::Enter);
    assert!(h.app.omp_ui.message.is_some(), "the run's box is up");
    assert!(h.kept(), "a failed run: kept");
    // OK with a good set: the run ends in the refresh.
    let mut h = H::new();
    ground(&mut h.app);
    h.open(Command::OmpParams);
    h.key(Key::Enter);
    assert!(h.app.omp_ui.dialog.is_none() && h.doc().omp.shown, "the run is done");
    assert!(!h.kept(), "OK with the run: dropped");
    // OK with a good set while a pasted lane is pending: no run (a bit-14 channel exists, `0x454ad0`), so no refresh.
    let mut h = H::new();
    ground(&mut h.app);
    h.doc().selection.insert(crate::app::ChanKey::Analog(0));
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    assert!(crate::omp_ui::has_pending_paste(h.doc()), "a pasted lane is pending");
    h.mark();
    h.open(Command::OmpParams);
    h.key(Key::Enter);
    assert!(h.app.omp_ui.dialog.is_none() && !h.doc().omp.shown, "OK closed the dialog and ran nothing");
    assert!(h.kept(), "OK with a pasted lane pending: kept");
}

/// «Анализ» (`0x449890`): a run refreshes the views, the clearing toggle (`0x4a17a0`) does not.
#[test]
fn omp_analysis_drops_the_position_with_a_run_not_with_the_clear() {
    let mut h = H::new();
    ground(&mut h.app);
    h.app.dispatch(Command::OmpAnalysis);
    assert!(h.doc().omp.shown, "the run is done");
    assert!(!h.kept(), "the run: dropped");
    h.mark();
    h.app.dispatch(Command::OmpAnalysis);
    assert!(!h.doc().omp.shown, "the result is cleared");
    assert!(h.kept(), "the clear: kept");
}

/// «Параметры файла» (`0x449f40`): the views are refreshed only for a new rate or a new correction.
#[test]
fn file_parameters_drop_the_position_with_a_change() {
    // Esc and an unchanged «Закрыть».
    for key in [Key::Escape, Key::Enter] {
        let mut h = H::new();
        h.open(Command::FileParams);
        assert!(h.app.show_file_params, "the dialog is up");
        h.key(key);
        assert!(!h.app.show_file_params, "{key:?} closed it");
        assert!(h.kept(), "{key:?}, nothing changed: kept");
    }
    // A new rate.
    let mut h = H::new();
    h.open(Command::FileParams);
    let rate = h.doc().osc.rate_r;
    h.app.dlg.file_params.as_mut().expect("the dialog's state").rate_text = format!("{}", rate as i64 + 50);
    h.key(Key::Enter);
    assert!(!h.app.show_file_params && h.doc().osc.rate_r != rate, "the rate changed");
    assert!(!h.kept(), "a new rate: dropped");
    // A new correction: a record with a frequency channel.
    let cfg = crate::app::DEMO_CFG.replacen("2,Ub,B,,V,", "2,Ub,B,,Гц,", 1);
    let osc = fvb_core::comtrade::parse(&cfg, crate::app::DEMO_DAT).unwrap();
    let mut app = App::new();
    app.add_doc(Doc::new(osc, "f".into()));
    let mut h = H { ctx: egui::Context::default(), app, t: 0.0 };
    h.doc().osc.freq_sel = 0;
    h.mark();
    h.open(Command::FileParams);
    h.app.dlg.file_params.as_mut().expect("the dialog's state").correction = 1;
    h.key(Key::Enter);
    assert!(!h.app.show_file_params && h.doc().osc.freq_sel == 1, "the correction changed");
    assert!(!h.kept(), "a new correction: dropped");
}

/// «Коэффициенты» (`0x42fdb0`): the handler's tail (recompute, UpdateAllViews, the bar update) runs whatever the
/// dialog returned.
#[test]
fn coefficients_drop_the_position_when_the_dialog_closes() {
    for key in [Key::Escape, Key::Enter] {
        let mut h = H::new();
        h.open(Command::Coefficients);
        assert!(h.app.dlg.coef.is_some(), "the dialog is up");
        h.key(key);
        assert!(h.app.dlg.coef.is_none(), "{key:?} closed it");
        assert!(!h.kept(), "{key:?}: dropped when it closed");
    }
}

/// «Каналы» (`0x4498b0`) refreshes the views from inside: each click on a row, each header click and each rename.
#[test]
fn channels_drop_the_position_at_the_first_click_inside() {
    fn cell(o: Pos2, row: Option<usize>, col: usize) -> Pos2 {
        let x = if col == 0 { 40.0 } else { 172.0 + 32.0 * (col - 1) as f32 + 16.0 };
        let y = match row {
            None => 12.0,
            Some(r) => 24.0 + 17.0 * r as f32 + 8.0,
        };
        o + Vec2::new(x, y)
    }
    fn open() -> (H, Pos2) {
        let mut h = H::new();
        h.open(Command::ChannelsDialog);
        let o = h.app.dlg.channels.as_ref().and_then(|s| s.origin).expect("the grid is drawn");
        (h, o)
    }
    // Opening and Esc: nothing.
    let (mut h, _) = open();
    h.key(Key::Escape);
    assert!(h.app.dlg.channels.is_none() && h.kept(), "opened and closed: kept");
    // A cell's click.
    let (mut h, o) = open();
    h.click(cell(o, Some(0), 1));
    assert!(!h.kept(), "a flag click: dropped");
    // A header click.
    let (mut h, o) = open();
    h.click(cell(o, None, 2));
    assert!(!h.kept(), "a header click: dropped");
    // A click on a name starts the rename, and refreshes too.
    let (mut h, o) = open();
    h.click(cell(o, Some(0), 0));
    assert!(h.app.dlg.channels.as_ref().unwrap().rename.is_some(), "the rename started");
    assert!(!h.kept(), "the click on a name: dropped");
    // A committed rename (with the position put back by hand after the click that started it).
    h.mark();
    h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Ux".into();
    h.key(Key::Enter);
    assert!(!h.kept(), "a committed rename: dropped");
}
