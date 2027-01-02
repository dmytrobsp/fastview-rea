//! The quick-analysis property sheet: one form per tab whose
//! OK button generates computed channels (`fvb_core::quick`).

use crate::app::{AnalysisTab, App};
use crate::i18n::{tr, tr_args};
use eframe::egui;
use fvb_core::addformula::Sentinel;
use fvb_core::recset::SetNode;
use fvb_core::quick::{self, Arm, Braking, Currents, GroupComp, PhaseComp, Reduction, Voltages, ZeroCurrent, ZeroVoltage};

/// Form state of every tab.
#[derive(Debug, Clone)]
pub struct QuickForms {
    pub ia: String,
    pub ib: String,
    pub ic: String,
    pub calc_ib: bool,
    pub currents_off: bool,
    pub voltages_off: bool,
    pub line_voltages: bool,
    pub ua: String,
    pub ub: String,
    pub uc: String,
    pub uab: String,
    pub ubc: String,
    /// Zero sequence: 1 calculated, 2 measured (current); 1 from
    /// Ua,Ub,Uc, 2 from Uни,Uик, 3 measured (voltage); each group's own
    /// «Відключити».
    pub zero_i: u8,
    pub zero_u: u8,
    pub zero_i_off: bool,
    pub zero_u_off: bool,
    pub i3o: String,
    pub u3o: String,
    pub uni: String,
    pub uik: String,
    pub itr: String,
    pub i0_parallel: String,
    pub per_unit: bool,
    pub r0: String,
    pub r1: String,
    pub rm: String,
    pub x0: String,
    pub x1: String,
    pub xm: String,
    pub k0: String,
    pub km: String,
    pub f0: String,
    pub fm: String,
    pub dif_phases: usize,
    /// «Кількість плечей» (2…24).
    pub dif_arms: usize,
    /// The page's 24 arm slots: lowering the count keeps the
    /// slots past it.
    pub arms: Vec<ArmForm>,
    /// «Приведення плечей», page-wide (its four radios are never stored per
    /// arm): 0 CoeffPriv, 1 CoeffTT, 2 CoeffPowerPriv, 3
    /// CoeffAmpPriv — the one the page's radios set.
    pub dif_reduction: u8,
    /// Further radios checked by a `.set` with more than one method key
    /// (the load checks each independently); cleared by a click.
    pub dif_also: Vec<u8>,
    /// «Врахування групи з'єднань», page-wide: 0 none, 1 GrsPosl, 2
    /// GrsTriangle.
    pub dif_group: u8,
    /// 0 half-sum of the magnitudes, 1 arms 1–2, 2 maximum.
    pub braking: u8,
    pub k_torm: String,
    /// The differential page's «Поточне плече» (0-based).
    pub cur_arm: usize,
}

#[derive(Debug, Clone)]
pub struct ArmForm {
    pub currents: [String; 3],
    /// Each reduction block's own edits: «За потужністю:» Kтс / Sном / Uном,
    /// «За номінальним струмом:» Kтс / Iном, «За коефіцієнтом приведення:»
    /// Kпр, «За коефіцієнтом трансформації ТС:» Kтс / Kтс.баз.
    pub pw_ktt: String,
    pub snom: String,
    pub unom: String,
    pub amp_ktt: String,
    pub inom: String,
    pub kpriv: String,
    pub tt_ktt: String,
    pub tt_base: String,
    /// The «Група:» combos of «За послідовностями»
    /// and «Цифровий трикутник»: two numbers per arm.
    pub seq_group: String,
    pub tri_group: String,
    pub remove_i0: bool,
}

/// The number of arm slots of the differential page.
pub const ARM_SLOTS: usize = 24;

impl Default for ArmForm {
    fn default() -> Self {
        ArmForm {
            currents: Default::default(),
            pw_ktt: "1.".into(),
            snom: "1.".into(),
            unom: "1.".into(),
            amp_ktt: "1.".into(),
            inom: "1.".into(),
            kpriv: "1.".into(),
            tt_ktt: "1.".into(),
            tt_base: "1.".into(),
            seq_group: "0".into(),
            tri_group: "0".into(),
            remove_i0: true,
        }
    }
}

impl Default for QuickForms {
    fn default() -> Self {
        let s = String::new;
        QuickForms {
            ia: s(),
            ib: s(),
            ic: s(),
            calc_ib: false,
            currents_off: false,
            voltages_off: false,
            line_voltages: false,
            ua: s(),
            ub: s(),
            uc: s(),
            uab: s(),
            ubc: s(),
            zero_i: 1,
            zero_u: 1,
            zero_i_off: false,
            zero_u_off: false,
            i3o: s(),
            u3o: s(),
            uni: s(),
            uik: s(),
            // The edits' initial texts: Iтр «0.25», R / X «1.», K0 / Ф0 / Rm /
            // Xm / Km / Фm «0.».
            itr: "0.25".into(),
            i0_parallel: s(),
            per_unit: true,
            r0: "1.".into(),
            r1: "1.".into(),
            rm: "0.".into(),
            x0: "1.".into(),
            x1: "1.".into(),
            xm: "0.".into(),
            k0: "0.".into(),
            km: "0.".into(),
            f0: "0.".into(),
            fm: "0.".into(),
            dif_phases: 3,
            dif_arms: 2,
            arms: vec![ArmForm::default(); ARM_SLOTS],
            dif_reduction: 2,
            dif_also: Vec::new(),
            dif_group: 0,
            braking: 0,
            k_torm: "0.5".into(),
            cur_arm: 0,
        }
    }
}




/// A combo's channel counts as chosen (not empty, not «Канал відсутній»).
fn chosen(s: &str) -> bool {
    !s.is_empty() && s != Sentinel::NoChannel.value()
}

impl QuickForms {
    /// The differential page's checked reduction methods in the generation's order (cast 0,
    /// TT 1, power 2, nominal current 3).
    pub fn dif_methods(&self) -> Vec<u8> {
        (0..4).filter(|m| *m == self.dif_reduction || self.dif_also.contains(m)).collect()
    }

    /// The method whose edit block is enabled: the enablers run per checked
    /// radio in the order power, nominal current, cast, TT, so
    /// the last checked one in that order.
    pub fn dif_edit_method(&self) -> u8 {
        let m = self.dif_methods();
        [2, 3, 0, 1].into_iter().rev().find(|x| m.contains(x)).unwrap_or(self.dif_reduction)
    }

    /// Whether «Розрахувати» is enabled on `tab` (the page's own check): symmetric —
    /// each group not switched off needs its
    /// combos (Ib unless calculated; Ua–Uc or Uab / Ubc by the radio); phase-phase
    /// — Iтр, the currents and the voltages; phase — the
    /// combos, Iтр, the active group's edits and, with a parallel line,
    /// its matching edits; zero — each
    /// live group the combos of its radio (Ia–Ic or 3Io; Ua–Uc, Uни / Uик or
    /// 3Uo). Other pages: always.
    pub fn ok_enabled(&self, tab: AnalysisTab) -> bool {
        let currents = chosen(&self.ia) && (self.calc_ib || chosen(&self.ib)) && chosen(&self.ic);
        let voltages = if self.line_voltages {
            chosen(&self.uab) && chosen(&self.ubc)
        } else {
            chosen(&self.ua) && chosen(&self.ub) && chosen(&self.uc)
        };
        match tab {
            AnalysisTab::Symmetric => (self.currents_off || currents) && (self.voltages_off || voltages),
            // An edit counts by its text's length: blanks fill it.
            AnalysisTab::PhasePhase => !self.itr.is_empty() && currents && voltages,
            AnalysisTab::Phase => {
                let filled = |v: &[&String]| v.iter().all(|s| !s.is_empty());
                let comp = if self.per_unit { filled(&[&self.x1, &self.r1, &self.x0, &self.r0]) } else { filled(&[&self.k0, &self.f0]) };
                let parallel = !self.parallel_used() || if self.per_unit { filled(&[&self.xm, &self.rm]) } else { filled(&[&self.km, &self.fm]) };
                let u = chosen(&self.ua) && chosen(&self.ub) && chosen(&self.uc);
                chosen(&self.ia) && chosen(&self.ib) && chosen(&self.ic) && u && !self.itr.is_empty() && comp && parallel
            }
            AnalysisTab::Zero => {
                let i = match self.zero_i {
                    2 => chosen(&self.i3o),
                    _ => chosen(&self.ia) && chosen(&self.ib) && chosen(&self.ic),
                };
                let u = match self.zero_u {
                    2 => chosen(&self.uni) && chosen(&self.uik),
                    3 => chosen(&self.u3o),
                    _ => chosen(&self.ua) && chosen(&self.ub) && chosen(&self.uc),
                };
                (self.zero_i_off || i) && (self.zero_u_off || u)
            }
            _ => true,
        }
    }

    /// The phase page's «3Ion:» is a channel, not «Не враховувати» (`Sentinel::NotCounted`).
    fn parallel_used(&self) -> bool {
        chosen(&self.i0_parallel) && self.i0_parallel != Sentinel::NotCounted.value()
    }

    fn currents(&self) -> Currents {
        Currents { ia: self.ia.clone(), ib: self.ib.clone(), ic: self.ic.clone(), calc_ib: self.calc_ib }
    }

    fn voltages(&self) -> Voltages {
        if self.line_voltages {
            Voltages::Line { uab: self.uab.clone(), ubc: self.ubc.clone() }
        } else {
            Voltages::Phase { ua: self.ua.clone(), ub: self.ub.clone(), uc: self.uc.clone() }
        }
    }

    /// The active tab's channels; `taken` = the record's channel names (the
    /// batch names its own channels as they will be appended).
    pub fn generate(&self, tab: AnalysisTab, taken: &[String]) -> quick::Generated {
        let i = (!self.currents_off).then(|| self.currents());
        let u = (!self.voltages_off).then(|| self.voltages());
        match tab {
            AnalysisTab::Symmetric => quick::symmetric(i.as_ref(), u.as_ref(), taken),
            AnalysisTab::Zero => {
                let zi = match self.zero_i {
                    _ if self.zero_i_off => None,
                    2 => Some(ZeroCurrent::Measured(self.i3o.clone())),
                    _ => Some(ZeroCurrent::Calculated { ia: self.ia.clone(), ib: self.ib.clone(), ic: self.ic.clone() }),
                };
                let zu = match self.zero_u {
                    _ if self.zero_u_off => None,
                    2 => Some(ZeroVoltage::FromUniUik { uni: self.uni.clone(), uik: self.uik.clone() }),
                    3 => Some(ZeroVoltage::Measured(self.u3o.clone())),
                    _ => Some(ZeroVoltage::FromPhases { ua: self.ua.clone(), ub: self.ub.clone(), uc: self.uc.clone() }),
                };
                quick::zero(zi.as_ref(), zu.as_ref(), taken)
            }
            AnalysisTab::PhasePhase => quick::phase_phase(&self.currents(), &self.voltages(), &self.itr, taken),
            AnalysisTab::Phase => {
                let comp = if self.per_unit {
                    PhaseComp::PerUnit {
                        r0: self.r0.clone(),
                        r1: self.r1.clone(),
                        rm: self.rm.clone(),
                        x0: self.x0.clone(),
                        x1: self.x1.clone(),
                        xm: self.xm.clone(),
                    }
                } else {
                    PhaseComp::Coefficients { k0: self.k0.clone(), km: self.km.clone(), f0: self.f0.clone(), fm: self.fm.clone() }
                };
                let i0n = if self.parallel_used() { self.i0_parallel.as_str() } else { "" };
                quick::phase_z(&self.currents(), [&self.ua, &self.ub, &self.uc], i0n, &comp, &self.itr, taken)
            }
            AnalysisTab::Differential => {
                // The methods are the page's radios, the values each
                // arm's own.
                let methods = self.dif_methods();
                let arms: Vec<Arm> = self.arms[..self.dif_arms]
                    .iter()
                    .map(|a| Arm {
                        currents: a.currents[..self.dif_phases].iter().map(|c| fvb_core::addformula::file_label(c)).collect(),
                        reductions: methods
                            .iter()
                            .map(|m| match m {
                                0 => Reduction::Priv { k: a.kpriv.clone() },
                                1 => Reduction::Tt { ktt: a.tt_ktt.clone(), ktt_base: a.tt_base.clone() },
                                2 => Reduction::PowerPriv { ktt: a.pw_ktt.clone(), snom: a.snom.clone(), unom: a.unom.clone() },
                                _ => Reduction::AmpPriv { ktt: a.amp_ktt.clone(), inom: a.inom.clone() },
                            })
                            .collect(),
                        group: if self.dif_group == 2 { a.tri_group.clone() } else { a.seq_group.clone() },
                        remove_i0: a.remove_i0,
                    })
                    .collect();
                let group = match self.dif_group {
                    _ if self.dif_phases == 1 => GroupComp::None,
                    1 => GroupComp::Posl,
                    2 => GroupComp::Triangle,
                    _ => GroupComp::None,
                };
                let braking = match self.braking {
                    1 => Braking::Sub { k: self.k_torm.clone() },
                    2 => Braking::Max,
                    _ => Braking::Sum { k: self.k_torm.clone() },
                };
                quick::differential(self.dif_phases, &arms, &group, &braking, taken, &crate::i18n::tr_with)
            }
            AnalysisTab::Formula | AnalysisTab::TimeAxis => quick::Generated::default(),
        }
    }
}

