//! The frequency diagram's window driven: in an outside window's pass, docked, and in the whole main window.

use super::super::rig::{rig, Rig, Whole, OWN, PANE};
use super::*;
use crate::app::{ChanKey, Command};
use crate::diaginst::VisorChoice;
use crate::docking::{Edge, Spot};
use crate::testkit::{demo_app, event, phasor_chans, spectrum_app, Harness, HARMONICS};
use eframe::egui::{Event, Key, PointerButton};

const P: PaneId = PaneId::FREQUENCY;

fn window(i: usize, u: usize) -> Rig {
    rig(spectrum_app(&phasor_chans(i, u), 50), P, OWN, true)
}

fn docked(i: usize, u: usize) -> Rig {
    let mut app = spectrum_app(&phasor_chans(i, u), 50);
    app.dock.docks[P].spot = Spot::Edge { edge: Edge::Right, outer: true };
    rig(app, P, PANE, false)
}

/// The middle of the number of field `k`, and of its upper and its lower arrow.
fn field(r: &Rig, k: usize) -> [Pos2; 3] {
    let id = field_id(r.app.insts[P].uid, r.app.active_doc().map(|d| d.serial), k);
    [id, id.with(("arrow", 0usize)), id.with(("arrow", 1usize))].map(|id| r.ctx.read_response(id).expect("the field drawn").rect.center())
}

fn numbers(r: &Rig) -> (usize, usize) {
    (r.app.opts(P).freq_periods, r.app.opts(P).freq_harmonics)
}

/// What the context menu and the settings dialog held is on the toolbar, in a window and in a docked pane, by the pointer
/// alone.
#[test]
fn every_command_of_the_old_menu_and_dialog_is_on_the_toolbar() {
    let _g = crate::i18n::isolate();
    for mut r in [window(3, 3), docked(3, 3)] {
        r.app.docs[0].v_shown = [true; 3];
        let on = |r: &Rig| r.app.docs[0].chans.iter().map(|c| c.on_freq).collect::<Vec<_>>();
        let at = r.button("Канали");
        r.click(at);
        for (row, want) in [("Приховати всі", vec![false; 6]), ("Показати всі", vec![true; 6]), ("IB Л-1", vec![true, false, true, true, true, true])] {
            let p = r.row(row);
            r.click(p);
            assert_eq!((on(&r), r.open()), (want, Some(ListId::Channels)), "{row}");
        }
        r.click(at);
        assert_eq!(r.open(), None, "its own button closes it");
        let at = r.button("Візир");
        for (row, want) in [("В2", VisorChoice::One(1)), ("Візири запису", VisorChoice::Follow)] {
            r.click(at);
            let p = r.row(row);
            r.click(p);
            assert_eq!((r.app.insts[P].visor, r.open()), (want, None), "{row}");
        }
        let at = r.button("Значення");
        for (row, want) in [("% від діючого значення (RMS)", (true, true)), ("Абсолютні величини", (false, true)), ("% від основної гармоніки (H1)", (true, false))] {
            r.click(at);
            let p = r.row(row);
            r.click(p);
            assert_eq!(((r.app.opts(P).freq_percent, r.app.opts(P).freq_use_rms), r.open()), (want, None), "{row}");
        }
        // «Періодів» and «Гармонік»: the arrows, and typed.
        let [_, up, down] = field(&r, 0);
        for (at, want) in [(up, 2), (up, 3), (down, 2)] {
            r.click(at);
            assert_eq!(numbers(&r), (want, 10));
        }
        for (title, digits, want) in [("Гармонік", "20", (2, 20)), ("Періодів", "1", (1, 10))] {
            let at = r.button(title);
            r.click(at);
            r.frame(vec![event::key_mod(Key::A, egui::Modifiers::COMMAND)]);
            r.frame(vec![Event::Text(digits.into())]);
            r.frame(vec![event::key(Key::Enter)]);
            r.idle(1);
            assert_eq!(numbers(&r), want, "{title}; the harmonics follow fewer periods down");
        }
    }
}

/// A right click does nothing: on a chart, the sliders, the toolbar, a field and the tables, in two passes and in one.
#[test]
fn a_right_click_opens_nothing() {
    for mut r in [window(12, 12), docked(12, 12)] {
        let (bar, content) = (r.app.insts[P].toolbar.unwrap(), r.app.insts[P].content.unwrap());
        let diagram = r.app.geo.pane_canvas[0].1;
        let state = |r: &Rig| format!("{:?} {:?} {:?}", r.app.opts(P), r.app.insts[P].chosen, r.app.docs[0].chans.iter().map(|c| c.on_freq).collect::<Vec<_>>());
        let before = state(&r);
        let [number, up, _] = field(&r, 0);
        for at in [content.left_top() + vec2(180.0, 100.0), diagram.right_top() + vec2(-18.0, 60.0), bar.left_top() + vec2(20.0, 20.0), number, up, content.right_bottom() - vec2(150.0, 40.0)] {
            r.arrive_and_click(at, PointerButton::Secondary, Default::default());
            r.idle(2);
            r.frame(vec![event::button(at, PointerButton::Secondary, true), event::button(at, PointerButton::Secondary, false)]);
            r.idle(2);
            assert!(r.app.diag.menu.is_none() && r.app.dock.pane_menu.is_none(), "{at:?}");
        }
        assert_eq!(state(&r), before);
    }
}

/// What the page's painter draws.
fn page_shapes(app: &mut App) -> Vec<egui::epaint::ClippedShape> {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(3000.0, 600.0))), ..Default::default() };
    let out = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.frequency_page(ui, P));
    });
    out.shapes
}

/// The values at the bars as the page's painter prints them, channel by channel.
fn page_values(app: &mut App) -> Vec<Vec<String>> {
    let texts: Vec<String> = page_shapes(app).iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    let r = app.freq_reading(P).unwrap();
    // The names and the frequencies come first.
    let n = r.k_max + 1;
    texts[texts.len() - n * r.chans.len()..].chunks(n).map(<[String]>::to_vec).collect()
}

