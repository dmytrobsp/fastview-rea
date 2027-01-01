//! Modal-ish dialog windows: About, channel properties, and the comment editor.

use crate::oscgeom::PixelLines;
use crate::app::App;
use crate::i18n::{tr, tr_args};
use eframe::egui::{self, Rect, Vec2};
// The dialog window, the dialog manager and the controls live in `widgets`; their old paths stay.
pub(crate) use crate::widgets::controls::*;
pub(crate) use crate::widgets::dialog::*;
pub(crate) use crate::widgets::tree::*;

/// «Коментарі до діаграми»'s body on its 379 × 307 DLU
/// template (569 × 499 px): the edit at 6, 6 (366 × 276), OK (the default)
/// and «Скасувати» at 244 and 310, 288 (62 × 14) — the code-page combo
/// (at 6, 288) stays hidden. The edit, the first tab stop, has the
/// focus whenever no other control has (a dialog always has one).
/// Returns the button pressed.
pub fn comment_dialog_body(ui: &mut egui::Ui, id: egui::Id, text: &mut String) -> Option<bool> {
    let (client, _) = ui.allocate_exact_size(dlu_size(379, 307), egui::Sense::hover());
    let focus = ui.memory(|m| m.focused().is_none());
    win_edit_multiline(ui, dlu(client, 6, 6, 366, 276), id, text, focus);
    // The buttons follow the edit in its span (template, no WS_GROUP).
    group_continue(ui);
    if win_button(ui, dlu(client, 244, 288, 62, 14), &tr("btn-ok"), true).clicked() {
        return Some(true);
    }
    // Esc is Cancel; Enter stays the edit's new line (ES_WANTRETURN).
    if win_button(ui, dlu(client, 310, 288, 62, 14), &tr("btn-cancel"), false).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(false);
    }
    None
}

/// A system file dialog owned by the frame: the
/// frame disabled while it is up and the dialog kept in front of it (an
/// unowned one let a click on the frame raise the frozen frame over the dialog).
pub fn file_dialog() -> rfd::FileDialog {
    let d = rfd::FileDialog::new();
    #[cfg(windows)]
    if let Some(o) = Owner::active() {
        return d.set_parent(&o);
    }
    d
}

/// The thread's active window (the frame, as a command runs) as a
/// system dialog's owner.
#[cfg(windows)]
pub struct Owner(std::num::NonZeroIsize);

#[cfg(windows)]
impl Owner {
    pub fn active() -> Option<Owner> {
        // SAFETY: no arguments; the calling (UI) thread's active window.
        let h = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        // An outside diagram window active: the main window owns the dialog (#156).
        std::num::NonZeroIsize::new(crate::views::outside::dialog_owner(h as isize)).map(Owner)
    }

    pub fn hwnd(&self) -> windows_sys::Win32::Foundation::HWND {
        self.0.get() as windows_sys::Win32::Foundation::HWND
    }
}

#[cfg(windows)]
impl raw_window_handle::HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let raw = raw_window_handle::RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(self.0));
        // SAFETY: the frame outlives the dialog it owns (the call blocks).
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw) })
    }
}

#[cfg(windows)]
impl raw_window_handle::HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}

/// Whether a dialog window (egui's `Order::Middle` layer, where every
/// `egui::Window` of ours lives or puts its backdrop) was shown last frame.
/// A floating diagram pane is a Middle window too but no dialog: it is an
/// ordinary tool window and the frame keeps working;
/// `panes` every pane ([`crate::docking::Docks::ids`]).
pub fn window_up(ctx: &egui::Context, panes: &[(crate::app::PaneId, u64)]) -> bool {
    // A backdrop shown in the last pass counts too, whatever its order (a
    // message box over a dialog sits above the Middle windows).
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(egui::Id::new("fv_modal_pass"))).is_some_and(|p| p + 1 >= pass)
        || ctx.memory(|m| m.areas().visible_layer_ids().iter().any(|l| l.order == egui::Order::Middle && !crate::views::is_floating_pane_layer(*l, panes)))
}

impl App {
    pub fn dialogs_ui(&mut self, ctx: &egui::Context) {
        self.about_window(ctx);
        self.windows_dialog(ctx);
        self.comment_window(ctx);
        self.channel_map_window(ctx);
        self.color_window(ctx);
        self.finder_window(ctx);
        self.loading_window(ctx);
        self.record_dialogs_ui(ctx);
        self.quick_sheet_window(ctx);
        self.formula_dlg_window(ctx);
        self.delete_window(ctx);
        self.save_prompt_window(ctx);
        self.large_record_window(ctx);
    }