impl App {
    /// Fill empty channel fields from the channel-role map.
    pub(crate) fn quick_defaults(&mut self) {
        let Some(d) = self.active_doc() else { return };
        // Every combo is preselected by its channel's name, ignoring case
        // (CB_FINDSTRINGEXACT): Ia… Uc, Uab / Ubc, 3I0 / 3U0;
        // a name the record lacks shows «Канал відсутній» at the top
        // (3Ion «Не враховувати»); Uни / Uик take the first channel.
        let all: Vec<String> = d.quick_names();
        let found = |want: &str| all.iter().find(|n| n.to_lowercase() == want).cloned();
        let named = |want: &str| found(want).unwrap_or_else(|| Sentinel::NoChannel.value().to_string());
        let (ua, ub, uc) = (named("ua"), named("ub"), named("uc"));
        let (ia, ib, ic) = (named("ia"), named("ib"), named("ic"));
        let (uab, ubc) = (named("uab"), named("ubc"));
        let (i3o, u3o) = (named("3i0"), named("3u0"));
        let i0n = found("3i0n").unwrap_or_else(|| Sentinel::NotCounted.value().to_string());
        let first = all.first().cloned().unwrap_or_default();
        let arm = [ia.clone(), ib.clone(), ic.clone()];
        for f in &mut self.quick {
            let vals = [&ua, &ub, &uc, &ia, &ib, &ic, &i3o, &u3o, &i0n, &uab, &ubc, &first, &first];
            for (slot, v) in [&mut f.ua, &mut f.ub, &mut f.uc, &mut f.ia, &mut f.ib, &mut f.ic, &mut f.i3o, &mut f.u3o, &mut f.i0_parallel, &mut f.uab, &mut f.ubc, &mut f.uni, &mut f.uik].into_iter().zip(vals) {
                if slot.is_empty() {
                    slot.clone_from(v);
                }
            }
            for a in &mut f.arms {
                for (slot, v) in a.currents.iter_mut().zip(&arm) {
                    if slot.is_empty() {
                        slot.clone_from(v);
                    }
                }
            }
        }
    }

    /// «Швидкий аналіз» (a property sheet with an Outlook-style page bar,
    /// 150 px): modal, caption `quick-title`, the seven pages in a left-hand
    /// bar (drawn glyphs, [`page_glyph`]), opened on «Редактор формул»; only
    /// «Розрахувати» (OK, `quick-calc`) and «Скасувати» (`quick-cancel`).
    /// «Розрахувати» generates from the active page alone; «Скасувати» generates
    /// nothing. On the page «Вісь часу» (#357) the button is «Додати» and adds the axis; a record without analog channels
    /// has that page alone.
    pub fn quick_sheet_window(&mut self, ctx: &egui::Context) {
        if !self.quick_open {
            return;
        }
        if self.active_doc().is_none() {
            self.quick_open = false;
            return;
        }
        let (mut calc, mut cancel, mut open, mut ok_now) = (false, false, true, false);
        let editing = self.formula_page.edit.is_some();
        let enabled = self.slots.formula_dlg.is_none() && self.formula_page.alert.is_none();
        let calculates = self.active_doc().is_some_and(|d| !d.osc.analog.is_empty());
        // A 670 × 692 client whose left-top is where a sheet 144 px
        // narrower and 38 px taller would be centred (the Outlook bar is
        // added after the centring): (1016, 317).
        // At > 100 % (125 %, say) the Outlook bar keeps its 148 px and its
        // 26 px images, its titles grow with the font (80 px for a
        // two-line item); the page and the buttons are the sheet's dialog
        // units (the page 604 px wide).
        use crate::dpi::{dx, dy};
        crate::dialogs::dlg(ctx, tr("quick-title"))
            .id(egui::Id::new("fv_quick_sheet"))
            .margin(0.0)
            .nudge(egui::vec2(72.0, -dy(19.0)))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                // Everything sits at its own place: no spacing after the client.
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                // The page (520 × 658 at 100 %) right of the 150 px bar, the
                // button strip (34) under it.
                let (page_w, page_h) = (dx(520.0), dy(658.0));
                let (client, _) = ui.allocate_exact_size(egui::vec2(150.0 + page_w, page_h + dy(34.0)), egui::Sense::hover());
                let at = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(client.min + egui::vec2(x, y), egui::vec2(w, h));
                ui.add_enabled_ui(enabled, |ui| {
                    // The Outlook bar, flat: (1, 1) 148 × 657 on `sunken` in a `border` frame; each page a 26 px
                    // image (drawn glyphs) 7 px below the item's top, its title centred under it in `text`, 13 px
                    // lines; items 42 px + the lines; no mark on the selected one.
                    let bar = at(1.0, 1.0, 148.0, page_h - 1.0);
                    let p = ui.painter().clone();
                    p.rect_filled(bar, 0.0, crate::theme::BORDER);
                    let inner = bar.shrink(1.0);
                    p.rect_filled(inner, 0.0, crate::theme::SUNKEN);
                    let ink = crate::theme::TEXT;
                    let mut y = inner.top();
                    for (tab, key) in PAGES {
                        let (title, glyph) = (tr(key), page_glyph(tab));
                        let open = calculates || tab == AnalysisTab::TimeAxis;
                        let ink = if open { ink } else { crate::widgets::dialog::off_ink() };
                        let g = ui.fonts(|f| f.layout_job(bar_title(f, &title, ink, inner.width())));
                        let lines = g.rows.len().max(1) as f32;
                        // (the line pitch 13 px, 19 / 23 at 125 / 150 %;
                        // the items 88 px apart at 150 %)
                        let item = egui::Rect::from_min_size(egui::pos2(inner.left(), y), egui::vec2(inner.width(), 42.0 + crate::dpi::measured(13.0, 19.0, 23.0) * lines));
                        let icon = egui::Rect::from_center_size(egui::pos2(inner.center().x, y + 7.0 + 13.0), egui::vec2(26.0, 26.0));
                        if open && ui.rect_contains_pointer(item) {
                            // The hot face under the pointer: 5 px round the image, `checked` with an `accent` outline.
                            let b = icon.expand(5.0);
                            p.rect_filled(b, crate::dpi::s(crate::theme::RADIUS), crate::theme::CHECKED);
                            p.rect_stroke(b.shrink(0.5), crate::dpi::s(crate::theme::RADIUS), egui::Stroke::new(1.0f32, crate::theme::ACCENT));
                        }
                        let selected = self.analysis_tab == tab;
                        p.rect_filled(icon, 4.0, crate::theme::WINDOW);
                        p.rect_stroke(icon.shrink(0.5), 4.0, egui::Stroke::new(1.0f32, if selected { crate::theme::ACCENT } else { crate::theme::LINE }));
                        let mark = if selected { crate::theme::ACCENT } else { ink };
                        if tab == AnalysisTab::TimeAxis {
                            crate::axis_page::paint_glyph(&p, icon.center(), mark);
                        } else {
                            p.text(icon.center(), egui::Align2::CENTER_CENTER, &glyph, egui::FontId::proportional(9.0), mark);
                        }
                        // Cut at the bar's edges (a long word at 150 %).
                        p.with_clip_rect(p.clip_rect().intersect(inner)).galley(egui::pos2(inner.center().x, icon.bottom() + 8.0), g, ink);
                        if ui.interact(item, ui.id().with(("fv_quick_page", key)), egui::Sense::click()).clicked() && open && self.analysis_tab != tab {
                            if self.analysis_tab == AnalysisTab::Formula {
                                self.fp_kill_active();
                            }
                            self.analysis_tab = tab;
                            self.axis_page.focus = tab == AnalysisTab::TimeAxis;
                            self.quick_show_page();
                        }
                        y = item.bottom();
                    }
                    // The page: (150, 0) to the client's right, white with a `border` line at its left and bottom.
                    let page = at(150.0, 0.0, page_w, page_h);
                    p.rect_filled(page, 0.0, crate::theme::WINDOW);
                    p.vline(page.left() + 0.5, page.y_range(), egui::Stroke::new(1.0f32, crate::theme::BORDER));
                    p.hline(page.x_range(), page.bottom() - 0.5, egui::Stroke::new(1.0f32, crate::theme::BORDER));
                    // A page's template from (154, −1) in the client
                    // (the formula page's list at 7, 7 DLU lands at 1182, 353).
                    let origin = client.min + egui::vec2(150.0 + dx(4.0), -1.0);
                    if self.analysis_tab == AnalysisTab::Formula {
                        self.formula_page_ui(ui, origin);
                    } else if self.analysis_tab == AnalysisTab::TimeAxis {
                        self.axis_page_ui(ui, page);
                    } else {
                        self.quick_tab_ui(ui, origin);
                    }
                    // The page list (the Outlook bar) is the last window of the sheet's page area with no
                    // WS_GROUP of its own: it ends the last span of the page, so ↓ from the last control of
                    // that span reaches it and ↑ from it goes back (symmetric / zero / formula; it has no tab stop,
                    // and a press on it gives it no focus).
                    crate::dialogs::group_continue(ui);
                    crate::dialogs::arrow_only_stop(ui, ui.id().with("fv_quick_bar"), bar, true);
                    // The sheet's own tab control (SysTabControl32, behind the pages). On the formula
                    // page it follows the list in that span (↓ from the list reaches it; on the other pages the walk
                    // does not), keeps ↑ / ↓, is the end of the Tab order (Tab -> the first control, Shift+Tab -> the
                    // last button), and ← / → on it switch to the previous / next page with the focus staying on it.
                    let formula = self.analysis_tab == AnalysisTab::Formula;
                    if formula {
                        crate::dialogs::group_continue(ui);
                    }
                    let keys = crate::dialogs::arrow_keeper_at_end(ui, ui.id().with("fv_quick_tabctl"), egui::Rect::from_min_size(bar.min, egui::vec2(1.0, 1.0)), formula);
                    for key in keys {
                        let step = match key {
                            egui::Key::ArrowLeft => -1i32,
                            egui::Key::ArrowRight => 1,
                            _ => continue,
                        };
                        let at = PAGES.iter().position(|t| t.0 == self.analysis_tab).unwrap_or(0) as i32;
                        if let Some(&(tab, _)) = PAGES.get((at + step).max(-1) as usize).filter(|_| calculates) {
                            if self.analysis_tab == AnalysisTab::Formula {
                                self.fp_kill_active();
                            }
                            self.analysis_tab = tab;
                            self.quick_show_page();
                        }
                    }
                    let axis = self.analysis_tab == AnalysisTab::TimeAxis;
                    let ok = if axis { self.axis_page.valid() } else { page_index(self.analysis_tab).is_none_or(|i| self.quick[i].ok_enabled(self.analysis_tab)) };
                    ok_now = ok;
                    let (bw, bh, by) = (dx(75.0), dy(23.0), page_h + dy(6.0));
                    // The sheet's own buttons are another dialog's span than the page's.
                    crate::dialogs::group_start(ui);
                    calc = crate::dialogs::win_button_en(ui, at(client.width() - dx(161.0), by, bw, bh), &tr(if axis { "axis-add" } else { "quick-calc" }), true, ok).clicked();
                    cancel = crate::dialogs::win_button(ui, at(client.width() - dx(80.0), by, bw, bh), &tr("quick-cancel"), false).clicked();
                });
            });
        if let Some(msg) = self.formula_page.alert {
            let mut close = false;
            crate::dialogs::dlg(ctx, crate::app::APP_TITLE)
                .id(egui::Id::new("fv_formula_page_alert"))
                .margin(0.0)
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    // An error box (MB_ICONHAND).
                    close = crate::dialogs::message_box(ui, crate::dialogs::MsgIcon::Error, &crate::setfile::refusal(msg, &self.formula_page.alike), &["OK"]).is_some();
                });
            if close || ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
                self.formula_page.alert = None;
            }
        } else if enabled && !editing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        } else if enabled && !editing && ok_now && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            // the sheet's default button «Розрахувати».
            calc = true;
        }
        if calc {
            self.quick_calc();
        } else if cancel || !open {
            self.quick_save_pages();
            self.quick_open = false;
        } else {
            self.quick_show_page();
        }
    }

    /// A page shown for the first time is created: its `.set` category is
    /// got-or-created and loaded into it.
    pub fn quick_show_page(&mut self) {
        // The page of the time axis keeps nothing in the `.set`.
        let k = match self.analysis_tab {
            AnalysisTab::TimeAxis => return,
            tab => page_index(tab).unwrap_or(5),
        };
        if self.quick_shown[k] {
            return;
        }
        self.quick_shown[k] = true;
        let Some(d) = self.active.and_then(|i| self.docs.get_mut(i)) else { return };
        let items: Vec<String> = d.quick_names();
        let sec = d.set.tree.section_mut(PAGE_KEYS[k]);
        if k < 5 {
            load_page(k, &mut self.quick[k], sec, &items);
        }
    }

    /// Every created page saves (on «Розрахувати» and on «Скасувати» alike);
    /// the record is not marked modified. The first page is created by
    /// then whatever was shown (the `.set` gets «SymmetricItemsPage»,
    /// after the pages used, with the sheet never on it).
    fn quick_save_pages(&mut self) {
        // A record without analog channels had the page of the time axis alone.
        if self.active_doc().is_none_or(|d| d.osc.analog.is_empty()) {
            return;
        }
        if !self.quick_shown[0] {
            let tab = self.analysis_tab;
            self.analysis_tab = AnalysisTab::Symmetric;
            self.quick_show_page();
            self.analysis_tab = tab;
        }
        let Some(d) = self.active.and_then(|i| self.docs.get_mut(i)) else { return };
        for k in (0..5).filter(|&k| self.quick_shown[k]) {
            save_page(k, &self.quick[k], d.set.tree.section_mut(PAGE_KEYS[k]));
        }
    }

    /// «Розрахувати»: the active page's channels —
    /// on the formula editor its kill-active, then its list applied — then
    /// every created page saves and the sheet closes.
    pub fn quick_calc(&mut self) {
        if let Some(i) = page_index(self.analysis_tab) {
            let taken: Vec<String> = self.active_doc().map(|d| fvb_core::quick::taken_names(&d.osc, d.computed.iter().map(|c| c.name.as_str()).chain(d.loose_defs.iter().map(|l| l.0.as_str()))).into_iter().chain(d.names_in_file()).collect()).unwrap_or_default();
            let g = self.quick[i].generate(self.analysis_tab, &taken);
            self.apply_quick(&g);
            // (The names were made free before the channels were: as they would be in an empty record they are the ones asked for.)
            let asked = self.quick[i].generate(self.analysis_tab, &[]);
            if let Some(d) = self.active_doc_mut() {
                let made: Vec<_> = asked.channels.iter().zip(&g.channels).filter(|(_, n)| d.computed.iter().any(|c| c.name == n.0)).map(|(a, n)| (a.0.as_str(), n.0.as_str())).collect();
                d.note_names(made);
            }
        } else if self.analysis_tab == AnalysisTab::TimeAxis {
            self.add_axis_of_page();
        } else {
            self.fp_kill_active();
            self.fp_apply();
        }
        self.quick_save_pages();
        self.quick_open = false;
        // `Command::QuickAnalysis` ends in the views' refresh and the refresh-all when the sheet is accepted: the
        // views' refresh sets the horizontal bar from the first sample again (#258).
        if let Some(d) = self.active_doc_mut() {
            d.drop_bar_position();
        }
        self.refresh_blocks();
    }

    /// The form of the active quick-analysis page.
    pub fn quick_tab_ui(&mut self, ui: &mut egui::Ui, origin: egui::Pos2) {
        self.quick_defaults();
        let Some(d) = self.active_doc() else { return };
        let names: Vec<String> = d.quick_names();
        let tab = self.analysis_tab;
        let Some(i) = page_index(tab) else { return };
        let f = &mut self.quick[i];
        let pg = Pg { o: egui::Rect::from_min_size(origin, egui::Vec2::ZERO) };
        match tab {
            AnalysisTab::Symmetric => symmetric_page(ui, &pg, f, &names, false),
            AnalysisTab::PhasePhase => symmetric_page(ui, &pg, f, &names, true),
            AnalysisTab::Zero => zero_page(ui, &pg, f, &names),
            AnalysisTab::Phase => phase_page(ui, &pg, f, &names),
            AnalysisTab::Differential => differential_page(ui, &pg, f, &names),
            AnalysisTab::Formula | AnalysisTab::TimeAxis => {}
        }
    }
}