/// The name, the values and the frequencies of each chart of a window that has them all in view.
fn chart_texts(r: &mut Rig) -> Vec<(String, Vec<String>, Vec<String>)> {
    let texts = r.texts();
    let diagram = r.app.geo.pane_canvas[0].1;
    let reading = r.app.freq_reading(P).unwrap();
    let t = Tiles::of(reading.chans.len(), diagram, &Look::of(Arrangement::Window));
    let n = reading.k_max + 1;
    (0..reading.chans.len())
        .map(|k| {
            let at = t.place(k, 0).expect("every chart in view");
            // As painted: the unit, the name, the values, the frequencies.
            let inside: Vec<String> = texts.iter().filter(|(_, q)| at.contains(q.center())).map(|(t, _)| t.clone()).collect();
            assert_eq!(inside.len(), 2 + 2 * n, "a value and a frequency for every bar: {inside:?}");
            (inside[1].clone(), inside[2..2 + n].to_vec(), inside[2 + n..].to_vec())
        })
        .collect()
}

/// #531: the window shows the numbers of the page, in every kind of values: a file channel, a computed, a pasted and an
/// empty one, one and several periods, 50 and 60 Hz. They are the record's: known harmonics.
#[test]
fn the_windows_numbers_are_the_pages() {
    let _g = crate::i18n::isolate();
    for hz in [50usize, 60] {
        for (periods, harmonics) in [(1usize, 10usize), (2, 8), (5, 6)] {
            let mut app = spectrum_app(&phasor_chans(1, 1), hz);
            // The current again as a pasted channel; computed ones: twice the current, and nothing at all.
            app.docs[0].selection = [ChanKey::Analog(0)].into_iter().collect();
            app.copy_channels_for_merge();
            app.paste_channels_for_merge();
            let d = &mut app.docs[0];
            let twice: Vec<f64> = d.osc.analog[0].samples.iter().map(|v| 2.0 * v).collect();
            for (name, samples) in [("Twice", twice), ("Empty", vec![0.0; 1000])] {
                let mut c = crate::app::Computed::new(name.into(), "2".into(), samples.into(), egui::Color32::BLUE);
                c.unit = "A".into();
                d.computed.push(c);
            }
            d.computed.iter_mut().for_each(|c| c.on_freq = true);
            app.diag_cmd(P, DiagCmd::FreqPeriods(periods));
            app.diag_cmd(P, DiagCmd::FreqHarmonics(harmonics));
            let mut r = rig(app, P, vec2(1500.0, 900.0), true);
            for values in [FreqValues::OfH1, FreqValues::OfRms, FreqValues::Absolute] {
                r.app.diag_cmd(P, DiagCmd::FreqValues(values));
                let what = format!("{hz} Hz, {periods} periods, {values:?}");
                let page = page_values(&mut r.app);
                r.idle(1);
                let charts = chart_texts(&mut r);
                assert_eq!((charts.len(), page.len()), (5, 5), "{what}");
                for (chart, want) in charts.iter().zip(&page) {
                    assert_eq!(&chart.1, want, "{what}: {}", chart.0);
                    let hz_of = |k: usize| freq_x_label(k as f64 * hz as f64 / periods as f64);
                    assert_eq!(chart.2, (0..=harmonics).map(hz_of).collect::<Vec<_>>(), "{what}");
                }
                let by_name = |n: &str| charts.iter().find(|c| c.0.starts_with(n)).unwrap_or_else(|| panic!("{n}: {charts:?}")).1.clone();
                // A percentage of nothing is no number (#622).
                let none = if values == FreqValues::Absolute { "0" } else { "—" };
                assert_eq!(by_name("Empty"), vec![none; harmonics + 1], "{what}");
                // The parts put in: bin `periods` is the fundamental, twice that the second harmonic.
                let current = by_name("IA Л-1");
                let second = (2 * periods <= harmonics).then(|| current[2 * periods].clone());
                match values {
                    FreqValues::OfH1 => {
                        assert_eq!((current[0].as_str(), current[periods].as_str()), ("12.4", "100"), "{what}");
                        assert!(second.is_none_or(|t| t == format!("{:.1}", 100.0 * HARMONICS[1])), "{what}: {current:?}");
                        assert_eq!(by_name("Twice"), current, "{what}: the same parts");
                    }
                    FreqValues::OfRms => assert_eq!(current[0], "12.0", "{what}: 0.124 · 3.840 / 3.958"),
                    FreqValues::Absolute => {
                        assert_eq!((current[0].as_str(), by_name("Twice")[0].as_str()), ("0.5", "1.0"), "{what}");
                        assert!(second.is_none_or(|t| t == "0.7"), "{what}: {current:?}");
                    }
                }
                // The table: the fundamental and the RMS, whatever the bars show.
                let row = |r: &mut Rig, name: &str| {
                    let t = r.texts();
                    let left = r.app.geo.pane_canvas[0].1.right();
                    let y = t.iter().find(|(s, q)| s.starts_with(name) && q.left() > left).unwrap_or_else(|| panic!("{name} in the table")).1.center().y;
                    t.iter().filter(|(_, q)| q.left() > left && (q.center().y - y).abs() < 3.0).skip(1).map(|(s, _)| s.clone()).collect::<Vec<_>>()
                };
                assert_eq!(row(&mut r, "IA Л-1"), ["3.840 А", "3.958 А"], "{what}");
                assert_eq!(row(&mut r, "Twice"), ["7.680 А", "7.916 А"], "{what}");
                assert_eq!(row(&mut r, "Empty"), ["0.000 А", "0.000 А"], "{what}");
            }
        }
    }
}

