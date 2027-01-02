//! A pasted channel with a skew (#467): its angle while it waits and after the merge, and the offset that the bar finds.

use super::{MergeBar, SyncMsg};
use crate::app::{App, ChanKey, Doc, PaneId};
use crate::testkit::{skew_phasor, skew_record, Skewed};

/// The waves `which` of a record of `from` pasted into one of `base`, all on the vector diagram, the visor at 0.05 s.
fn pasted(base: Skewed, from: Skewed, which: &[usize]) -> App {
    let mut app = App::new();
    app.add_doc(Doc::new(skew_record(base), "a".into()));
    app.add_doc(Doc::new(skew_record(from), "b".into()));
    app.active = Some(1);
    app.docs[1].selection = which.iter().map(|&i| ChanKey::Analog(i)).collect();
    app.copy_channels_for_merge();
    app.active = Some(0);
    let d = &mut app.docs[0];
    d.selection.clear();
    d.main_cursor = (base.rate * 0.05) as usize;
    d.chans.iter_mut().take(3).for_each(|c| c.on_vector = true);
    app.paste_channels_for_merge();
    app.docs[0].computed.iter_mut().for_each(|c| c.on_vector = true);
    app
}

const PLAIN: Skewed = Skewed { n: 800, rate: 4000.0, skews: [0.0; 4], from: 0.0, jump: usize::MAX };

/// Where the vector diagram has the phasors they are where the waves are, whatever the skews: the record's own and the pasted
/// ones, before the merge and after it, at the record's rate and at a higher one. The record's file is not touched.
#[test]
fn a_pasted_channel_has_the_angle_of_its_wave() {
    let skews = |s: [f64; 4]| Skewed { skews: s, ..PLAIN };
    for (base, from) in [
        (skews([0.0, 200.0, 50.0, 0.0]), PLAIN),
        (PLAIN, skews([0.0, 200.0, 50.0, 0.0])),
        (skews([50.0, 0.0, 200.0, 0.0]), skews([0.0, 200.0, -75.0, 0.0])),
        (skews([0.0, 200.0, 50.0, 0.0]), Skewed { rate: 8000.0, n: 1600, ..skews([0.0, 100.0, 50.0, 0.0]) }),
        (Skewed { rate: 8000.0, n: 1600, ..skews([0.0, 100.0, 50.0, 0.0]) }, skews([0.0, 200.0, 50.0, 0.0])),
    ] {
        for corrected in [0, 1] {
            let what = format!("{:?} at {} Hz into {:?} at {} Hz, corrected {corrected}", from.skews, from.rate, base.skews, base.rate);
            let mut app = pasted(base, from, &[1, 2]);
            app.docs[0].osc.freq_sel = corrected;
            app.recompute_doc(0);
            let check = |app: &App, what: &str| {
                let r = app.vector_reading(PaneId::VECTOR).unwrap();
                assert_eq!(r.phasors.len(), 5, "{what}");
                let d = &app.docs[0];
                let t = d.osc.time[d.main_cursor];
                for (p, i) in r.phasors.iter().zip([0, 1, 2, 1, 2]) {
                    let off = (p.z / skew_phasor(i, t)).arg().to_degrees();
                    assert!(off.abs() < 0.03 && (p.z.norm() / skew_phasor(i, t).norm() - 1.0).abs() < 2e-3, "{what}: {} is {off}° off, {}", p.name, p.z.norm());
                }
            };
            check(&app, &what);
            app.merge_records();
            check(&app, &format!("{what}, merged"));
            let now: Vec<f64> = app.docs[0].osc.analog.iter().map(|c| c.skew).collect();
            assert_eq!(now, [&base.skews[..], &from.skews[1..3]].concat(), "{what}");
        }
    }
}

/// The clipboard has the skew that counts, and none where there is none or all channels have the same.
#[test]
fn the_clipboard_says_the_skew() {
    let clip = |s: [f64; 4]| {
        let mut d = Doc::new(skew_record(Skewed { skews: s, ..PLAIN }), "a".into());
        d.selection = (0..3).map(ChanKey::Analog).collect();
        let text = super::clip_record(&d).to_text();
        (text.contains("skew="), fvb_core::clipdata::ClipRecord::parse(&text).unwrap().channels.iter().map(|c| c.skew).collect::<Vec<_>>())
    };
    assert_eq!(clip([0.0, 62.5, -0.1, 0.0]), (true, vec![0.0, 62.5, -0.1]));
    assert_eq!(clip([0.0; 4]), (false, vec![0.0; 3]));
    assert_eq!(clip([62.5; 4]), (false, vec![0.0; 3]));
}

/// A record that begins 3 ms later is found to, by either method, from channels of any skew.
#[test]
fn the_merge_bar_counts_the_skew() {
    for (one, two) in [([0.0; 4], [0.0; 4]), ([200.0, 0.0, 0.0, 0.0], [0.0; 4]), ([0.0; 4], [200.0, 0.0, 0.0, 0.0]), ([200.0, 0.0, 0.0, 0.0], [50.0, 0.0, 0.0, 0.0])] {
        // The jump is at one and the same moment of the channel's own times: 0.1 s and 0.097 s, each later by its skew.
        let base = Skewed { skews: one, jump: 400, ..PLAIN };
        let from = Skewed { skews: two, from: 0.003, jump: 388, ..PLAIN };
        let mut app = pasted(base, from, &[0]);
        // A formula channel that is the wave is as much later as its channel.
        app.append_computed(&[("W".into(), "Ua*1".into())]).unwrap();
        let w = app.docs[0].computed.iter().position(|c| c.name == "W").unwrap();
        for (method, cursor, ch1) in [(2, 300, ChanKey::Analog(0)), (1, 400, ChanKey::Analog(0)), (2, 300, ChanKey::Computed(w)), (1, 400, ChanKey::Computed(w))] {
            app.docs[0].set_merge_offset(0.0);
            app.docs[0].main_cursor = cursor;
            let bar = app.merge.get_or_insert_with(MergeBar::default);
            (bar.method, bar.ch1, bar.ch2) = (method, Some(ch1), Some(0));
            app.synchronise();
            assert_eq!(app.merge.as_ref().unwrap().status, crate::i18n::tr(SyncMsg::Done.key()), "{one:?}, {two:?}, {ch1:?}, method {method}");
            let offset = app.docs[0].merge_offset;
            // (The jump falls on a sample of each channel, so at two moments, as far apart as the skews.)
            let want = if method == 1 { 0.003 + (one[0] - two[0]) * 1e-6 } else { 0.003 };
            assert!((offset - want).abs() < 1e-6, "{one:?}, {two:?}, {ch1:?}, method {method}: {offset} s");
        }
    }
}