/// A property page's controls at its template's dialog units from the
/// page's origin ((154, −1) in the sheet's client).
struct Pg {
    o: egui::Rect,
}

impl Pg {
    fn r(&self, x: i32, y: i32, w: i32, h: i32) -> egui::Rect {
        crate::dialogs::dlu(self.o, x, y, w, h)
    }
    fn label(&self, ui: &egui::Ui, (x, y, w, h): (i32, i32, i32, i32), text: &str, right: bool, enabled: bool) {
        crate::dialogs::win_label_fit(ui, self.r(x, y, w, h), text, right, enabled);
    }
    fn group(&self, ui: &egui::Ui, (x, y, w, h): (i32, i32, i32, i32), title: &str) {
        crate::dialogs::win_group(ui, self.r(x, y, w, h), title);
    }
    /// A channel list: the placeholder at the top while it is the value,
    /// then the record's channels.
    fn combo(&self, ui: &mut egui::Ui, (x, y, w, h): (i32, i32, i32, i32), id: &str, value: &mut String, names: &[String], enabled: bool) {
        let mut items = Vec::new();
        if Sentinel::from_value(value).is_some() {
            items.push(value.clone());
        }
        items.extend(names.iter().cloned());
        let cur = items.iter().position(|n| n == value).unwrap_or(0);
        let shown: Vec<String> = items.iter().map(|v| fvb_core::addformula::item_label(v, &crate::i18n::tr)).collect();
        if let Some(k) = crate::dialogs::win_combo_list(ui, self.r(x, y, w, h), egui::Id::new(id), &shown, cur, enabled) {
            *value = items[k].clone();
        }
    }
    /// A fixed list of choices; returns the one picked.
    fn choice(&self, ui: &mut egui::Ui, (x, y, w, h): (i32, i32, i32, i32), id: &str, items: &[String], cur: usize, enabled: bool) -> Option<usize> {
        crate::dialogs::win_combo_list(ui, self.r(x, y, w, h), egui::Id::new(id), items, cur, enabled)
    }
    fn check(&self, ui: &mut egui::Ui, (x, y, w, h): (i32, i32, i32, i32), text: &str, v: &mut bool, enabled: bool, left: bool) {
        if crate::dialogs::win_check_ex(ui, self.r(x, y, w, h), text, *v, enabled, left) {
            *v = !*v;
        }
    }
    fn radio(&self, ui: &mut egui::Ui, (x, y, w, h): (i32, i32, i32, i32), text: &str, checked: bool, enabled: bool) -> bool {
        crate::dialogs::win_radio_en(ui, self.r(x, y, w, h), text, checked, enabled)
    }
    fn edit(&self, ui: &mut egui::Ui, (x, y, w, h): (i32, i32, i32, i32), id: &str, v: &mut String, enabled: bool) {
        crate::dialogs::win_edit_en(ui, self.r(x, y, w, h), egui::Id::new(id), v, false, enabled);
    }
}

/// Pages «Симетричні складові» and (`interphase`)
/// «Міжфазні опори» on their templates: «Струми» (Ia / Ib / Ic,
/// «Розрахувати Ib за Ia та Ic *» greying Ib; the latter: «Iтр, А:») and
/// «Напруги» (phase / line radios enabling Ua–Uc or Uab / Ubc);
/// on the former each group's «Відключити» (BS_LEFTTEXT) greys its
/// block and the other group's check.
fn symmetric_page(ui: &mut egui::Ui, pg: &Pg, f: &mut QuickForms, names: &[String], interphase: bool) {
    let (i_off, u_off) = if interphase { (false, false) } else { (f.currents_off, f.voltages_off) };
    let line = f.line_voltages;
    if interphase {
        pg.group(ui, (7, 7, 307, 119), &tr("quick-currents"));
        for (k, (ly, cy)) in [(22, 18), (41, 39), (62, 60)].into_iter().enumerate() {
            pg.label(ui, (12, ly, 24, 8), ["Ia:", "Ib:", "Ic:"][k], true, k != 1 || !f.calc_ib);
            let v = match k { 0 => &mut f.ia, 1 => &mut f.ib, _ => &mut f.ic };
            // The template's tab order (phase-phase): Ia–Ic, the check box, the
            // checked radio, Ua–Uc, «Iтр», Uab, Ubc.
            crate::dialogs::tab_index(ui, k as u32);
            if k == 2 {
                // «Ic:» (WS_GROUP) begins the span of the combo box and the check box: ↓ from the check box
                // wraps to it and stays.
                crate::dialogs::group_static(ui, true, true);
            }
            pg.combo(ui, (42, cy, 150, 54), ["q_ia", "q_ib", "q_ic"][k], v, names, k != 1 || !f.calc_ib);
        }
        // No WS_GROUP: the check box is in the span of «Ic» (phase-phase template).
        crate::dialogs::group_continue(ui);
        crate::dialogs::tab_index(ui, 3);
        pg.check(ui, (204, 42, 102, 10), &tr("quick-calc-ib"), &mut f.calc_ib, true, false);
        pg.label(ui, (12, 86, 24, 8), &tr("quick-itr"), true, true);
        crate::dialogs::group_continue(ui);
        crate::dialogs::tab_index(ui, 8);
        pg.edit(ui, (42, 84, 150, 14), "q_itr", &mut f.itr, true);
        pg.label(ui, (204, 88, 102, 8), &tr("quick-itr-note"), false, true);
        pg.label(ui, (24, 108, 162, 8), &tr("quick-isolated-note"), false, true);
        pg.group(ui, (6, 138, 307, 109), &tr("quick-voltages"));
        // The span starts at the label «* - лише…» (WS_GROUP), with the group box «Напруги» (no WS_GROUP) inside it
        // before the radio: ↑ stays.
        crate::dialogs::tab_index(ui, 4);
        crate::dialogs::group_static(ui, true, true);
        if pg.radio(ui, (54, 150, 85, 10), &tr("quick-phase-voltages"), !line, true) {
            f.line_voltages = false;
        }
        crate::dialogs::tab_index(ui, 4);
        if pg.radio(ui, (198, 150, 93, 10), &tr("quick-line-voltages"), line, true) {
            f.line_voltages = true;
        }
        for (k, (ly, cy)) in [(170, 168), (190, 188), (210, 208)].into_iter().enumerate() {
            pg.label(ui, (12, ly, 18, 8), ["Ua:", "Ub:", "Uc:"][k], true, !line);
            let v = match k { 0 => &mut f.ua, 1 => &mut f.ub, _ => &mut f.uc };
            // The voltage radios, these combo boxes and «Iтр» are one span (phase-phase template).
            crate::dialogs::group_continue(ui);
            crate::dialogs::tab_index(ui, 5 + k as u32);
            pg.combo(ui, (36, cy, 120, 54), ["q_u0", "q_u1", "q_u2"][k], v, names, !line);
        }
        pg.label(ui, (165, 171, 22, 8), "Uab:", true, line);
        crate::dialogs::tab_index(ui, 9);
        pg.combo(ui, (189, 168, 120, 54), "q_uab", &mut f.uab, names, line);
        pg.label(ui, (162, 190, 24, 8), "Ubc:", true, line);
        crate::dialogs::tab_index(ui, 10);
        pg.combo(ui, (189, 188, 120, 54), "q_ubc", &mut f.ubc, names, line);
        return;
    }
    // The template's tab order (symmetric): Ia–Ic, the check box, the
    // checked radio, Ua–Uc, Uab, Ubc, then the two «Відключити».
    pg.group(ui, (6, 7, 306, 113), &tr("quick-currents"));
    crate::dialogs::tab_index(ui, 11);
    pg.check(ui, (225, 11, 86, 10), &tr("quick-off"), &mut f.currents_off, !u_off, true);
    for (k, (ly, cy)) in [(34, 30), (54, 52), (74, 73)].into_iter().enumerate() {
        pg.label(ui, (12, ly, 24, 8), ["Ia:", "Ib:", "Ic:"][k], true, !i_off && (k != 1 || !f.calc_ib));
        let v = match k { 0 => &mut f.ia, 1 => &mut f.ib, _ => &mut f.ic };
        crate::dialogs::tab_index(ui, k as u32);
        if k == 2 {
            // «Ic:» begins the span of the combo box and the check box (↓ from the check box stays).
            crate::dialogs::group_static(ui, true, !i_off);
        }
        pg.combo(ui, (42, cy, 150, 54), ["q_ia", "q_ib", "q_ic"][k], v, names, !i_off && (k != 1 || !f.calc_ib));
    }
    // No WS_GROUP: the check box is in the span of «Ic» (symmetric template).
    crate::dialogs::group_continue(ui);
    crate::dialogs::tab_index(ui, 3);
    pg.check(ui, (204, 54, 102, 10), &tr("quick-calc-ib"), &mut f.calc_ib, !i_off, false);
    pg.label(ui, (27, 102, 162, 8), &tr("quick-isolated-note"), false, !i_off);
    pg.group(ui, (6, 126, 307, 108), &tr("quick-voltages"));
    // The second «Відключити» has no WS_GROUP either: the two are one span (symmetric template, as zero's).
    crate::dialogs::group_continue(ui);
    crate::dialogs::tab_index(ui, 12);
    pg.check(ui, (200, 131, 112, 8), &tr("quick-off"), &mut f.voltages_off, !i_off, true);
    crate::dialogs::tab_index(ui, 4);
    // The span starts at the label «* - лише…» (WS_GROUP), with the group box «Напруги» (no WS_GROUP) inside it
    // before the first radio: ↑ stays.
    crate::dialogs::group_static(ui, true, true);
    if pg.radio(ui, (47, 150, 85, 10), &tr("quick-phase-voltages"), !line, !u_off) {
        f.line_voltages = false;
    }
    crate::dialogs::tab_index(ui, 4);
    if pg.radio(ui, (191, 150, 93, 10), &tr("quick-line-voltages"), line, !u_off) {
        f.line_voltages = true;
    }
    for (k, (ly, cy)) in [(170, 169), (190, 187), (210, 209)].into_iter().enumerate() {
        pg.label(ui, (11, ly, 18, 8), ["Ua:", "Ub:", "Uc:"][k], true, !u_off && !line);
        let v = match k { 0 => &mut f.ua, 1 => &mut f.ub, _ => &mut f.uc };
        crate::dialogs::tab_index(ui, 5 + k as u32);
        pg.combo(ui, (35, cy, 114, 54), ["q_u0", "q_u1", "q_u2"][k], v, names, !u_off && !line);
    }
    pg.label(ui, (161, 171, 22, 8), "Uab:", true, !u_off && line);
    crate::dialogs::tab_index(ui, 8);
    pg.combo(ui, (185, 169, 120, 54), "q_uab", &mut f.uab, names, !u_off && line);
    pg.label(ui, (158, 190, 24, 8), "Ubc:", true, !u_off && line);
    crate::dialogs::tab_index(ui, 9);
    pg.combo(ui, (185, 187, 120, 54), "q_ubc", &mut f.ubc, names, !u_off && line);
}