/// The table of the chosen channel's harmonics: number (bin / periods), frequency, percent of the chosen norm, value; with
/// absolute values the norm chosen last, named in the header.
#[test]
fn the_harmonics_of_the_chosen_channel() {
    let _g = crate::i18n::isolate();
    let mut app = spectrum_app(&phasor_chans(2, 1), 60);
    app.diag_cmd(P, DiagCmd::FreqPeriods(2));
    let rows = |app: &App| {
        let r = app.freq_reading(P).unwrap();
        let t = harmonics_table(&r, &r.chans[0]);
        (t.cols[1].head.clone(), t.of.clone().unwrap().0, t.rows.into_iter().map(|r| std::iter::once(r.name).chain(r.cells).collect::<Vec<_>>().join(" | ")).collect::<Vec<_>>())
    };
    let (head, name, all) = rows(&app);
    assert_eq!((head.as_str(), name.as_str(), all.len()), ("", "IA Л-1", 11));
    assert_eq!(all[..5], ["0.0 | 0 Гц | 12.4 % | 0.476 А", "0.5 | 30 Гц | 0.0 % | 0.000 А", "1.0 | 60 Гц | 100.0 % | 3.840 А", "1.5 | 90 Гц | 0.0 % | 0.000 А", "2.0 | 120 Гц | 18.4 % | 0.707 А"]);
    app.diag_cmd(P, DiagCmd::FreqValues(FreqValues::OfRms));
    let of_rms = rows(&app);
    assert_eq!((of_rms.0.as_str(), of_rms.2[2].as_str()), ("", "1.0 | 60 Гц | 97.0 % | 3.840 А"));
    app.diag_cmd(P, DiagCmd::FreqValues(FreqValues::Absolute));
    let absolute = rows(&app);
    assert_eq!((absolute.0.as_str(), &absolute.2), ("% від RMS", &of_rms.2), "the norm stays");
    app.diag_cmd(P, DiagCmd::FreqValues(FreqValues::OfH1));
    app.diag_cmd(P, DiagCmd::FreqValues(FreqValues::Absolute));
    assert_eq!((rows(&app).0.as_str(), rows(&app).2), ("% від H1", all));
    // The header has both the channel's name and the norm's.
    let mut r = rig(app, P, OWN, true);
    let titled = r.texts().iter().filter(|(t, q)| t == "IA Л-1" && q.left() > 740.0).count();
    assert!(titled == 2 && r.has("% від H1"), "whole in both tables: {titled}");
    assert_eq!(harmonic_numbers(3, 3), ["0.00", "0.33", "0.67", "1.00"]);
    assert_eq!(harmonic_numbers(10, 1)[9..], [" 9", "10"]);
    for periods in [3, 20, 50, 99, 100, 101, 250, 1000, 1001] {
        let all = harmonic_numbers(3 * periods, periods);
        assert!(all.windows(2).all(|w| w[0] != w[1]), "{periods} periods: neighbours with one number: {:?}", &all[..8]);
    }
    assert_eq!([Some(0.04), Some(18.44), Some(999.94), Some(1000.4), Some(2.5e7), None].map(percent_text), ["0.0 %", "18.4 %", "999.9 %", "1000 %", "2e7 %", "—"]);
}

/// #622: where the norm is 0, exactly or but for the rounding of the others, a percentage has no meaning: no bar in the window
/// and on the page, «—» for its value and in the table; the absolute values are drawn. A fundamental that is small but
/// there is a norm.
#[test]
fn a_percentage_of_nothing_has_no_bar() {
    let _g = crate::i18n::isolate();
    let mut app = spectrum_app(&phasor_chans(1, 0), 50);
    app.docs[0].chans[0].on_freq = false;
    // An impedance that stands still, one that swings twice a period, one at 0, one with a fundamental of a millionth.
    let wave = |level: f64, h: f64, size: f64| (0..1000).map(|k| level + size * (std::f64::consts::TAU * 0.05 * h * k as f64).sin()).collect::<Vec<f64>>();
    let all = [("Stands", wave(12.3, 1.0, 0.0)), ("Twice", wave(0.0, 2.0, 7.0)), ("Nothing", vec![0.0; 1000]), ("Ripple", wave(12.3, 1.0, 12.3e-6))];
    for (k, (name, samples)) in all.into_iter().enumerate() {
        let mut c = crate::app::Computed::new(name.into(), "2".into(), samples.into(), egui::Color32::from_rgb(200, 10, 20 + k as u8));
        (c.unit, c.on_freq) = ("Ohm".into(), true);
        app.docs[0].computed.push(c);
    }
    app.diag_cmd(P, DiagCmd::FreqHarmonics(4));
    let mut r = rig(app, P, vec2(1500.0, 900.0), true);
    let colors: Vec<egui::Color32> = r.app.docs[0].computed.iter().map(|c| c.color).collect();
    // The bars of each channel: in its chart, and on the page (where they shade to white).
    let in_charts = |r: &mut Rig| {
        r.idle(1);
        let diagram = r.app.geo.pane_canvas[0].1;
        let tiles = Tiles::of(4, diagram, &Look::of(Arrangement::Window));
        let bar = |k: usize, c: &egui::epaint::ClippedShape| matches!(&c.shape, egui::Shape::Rect(q) if q.fill == colors[k] && tiles.place(k, 0).unwrap().contains(q.rect.center()));
        // (One of them is the swatch.)
        (0..4).map(|k| r.shapes.iter().filter(|c| bar(k, c)).count() - 1).collect::<Vec<_>>()
    };
    let on_page = |r: &mut Rig| {
        let shapes = page_shapes(&mut r.app);
        colors.iter().map(|q| shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Mesh(m) if m.vertices.iter().any(|v| v.color == *q))).count()).collect::<Vec<_>>()
    };
    let none = vec!["—".to_string(); 5];
    for values in [FreqValues::OfH1, FreqValues::OfRms, FreqValues::Absolute] {
        r.app.diag_cmd(P, DiagCmd::FreqValues(values));
        let (charts, page) = (chart_texts(&mut r), page_values(&mut r.app));
        for (chart, page) in charts.iter().zip(&page) {
            assert_eq!(&chart.1, page, "{values:?}: {}", chart.0);
            let dashes = matches!((values, chart.0.as_str()), (FreqValues::OfH1, "Stands" | "Twice" | "Nothing") | (FreqValues::OfRms, "Nothing"));
            assert_eq!(chart.1 == none, dashes, "{values:?}: {chart:?}");
            assert!(dashes || !chart.1.contains(&none[0]), "{values:?}: {chart:?}");
        }
        // The one that stands still has its mean, the next its second harmonic: the other bins are too low to see. On the
        // page every bin that is not exactly 0 has at least its foot.
        let bars = match values {
            FreqValues::OfH1 => [0, 0, 0, 1],
            FreqValues::OfRms | FreqValues::Absolute => [1, 1, 0, 1],
        };
        assert_eq!(in_charts(&mut r), bars, "{values:?}: the window");
        assert_eq!(on_page(&mut r).iter().map(|n| usize::from(*n > 0)).collect::<Vec<_>>(), bars, "{values:?}: the page");
    }
    // The table names the norm chosen last, whatever the bars show.
    for (last, k, want) in [(FreqValues::OfH1, 0, "—"), (FreqValues::OfH1, 1, "—"), (FreqValues::OfH1, 2, "—"), (FreqValues::OfRms, 0, "0.0 %"), (FreqValues::OfRms, 2, "—")] {
        for shown in [last, FreqValues::Absolute] {
            r.app.diag_cmd(P, DiagCmd::FreqValues(last));
            r.app.diag_cmd(P, DiagCmd::FreqValues(shown));
            let reading = r.app.freq_reading(P).unwrap();
            let t = harmonics_table(&reading, &reading.chans[k]);
            assert_eq!(t.rows[1].cells[1], want, "{last:?}, {shown:?}, channel {k}");
        }
    }
    r.app.diag_cmd(P, DiagCmd::FreqValues(FreqValues::OfH1));
    let reading = r.app.freq_reading(P).unwrap();
    let ripple = harmonics_table(&reading, &reading.chans[3]);
    assert_eq!(ripple.rows[1].cells[1], "100.0 %");
}