    /// «Завантаження осцилограми»: an indeterminate progress bar per large file
    /// being read, and «Скасувати», which abandons that open.
    fn loading_window(&mut self, ctx: &egui::Context) {
        let before = self.loading.len();
        self.poll_loading();
        // The record, or what went wrong with it, came after this frame's panes were drawn: without an input nothing
        // else would show it (#621).
        if self.loading.len() != before {
            ctx.request_repaint();
        }
        if self.loading.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let now = ctx.input(|i| i.time);
        let mut cancel = None;
        // The loading dialog: a progress bar 0..100 and «Скасувати», no close box, no
        // text; the bar is set every 500 ms.
        for (i, l) in self.loading.iter_mut().enumerate().filter(|(_, l)| l.big) {
            if now - l.shown.1 >= 0.5 {
                l.shown = (l.progress.percent(), now);
            }
            // Its template: 200 × 25 DLU (300 × 41 px), no WS_SYSMENU — no
            // close button; the bar at 5, 7 and «Скасувати» at 135, 6.
            crate::dialogs::dlg(ctx, tr("loading-title")).id(egui::Id::new(("fv_loading", i))).margin(0.0).no_close().collapsible(false).resizable(false).show(ctx, |ui| {
                let (client, _) = ui.allocate_exact_size(dlu_size(200, 25), egui::Sense::hover());
                win_progress(ui, dlu(client, 5, 7, 120, 11), l.shown.0 as f32 / 100.0);
                // No WS_GROUP on «Скасувати»: it is in the bar's span (template).
                group_continue(ui);
                if win_button(ui, dlu(client, 135, 6, 60, 12), &tr("btn-cancel"), false).clicked() {
                    cancel = Some(i);
                }
            });
        }
        // «Скасувати» sets the flag the readers poll; the open is abandoned.
        if let Some(i) = cancel {
            self.loading[i].progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.loading.remove(i);
        }
    }

    /// Channel-role assignment (not «Відображення каналів», the visibility grid,
    /// `chandlg`): pick which analog channel plays Ua/Ub/Uc and Ia/Ib/Ic
    /// for our analyses and diagrams. Pre-filled from the names.
    fn channel_map_window(&mut self, ctx: &egui::Context) {
        if !self.slots.show_channel_map {
            return;
        }
        let mut open = true;
        crate::dialogs::dlg(ctx, tr("chanmap-title"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                let Some(d) = self.active.and_then(|a| self.docs.get_mut(a)) else {
                    ui.label(tr("chanmap-none-active"));
                    return;
                };
                let ids: Vec<(usize, String)> = d
                    .osc
                    .analog
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (i, format!("{} [{}]", c.id, c.unit)))
                    .collect();
                ui.label(tr("chanmap-currents"));
                let calc_ib = d.analysis.calc_ib;
                egui::Grid::new("imap").num_columns(2).spacing([crate::dpi::s(10.0), crate::dpi::s(4.0)]).show(ui, |ui| {
                    role_combo(ui, "Ia:", &mut d.analysis.i_abc[0], &ids, true);
                    ui.end_row();
                    role_combo(ui, "Ib:", &mut d.analysis.i_abc[1], &ids, !calc_ib);
                    ui.end_row();
                    role_combo(ui, "Ic:", &mut d.analysis.i_abc[2], &ids, true);
                    ui.end_row();
                });
                ui.checkbox(&mut d.analysis.calc_ib, tr("chanmap-calc-ib"));
                ui.separator();
                ui.label(tr("chanmap-voltages"));
                egui::Grid::new("umap").num_columns(2).spacing([crate::dpi::s(10.0), crate::dpi::s(4.0)]).show(ui, |ui| {
                    role_combo(ui, "Ua:", &mut d.analysis.u_abc[0], &ids, true);
                    ui.end_row();
                    role_combo(ui, "Ub:", &mut d.analysis.u_abc[1], &ids, true);
                    ui.end_row();
                    role_combo(ui, "Uc:", &mut d.analysis.u_abc[2], &ids, true);
                    ui.end_row();
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(tr("chanmap-note"))
                    .small()
                    .weak(),
                );
            });
        self.slots.show_channel_map = open;
    }