/// Page «Нульова послідовність» on its template: «Струм 3Io»
/// (calculated → Ia–Ic, measured → «3Io:») and «Напруга
/// 3Uo» (from Ua, Ub, Uc / from Uни, Uик / measured, each enabling its own
/// combos); the «Відключити» pair as on the symmetric page.
fn zero_page(ui: &mut egui::Ui, pg: &Pg, f: &mut QuickForms, names: &[String]) {
    let (i_off, u_off) = (f.zero_i_off, f.zero_u_off);
    // The template's tab order (zero): Ia–Ic, the checked 3Io radio, Ua–Uc,
    // the checked 3Uo radio, 3Io, Uни, Uик, 3Uo, the two «Відключити».
    pg.group(ui, (6, 12, 319, 113), &tr("quick-zero-i-group"));
    // The two «Відключити» are a span of their own (a hidden WS_GROUP static
    // before them in the zero template); a disabled one stays in it.
    crate::dialogs::group_start(ui);
    crate::dialogs::tab_index(ui, 12);
    pg.check(ui, (238, 17, 86, 10), &tr("quick-off"), &mut f.zero_i_off, !u_off, true);
    // The radios have no WS_GROUP: with the combo box of «Ic» they make one
    // span for the arrows (↑ from «Розрахований» reaches that combo).
    crate::dialogs::group_continue(ui);
    crate::dialogs::tab_index(ui, 3);
    if pg.radio(ui, (72, 36, 80, 10), &tr("quick-calculated"), f.zero_i != 2, !i_off) {
        f.zero_i = 1;
    }
    crate::dialogs::tab_index(ui, 3);
    if pg.radio(ui, (228, 36, 90, 10), &tr("quick-measured"), f.zero_i == 2, !i_off) {
        f.zero_i = 2;
    }
    let calc = f.zero_i != 2;
    for (k, (ly, cy)) in [(57, 55), (75, 76), (97, 95)].into_iter().enumerate() {
        pg.label(ui, (12, ly, 18, 8), ["Ia:", "Ib:", "Ic:"][k], true, !i_off && calc);
        let v = match k { 0 => &mut f.ia, 1 => &mut f.ib, _ => &mut f.ic };
        crate::dialogs::tab_index(ui, k as u32);
        if k == 2 {
            // «Ic:» begins the span that ends with the radios and more: ↓ from its last control wraps to the
            // label and stays.
            crate::dialogs::group_static(ui, true, !i_off && calc);
        }
        pg.combo(ui, (36, cy, 132, 54), ["q_zia", "q_zib", "q_zic"][k], v, names, !i_off && calc);
    }
    pg.label(ui, (179, 57, 14, 8), "3Io:", true, !i_off && !calc);
    // Last in the span of «Uc» and the voltage radios (its label follows it
    // in the template).
    crate::dialogs::group_continue(ui);
    crate::dialogs::tab_index(ui, 8);
    pg.combo(ui, (198, 55, 120, 54), "q_z3io", &mut f.i3o, names, !i_off && !calc);
    // The group box «Напруга 3Uo» (no WS_GROUP) ends the span of «Ic:», the 3Io radios: ↓ from «Виміряний» stays
    // even where the label is disabled.
    crate::dialogs::tab_index(ui, 3);
    crate::dialogs::group_static(ui, false, true);
    pg.group(ui, (6, 132, 318, 138), &tr("quick-zero-u-group"));
    crate::dialogs::tab_index(ui, 13);
    // «Відключити» ×2 are one span (zero template).
    crate::dialogs::group_continue(ui);
    pg.check(ui, (244, 137, 78, 8), &tr("quick-off"), &mut f.zero_u_off, !i_off, true);
    for (m, (r, text)) in [((54, 156, 107, 10), &tr("quick-u0-from-phase")), ((198, 156, 102, 10), &tr("quick-u0-from-delta")), ((198, 228, 72, 10), &tr("quick-measured-voltage"))].into_iter().enumerate() {
        if m == 0 {
            crate::dialogs::group_continue(ui);
        }
        crate::dialogs::tab_index(ui, 7);
        if pg.radio(ui, r, text, f.zero_u == m as u8 + 1, !u_off) {
            f.zero_u = m as u8 + 1;
        }
    }
    let m = f.zero_u;
    for (k, (ly, cy)) in [(176, 174), (196, 195), (219, 216)].into_iter().enumerate() {
        pg.label(ui, (12, ly, 18, 8), ["Ua:", "Ub:", "Uc:"][k], true, !u_off && m == 1);
        let v = match k { 0 => &mut f.ua, 1 => &mut f.ub, _ => &mut f.uc };
        crate::dialogs::tab_index(ui, 4 + k as u32);
        if k == 0 {
            // «Ua:» (WS_GROUP) begins a span of its own, after the 3Io radios' span that the group box ends.
            crate::dialogs::group_start(ui);
        }
        if k == 2 {
            // «Uc:» (WS_GROUP) begins the span of its combo box, the three 3Uo radios and the 3Io combo box: with
            // the combo boxes disabled, ↓ from the last radio wraps to the label and stays.
            crate::dialogs::group_static(ui, true, !u_off && m == 1);
        }
        pg.combo(ui, (36, cy, 132, 54), ["q_zua", "q_zub", "q_zuc"][k], v, names, !u_off && m == 1);
    }
    pg.label(ui, (176, 177, 16, 8), &tr("quick-uni"), true, !u_off && m == 2);
    crate::dialogs::tab_index(ui, 9);
    pg.combo(ui, (198, 174, 120, 54), "q_zuni", &mut f.uni, names, !u_off && m == 2);
    pg.label(ui, (176, 197, 16, 8), &tr("quick-uik"), true, !u_off && m == 2);
    crate::dialogs::tab_index(ui, 10);
    pg.combo(ui, (198, 195, 120, 54), "q_zuik", &mut f.uik, names, !u_off && m == 2);
    pg.label(ui, (168, 248, 24, 8), "3Uo:", true, !u_off && m == 3);
    crate::dialogs::tab_index(ui, 11);
    pg.combo(ui, (198, 246, 122, 54), "q_z3uo", &mut f.u3o, names, !u_off && m == 3);
}

/// Page «Фазні опори» on its template: «Струми» (Ia–Ic, «Iтр,
/// А:»), «Струм 3Io*» (per-unit parameters → X1 / R1 / X0 / R0;
/// compensation factors → K0 / Ф0), «Струм 3Io паралельної
/// лінії» («3Ion:» with «Не враховувати» first; its edits — Xm / Rm or Km /
/// Фm by the radio — only with a channel) and «Напруги»
/// (Ua–Uc).
fn phase_page(ui: &mut egui::Ui, pg: &Pg, f: &mut QuickForms, names: &[String]) {
    pg.group(ui, (7, 7, 315, 89), &tr("quick-currents"));
    for (k, (ly, cy)) in [(20, 18), (39, 39), (60, 59)].into_iter().enumerate() {
        pg.label(ui, (12, ly, 24, 8), ["Ia:", "Ib:", "Ic:"][k], true, true);
        let v = match k { 0 => &mut f.ia, 1 => &mut f.ib, _ => &mut f.ic };
        crate::dialogs::tab_index(ui, k as u32);
        if k == 2 {
            // «Ic:» begins the span that ends with the two radios: the wrap from the last reaches it and stays.
            crate::dialogs::group_static(ui, true, true);
        }
        pg.combo(ui, (42, cy, 126, 54), ["q_pia", "q_pib", "q_pic"][k], v, names, true);
    }
    // The template's tab order (phase): Ia–Ic, the checked radio, R0, R1,
    // X0, X1, K0, Ф0, 3Ion, Rm, Xm, Km, Фm, Ua–Uc, then «Iтр».
    pg.label(ui, (12, 80, 24, 8), &tr("quick-itr"), true, true);
    crate::dialogs::tab_index(ui, 18);
    pg.edit(ui, (42, 78, 126, 14), "q_pitr", &mut f.itr, true);
    pg.label(ui, (174, 80, 102, 8), &tr("quick-itr-note"), false, true);
    pg.group(ui, (7, 99, 315, 127), &tr("quick-phase-i0-group"));
    pg.label(ui, (42, 111, 270, 8), &tr("quick-comp-title"), false, true);
    // No WS_GROUP: the radios join the span of «Ic»'s combo box.
    crate::dialogs::group_continue(ui);
    crate::dialogs::tab_index(ui, 3);
    // The group box «Струм 3Io*» before the first radio: ↑ stays.
    crate::dialogs::group_static(ui, false, true);
    if pg.radio(ui, (24, 123, 165, 10), &tr("quick-per-unit"), f.per_unit, true) {
        f.per_unit = true;
    }
    crate::dialogs::tab_index(ui, 3);
    if pg.radio(ui, (192, 123, 126, 10), &tr("quick-per-coeff"), !f.per_unit, true) {
        f.per_unit = false;
    }
    let pu = f.per_unit;
    for (((ly, ey, label), (id, v)), place) in [(143, 141, &tr("quick-x1")), (159, 159, &tr("quick-r1")), (177, 177, &tr("quick-x0")), (195, 195, &tr("quick-r0"))].into_iter().zip([("q_x1", &mut f.x1), ("q_r1", &mut f.r1), ("q_x0", &mut f.x0), ("q_r0", &mut f.r0)]).zip([7, 5, 6, 4]) {
        pg.label(ui, (12, ly, 42, 8), label, true, pu);
        crate::dialogs::tab_index(ui, place);
        pg.edit(ui, (60, ey, 96, 12), id, v, pu);
    }
    pg.label(ui, (168, 143, 33, 8), "K0:", true, !pu);
    crate::dialogs::tab_index(ui, 8);
    pg.edit(ui, (204, 141, 108, 12), "q_k0", &mut f.k0, !pu);
    pg.label(ui, (168, 161, 33, 8), &tr("quick-f0"), true, !pu);
    crate::dialogs::tab_index(ui, 9);
    pg.edit(ui, (204, 159, 108, 12), "q_f0", &mut f.f0, !pu);
    pg.label(ui, (42, 213, 239, 8), &tr("quick-i0-note"), false, true);
    pg.group(ui, (6, 229, 316, 80), &tr("quick-parallel-group"));
    if f.i0_parallel.is_empty() {
        f.i0_parallel = Sentinel::NotCounted.value().into();
    }
    pg.label(ui, (12, 249, 18, 8), "3Ion:", true, true);
    let mut items = vec![Sentinel::NotCounted.value().to_string()];
    items.extend(names.iter().cloned());
    let cur = items.iter().position(|n| *n == f.i0_parallel).unwrap_or(0);
    crate::dialogs::tab_index(ui, 10);
    let shown: Vec<String> = items.iter().map(|v| fvb_core::addformula::item_label(v, &crate::i18n::tr)).collect();
    if let Some(k) = pg.choice(ui, (36, 247, 132, 30), "q_p3ion", &shown, cur, true) {
        f.i0_parallel = items[k].clone();
    }
    let used = f.parallel_used();
    pg.label(ui, (12, 274, 42, 8), &tr("quick-xm"), true, used && pu);
    crate::dialogs::tab_index(ui, 12);
    pg.edit(ui, (60, 271, 96, 14), "q_xm", &mut f.xm, used && pu);
    pg.label(ui, (13, 292, 41, 8), &tr("quick-rm"), true, used && pu);
    crate::dialogs::tab_index(ui, 11);
    pg.edit(ui, (60, 289, 96, 14), "q_rm", &mut f.rm, used && pu);
    pg.label(ui, (168, 274, 31, 8), "Km:", true, used && !pu);
    crate::dialogs::tab_index(ui, 13);
    pg.edit(ui, (204, 271, 108, 14), "q_km", &mut f.km, used && !pu);
    pg.label(ui, (164, 291, 35, 8), &tr("quick-fm"), true, used && !pu);
    crate::dialogs::tab_index(ui, 14);
    pg.edit(ui, (204, 289, 108, 14), "q_fm", &mut f.fm, used && !pu);
    pg.group(ui, (6, 312, 316, 76), &tr("quick-voltages"));
    for (k, (ly, cy)) in [(330, 328), (350, 348), (370, 368)].into_iter().enumerate() {
        pg.label(ui, (12, ly, 18, 8), ["Ua:", "Ub:", "Uc:"][k], true, true);
        let v = match k { 0 => &mut f.ua, 1 => &mut f.ub, _ => &mut f.uc };
        crate::dialogs::tab_index(ui, 15 + k as u32);
        pg.combo(ui, (36, cy, 132, 54), ["q_pua", "q_pub", "q_puc"][k], v, names, true);
    }
}