/// The harmonics table's percents of channel `k`.
fn percents(app: &App, k: usize) -> Vec<String> {
    let r = app.freq_reading(P).unwrap();
    harmonics_table(&r, &r.chans[k]).rows.into_iter().map(|r| r.cells[1].clone()).collect()
}

/// #656, #657: with a measured frequency between whole samples a constant has no fundamental, so no percentage of it, and its
/// mean is all of its RMS, in the window, its table and on the page; a wave's mean stands beside its fundamental as it is.
#[test]
fn a_constant_under_the_correction_is_its_mean() {
    let _g = crate::i18n::isolate();
    for hz in [49.7, 50.0, 52.3] {
        for periods in [1usize, 2] {
            let mut app = spectrum_app(&phasor_chans(3, 0), 50);
            let d = &mut app.docs[0];
            let n = d.osc.sample_count();
            d.osc.analog[0].samples = vec![12.3; n].into();
            d.osc.analog[1].samples = (0..n).map(|k| 5.0 + 10.0 * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * hz * k as f64 / 1000.0).sin()).collect();
            d.osc.analog[2].phase = "system".into();
            d.osc.analog[2].samples = vec![hz; n].into();
            d.osc.freq_sel = 1;
            d.chans[2].on_freq = false;
            d.recompute(false);
            assert!(fvb_core::freqcorr::of(&app.docs[0].osc).is_some());
            app.diag_cmd(P, DiagCmd::FreqPeriods(periods));
            app.diag_cmd(P, DiagCmd::FreqHarmonics(4));
            let mut r = rig(app, P, vec2(1500.0, 900.0), true);
            for (values, constant, mean) in [(FreqValues::OfH1, ["—"; 5], "50.0"), (FreqValues::OfRms, ["100", "0", "0", "0", "0"], "44.7"), (FreqValues::Absolute, ["12.3", "0", "0", "0", "0"], "5.0")] {
                r.app.diag_cmd(P, DiagCmd::FreqValues(values));
                let what = format!("{hz} Hz, {periods} periods, {values:?}");
                let (mut charts, mut page) = (chart_texts(&mut r), page_values(&mut r.app));
                // (The mean by an RMS that is one in the last place from it reads 100.0.)
                for t in [&mut charts[0].1[0], &mut page[0][0]] {
                    *t = t.replace("100.0", "100");
                }
                assert_eq!((&charts[0].1[..], &page[0][..]), (&constant.map(String::from)[..], &constant.map(String::from)[..]), "{what}");
                assert_eq!((charts[1].1[0].as_str(), page[1][0].as_str()), (mean, mean), "{what}");
                let table = percents(&r.app, 0);
                match values {
                    FreqValues::OfH1 => assert_eq!(table, ["—"; 5], "{what}"),
                    _ => assert_eq!(table, ["100.0 %", "0.0 %", "0.0 %", "0.0 %", "0.0 %"], "{what}"),
                }
            }
        }
    }
}

/// #660: with a measured frequency between whole samples a channel of a second harmonic alone has no percentages of the first one,
/// which is not there, in the window, its table and on the page; one with a first harmonic of a hundredth has them.
#[test]
fn a_first_harmonic_that_is_not_there_has_no_percentages() {
    let _g = crate::i18n::isolate();
    for (hz, periods) in [(49.7, 1usize), (50.02, 1), (52.3, 2)] {
        let mut app = spectrum_app(&phasor_chans(3, 0), 50);
        let d = &mut app.docs[0];
        let n = d.osc.sample_count();
        let wave = |of: f64, k: usize| 10.0 * (std::f64::consts::TAU * of * hz * k as f64 / 1000.0).sin();
        d.osc.analog[0].samples = (0..n).map(|k| wave(2.0, k)).collect();
        d.osc.analog[1].samples = (0..n).map(|k| wave(2.0, k) + 0.1 * wave(1.0, k)).collect();
        d.osc.analog[2].phase = "system".into();
        d.osc.analog[2].samples = vec![hz; n].into();
        d.osc.freq_sel = 1;
        d.chans[2].on_freq = false;
        d.recompute(false);
        app.diag_cmd(P, DiagCmd::FreqPeriods(periods));
        app.diag_cmd(P, DiagCmd::FreqHarmonics(4));
        let mut r = rig(app, P, vec2(1500.0, 900.0), true);
        r.app.diag_cmd(P, DiagCmd::FreqValues(FreqValues::OfH1));
        let (charts, page) = (chart_texts(&mut r), page_values(&mut r.app));
        let what = format!("{hz} Hz, {periods} periods");
        assert_eq!((&charts[0].1[..], &page[0][..]), (&["—"; 5].map(String::from)[..], &["—"; 5].map(String::from)[..]), "{what}");
        assert_eq!(percents(&r.app, 0), ["—"; 5], "{what}");
        assert!([&charts[1].1, &page[1]].iter().all(|t| !t.iter().any(|t| t == "—")), "{what}: {:?}", charts[1].1);
    }
}

