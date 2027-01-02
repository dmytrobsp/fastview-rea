//! The window of a mark's words, until it has one of its own.

use crate::app::App;
use crate::i18n::tr;
use eframe::egui;

/// The mark whose words are being edited, by its place in the list, and the words.
#[derive(Debug, Clone)]
pub struct MarkEdit {
    pub idx: usize,
    pub text: String,
}

impl App {
    /// «Коментарі до діаграми»: the mark's words; OK sets them, one step of the history.
    pub fn comment_window(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.slots.comment_edit.take() else { return };
        let mut open = true;
        let mut done: Option<bool> = None;
        crate::dialogs::dlg(ctx, tr("comment-title"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                done = crate::dialogs::comment_dialog_body(ui, egui::Id::new("fv_comment_text"), &mut ed.text);
            });
        match done {
            Some(true) => {
                if let Some(d) = self.active_doc_mut() {
                    // No CR, as the record comment's dialog: a deleted line break takes the LF alone (#546).
                    let (at, words) = (ed.idx, ed.text.replace('\r', ""));
                    if d.marks.get(at).is_some_and(|m| d.mark_words(m) != words) {
                        d.mark_step(|all| all[at].text = all[at].with_words(&words));
                    }
                }
            }
            Some(false) => {}
            None if open => self.slots.comment_edit = Some(ed),
            None => {}
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::Mark;

    /// #546: the text read from a settings file has CR LF; with the line break deleted in the dialog, which takes the LF
    /// alone, no CR is left behind.
    #[test]
    fn a_review_elements_text_keeps_no_cr_of_a_deleted_line_break() {
        let osc = fvb_core::comtrade::parse(include_str!("../../../../assets/demo/demo_fault.uk.cfg"), include_bytes!("../../../../assets/demo/demo_fault.uk.dat")).unwrap();
        let mut app = App::new();
        app.persist = false;
        app.add_doc(crate::app::Doc::new(osc, "d".into()));
        app.docs[0].marks.push(Mark::moment_at(crate::app::ChanKey::Analog(0), 1));
        app.slots.comment_edit = Some(MarkEdit { idx: 0, text: "one\rtwo\r\nthree".into() });
        let ctx = egui::Context::default();
        // Tab leaves the edit for OK, the default button.
        for key in [None, None, Some(egui::Key::Tab), None, Some(egui::Key::Enter), None, None] {
            let raw = key.map_or_else(egui::RawInput::default, crate::testkit::key_input);
            let _ = ctx.run(raw, |ctx| app.comment_window(ctx));
        }
        assert!(app.slots.comment_edit.is_none(), "OK closed the dialog");
        assert_eq!(app.docs[0].marks[0].says(), "onetwo\nthree");
        assert_eq!((app.docs[0].undo.len(), app.docs[0].redo.len()), (1, 0), "one step");
    }
}