/// Page «Диференційні струми» on its template (its controls given
/// the template's tab places): arm and phase
/// counts; per arm (kept per arm) «Приведення плечей» (its radio enables
/// only its edit block) and «Врахування групи з'єднань» (3 phases
/// only: by sequences → «Група» 0…11 + «Видалити
/// I0», digital delta → {0, 1, 11}, none → 0…11 greyed);
/// «<<» / «Поточне плече:» / «>>» (greyed at the ends); the arm's group
/// «Плече N» (`quick-arm`); «Розрахунок гальмівного
/// струму» — «Піврізниця струмів» only with 2 arms (else forced to
/// the half-sum), «Kгальм:» {1, 0.5} for the half-sum or half-difference
/// with 2 arms.
fn differential_page(ui: &mut egui::Ui, pg: &Pg, f: &mut QuickForms, names: &[String]) {
    pg.label(ui, (12, 12, 90, 8), &tr("quick-arms-count"), true, true);
    // A changed count keeps every slot.
    let arms: Vec<String> = (2..=ARM_SLOTS).map(|k| k.to_string()).collect();
    crate::dialogs::tab_index(ui, 0);
    if let Some(k) = pg.choice(ui, (108, 10, 42, 30), "q_dif_n", &arms, f.dif_arms.saturating_sub(2), true) {
        f.dif_arms = k + 2;
    }
    pg.label(ui, (192, 13, 72, 8), &tr("quick-phases-count"), true, true);
    let phases = ["1".to_string(), "3".to_string()];
    crate::dialogs::tab_index(ui, 1);
    if let Some(k) = pg.choice(ui, (270, 10, 44, 30), "q_dif_ph", &phases, usize::from(f.dif_phases == 3), true) {
        f.dif_phases = if k == 1 { 3 } else { 1 };
    }
    let n = f.dif_arms;
    if n > 2 && f.braking == 1 {
        f.braking = 0;
    }
    f.cur_arm = f.cur_arm.min(n - 1);
    let three = f.dif_phases == 3;
    let cur = f.cur_arm;
    pg.group(ui, (6, 31, 305, 40), &tr("quick-reduction-group"));
    let checked = f.dif_methods();
    for (m, r, text) in [(2u8, (18, 45, 60, 10), &tr("quick-by-power")), (3, (18, 58, 93, 10), &tr("quick-by-rated-current")), (0, (150, 45, 119, 10), &tr("quick-by-reduction-ratio")), (1, (150, 58, 141, 10), &tr("quick-by-ct-ratio"))] {
        // The radios have no WS_GROUP, nor has the box drawn before them: they join
        // the span of «Ic» (differential template).
        crate::dialogs::group_continue(ui);
        crate::dialogs::tab_index(ui, 6 + m as u32);
        if m == 0 {
            // The first radio in the template's order: the group box «Приведення плечей» before it, ↑ stays.
            crate::dialogs::group_static(ui, false, true);
        }
        if pg.radio(ui, r, text, checked.contains(&m), true) {
            f.dif_reduction = m;
            f.dif_also.clear();
        }
    }
    pg.group(ui, (6, 79, 306, 42), &tr("quick-conn-group"));
    for (g, r, text) in [(0u8, (18, 91, 64, 10), &tr("quick-conn-none")), (1, (18, 103, 102, 10), &tr("quick-conn-sequences")), (2, (150, 103, 96, 10), &tr("quick-conn-delta"))] {
        crate::dialogs::tab_index(ui, 20 + g as u32);
        if g == 0 {
            crate::dialogs::group_static(ui, true, true);
        }
        if pg.radio(ui, r, text, f.dif_group == g, three) {
            f.dif_group = g;
        }
    }
    let (r, grp) = (f.dif_edit_method(), f.dif_group);
    pg.label(ui, (48, 133, 66, 8), &tr("quick-current-arm"), true, true);
    crate::dialogs::group_continue(ui);
    crate::dialogs::tab_index(ui, 10);
    if crate::dialogs::win_button_en(ui, pg.r(120, 133, 24, 14), "<<", false, cur > 0).clicked() {
        f.cur_arm -= 1;
    }
    let curs: Vec<String> = (1..=n).map(|k| k.to_string()).collect();
    crate::dialogs::tab_index(ui, 2);
    if let Some(k) = pg.choice(ui, (150, 133, 42, 30), "q_dif_cur", &curs, cur, true) {
        f.cur_arm = k;
    }
    crate::dialogs::tab_index(ui, 11);
    if crate::dialogs::win_button_en(ui, pg.r(198, 133, 24, 14), ">>", false, cur + 1 < n).clicked() {
        f.cur_arm += 1;
    }
    let arm = &mut f.arms[cur];
    pg.group(ui, (6, 151, 306, 192), &tr_args("quick-arm", &[("n", (cur + 1).into())]));
    {
        let [ia, ib, ic] = &mut arm.currents;
        for (k, (ly, cy), v) in [(0, (167, 165), ia), (1, (188, 186), ib), (2, (209, 207), ic)] {
            pg.label(ui, (15, ly, 24, 8), ["Ia:", "Ib:", "Ic:"][k], true, k == 0 || three);
            crate::dialogs::tab_index(ui, 3 + k as u32);
            if k == 2 {
                // «Ic:» begins the span of the combo box, the reduction radios and «<<» / «>>»: the wrap from
                // the last of them reaches the label and stays.
                crate::dialogs::group_static(ui, true, three);
            }
            pg.combo(ui, (45, cy, 150, 54), ["q_dia", "q_dib", "q_dic"][k], v, names, k == 0 || three);
        }
    }
    pg.label(ui, (155, 229, 150, 8), &tr("quick-by-reduction-ratio-colon"), false, r == 0);
    pg.label(ui, (173, 242, 30, 8), &tr("quick-k-reduction"), false, r == 0);
    crate::dialogs::tab_index(ui, 12);
    pg.edit(ui, (203, 241, 102, 12), "q_kpriv", &mut arm.kpriv, r == 0);
    pg.label(ui, (155, 258, 150, 8), &tr("quick-by-ct-ratio-colon"), false, r == 1);
    pg.label(ui, (173, 271, 27, 8), &tr("quick-k-ct"), false, r == 1);
    crate::dialogs::tab_index(ui, 13);
    pg.edit(ui, (203, 271, 102, 12), "q_tt_ktt", &mut arm.tt_ktt, r == 1);
    pg.label(ui, (173, 289, 29, 8), &tr("quick-k-ct-base"), false, r == 1);
    crate::dialogs::tab_index(ui, 14);
    pg.edit(ui, (203, 289, 102, 12), "q_tt_base", &mut arm.tt_base, r == 1);
    pg.label(ui, (19, 229, 130, 8), &tr("quick-by-power-colon"), false, r == 2);
    pg.label(ui, (25, 241, 24, 8), &tr("quick-k-ct"), true, r == 2);
    crate::dialogs::tab_index(ui, 15);
    pg.edit(ui, (49, 241, 90, 12), "q_pw_ktt", &mut arm.pw_ktt, r == 2);
    pg.label(ui, (7, 259, 42, 8), &tr("quick-s-rated"), true, r == 2);
    crate::dialogs::tab_index(ui, 16);
    pg.edit(ui, (49, 259, 90, 12), "q_snom", &mut arm.snom, r == 2);
    pg.label(ui, (7, 277, 42, 8), &tr("quick-u-rated"), true, r == 2);
    crate::dialogs::tab_index(ui, 17);
    pg.edit(ui, (49, 277, 90, 12), "q_unom", &mut arm.unom, r == 2);
    pg.label(ui, (19, 295, 130, 8), &tr("quick-by-rated-current-colon"), false, r == 3);
    pg.label(ui, (25, 306, 24, 8), &tr("quick-k-ct"), true, r == 3);
    crate::dialogs::tab_index(ui, 18);
    pg.edit(ui, (49, 306, 90, 12), "q_amp_ktt", &mut arm.amp_ktt, r == 3);
    pg.label(ui, (13, 327, 36, 8), &tr("quick-i-rated"), true, r == 3);
    crate::dialogs::tab_index(ui, 19);
    pg.edit(ui, (49, 325, 90, 12), "q_inom", &mut arm.inom, r == 3);
    // Two «Група:» combos at one place, one per method; with
    // one phase the sequence combo shows, whatever the radio.
    let (groups, value): (&[&str], &mut String) = if three && grp == 2 {
        (&["0", "1", "11"], &mut arm.tri_group)
    } else {
        (&["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"], &mut arm.seq_group)
    };
    let gl: Vec<String> = groups.iter().map(|g| g.to_string()).collect();
    let genabled = three && grp != 0;
    pg.label(ui, (173, 328, 28, 8), &tr("quick-group-colon"), false, genabled);
    let gcur = gl.iter().position(|g| g == value).unwrap_or(0);
    crate::dialogs::tab_index(ui, 27);
    if let Some(k) = pg.choice(ui, (203, 325, 29, 30), &format!("q_dif_grp{grp}"), &gl, gcur, genabled) {
        *value = gl[k].clone();
    }
    crate::dialogs::tab_index(ui, 28);
    pg.check(ui, (237, 328, 70, 10), &tr("quick-remove-i0"), &mut arm.remove_i0, three && grp == 1, false);
    pg.group(ui, (6, 346, 305, 53), &tr("quick-restraint-group"));
    for (b, r, text, en) in [(0u8, (17, 357, 105, 10), &tr("quick-restraint-sum"), true), (1, (17, 370, 85, 10), &tr("quick-restraint-diff"), n == 2), (2, (17, 383, 97, 10), &tr("quick-restraint-max"), true)] {
        crate::dialogs::tab_index(ui, 24 + b as u32);
        if pg.radio(ui, r, text, f.braking == b, en) {
            f.braking = b;
        }
    }
    let kt = f.braking == 0 || (f.braking == 1 && n == 2);
    pg.label(ui, (125, 363, 48, 8), &tr("quick-k-restraint"), true, kt);
    let kts = ["1".to_string(), "0.5".to_string()];
    let kcur = kts.iter().position(|k| *k == f.k_torm).unwrap_or(0);
    // The «Kгальм» combo box has no WS_GROUP: it ends the span of the three radios before it (differential template).
    crate::dialogs::group_continue(ui);
    crate::dialogs::tab_index(ui, 23);
    // The group box «Розрахунок гальмівного струму» lies between the last «Врахування групи» radio and this combo box.
    crate::dialogs::group_static(ui, false, true);
    if let Some(k) = pg.choice(ui, (185, 362, 42, 30), "q_dif_kt", &kts, kcur, kt) {
        f.k_torm = kts[k].clone();
    }
}