/// At the start of a record too, where a frequency above the nominal one has its shorter window whole before the nominal one is.
#[test]
fn there_are_no_absurd_percentages_at_the_start() {
    let _g = crate::i18n::isolate();
    let mut app = spectrum_app(&phasor_chans(3, 0), 50);
    let d = &mut app.docs[0];
    let n = d.osc.sample_count();
    d.osc.analog[0].samples = (0..n).map(|k| 10.0 * (std::f64::consts::TAU * 2.0 * 51.0 * k as f64 / 1000.0 + 0.3).sin()).collect();
    d.osc.analog[1].samples = vec![12.3; n].into();
    d.osc.analog[2].phase = "system".into();
    d.osc.analog[2].samples = vec![51.0; n].into();
    d.osc.freq_sel = 1;
    d.chans[2].on_freq = false;
    d.recompute(false);
    app.diag_cmd(P, DiagCmd::FreqPeriods(10));
    app.diag_cmd(P, DiagCmd::FreqHarmonics(40));
    for at in 190..206 {
        app.docs[0].main_cursor = at;
        let r = app.freq_reading(P).unwrap();
        for c in &r.chans {
            assert!((0..=40).all(|k| r.percent_of(c, k).is_none()), "sample {at}, {}: {:?}", c.name, r.percent_of(c, 20));
        }
    }
}

/// A channel of no numbers (0 / 0) reads «—» in every kind of values, in the window, its table and on the page.
#[test]
fn a_channel_of_no_numbers_has_no_values() {
    let _g = crate::i18n::isolate();
    let mut app = spectrum_app(&phasor_chans(1, 0), 50);
    app.docs[0].chans[0].on_freq = false;
    app.append_computed(&[("None".into(), "0/0".into())]).unwrap();
    let c = &mut app.docs[0].computed[0];
    assert!(c.samples.iter().all(|v| v.is_nan()));
    c.on_freq = true;
    app.diag_cmd(P, DiagCmd::FreqHarmonics(4));
    let mut r = rig(app, P, vec2(1500.0, 900.0), true);
    for values in [FreqValues::OfH1, FreqValues::OfRms, FreqValues::Absolute] {
        r.app.diag_cmd(P, DiagCmd::FreqValues(values));
        assert_eq!((&chart_texts(&mut r)[0].1[..], &page_values(&mut r.app)[0][..]), (&["—"; 5].map(String::from)[..], &["—"; 5].map(String::from)[..]), "{values:?}");
        assert_eq!(percents(&r.app, 0), ["—"; 5], "{values:?}");
    }
}

/// The numbers of the harmonics are never cut for the columns beside them, with fractions and a slider too.
#[test]
fn the_harmonics_numbers_are_whole() {
    for (periods, harmonics, want) in [(3, 30, " 0.33"), (3, 8, "0.33"), (1, 10, " 1"), (10, 100, " 0.1")] {
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            let mut app = spectrum_app(&phasor_chans(3, 3), 50);
            app.diag_cmd(P, DiagCmd::FreqPeriods(periods));
            app.diag_cmd(P, DiagCmd::FreqHarmonics(harmonics));
            let mut r = rig(app, P, OWN * crate::dpi::k(), true);
            let seen = r.has(want);
            crate::dpi::set(96);
            assert!(seen, "{periods} periods at {dpi}: {want}");
        }
    }
}

/// A click on a chart chooses its channel (one pass or two), kept by its name while it is shown and renamed; hidden, the
/// first one is chosen. The table names it; the outline is the accent's.
#[test]
fn a_click_chooses_a_chart() {
    let _g = crate::i18n::isolate();
    let mut r = window(3, 3);
    let chosen = |r: &mut Rig| {
        let texts = r.texts();
        let y = texts.iter().find(|(t, _)| t == "Гармоніки").expect("the table").1.center().y;
        let name = texts.iter().find(|(t, q)| (q.center().y - y).abs() < 4.0 && q.left() > 740.0 && t != "Гармоніки").unwrap().0.clone();
        // One chart has the accent's outline, the chosen one.
        let outlined: Vec<Rect> = r.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).filter(|b| b.2 == theme::ACCENT).map(|b| b.0).collect();
        assert_eq!(outlined.len(), 1);
        assert!(texts.iter().any(|(t, q)| *t == name && outlined[0].contains(q.center())), "{name}");
        name
    };
    assert_eq!(chosen(&mut r), "IA Л-1");
    let of = |r: &mut Rig, name: &str| r.texts().iter().find(|(t, q)| t == name && q.left() < 700.0).unwrap().1.center() + vec2(40.0, 60.0);
    let at = of(&mut r, "UB СШ-1");
    r.click(at);
    assert_eq!(chosen(&mut r), "UB СШ-1");
    let at = of(&mut r, "IC Л-1");
    r.click_one_pass(at);
    assert_eq!(chosen(&mut r), "IC Л-1");
    // The ones before it hidden: still it. Renamed: still it. Hidden: the first; shown again: it.
    r.app.docs[0].chans[0].on_freq = false;
    assert_eq!(chosen(&mut r), "IC Л-1");
    let old = r.app.docs[0].osc.analog[2].id.clone();
    r.app.docs[0].osc.analog[2].id = "IC".into();
    r.app.rename_channels(0, &[(old.clone(), "IC".into())]);
    assert_eq!(chosen(&mut r), "IC");
    r.app.docs[0].chans[2].on_freq = false;
    assert_eq!(chosen(&mut r), "IB Л-1");
    r.app.docs[0].chans[2].on_freq = true;
    assert_eq!(chosen(&mut r), "IC");
    // Two channels of one name are two.
    for k in 3..5 {
        r.app.docs[0].osc.analog[k].id = "U".into();
    }
    r.idle(1);
    let second = r.texts().iter().filter(|(t, q)| t == "U" && q.left() < 700.0).nth(1).unwrap().1.center() + vec2(40.0, 60.0);
    r.click(second);
    assert_eq!(chosen(&mut r), "U");
}