    /// `Command::About`, the about box:
    /// a borderless 630 × 400 modal centred on the main window over its own
    /// picture (drawn here: the program's title on a (51,104,154) ground);
    /// white Verdana 14 text at (35,300)
    /// — the version, then the site and support lines —, the two links
    /// underlined in (0,172,134) with a hand cursor, the bottom-right corner
    /// (530,350)–(630,400) closing it; Esc / Enter close it too. The texts
    /// are this program's own.
    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.slots.show_about {
            return;
        }
        const BG: egui::Color32 = egui::Color32::from_rgb(51, 104, 154);
        const LINK: egui::Color32 = egui::Color32::from_rgb(0, 172, 134);
        const SITE: &str = "https://github.com/dmytrobsp/fastview-rea";
        const ISSUES: &str = "https://github.com/dmytrobsp/fastview-rea/issues";
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter));
        modal_backdrop(ctx, "fv_about_block", egui::Order::Middle);
        let size = Vec2::new(630.0, 400.0);
        egui::Area::new(egui::Id::new("fv_about"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let p = ui.painter();
                let o = rect.min;
                p.rect_filled(rect, 0.0, BG);
                // The name in large type, the words it stands for under it (no mark, no maker).
                p.text(o + Vec2::new(36.0, 44.0), egui::Align2::LEFT_TOP, crate::app::APP_TITLE, egui::FontId::proportional(34.0), egui::Color32::WHITE);
                p.text(o + Vec2::new(38.0, 92.0), egui::Align2::LEFT_TOP, &crate::app::about_lines()[0], egui::FontId::proportional(15.0), egui::Color32::WHITE);
                p.text(o + Vec2::new(38.0, 116.0), egui::Align2::LEFT_TOP, crate::app::about_lines()[1..].join("\n"), egui::FontId::proportional(14.0), egui::Color32::from_gray(220));
                // The text block at (35,300), 14 px lines.
                let font = egui::FontId::proportional(12.5);
                let line = |k: f32| o + Vec2::new(35.0, 300.0 + 14.0 * k);
                p.text(line(0.0), egui::Align2::LEFT_TOP, tr_args("about-version", &[("version", env!("CARGO_PKG_VERSION").into())]), font.clone(), egui::Color32::WHITE);
                let link = |k: f32, label: &str, text: &str, url: &str| {
                    let g = p.text(line(k), egui::Align2::LEFT_TOP, label, font.clone(), egui::Color32::WHITE);
                    let at = egui::pos2(g.right() + 4.0, g.top());
                    let r = p.text(at, egui::Align2::LEFT_TOP, text, font.clone(), LINK);
                    p.px_hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0f32, LINK));
                    let resp = ui.interact(r, ui.id().with(url), egui::Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        crate::shell::open_url(url);
                    }
                };
                link(1.0, &tr("about-site"), "github.com/dmytrobsp/fastview-rea", SITE);
                link(2.0, &tr("about-feedback"), "github.com/dmytrobsp/fastview-rea/issues", ISSUES);
                // The close corner.
                let corner = Rect::from_min_max(o + Vec2::new(530.0, 350.0), o + Vec2::new(630.0, 400.0));
                p.text(corner.center(), egui::Align2::CENTER_CENTER, tr("about-close"), egui::FontId::proportional(14.0), egui::Color32::WHITE);
                let resp = ui.interact(corner, ui.id().with("fv_about_close"), egui::Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                close |= resp.clicked();
            });
        if close {
            self.slots.show_about = false;
        }
    }

}

/// A labelled channel-role combo bound to an `Option<usize>` slot.
fn role_combo(ui: &mut egui::Ui, label: &str, slot: &mut Option<usize>, ids: &[(usize, String)], enabled: bool) {
    ui.label(label);
    let cur = slot
        .and_then(|i| ids.iter().find(|(j, _)| *j == i))
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| tr("role-none"));
    ui.add_enabled_ui(enabled, |ui| {
        egui::ComboBox::from_id_salt(label).selected_text(cur).width(crate::dpi::s(170.0)).show_ui(ui, |ui| {
            ui.selectable_value(slot, None, tr("role-none"));
            for (i, n) in ids {
                ui.selectable_value(slot, Some(*i), n);
            }
        });
    });
}

/// An integer field's value: its first 63 characters read as C's `%d`
/// reads them — leading blanks and a sign,
/// then at least one digit; anything after the number is ignored ("50.5"
/// → 50, "12 Гц" → 12); `None` = «Введіть ціле число.» (`diag-error-int`).
pub fn parse_int_field(s: &str) -> Option<i32> {
    let s: String = s.chars().take(63).collect();
    let t = s.trim_start();
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: Vec<u32> = rest.chars().map_while(|c| c.to_digit(10)).collect();
    if digits.is_empty() {
        return None;
    }
    // Overflow wraps (as the CRT's conversion does).
    let v = digits.iter().fold(0i32, |a, &d| a.wrapping_mul(10).wrapping_add(d as i32));
    Some(if neg { v.wrapping_neg() } else { v })
}

#[cfg(test)]
mod int_field_tests {
    #[test]
    fn int_field_reads_leading_number() {
        use super::parse_int_field;
        assert_eq!(parse_int_field(" 50.5"), Some(50));
        assert_eq!(parse_int_field("12 Гц"), Some(12));
        assert_eq!(parse_int_field("-7x"), Some(-7));
        assert_eq!(parse_int_field("0x10"), Some(0));
        assert_eq!((parse_int_field(""), parse_int_field("-"), parse_int_field("abc")), (None, None, None));
    }
}