/// The `.set` category of each page, in
/// [`page_index`] order, then the formula editor's.
pub const PAGE_KEYS: [&str; 6] = ["SymmetricItemsPage", "NullSequencePage", "InterPhaseResistPage", "PhaseResistPage", "DiffCurrentsPage", "FormulaEditorPage"];

/// Combo load: a non-empty stored text that the list has
/// (case-insensitively) selects the first item STARTING with it (the
/// combo's prefix search); anything else leaves the selection.
fn load_text(stored: Option<&String>, items: &[String], slot: &mut String) {
    let Some(v) = stored.filter(|v| !v.is_empty()) else { return };
    let lv = v.to_lowercase();
    if items.iter().any(|n| n.to_lowercase() == lv) {
        if let Some(n) = items.iter().find(|n| n.to_lowercase().starts_with(&lv)) {
            slot.clone_from(n);
        }
    }
}

/// A channel combo kept in a child node `key` as `channelName` (flag 1;
/// the child is created on load too).
fn load_chan(sec: &mut SetNode, key: &str, items: &[String], slot: &mut String) {
    let c = sec.child_mut(key);
    let stored = c.attrs.get("channelName").map(|t| stored_value(t));
    load_text(stored.as_ref(), items, slot);
}

/// A sentinel is saved as one fixed spelling (`addformula::file_label`, the Russian text older `.set` files carry),
/// whatever the interface language (a saved file never depends on it).
fn save_chan(sec: &mut SetNode, key: &str, slot: &str) {
    sec.child_mut(key).set_str("channelName", &fvb_core::addformula::file_label(slot));
}

/// A saved text back to a list value: a sentinel written in the file spelling (as older files have it) or as a
/// label of any language an earlier build wrote becomes its token; a channel name stays.
fn stored_value(t: &str) -> String {
    let all = [Sentinel::NotCounted, Sentinel::NotUsed, Sentinel::NoChannel];
    Sentinel::from_file_text(t)
        .or_else(|| all.into_iter().find(|s| crate::i18n::tr_each(s.key()).iter().any(|x| x == t)))
        .map_or_else(|| t.to_string(), |s| s.value().to_string())
}

/// An edit: only a non-empty stored text is applied.
fn load_edit(sec: &SetNode, key: &str, slot: &mut String) {
    if let Some(v) = sec.attrs.get(key).filter(|v| !v.is_empty()) {
        slot.clone_from(v);
    }
}

/// A check / radio: `%i`, missing → `None` (the control is left alone).
fn load_check(sec: &SetNode, key: &str) -> Option<bool> {
    sec.attrs.get(key).map(|v| fvb_core::recset::wtoi(v) != 0)
}

fn save_check(sec: &mut SetNode, key: &str, on: bool) {
    sec.set_int(key, i32::from(on));
}

const CHAN_KEYS: [&str; 8] = ["IA", "IB", "IC", "UA", "UB", "UC", "UAB", "UBC"];

fn chan_slots(f: &mut QuickForms) -> [&mut String; 8] {
    [&mut f.ia, &mut f.ib, &mut f.ic, &mut f.ua, &mut f.ub, &mut f.uc, &mut f.uab, &mut f.ubc]
}

/// Page `i`'s load from its `.set` category, with the forced radio
/// defaults when none is stored.
pub fn load_page(i: usize, f: &mut QuickForms, sec: &mut SetNode, items: &[String]) {
    match i {
        0 | 2 => {
            if i == 2 {
                load_edit(sec, "itr", &mut f.itr);
            }
            let keys = CHAN_KEYS;
            for (k, slot) in keys.iter().zip(chan_slots(f)) {
                load_chan(sec, k, items, slot);
            }
            if i == 0 {
                if let Some(v) = load_check(sec, "currOffState") {
                    f.currents_off = v;
                }
                if let Some(v) = load_check(sec, "voltOffState") {
                    f.voltages_off = v;
                }
            }
            if let Some(v) = load_check(sec, "calcIBState") {
                f.calc_ib = v;
            }
            let phase = load_check(sec, "phaseVoltState") == Some(true);
            let line = load_check(sec, "lineVoltState") == Some(true);
            f.line_voltages = !phase && line;
        }
        1 => {
            for (k, slot) in CHAN_KEYS[..6].iter().zip(chan_slots(f)) {
                load_chan(sec, k, items, slot);
            }
            load_chan(sec, "3I0_0", items, &mut f.i3o);
            load_chan(sec, "UNI", items, &mut f.uni);
            load_chan(sec, "UIK", items, &mut f.uik);
            load_chan(sec, "3U0", items, &mut f.u3o);
            f.zero_i = if load_check(sec, "measuredCurrState") == Some(true) && load_check(sec, "calcCurrState") != Some(true) { 2 } else { 1 };
            f.zero_u = if load_check(sec, "calcUABCState") == Some(true) {
                1
            } else if load_check(sec, "calcUniUicState") == Some(true) {
                2
            } else if load_check(sec, "measuredVoltState") == Some(true) {
                3
            } else {
                1
            };
            if let Some(v) = load_check(sec, "currOffState") {
                f.zero_i_off = v;
            }
            if let Some(v) = load_check(sec, "voltOffState") {
                f.zero_u_off = v;
            }
        }
        3 => {
            for (k, slot) in [("R0", &mut f.r0), ("R1", &mut f.r1), ("X0", &mut f.x0), ("X1", &mut f.x1), ("K0", &mut f.k0), ("F0", &mut f.f0), ("RM", &mut f.rm), ("XM", &mut f.xm), ("KM", &mut f.km), ("FM", &mut f.fm), ("ITR", &mut f.itr)] {
                load_edit(sec, k, slot);
            }
            for (k, slot) in CHAN_KEYS[..6].iter().zip(chan_slots(f)) {
                load_chan(sec, k, items, slot);
            }
            let mut with_none = vec![Sentinel::NotCounted.value().to_string()];
            with_none.extend(items.iter().cloned());
            load_chan(sec, "3I0n", &with_none, &mut f.i0_parallel);
            f.per_unit = !(load_check(sec, "compensateState") == Some(true) && load_check(sec, "specificState") != Some(true));
        }
        _ => load_diff(f, sec, items),
    }
}

/// Page `i`'s save (on «Розрахувати» and «Скасувати» alike; the
/// record is not marked modified): every key, `""` for an empty combo.
pub fn save_page(i: usize, f: &QuickForms, sec: &mut SetNode) {
    let chans = [&f.ia, &f.ib, &f.ic, &f.ua, &f.ub, &f.uc, &f.uab, &f.ubc];
    match i {
        0 | 2 => {
            if i == 2 {
                sec.set_str("itr", &f.itr);
            }
            for (k, v) in CHAN_KEYS.iter().zip(chans) {
                save_chan(sec, k, v);
            }
            if i == 0 {
                save_check(sec, "currOffState", f.currents_off);
                save_check(sec, "voltOffState", f.voltages_off);
            }
            save_check(sec, "calcIBState", f.calc_ib);
            save_check(sec, "phaseVoltState", !f.line_voltages);
            save_check(sec, "lineVoltState", f.line_voltages);
        }
        1 => {
            for (k, v) in CHAN_KEYS[..6].iter().zip(chans) {
                save_chan(sec, k, v);
            }
            for (k, v) in [("3I0_0", &f.i3o), ("UNI", &f.uni), ("UIK", &f.uik), ("3U0", &f.u3o)] {
                save_chan(sec, k, v);
            }
            save_check(sec, "calcCurrState", f.zero_i != 2);
            save_check(sec, "measuredCurrState", f.zero_i == 2);
            save_check(sec, "calcUABCState", f.zero_u == 1);
            save_check(sec, "calcUniUicState", f.zero_u == 2);
            save_check(sec, "measuredVoltState", f.zero_u == 3);
            save_check(sec, "currOffState", f.zero_i_off);
            save_check(sec, "voltOffState", f.zero_u_off);
        }
        3 => {
            for (k, v) in [("R0", &f.r0), ("R1", &f.r1), ("X0", &f.x0), ("X1", &f.x1), ("K0", &f.k0), ("F0", &f.f0), ("RM", &f.rm), ("XM", &f.xm), ("KM", &f.km), ("FM", &f.fm), ("ITR", &f.itr)] {
                sec.set_str(k, v);
            }
            for (k, v) in CHAN_KEYS[..6].iter().zip(chans) {
                save_chan(sec, k, v);
            }
            save_chan(sec, "3I0n", &f.i0_parallel);
            save_check(sec, "specificState", f.per_unit);
            save_check(sec, "compensateState", !f.per_unit);
        }
        _ => save_diff(f, sec),
    }
}