/// Two channels of one name: the chosen one stays itself while the other is hidden, shown or renamed; hidden itself, the
/// other of its name is chosen.
#[test]
fn the_chosen_one_of_two_with_a_name_stays_itself() {
    let setup = |k: usize| {
        let mut r = window(3, 3);
        for i in 3..5 {
            r.app.docs[0].osc.analog[i].id = "U".into();
        }
        r.idle(1);
        let at = r.texts().iter().filter(|(t, q)| t == "U" && q.left() < 700.0).nth(k).unwrap().1.center() + vec2(40.0, 60.0);
        r.click(at);
        r
    };
    // The record's channel that is chosen, by its colour (each phase has its own).
    let chosen = |r: &mut Rig| {
        r.idle(1);
        let chans = r.app.freq_reading(P).unwrap().chans;
        let color = chans[r.app.chosen_chart(P, &chans)].color;
        (3..6).find(|&i| r.app.docs[0].chans[i].color == color)
    };
    for (k, this, other) in [(0, 3, 4), (1, 4, 3)] {
        let mut r = setup(k);
        assert_eq!(chosen(&mut r), Some(this));
        r.app.docs[0].chans[other].on_freq = false;
        assert_eq!(chosen(&mut r), Some(this), "the other hidden");
        r.app.docs[0].chans[other].on_freq = true;
        assert_eq!(chosen(&mut r), Some(this), "and shown again");
        r.app.docs[0].chans[this].on_freq = false;
        assert_eq!(chosen(&mut r), Some(other), "itself hidden");
        r.app.docs[0].chans[this].on_freq = true;
        assert_eq!(chosen(&mut r), Some(this), "and shown again");
        for (i, new) in [(other, "V"), (this, "W"), (other, "W")] {
            let old = std::mem::replace(&mut r.app.docs[0].osc.analog[i].id, new.into());
            r.app.rename_channels(0, &[(old.clone(), new.to_string())]);
            assert_eq!(chosen(&mut r), Some(this), "{i} renamed {new}");
        }
    }
}

/// A chart that gets lower loses its frequencies first, then its values; the bars keep a room always.
#[test]
fn a_low_chart_loses_the_frequencies_first() {
    for look in [Look::of(Arrangement::Window), Look::of(Arrangement::Beside)] {
        // The room over the bars of level values, and of turned ones.
        for head in [14.0, 25.0] {
            let mut stages = Vec::new();
            for h in (45..200).rev() {
                let r = Rect::from_min_size(Pos2::ZERO, vec2(300.0, h as f32));
                let p = parts(r, &look, head);
                assert!(p.plot.height() >= if h >= 60 { 13.0 } else { 1.0 } && r.contains_rect(p.plot), "{h}: {p:?}");
                if stages.last() != Some(&(p.values, p.frequencies)) {
                    stages.push((p.values, p.frequencies));
                }
            }
            assert_eq!(stages, [(true, true), (true, false), (false, false)], "head {head}, {look:?}");
        }
    }
}

/// The charts lie inside their area and apart, at least 300 wide where there are several columns and 150 high where the
/// area is; the slider when they do not all fit; every chart reached.
#[test]
fn the_charts_fill_their_area() {
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        for (w, h, arr) in [(740.0, 632.0, Arrangement::Window), (1800.0, 900.0, Arrangement::Window), (360.0, 480.0, Arrangement::Below), (200.0, 120.0, Arrangement::Below), (1000.0, 134.0, Arrangement::Beside), (1000.0, 60.0, Arrangement::Beside)] {
            for n in [1usize, 2, 3, 4, 6, 7, 24, 100] {
                let area = Rect::from_min_size(pos2(5.0, 50.0), vec2(s(w), s(h)));
                let t = Tiles::of(n, area, &Look::of(arr));
                let what = format!("{n} in {w} x {h} at {dpi}: {t:?}");
                assert!(t.cols <= n && t.cols * t.rows >= n && t.shown <= t.rows && (t.track.is_some() == (t.shown < t.rows)), "{what}");
                assert!(t.cols == 1 || t.size.x >= s(300.0) - 1.0, "{what}");
                assert!(t.shown == 1 || t.size.y >= s(150.0) - 1.0, "{what}");
                let mut seen = vec![false; n];
                for first in 0..=t.rows - t.shown {
                    let at: Vec<(usize, Rect)> = (0..n).filter_map(|k| Some((k, t.place(k, first)?))).collect();
                    for (i, (k, a)) in at.iter().enumerate() {
                        seen[*k] = true;
                        assert!(area.contains_rect(*a), "{what}: {a:?}");
                        assert!(t.track.is_none_or(|b| area.contains_rect(b) && a.right() < b.left()), "{what}");
                        assert!(at[..i].iter().all(|(_, b)| !a.intersects(*b)), "{what}");
                    }
                }
                assert!(seen.iter().all(|s| *s), "{what}");
            }
        }
    }
    crate::dpi::set(96);
    // The layout's window: two columns of three, the phases under each other; 24 along the rows.
    let area = Rect::from_min_size(Pos2::ZERO, vec2(740.0, 632.0));
    let six = Tiles::of(6, area, &Look::of(Arrangement::Window));
    assert_eq!((six.cols, six.rows, six.shown), (2, 3, 3));
    let top = |t: &Tiles, k: usize| t.place(k, 0).unwrap().top();
    assert!(top(&six, 1) > top(&six, 0) && top(&six, 3) == top(&six, 0));
    let many = Tiles::of(24, area, &Look::of(Arrangement::Window));
    assert_eq!((many.cols, many.rows, many.shown), (2, 12, 3));
    assert_eq!(top(&many, 1), top(&many, 0));
}

