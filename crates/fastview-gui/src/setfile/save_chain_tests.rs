//! Random chains of saves as new records, over every revision, data type and code page, with channels changed, computed, renamed,
//! copied, deleted, pasted and merged before each. What [`super::as_shown`] holds every save to (the values, the scales, the times,
//! the discrete channels) is checked by the save itself; here the names, the colours, the flags, the angles and what the
//! window says of them, in the tab and opened again.

use super::formats_tests::{source_at, types};
use super::own_set_tests::{new_app, open};
use super::{ComplexAs, SaveHow};
use crate::app::{App, ChanKey, Doc, ValueMode};
use fvb_core::harmonic::{Harm, Norm};
use crate::i18n::tr_args;
use fvb_core::comtrade::{self, Encoding};
use fvb_core::gaps::Gaps;
use num_complex::Complex64;
use std::collections::BTreeMap;
use std::path::Path;

fn reads(path: &Path, program: Encoding) -> App {
    let mut app = new_app();
    app.encoding = program;
    open(&mut app, path);
    app
}

/// What the diagrams have of the channel `k`, when it is no phasor of its samples.
fn angle(d: &Doc, complex: &[usize], k: ChanKey) -> Option<Vec<Complex64>> {
    match k {
        ChanKey::Analog(i) => d.osc.analog[i].known_phasors().map(<[_]>::to_vec),
        ChanKey::Computed(j) if complex.contains(&j) => d.computed[j].raw_phasors.as_ref().map(|z| z.to_vec()),
        _ => None,
    }
}

/// How the channels are shown, in the order of the list.
fn looks(app: &App) -> Vec<String> {
    let d = &app.docs[0];
    let analog = d.osc.analog.iter().zip(&d.chans).map(|(c, v)| format!("{} {:?} {} {} {} {} {} {:?} {}", c.id, v.color, v.custom_color, v.invert, v.remove_dc, v.adc_counts, v.visible, v.mode, v.on_vector));
    let digital = (0..d.osc.digital.len()).map(|i| format!("{} {} {}", d.osc.digital[i].id, d.digital_visible[i], d.dig(i).invert));
    let lanes = crate::lanes::lane_layout(d).iter().map(|r| d.key_name(r.key)).collect::<Vec<_>>();
    analog.chain(digital).chain(lanes).collect()
}

const FORMULAS: [&str; 10] = ["A*2", "A+B", "A+1", "Mod:(A/B)[Ohm]", "(A/B)[Ohm]", "Mod:(A*B)[VA]", "Mod:(A/(B+3)/1000)[kOhm]", "A*0+5", "Rms: (A)", "Mod:(A-B)"];
const NAMES: [&str; 8] = ["Їжак", "Ubb", "Напруга, фаза і", "日本", "№ 5", "Фаза", "Лі", " U "];