/// An arm's edits in a `Leg_%d` node, by the controls the keys name
/// (R0 Kпр, R1 Kтс.баз, R2 Kтс (CT ratio), R3 Kтс (power), R4 Kтс
/// (rated current), R5 Sном, R6 Iном, X0 Uном).
fn leg_edits(a: &mut ArmForm) -> [(&'static str, &mut String); 8] {
    [
        ("R0", &mut a.kpriv),
        ("R1", &mut a.tt_base),
        ("R2", &mut a.tt_ktt),
        ("R3", &mut a.pw_ktt),
        ("R4", &mut a.amp_ktt),
        ("R5", &mut a.snom),
        ("R6", &mut a.inom),
        ("X0", &mut a.unom),
    ]
}

const REDUCTION_KEYS: [(&str, u8); 4] = [("byPowerState", 2), ("byNomCurState", 3), ("byCastCoeffState", 0), ("byTransCoeffState", 1)];
const GROUP_KEYS: [(&str, u8); 3] = [("doNotConsider", 0), ("bySequence", 1), ("byTriangle", 2)];
const BRAKE_KEYS: [(&str, u8); 3] = [("bySumState", 0), ("bySubState", 1), ("byMaxState", 2)];

/// The first stored-and-set radio of a group, else the forced first one.
fn load_radio(sec: &mut SetNode, keys: &[(&str, u8)]) -> u8 {
    keys.iter().find(|(k, _)| load_check(sec, k) == Some(true)).map_or(keys[0].1, |&(_, v)| v)
}

/// An arm slot as the page's load fills all 24 from the
/// controls' initial state: the edits «1.», groups «0», «Видалити
/// I0» on, the current combos preselected by name, case-insensitively
/// («Ia», «Ib», «Ic»).
fn initial_arm(items: &[String]) -> ArmForm {
    let named = |want: &str| items.iter().find(|n| n.to_lowercase() == want).cloned().unwrap_or_default();
    ArmForm { currents: [named("ia"), named("ib"), named("ic")], ..Default::default() }
}

/// The differential page: the three option groups (`legOption`,
/// `groupConnOption`, `brakeCurrOption`; none set → «За потужністю», «Не
/// враховувати»), the counts and Kгальм as item texts, every slot set to the
/// initial arm, then each `Leg_%d` over its own slot — a missing value
/// keeps the initial one; the last arm is the one shown.
fn load_diff(f: &mut QuickForms, sec: &mut SetNode, items: &[String]) {
    // Each stored key checks its radio on its own; none
    // checked → «За потужністю».
    let opt = sec.child_mut("legOption");
    let on: Vec<u8> = REDUCTION_KEYS.iter().filter(|(k, _)| load_check(opt, k) == Some(true)).map(|&(_, v)| v).collect();
    f.dif_reduction = on.first().copied().unwrap_or(REDUCTION_KEYS[0].1);
    f.dif_also = on.iter().skip(1).copied().collect();
    f.dif_group = load_radio(sec.child_mut("groupConnOption"), &GROUP_KEYS);
    f.braking = load_radio(sec.child_mut("brakeCurrOption"), &BRAKE_KEYS);
    let counts: Vec<String> = (2..=24).map(|k| k.to_string()).collect();
    let mut n = f.dif_arms.to_string();
    load_text(sec.attrs.get("legCount"), &counts, &mut n);
    let mut ph = f.dif_phases.to_string();
    load_text(sec.attrs.get("phaseCount"), &["1".into(), "3".into()], &mut ph);
    f.dif_phases = ph.parse().unwrap_or(3);
    load_text(sec.attrs.get("brakeCoeff"), &["1".into(), "0.5".into()], &mut f.k_torm);
    f.dif_arms = n.parse().unwrap_or(2);
    f.arms = vec![initial_arm(items); ARM_SLOTS];
    let seq: Vec<String> = (0..12).map(|k| k.to_string()).collect();
    let tri: Vec<String> = ["0", "1", "11"].iter().map(|s| s.to_string()).collect();
    for i in 0..f.dif_arms {
        let leg = sec.child_mut(&format!("Leg_{i}"));
        let arm = &mut f.arms[i];
        let [ia, ib, ic] = &mut arm.currents;
        for (k, slot) in [("IA", ia), ("IB", ib), ("IC", ic)] {
            let stored = leg.attrs.get(k).map(|t| stored_value(t));
            load_text(stored.as_ref(), items, slot);
        }
        for (k, slot) in leg_edits(arm) {
            load_edit(leg, k, slot);
        }
        load_text(leg.attrs.get("seqGroup"), &seq, &mut arm.seq_group);
        load_text(leg.attrs.get("triangleGroup"), &tri, &mut arm.tri_group);
        if let Some(v) = load_check(leg, "I0State") {
            arm.remove_i0 = v;
        }
    }
    f.cur_arm = f.dif_arms - 1;
}

/// The differential page's save: the page's options, the counts, then every
/// arm's `Leg_%d` with both group numbers (higher `Leg_` nodes of a former,
/// larger count stay).
fn save_diff(f: &QuickForms, sec: &mut SetNode) {
    let methods = f.dif_methods();
    let c = sec.child_mut("legOption");
    for (k, kv) in REDUCTION_KEYS {
        save_check(c, k, methods.contains(&kv));
    }
    for (node, keys, v) in [("groupConnOption", &GROUP_KEYS[..], f.dif_group), ("brakeCurrOption", &BRAKE_KEYS[..], f.braking)] {
        let c = sec.child_mut(node);
        for (k, kv) in keys {
            save_check(c, k, *kv == v);
        }
    }
    sec.set_str("legCount", &f.dif_arms.to_string());
    sec.set_str("phaseCount", &f.dif_phases.to_string());
    sec.set_str("brakeCoeff", &f.k_torm);
    for (i, arm) in f.arms[..f.dif_arms].iter().enumerate() {
        let mut a = arm.clone();
        let leg = sec.child_mut(&format!("Leg_{i}"));
        let [ia, ib, ic] = &a.currents;
        for (k, v) in [("IA", ia), ("IB", ib), ("IC", ic)] {
            leg.set_str(k, &fvb_core::addformula::file_label(v));
        }
        leg.set_str("seqGroup", &a.seq_group);
        leg.set_str("triangleGroup", &a.tri_group);
        save_check(leg, "I0State", a.remove_i0);
        for (k, v) in leg_edits(&mut a) {
            leg.set_str(k, v);
        }
    }
}

/// The form of a generator page: each page keeps its own fields (its own
/// controls and `.set` category).
pub fn page_index(tab: AnalysisTab) -> Option<usize> {
    match tab {
        AnalysisTab::Symmetric => Some(0),
        AnalysisTab::Zero => Some(1),
        AnalysisTab::PhasePhase => Some(2),
        AnalysisTab::Phase => Some(3),
        AnalysisTab::Differential => Some(4),
        AnalysisTab::Formula | AnalysisTab::TimeAxis => None,
    }
}

/// The sheet's pages in their order: the tab and the key of the page's title.
const PAGES: [(AnalysisTab, &str); 7] = [
    (AnalysisTab::Symmetric, "quick-page-symmetric"),
    (AnalysisTab::Zero, "quick-page-zero"),
    (AnalysisTab::PhasePhase, "quick-page-phase-phase"),
    (AnalysisTab::Phase, "quick-page-phase"),
    (AnalysisTab::Differential, "quick-page-differential"),
    (AnalysisTab::Formula, "quick-page-formula"),
    (AnalysisTab::TimeAxis, "quick-page-time-axis"),
];

/// A page's glyph on its Outlook-bar icon (drawn as text; no bitmap).
fn page_glyph(tab: AnalysisTab) -> String {
    match tab {
        AnalysisTab::Symmetric => "I₁ I₂".into(),
        AnalysisTab::Zero => "3I₀".into(),
        AnalysisTab::PhasePhase => "Zab".into(),
        AnalysisTab::Phase => "Za".into(),
        AnalysisTab::Differential => tr("quick-glyph-differential"),
        AnalysisTab::Formula => "f(x)".into(),
        // Drawn (`axis_page::paint_glyph`).
        AnalysisTab::TimeAxis => String::new(),
    }
}

/// The titles of all the pages in the current language.
fn page_titles() -> Vec<String> {
    PAGES.iter().map(|(_, key)| tr(key)).collect()
}

/// An Outlook-bar page title: Inter at 12 px, centred, wrapped 4 px in from
/// each side; in Inter a title wider than that takes two lines.
fn bar_title(fonts: &egui::epaint::Fonts, title: &str, ink: egui::Color32, width: f32) -> egui::text::LayoutJob {
    // DrawText breaks between words only, so a word wider than the bar (in Inter at 150 %, the longest ones) would
    // be cut at both sides. The bar's titles shrink together, to the one size at which
    // the longest word of any of them fits 2 px in from each side (the sizes no longer differ from title to title).
    let mut font = egui::FontId::proportional(crate::dpi::font(12.0));
    let longest = |font: &egui::FontId, title: &str| title.split(' ').map(|w| fonts.layout_no_wrap(w.to_string(), font.clone(), ink).size().x).fold(0.0, f32::max);
    let titles = page_titles();
    let longest_of_all = |font: &egui::FontId| titles.iter().map(|t| longest(font, t)).fold(longest(font, title), f32::max);
    let room = (width - 4.0).max(1.0);
    while font.size > 6.0 && longest_of_all(&font) > room {
        font.size -= 0.5;
    }
    let wrap = (width - 8.0).max(longest(&font, title).ceil());
    let mut job = egui::text::LayoutJob::simple(title.to_string(), font, ink, wrap);
    job.halign = egui::Align::Center;
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::demo_app;

    /// The zero-sequence voltage's third radio has its own word (feminine in Ukrainian, as «Розрахована»), and the
    /// English relay terms are the usual ones: the accuracy current is not "Iop", the designations Uни / Uик are kept
    /// untranslated on purpose, the restraint factor is "Kres".
    #[test]
    fn the_quick_pages_use_the_right_words() {
        let _iso = crate::i18n::isolate();
        assert_eq!((tr("quick-measured"), tr("quick-measured-voltage")), ("Виміряний".to_owned(), "Виміряна".to_owned()));
        assert_eq!(tr("quick-u0-from-delta"), "Розрахована з Uни, Uик");
        assert_eq!((tr("ffield-uni"), tr("ffield-unk")), ("Uни:".to_owned(), "Uнк:".to_owned()));
        crate::i18n::set_language("en");
        assert_eq!((tr("quick-itr"), tr("quick-k-restraint"), tr("quick-uni")), ("Iacc, A:".to_owned(), "Kres:".to_owned(), "Uни:".to_owned()));
        assert_eq!((tr("quick-uik"), tr("quick-u0-from-delta"), tr("ffield-uni"), tr("ffield-unk")), ("Uик:".to_owned(), "Calculated from Uни, Uик".to_owned(), "Uни:".to_owned(), "Uнк:".to_owned()));
        assert_eq!((tr("quick-conn-group"), tr("quick-conn-none"), tr("quick-reduction-group")), ("Vector group compensation".to_owned(), "None".to_owned(), "Arm matching".to_owned()));
        assert_eq!((tr("quick-s-rated"), tr("quick-x1")), ("Sn, kVA:".to_owned(), "X1, Ω/km:".to_owned()));
    }

    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        ctx
    }

    /// No title's line is wider than the bar at 100, 125 and 150 %, in either language (in Inter at 150 % a long word
    /// was cut at both sides of the bar). The width given is the one the dialog passes (`inner.width()`: the 148 px
    /// bar less 1 px each side, never scaled).
    #[test]
    fn outlook_titles_fit_the_bar_at_every_scale() {
        let _iso = crate::i18n::isolate();
        let ctx = ctx();
        for lang in ["uk", "en"] {
            crate::i18n::set_language(lang);
            for (d, bar) in [(96, 146.0), (120, 146.0), (144, 146.0)] {
                crate::dpi::set(d);
                for t in page_titles() {
                    let widest = ctx.fonts(|f| f.layout_job(bar_title(f, &t, egui::Color32::BLACK, bar)).rows.iter().map(|r| r.rect.width()).fold(0.0, f32::max));
                    assert!(widest <= bar - 4.0 + 0.5, "{lang} {d} dpi: «{t}» is {widest} px in a bar {bar} wide");
                }
            }
        }
        crate::dpi::set(96);
    }

    /// The bar's titles are set in one size, the same for every title, at every scale and in either language (the size
    /// shrinks only so far as the longest word of all the titles needs).
    #[test]
    fn outlook_titles_share_one_size_at_every_scale() {
        let _iso = crate::i18n::isolate();
        let ctx = ctx();
        for lang in ["uk", "en"] {
            crate::i18n::set_language(lang);
            for d in [96, 120, 144] {
                crate::dpi::set(d);
                let sizes: Vec<f32> = page_titles().iter().map(|t| ctx.fonts(|f| f.layout_job(bar_title(f, t, egui::Color32::BLACK, 146.0)).job.sections[0].format.font_id.size)).collect();
                assert!(sizes.iter().all(|s| *s == sizes[0]), "{lang} {d} dpi: {sizes:?}");
            }
        }
        crate::dpi::set(96);
    }

    /// The Outlook bar's titles break between words only, in Inter: never more than three lines.
    #[test]
    fn outlook_titles_wrap_between_words_in_inter() {
        let _iso = crate::i18n::isolate();
        let ctx = ctx();
        for lang in ["uk", "en"] {
            crate::i18n::set_language(lang);
            for d in [96, 144] {
                crate::dpi::set(d);
                for t in page_titles() {
                    let lines: Vec<String> = ctx.fonts(|f| f.layout_job(bar_title(f, &t, egui::Color32::BLACK, 146.0)).rows.iter().map(|r| r.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_owned()).collect());
                    assert!(lines.len() <= 3, "{lang} {d} dpi: «{t}» takes {} lines", lines.len());
                    // Breaks fall at a space or after a hyphen, never inside a word: no letter is lost or doubled, and
                    // every line but the last ends at a space-break or a hyphen.
                    assert_eq!(lines.concat().replace(' ', ""), t.replace(' ', ""), "{lang} {d} dpi: {lines:?}");
                    assert!(lines[..lines.len() - 1].iter().all(|l| t.contains(&format!("{l} ")) || l.ends_with('-')), "{lang} {d} dpi: a break inside a word: {lines:?}");
                }
            }
        }
        crate::dpi::set(96);
    }

    /// Closing the sheet opened on the formula editor writes
    /// «SymmetricItemsPage» too (the sheet's first page is created).
    #[test]
    fn closing_the_sheet_creates_its_first_page() {
        let mut app = demo_app();
        app.dispatch(crate::app::Command::QuickAnalysis);
        let d = app.active_doc().unwrap();
        assert!(d.set.tree.section(PAGE_KEYS[0]).is_none());
        app.quick_save_pages();
        let sec = app.active_doc().unwrap().set.tree.section(PAGE_KEYS[0]).expect("SymmetricItemsPage");
        assert!(sec.child("IA").is_some() && sec.attrs.contains_key("phaseVoltState"));
    }

    /// The `.set` contract of the symmetric page: channel combos as `<IA channelName=…>`
    /// children, checks as `%i`; a stored name loads only when the list has
    /// it, and then selects the first item starting with it.
    #[test]
    fn symmetric_page_round_trips_through_the_set() {
        let items: Vec<String> = ["Ia1", "Ia", "Ib", "Ic", "Ua", "Ub", "Uc"].iter().map(|s| s.to_string()).collect();
        let mut f = QuickForms { ia: "Ia".into(), ib: "Ib".into(), line_voltages: true, voltages_off: true, ..Default::default() };
        let mut sec = SetNode::default();
        save_page(0, &f, &mut sec);
        assert_eq!(sec.child("IA").unwrap().attrs["channelName"], "Ia");
        assert_eq!(sec.child("IC").unwrap().attrs["channelName"], "");
        assert_eq!((sec.attrs["voltOffState"].as_str(), sec.attrs["lineVoltState"].as_str(), sec.attrs["phaseVoltState"].as_str()), ("1", "1", "0"));
        let mut g = QuickForms::default();
        load_page(0, &mut g, &mut sec, &items);
        assert_eq!(g.ia, "Ia1", "the combo's prefix search picks the first item starting with «Ia»");
        assert_eq!(g.ib, "Ib");
        assert!(g.line_voltages && g.voltages_off && !g.currents_off);
        // Nothing stored: the phase radio is forced, a name the record lacks is ignored.
        let mut empty = SetNode::default();
        empty.child_mut("UA").set_str("channelName", "Нет такого");
        f = QuickForms { ua: "Ua".into(), line_voltages: true, ..Default::default() };
        load_page(0, &mut f, &mut empty, &items);
        assert!(!f.line_voltages);
        assert_eq!(f.ua, "Ua");
    }

    /// The differential page: each `Leg_%d` over its own slot — a missing leg keeps the
    /// initial arm; the edits by their control's key; the
    /// methods page-wide, two group numbers per arm; the last arm shown.
    #[test]
    fn differential_page_legs_load_over_initial_arms() {
        let items: Vec<String> = ["I1a", "I2a", "IA", "ib"].iter().map(|s| s.to_string()).collect();
        let mut f = QuickForms::default();
        f.arms[0].currents[0] = "I1a".into();
        f.arms[0].kpriv = "2.5".into();
        f.arms[0].seq_group = "5".into();
        f.arms[0].tri_group = "11".into();
        f.arms[1].currents[0] = "I2a".into();
        f.braking = 2;
        f.dif_group = 2;
        let mut sec = SetNode::default();
        save_page(4, &f, &mut sec);
        let leg0 = sec.child("Leg_0").unwrap();
        assert_eq!(leg0.attrs["R0"], "2.5", "R0 = Kпр");
        assert_eq!((leg0.attrs["seqGroup"].as_str(), leg0.attrs["triangleGroup"].as_str()), ("5", "11"));
        assert_eq!(sec.attrs["legCount"], "2");
        assert!(sec.child("Leg_2").is_none());
        sec.set_str("legCount", "3");
        let mut g = QuickForms::default();
        load_page(4, &mut g, &mut sec, &items);
        assert_eq!((g.dif_arms, g.arms.len(), g.cur_arm), (3, ARM_SLOTS, 2));
        assert_eq!(g.arms[1].currents[0], "I2a");
        assert_eq!(g.arms[2].currents, ["IA".to_string(), "ib".into(), String::new()], "Leg_2 missing: the initial arm");
        assert_eq!(g.arms[2].kpriv, "1.");
        assert_eq!((g.arms[0].kpriv.as_str(), g.arms[0].seq_group.as_str(), g.arms[0].tri_group.as_str()), ("2.5", "5", "11"));
        assert_eq!((g.braking, g.dif_group, g.dif_reduction), (2, 2, 2), "no reduction key: «За потужністю»");
    }

    /// A saved file never depends on the interface language: a sentinel is written in one fixed spelling (the
    /// Russian text older files carry), and a set saved in one language loads the same in the other.
    #[test]
    fn a_saved_sentinel_is_the_same_in_every_language() {
        let _g = crate::i18n::isolate();
        let items: Vec<String> = ["Ia", "Ib", "Ic", "3I0n"].iter().map(|s| s.to_string()).collect();
        let f = QuickForms { i0_parallel: Sentinel::NotCounted.value().into(), ia: "Ia".into(), ib: "Ib".into(), ic: "Ic".into(), ..Default::default() };
        let (mut uk_set, mut en_set) = (SetNode::default(), SetNode::default());
        assert!(crate::i18n::set_language("uk"));
        save_page(3, &f, &mut uk_set);
        assert!(crate::i18n::set_language("en"));
        save_page(3, &f, &mut en_set);
        assert_eq!(uk_set.child("3I0n").unwrap().attrs["channelName"], "Не учитывать", "the file spelling");
        assert_eq!(uk_set.child("3I0n").unwrap().attrs, en_set.child("3I0n").unwrap().attrs, "the same file in both languages");
        for lang in ["en", "uk"] {
            assert!(crate::i18n::set_language(lang));
            let mut g = QuickForms::default();
            load_page(3, &mut g, &mut uk_set.clone(), &items);
            assert_eq!(g.i0_parallel, Sentinel::NotCounted.value(), "loaded in {lang}");
        }
        // An old file (the Russian text), and a file an earlier build wrote in either language.
        for text in ["Не учитывать", "Не враховувати", "Not counted"] {
            for lang in ["en", "uk"] {
                assert!(crate::i18n::set_language(lang));
                let mut sec = SetNode::default();
                sec.child_mut("3I0n").set_str("channelName", text);
                let mut g = QuickForms::default();
                load_page(3, &mut g, &mut sec, &items);
                assert_eq!(g.i0_parallel, Sentinel::NotCounted.value(), "{text} in {lang}");
            }
        }
    }

    /// The Differential page with no «Ia» in the record: neither the saved set nor a generated formula holds the
    /// internal token.
    #[test]
    fn the_internal_token_never_reaches_a_file_or_a_formula() {
        let _g = crate::i18n::isolate();
        let mut f = QuickForms::default();
        for a in &mut f.arms {
            a.currents = std::array::from_fn(|_| Sentinel::NoChannel.value().to_string());
        }
        let mut sec = SetNode::default();
        save_page(4, &f, &mut sec);
        fn walk(n: &SetNode, bad: &mut Vec<String>) {
            bad.extend(n.attrs.values().filter(|v| v.contains('\u{1}')).cloned());
            for c in n.children.values() {
                walk(c, bad);
            }
        }
        let mut bad = vec![];
        walk(&sec, &mut bad);
        assert!(bad.is_empty(), "token in the set: {bad:?}");
        assert_eq!(sec.child("Leg_0").unwrap().attrs["IA"], "Канал отсутствует");
        // ...and it loads back as the sentinel, in either language.
        for lang in ["uk", "en"] {
            assert!(crate::i18n::set_language(lang));
            let mut g = QuickForms::default();
            load_page(4, &mut g, &mut sec.clone(), &["Ia".to_string(), Sentinel::NoChannel.value().to_string()]);
            assert_eq!(g.arms[0].currents[0], Sentinel::NoChannel.value());
        }
        let g = f.generate(AnalysisTab::Differential, &[]);
        assert!(!g.channels.is_empty());
        assert!(g.channels.iter().all(|(n, t)| !n.contains('\u{1}') && !t.contains('\u{1}')), "{:?}", g.channels);
    }

    /// A `.set` with two method keys: both radios checked,
    /// the last enabler's block (power, nominal, cast, TT order) editable,
    /// both reductions emitted in the generation's order.
    #[test]
    fn two_stored_methods_both_reduce() {
        let mut sec = SetNode::default();
        let opt = sec.child_mut("legOption");
        opt.set_int("byPowerState", 1);
        opt.set_int("byCastCoeffState", 1);
        let mut f = QuickForms::default();
        load_page(4, &mut f, &mut sec, &[]);
        assert_eq!((f.dif_methods(), f.dif_edit_method()), (vec![0, 2], 0));
        let g = f.generate(AnalysisTab::Differential, &[]);
        let firsts: Vec<&str> = g.channels.iter().map(|(_, t)| t.as_str()).take(6).collect();
        assert!(firsts[0].starts_with("CoeffPriv") && firsts[2].starts_with("CoeffPriv"), "{firsts:?}");
        let n_power = g.channels.iter().filter(|(_, t)| t.starts_with("CoeffPowerPriv")).count();
        assert_eq!(n_power, 2 * 3, "every arm and phase");
        let mut back = SetNode::default();
        save_page(4, &f, &mut back);
        let o = back.child("legOption").unwrap();
        assert_eq!((o.attrs["byPowerState"].as_str(), o.attrs["byCastCoeffState"].as_str(), o.attrs["byTransCoeffState"].as_str()), ("1", "1", "0"));
    }

    /// The differential page's generation: the page's methods for every arm, each arm's own
    /// values and the group number of the chosen method.
    #[test]
    fn differential_methods_are_page_wide() {
        let mut f = QuickForms { dif_reduction: 0, dif_group: 2, ..Default::default() };
        for (a, ch) in f.arms.iter_mut().zip(["A", "B"]) {
            a.currents = [format!("{ch}a"), format!("{ch}b"), format!("{ch}c")];
        }
        f.arms[0].kpriv = "2".into();
        f.arms[1].kpriv = "3".into();
        f.arms[1].tri_group = "11".into();
        f.arms[1].seq_group = "7".into();
        f.cur_arm = 1;
        let mut q = f.clone();
        q.cur_arm = 0;
        let (a, b) = (f.generate(AnalysisTab::Differential, &[]), q.generate(AnalysisTab::Differential, &[]));
        assert_eq!(a.channels, b.channels, "the shown arm does not matter");
        let all = a.channels.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n");
        assert!(all.contains("CoeffPriv") && all.contains('3') && all.contains("11"), "{all}");
        assert!(!all.contains("GrsPosl"), "{all}");
    }

    /// The pages' per-combo test reads the combo's text and compares it with `Sentinel::NoChannel` («Канал
    /// відсутній») exactly (case-sensitive): only that text is unchosen; «Не враховувати» and any other channel
    /// name count as chosen. (An empty text cannot occur: a loaded record has an analog channel, so no combo is
    /// empty; it is treated as unchosen all the same.) #193
    #[test]
    fn only_the_no_channel_text_is_unchosen() {
        assert!(!chosen(Sentinel::NoChannel.value()));
        assert!(chosen("канал отсутствует"), "the compare is case-sensitive");
        assert!(chosen(Sentinel::NotCounted.value()));
        assert!(chosen("Ia"));
    }

    /// «Розрахувати» greying of the symmetric and phase-phase pages.
    #[test]
    fn calculate_needs_the_pages_channels() {
        let mut f = QuickForms::default();
        assert!(!f.ok_enabled(AnalysisTab::Symmetric), "no channels chosen");
        assert!(f.ok_enabled(AnalysisTab::Differential), "the differential page has no check");
        for (slot, v) in [(&mut f.ia, "Ia"), (&mut f.ic, "Ic"), (&mut f.ua, "Ua"), (&mut f.ub, "Ub"), (&mut f.uc, "Uc")] {
            *slot = v.into();
        }
        assert!(!f.ok_enabled(AnalysisTab::Symmetric), "Ib missing");
        f.calc_ib = true;
        assert!(f.ok_enabled(AnalysisTab::Symmetric), "Ib calculated");
        f.line_voltages = true;
        assert!(!f.ok_enabled(AnalysisTab::Symmetric), "line voltages not chosen");
        f.voltages_off = true;
        assert!(f.ok_enabled(AnalysisTab::Symmetric), "voltages switched off");
        assert!(!f.ok_enabled(AnalysisTab::PhasePhase), "the phase-phase page has no «Відключити»");
        f.line_voltages = false;
        assert!(f.ok_enabled(AnalysisTab::PhasePhase));
        f.itr.clear();
        assert!(!f.ok_enabled(AnalysisTab::PhasePhase), "Iтр empty");
        // Zero: the radio's combos of each live group.
        let mut z = QuickForms::default();
        for (slot, v) in [(&mut z.ia, "Ia"), (&mut z.ib, "Ib"), (&mut z.ic, "Ic"), (&mut z.ua, "Ua"), (&mut z.ub, "Ub"), (&mut z.uc, "Uc")] {
            *slot = v.into();
        }
        assert!(z.ok_enabled(AnalysisTab::Zero));
        z.zero_i = 2;
        assert!(!z.ok_enabled(AnalysisTab::Zero), "3Io not chosen");
        z.zero_i_off = true;
        z.zero_u = 3;
        assert!(!z.ok_enabled(AnalysisTab::Zero), "3Uo not chosen");
        z.u3o = "3U0".into();
        assert!(z.ok_enabled(AnalysisTab::Zero));
        // Phase: the active group's edits; a parallel line's own.
        assert!(z.ok_enabled(AnalysisTab::Phase), "defaults fill every edit");
        z.x1.clear();
        assert!(!z.ok_enabled(AnalysisTab::Phase));
        z.per_unit = false;
        assert!(z.ok_enabled(AnalysisTab::Phase), "X1 is not needed by the coefficients");
        z.i0_parallel = "3I0n".into();
        z.km.clear();
        assert!(!z.ok_enabled(AnalysisTab::Phase), "Km needed with a parallel line");
        z.i0_parallel = Sentinel::NotCounted.value().into();
        assert!(z.ok_enabled(AnalysisTab::Phase));
    }
}