/// The wheel over the charts and their slider reach the last one.
#[test]
fn the_charts_scroll_to_the_last_one() {
    for mut r in [window(12, 12), docked(12, 12)] {
        let diagram = r.app.geo.pane_canvas[0].1;
        let last = phasor_chans(12, 12)[23].0.clone();
        let shown = |r: &mut Rig, name: &str| r.texts().iter().any(|(t, q)| t == name && diagram.contains(q.center()));
        assert!(shown(&mut r, "IA Л-1") && !shown(&mut r, &last));
        r.wheel(diagram.center(), -1.0, Default::default());
        assert!(!shown(&mut r, "IA Л-1"), "a row a notch");
        r.wheel(diagram.center(), -40.0, Default::default());
        assert!(shown(&mut r, &last));
        r.wheel(diagram.center(), 40.0, Default::default());
        assert!(shown(&mut r, "IA Л-1"));
        // A press at the end of the slider, a page at a time.
        let at = diagram.right_bottom() + vec2(if diagram.width() > 500.0 { -20.0 } else { -16.0 }, -20.0);
        for _ in 0..24 {
            r.click(at);
        }
        assert!(shown(&mut r, &last), "by the slider");
    }
}

/// The values of a chart stand one way: level while the widest fits its slot, else all turned. Where the slots are too
/// narrow for that, every so many bars have a value, the fundamental always. No two texts touch.
#[test]
fn the_texts_at_the_bars_never_touch() {
    assert_eq!(every(11, 1, |m| m >= 1), 1);
    assert_eq!((every(31, 3, |m| m >= 2), every(31, 3, |m| m >= 4)), (3, 6));
    assert_eq!(labelled(31, 3, 6).take(3).collect::<Vec<_>>(), [3, 9, 15]);
    assert_eq!(labelled(5, 2, every(5, 2, |_| false)).collect::<Vec<_>>(), [2], "the fundamental alone");
    assert_eq!(labelled(5, 9, every(5, 9, |_| false)).count(), 0, "or none, when it is not shown");
    // 24 channels in a window: the slider narrows the slots, the values stay level.
    for (channels, periods, harmonics, turned) in [(12, 1, 10, false), (3, 1, 10, false), (3, 3, 30, true), (3, 10, 100, true), (3, 20, 200, true), (3, 7, 3, false)] {
        for mut r in [window(channels, channels), docked(channels, channels)] {
            r.app.diag_cmd(P, DiagCmd::FreqPeriods(periods));
            r.app.diag_cmd(P, DiagCmd::FreqHarmonics(harmonics));
            r.idle(1);
            let diagram = r.app.geo.pane_canvas[0].1;
            let mut ways = Vec::new();
            // The boxes of the texts, a turned one's too; their ink: a row is higher than its digits.
            let mut boxes: Vec<(String, Rect)> = Vec::new();
            for c in &r.shapes {
                let egui::Shape::Text(t) = &c.shape else { continue };
                if !diagram.contains(t.pos) {
                    continue;
                }
                let (g, text) = (t.galley.size(), t.galley.text().to_string());
                if text == "100" && t.galley.job.sections[0].format.color == theme::TEXT {
                    ways.push(t.angle != 0.0);
                }
                boxes.push((text, if t.angle == 0.0 { Rect::from_min_size(t.pos, g).shrink2(vec2(0.0, 2.5)) } else { Rect::from_min_max(t.pos - vec2(0.0, g.x), t.pos + vec2(g.y, 0.0)).shrink2(vec2(2.5, 0.0)) }));
            }
            let what = format!("{channels} channels, {periods} periods, {harmonics} harmonics, {} wide", diagram.width());
            for (i, (t, a)) in boxes.iter().enumerate() {
                assert!(diagram.contains_rect(*a), "{what}: {t}");
                for (u, b) in &boxes[..i] {
                    assert!(!a.intersects(*b), "{what}: «{t}» {a:?} and «{u}» {b:?}");
                }
            }
            if harmonics >= periods {
                assert!(ways.len() >= 2 && ways.iter().all(|w| *w == turned), "{what}, the fundamental's values turned: {ways:?}");
            }
            let any_turned = r.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.angle != 0.0));
            assert_eq!(any_turned, turned, "{what}: one way");
        }
    }
}

/// Docked: the charts over the table of the channels alone; at the bottom beside it, at the pane's start-up height.
#[test]
fn a_docked_pane_has_charts_and_the_channels() {
    let _g = crate::i18n::isolate();
    for (edge, deep) in [(Edge::Right, 360.0), (Edge::Bottom, 200.0)] {
        let mut app = spectrum_app(&phasor_chans(3, 3), 50);
        for q in [PaneId::CIRCLE, PaneId::DIFFERENTIAL, PaneId::VECTOR] {
            app.panes.set(q, false);
        }
        app.panes.set(P, true);
        app.dock.docks[P].spot = Spot::Edge { edge, outer: true };
        app.dock.docks[P].extent = Some(deep);
        let mut w = Harness::of(app, Vec2::new(1320.0, 860.0), Whole);
        w.ctx.set_fonts(crate::app_fonts());
        w.idle(4);
        let (diagram, content) = (w.app.geo.pane_canvas.iter().find(|(p, _)| *p == P).unwrap().1, w.app.insts[P].content.unwrap());
        let texts: Vec<(String, Pos2)> = w.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some((t.galley.text().to_string(), t.pos)) } else { None }).collect();
        let in_table = |t: &str| texts.iter().any(|(s, q)| s == t && content.contains(*q) && !diagram.contains(*q));
        assert!(in_table("IA Л-1") && in_table("3.840 А") && in_table("3.958 А") && !in_table("Гармоніки"), "{edge:?}");
        if edge == Edge::Bottom {
            assert_eq!(diagram.height(), content.height(), "the table beside the charts");
            // Three charts in view, each with its values and frequencies.
            assert!(["IA Л-1", "IB Л-1", "IC Л-1"].iter().all(|n| texts.iter().any(|(s, q)| s == n && diagram.contains(*q))));
            assert_eq!(texts.iter().filter(|(s, q)| s == "250" && diagram.contains(*q)).count(), 3);
        } else {
            assert!(diagram.bottom() < content.bottom() - 100.0);
        }
        // The copied picture is as large as all under the toolbar; the window takes a drop there.
        let c = w.app.diagram_picture(P).expect("the picture");
        assert_eq!((c.w, c.h), (content.width().round() as usize, content.height().round() as usize));
        assert_eq!(w.app.geo.drop_targets.iter().find(|(p, _)| *p == P).expect("a drop target").1, content);
    }
}