/// One chain by the random numbers of `seed`; how many saves, and how many angles were kept and lost.
fn chain(seed: u64) -> [usize; 3] {
    let mut s = (seed + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x0F1E_2D3C_4B5A_6978;
    let mut random = move |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % n as u64) as usize
    };
    let all: Vec<_> = types().filter(|t| t.exists()).collect();
    let dir = tempfile::tempdir().unwrap();
    let from = all[random(all.len())];
    let program = [Encoding::Cp1251, Encoding::Cp1251, Encoding::Cp866, Encoding::Koi8r, Encoding::Utf8][random(5)];
    let utf8 = from.rev == 2013 && random(2) == 0;
    // (At two rates the second part is no wave of the network, and the phasors there are nearly nothing.)
    let even = random(4) > 0;
    let first = source_at(dir.path(), from, from.rev == 2013 && random(3) == 0, utf8, even);
    if seed.is_multiple_of(3) {
        // The second channel's samples are taken much later than the others, by 22 degrees.
        let bytes = std::fs::read(&first).unwrap();
        let of = b",12.5,-32767";
        let at = bytes.windows(of.len()).position(|w| w == of).unwrap();
        std::fs::write(&first, [&bytes[..at], b",1234.5,-32767", &bytes[at + of.len()..]].concat()).unwrap();
    }
    if !utf8 && program != Encoding::Cp1251 && first.extension().unwrap() == "cfg" {
        // In the program's page; the letters that it has not go.
        let text = comtrade::decode_bytes(&std::fs::read(&first).unwrap(), Encoding::Cp1251);
        let text = if program == Encoding::Utf8 { text } else { text.replace('і', "и").replace('є', "е") };
        std::fs::write(&first, comtrade::encode_text(&text, program)).unwrap();
    }
    let mut app = reads(&first, program);
    let mut log = vec![format!("{from:?} utf8 {utf8} in {program:?} {}", first.extension().unwrap().to_string_lossy())];
    let mut count = [0; 3];
    for step in 0..18 {
        let d = &app.docs[0];
        let (na, nc) = (d.osc.analog.len(), d.computed.len());
        let name = |r: usize| if r % (na + nc) < na { ChanKey::Analog(r % (na + nc)) } else { ChanKey::Computed(r % (na + nc) - na) };
        let analog: Vec<String> = (0..na).map(|i| d.osc.analog[i].id.clone()).collect();
        match random(15) {
            0 | 1 => {
                let v = &mut app.docs[0].chans[random(na)];
                match random(8) {
                    0 => v.invert ^= true,
                    1 => v.remove_dc ^= true,
                    2 => v.adc_counts ^= true,
                    3 => (v.adc_counts, v.remove_dc) = (true, true),
                    4 => v.primary ^= true,
                    5 => v.visible ^= true,
                    6 => v.mode = ValueMode::Harmonic(Harm { n: 2, periods: 3, norm: Norm::Absolute }),
                    _ => v.mode = ValueMode::Rms,
                }
                let p = app.docs[0].chans[0].primary;
                app.docs[0].chans.iter_mut().for_each(|v| v.primary = p);
                app.docs[0].recompute_signals();
                log.push(format!("flags {:?}", app.docs[0].chans.iter().map(|v| [v.invert, v.remove_dc, v.adc_counts, v.primary]).collect::<Vec<_>>()));
            }
            2..=5 => {
                let (a, b) = (&analog[random(na)], &analog[random(na)]);
                // (The one part of a quotient that has next to none of it is noise.)
                if [a, b].iter().any(|n| n.contains('"') || n.ends_with(" Q") || n.ends_with(" X")) || nc > 4 {
                    continue;
                }
                let f = FORMULAS[random(FORMULAS.len())].replace('A', "\u{1}").replace('B', "\u{2}").replace("V\u{1}", "VA").replace('\u{1}', &format!("\"{}\"", a.trim_end())).replace('\u{2}', &format!("\"{}\"", b.trim_end()));
                app.append_computed(&[(format!("K{step}"), f.clone())]);
                app.dlg.alerts.clear();
                if let Some(c) = app.docs[0].computed.last_mut().filter(|_| random(3) == 0) {
                    (c.on_vector, c.invert) = (true, true);
                }
                app.docs[0].recompute_signals();
                log.push(f);
            }
            6 => {
                let n = NAMES[random(NAMES.len())];
                let k = if random(4) == 0 { ChanKey::Digital(random(17)) } else { name(random(50)) };
                if app.rename_channel(0, k, n).is_ok() {
                    log.push(format!("{k:?} is {n:?}"));
                }
            }
            7 => {
                let page = [Encoding::Cp866, Encoding::Cp1251, app.docs[0].read_enc][random(3)];
                app.apply_codepage(0, page);
                log.push(format!("page {page:?}"));
            }
            8 | 9 => {
                let (i, times, offset) = (random(na), [0.5, 1.0, 1.0, 3.0][random(4)], [0.0, -0.1, 0.05, 0.3][random(4)]);
                if !app.docs[0].pending.is_empty() || app.docs[0].osc.time.len() > 2500 || na > 9 {
                    continue;
                }
                app.docs[0].selection = [ChanKey::Analog(i), ChanKey::Digital(2)].into();
                let mut clip = crate::merge_ui::clip_record(&app.docs[0]);
                clip.rate *= times;
                clip.times_us.iter_mut().for_each(|t| *t = (*t as f64 / times) as i64);
                assert!(app.clip.put(Some(&clip.to_text()), None));
                app.paste_channels_for_merge();
                app.docs[0].set_merge_offset(offset);
                let merged = random(2) == 0;
                if merged {
                    app.merge_records();
                }
                app.dlg.alerts.clear();
                log.push(format!("paste {} at {times} times the rate, {offset} s, merged {merged}", analog[i]));
            }
            10 => {
                let k = name(random(50));
                if app.docs[0].can_duplicate(&[k]) && na < 9 {
                    app.duplicate_channels(0, &[k]);
                    log.push(format!("a copy of {k:?}"));
                }
            }
            11 => {
                let k = name(random(50));
                if na > 3 && app.docs[0].can_delete(&[k]) {
                    log.push(format!("delete {k:?}"));
                    app.delete_channels(0, &[k], random(2) == 0);
                }
            }
            _ => {
                let window = {
                    app.ask_save_as(0, |_, _, _| {});
                    let w = app.setfile.window.take();
                    app.setfile.prompt = None;
                    app.dlg.alerts.clear();
                    w
                };
                let Some(mut w) = window else { continue };
                let to = all[random(all.len())];
                let complex = [ComplexAs::One, ComplexAs::One, ComplexAs::Two][random(3)];
                if !w.offers(to) {
                    continue;
                }
                let cff = to.rev == 2013 && random(3) == 0;
                let how = SaveHow { file: to, complex };
                (w.how, w.cff) = (how, cff);
                w.told.look(how, &mut app.docs[0], program, true);
                let notes = w.notes();
                log.push(format!("save as {to:?} cff {cff} {complex:?}"));
                let tag = format!("seed {seed}: {log:#?}");
                let d = &app.docs[0];
                let of_own = d.complex_formulas();
                // (With another rate the phasors are others.)
                let waits = !d.pending.is_empty() || d.rec_diff.retimed;
                let keys: Vec<ChanKey> = (0..na).map(ChanKey::Analog).chain((0..nc).map(ChanKey::Computed)).chain((0..17).map(ChanKey::Digital).filter(|k| matches!(k, ChanKey::Digital(i) if *i < d.osc.digital.len()))).collect();
                let was: Vec<(String, Option<Vec<Complex64>>)> = keys.iter().map(|&k| (d.key_name(k), angle(d, &of_own, k))).collect();
                // (In counts the time that a merge adds may be so large a number that a curve is its samples' wave beside it.)
                let waves_then: Vec<String> = if d.pending.is_empty() {
                    Vec::new()
                } else {
                    let mut m = d.copy_for_save(&Default::default());
                    m.merge_pending().unwrap();
                    let own = m.complex_formulas();
                    (0..m.computed.len()).filter(|j| !own.contains(j)).map(|j| m.computed[j].name.clone()).collect()
                };
                // The phasors of the waves among the computed ones.
                let wave = |j: &usize| !of_own.contains(j) && d.computed[*j].formula != crate::merge_ui::PENDING;
                let of_wave = |j: usize| {
                    let c = &d.computed[j];
                    // (Ohms have the limit where they lack a value at 1991, and that is no wave.)
                    let none = if super::new_record::is_ohm(&c.unit) { c.gaps.window.clone() } else { Gaps::default() };
                    Some((c.name.clone(), c.phasors.as_ref()?.to_vec(), none))
                };
                let waves: Vec<(String, Vec<Complex64>, Gaps)> = (0..nc).filter(wave).filter_map(of_wave).collect();
                let units: Vec<(String, f64)> = d.computed.iter().map(|c| (c.name.clone(), fvb_core::units::normalize(c.unit.trim()).mult)).collect();
                let target = dir.path().join(format!("s{step}.{}", if cff { "cff" } else { "cfg" }));
                let saved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.save_doc_with(0, &target, how)));
                match saved {
                    Ok(done) => done.unwrap_or_else(|e| panic!("{tag}: {e}")),
                    Err(e) => panic!("{tag}: {}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()),
                }
                count[0] += 1;
                let opened = reads(&target, program);
                app.track_settings();
                assert_eq!(looks(&app), looks(&opened), "{tag}: the tab and the file");
                // Every channel is there by its name (a second one of that name has another).
                let mut now: BTreeMap<String, Vec<Option<Vec<Complex64>>>> = BTreeMap::new();
                let d = &opened.docs[0];
                for (i, c) in d.osc.analog.iter().enumerate() {
                    now.entry(c.id.trim().to_string()).or_default().push(angle(d, &[], ChanKey::Analog(i)));
                }
                d.osc.digital.iter().for_each(|c| now.entry(c.id.trim().to_string()).or_default().push(None));
                for (name, angle) in &was {
                    let name = name.trim();
                    let several = was.iter().filter(|w| w.0.trim() == name).count() > 1;
                    let Some(have) = now.get(name) else {
                        let parts = complex == ComplexAs::Two && now.keys().any(|n| n.starts_with(&format!("{name} ")));
                        assert!(parts || several, "{tag}: no {name:?} among {:?}", now.keys());
                        continue;
                    };
                    let Some(z) = angle.as_ref().filter(|_| !several && have.len() == 1) else { continue };
                    // (A quotient by the noise of a steady channel has no angle to speak of.)
                    if z.iter().filter(|z| z.norm() > 1e12).count() > z.len() / 20 {
                        continue;
                    }
                    // Its angle is there, or the window has said that it will not be.
                    // (A note names eight at most: `or_more`, it may be among the others.)
                    let said = |key: &str, or_more: bool| {
                        let text = tr_args(key, &[("names", "|".into())]);
                        let (a, b) = text.split_once('|').unwrap();
                        notes.iter().filter_map(|n| n.strip_prefix(a)?.strip_suffix(b)).any(|n| n.split(", ").any(|n| n.trim() == name || or_more && n.trim() == "…") || name.contains(',') && n.contains(name))
                    };
                    let told = |or_more| said("save-note-no-angle", or_more) || said("save-note-angle-merged", or_more) || said("save-note-lost", or_more) && complex == ComplexAs::One;
                    let split = complex == ComplexAs::Two && now.keys().any(|n| n.starts_with(&format!("{name} ")));
                    match &have[0] {
                        Some(y) => {
                            assert!(!told(false), "{tag}: {name} has its angle, and the window said it would not");
                            count[1] += 1;
                            if even && !waits && z.len() == y.len() {
                                // (The unit's prefix.)
                                let unit = units.iter().find(|u| u.0.trim() == name).map_or(1.0, |u| u.1);
                                let mut sizes: Vec<f64> = z.iter().map(|z| z.norm() * unit).filter(|z| *z > 0.0 && z.is_finite()).collect();
                                sizes.sort_by(f64::total_cmp);
                                let middle = sizes.get(sizes.len() / 2).copied().unwrap_or_default();
                                // (A phasor that is little beside the values it is of goes with their steps.)
                                let peak = d.osc.analog.iter().find(|c| c.id.trim() == name).map_or(0.0, |c| 1e-3 * c.samples.iter().fold(0.0f64, |m, v| m.max(v.abs())) + 2.0 * c.step().abs());
                                // (Where a merge has added time there is no signal, and its formula may have given one.)
                                let silent = |k: usize| d.osc.analog.iter().any(|c| c.id.trim() == name && c.samples[k] == 0.0);
                                let off = |(k, (a, b)): &(usize, (&Complex64, &Complex64))| !(a.norm() == 0.0 && silent(*k)) && b.norm() > 0.0 && a.is_finite() && b.is_finite() && (*a - *b * unit).norm() > 0.1 * (*b * unit).norm() + 0.01 * middle + peak + 1e-9;
                                let far: Vec<_> = y.iter().zip(z).enumerate().filter(off).collect();
                                assert!(far.len() <= y.len() / 10, "{tag}: {name}: {} angles of {} are others: {:?} {:?} by {unit}", far.len(), y.len(), far.first(), far.last());
                            }
                        }
                        None => {
                            assert!(told(true) || split || waves_then.iter().any(|n| n.trim() == name), "{tag}: {name} has no angle, and the window did not say so: {notes:?}");
                            count[2] += 1;
                        }
                    }
                }
                for (name, z, none) in waves.iter().filter(|_| even && !waits) {
                    let name = name.trim();
                    let at: Vec<usize> = (0..d.osc.analog.len()).filter(|&i| d.osc.analog[i].id.trim() == name).collect();
                    let told = || ["save-note-no-angle", "save-note-angle-merged"].iter().any(|k| {
                        let text = tr_args(k, &[("names", "|".into())]);
                        notes.iter().any(|n| n.starts_with(text.split('|').next().unwrap()))
                    });
                    let (&[i], false) = (&at[..], was.iter().filter(|w| w.0.trim() == name).count() > 1 || told()) else { continue };
                    let unit = units.iter().find(|u| u.0.trim() == name).map_or(1.0, |u| u.1);
                    let c = &d.osc.analog[i];
                    let peak = 1e-2 * c.samples.iter().fold(0.0f64, |m, v| m.max(v.abs())) + 2.0 * c.step().abs();
                    for (k, (y, z)) in d.analysis.phasors[i].iter().zip(z).enumerate().filter(|(k, _)| !d.window_gaps[i].at(*k) && !none.at(*k)) {
                        assert!((y - z * unit).norm() <= 0.01 * (z * unit).norm() + peak, "{tag}: {name} at {k} is {y}, not {z} by {unit}");
                    }
                    count[1] += 1;
                }
                if random(3) == 0 {
                    app = opened;
                    log.push("opened again".into());
                }
            }
        }
    }
    count
}

/// The chains of the suite; `CASTOR_SEEDS` (from, to) for more by hand.
#[test]
fn random_chains_of_saves_keep_what_was_shown() {
    let seeds = std::env::var("CASTOR_SEEDS").ok().and_then(|v| v.split_once(',').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((0, 24));
    let (mut all, mut failed) = ([0; 3], Vec::new());
    for seed in seeds.0..seeds.1 {
        match std::panic::catch_unwind(|| chain(seed)) {
            Ok(n) => all.iter_mut().zip(n).for_each(|(a, n)| *a += n),
            Err(e) => failed.push(e.downcast_ref::<String>().cloned().unwrap_or_else(|| format!("seed {seed}"))),
        }
    }
    eprintln!("{} saves, {} angles kept, {} lost; {} chains fail", all[0], all[1], all[2], failed.len());
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
    assert!(all[0] > seeds.1 as usize - seeds.0 as usize, "{all:?}");
}