/// The printed page tiles by the whole window under the toolbar, not by its charts alone.
#[test]
fn the_page_tiles_by_the_whole_window() {
    use crate::printout::{Device, PageKind, PageSetup};
    let page = |canvas: Vec2, content: Option<Vec2>| {
        let mut app = spectrum_app(&phasor_chans(3, 3), 50);
        app.docs[0].print_ticks = [true; 5];
        app.geo.view_width = 1700.0;
        let at = |v: Vec2| Rect::from_min_size(Pos2::ZERO, v);
        app.geo.pane_canvas.push((P, at(canvas)));
        app.insts[P].content = content.map(at);
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 300.0), setup);
        let i = job.pages.iter().position(|p| matches!(p, PageKind::Diagram(q) if *q == P)).expect("the frequency page");
        app.render_page(&crate::app_fonts(), &job, i, false).px
    };
    let (whole, charts) = (vec2(1300.0, 160.0), vec2(700.0, 600.0));
    assert!(page(charts, Some(whole)) == page(whole, None));
    assert!(page(charts, None) != page(whole, None), "the two tile differently");
}

/// A field with a number typed: a click elsewhere applies it; another record takes nothing of it.
#[test]
fn a_typed_number_stays_with_its_record() {
    let mut r = window(2, 0);
    let [number, ..] = field(&r, 0);
    let write = |r: &mut Rig, t: &str| {
        r.click(number);
        r.frame(vec![event::key_mod(Key::A, egui::Modifiers::COMMAND)]);
        r.frame(vec![Event::Text(t.into())]);
        r.idle(1);
    };
    write(&mut r, "4");
    assert_eq!(numbers(&r).0, 1);
    let content = r.app.insts[P].content.unwrap();
    r.click(content.center());
    assert_eq!(numbers(&r).0, 4);
    write(&mut r, "6");
    let other = crate::app::Doc::new(r.app.docs[0].osc.clone(), "other".into());
    r.app.add_doc(other);
    r.idle(3);
    r.app.track_settings();
    assert_eq!((numbers(&r), r.ctx.memory(|m| m.focused())), ((1, 10), None));
    let first = r.app.docs[0].set.tree.section("Frequency Chart").expect("the first record's");
    assert_eq!((first.get_int("NumPeriods", 0), r.app.docs[1].set.modified), (6, false));
}

/// Without a record the toolbar is disabled and nothing is drawn under it; without a shown channel nothing either.
#[test]
fn without_a_record_or_a_channel() {
    let _g = crate::i18n::isolate();
    let mut r = rig(App::new(), P, OWN, true);
    let bar = r.app.insts[P].toolbar.unwrap();
    let before = r.app.opts(P).clone();
    for x in (20..800).step_by(12) {
        r.click(pos2(x as f32, bar.center().y - 5.0));
        r.frame(vec![event::wheel(1.0, Default::default())]);
        assert!(r.app.diag.menu.is_none() && r.ctx.memory(|m| m.focused()).is_none(), "{x}");
    }
    assert_eq!(*r.app.opts(P), before);
    assert!(r.has("10") && r.has("1"), "the fields show the numbers all the same");
    // Their tooltips name no range, and they are as wide as a record's.
    let mut tips = std::collections::BTreeSet::new();
    for x in (440..800).step_by(30) {
        r.frame(vec![Event::PointerMoved(pos2(x as f32, bar.center().y))]);
        r.t += 1.0;
        r.idle(2);
        tips.extend(r.texts().into_iter().map(|t| t.0).filter(|t| t.starts_with("Скільки")));
    }
    assert_eq!(tips.into_iter().collect::<Vec<_>>(), ["Скільки гармонік показувати", "Скільки періодів обробляти"]);
    let label = |r: &mut Rig| r.texts().iter().find(|(t, _)| t == "Гармонік").unwrap().1.left();
    assert_eq!(label(&mut r), label(&mut window(1, 0)));
    let blank = |r: &mut Rig| {
        r.frame(vec![Event::PointerMoved(pos2(900.0, 600.0))]);
        r.idle(1);
        let content = r.app.insts[P].content.unwrap();
        r.texts().iter().all(|(_, t)| !content.contains(t.center()))
    };
    assert!(blank(&mut r));
    let mut r = window(2, 2);
    r.app.diag_cmd(P, DiagCmd::ShowAll(false));
    assert!(blank(&mut r));
}

/// Long names: cut with «…» in a chart, its table and the harmonics' title, whole in the tooltip.
#[test]
fn long_names_are_cut_and_whole_in_the_tooltip() {
    let long = "Струм фази A лінії Л-110 до підстанції з довгою назвою (друге коло)";
    let mut r = rig(spectrum_app(&[(long.into(), "A", 3.0, 0.0), ("IB".into(), "A", 3.0, 0.0), ("IC".into(), "A", 3.0, 0.0), ("I0".into(), "A", 3.0, 0.0), ("IN".into(), "A", 3.0, 0.0)], 50), P, OWN, true);
    let cut: Vec<Rect> = r.texts().into_iter().filter(|(t, _)| t.starts_with("Струм") && t.ends_with('…')).map(|t| t.1).collect();
    assert_eq!(cut.len(), 3, "{:?}", r.texts());
    for at in cut {
        r.frame(vec![Event::PointerMoved(at.center())]);
        r.t += 1.0;
        r.idle(2);
        assert!(r.has(long), "{at:?}");
        r.frame(vec![Event::PointerMoved(pos2(5.0, 5.0))]);
        r.idle(1);
    }
}

/// A record without settings: percent of the fundamental, one period, ten harmonics.
#[test]
fn a_record_without_settings_shows_percents_of_the_fundamental() {
    let mut app = demo_app();
    app.dispatch(Command::ActivatePane(P));
    app.track_settings();
    let o = app.opts(P);
    assert_eq!((FreqValues::of(o), o.freq_periods, o.freq_harmonics), (FreqValues::OfH1, 1, 10));
}

/// A chosen visor that the record hides: the button names the one that is read.
#[test]
fn the_visor_button_names_what_is_read() {
    for r in [window(3, 3), docked(3, 3)] {
        r.visor_button_names_what_is_read();
    }
}
