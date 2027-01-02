//! «Параметри файлу»: what the record says of its clock (#468), and the correction where there is none (#681).

use super::*;
use crate::app::Doc;
use fvb_core::comtrade::parse;

/// A record with a frequency channel; `lines`: its rate sections; `tail`: what follows the data-file type.
fn record(rev: &str, lines: &[(u32, usize)], tail: &str) -> Doc {
    let n = lines.last().unwrap().1;
    let rates: String = lines.iter().map(|(r, e)| format!("{r},{e}\n")).collect();
    let cfg = format!("S,D,{rev}\n2,2A,0D\n1,U,,,V,1,0,0,-99999,99999,1,1,S\n2,F,,,Hz,1,0,0,-99999,99999,1,1,S\n50\n{}\n{rates}01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n{tail}", lines.len());
    let dat: String = (0..n).map(|k| format!("{},{},{},50\n", k + 1, k * 1000, k % 20)).collect();
    Doc::new(parse(&cfg, dat.as_bytes()).unwrap(), "rec".into())
}

fn opened(d: Doc) -> Win {
    let mut app = App::new();
    app.add_doc(d);
    let mut w = Win::over(app);
    w.idle(2);
    w.app.dispatch(app::Command::FileParams);
    w.idle(4);
    w
}

/// The texts drawn, each with its place.
fn texts(w: &mut Win) -> Vec<(Rect, String)> {
    let text = |s: egui::epaint::ClippedShape| if let egui::Shape::Text(t) = s.shape { Some((t.visual_bounding_rect(), t.galley.text().to_string())) } else { None };
    w.shapes().into_iter().filter_map(text).collect()
}

/// The value beside the label with the key `label`; the labels one under another.
fn value(all: &[(Rect, String)], label: &str) -> Option<String> {
    let label = i18n::tr(label);
    let at = all.iter().find(|t| t.1 == label)?.0;
    all.iter().filter(|t| t.0.left() >= at.right() && (t.0.center().y - at.center().y).abs() < 6.0).min_by(|a, b| a.0.left().total_cmp(&b.0.left())).map(|t| t.1.clone())
}

#[test]
fn the_time_quality_and_the_leap_second_are_said() {
    let rates = [(1000, 100)];
    for (codes, quality, leap) in [
        ("0,0", Some("Годинник синхронізовано"), Some("Не було")),
        ("1,1", Some("Годинник не синхронізовано, похибка до 1 нс"), Some("Додано в цьому записі")),
        ("3,2", Some("Годинник не синхронізовано, похибка до 100 нс"), Some("Вилучено в цьому записі")),
        ("4,3", Some("Годинник не синхронізовано, похибка до 1 мкс"), Some("Джерело часу про неї не повідомляє")),
        ("8,0", Some("Годинник не синхронізовано, похибка до 10 мс"), Some("Не було")),
        ("a,", Some("Годинник не синхронізовано, похибка до 1 с"), None),
        ("B,7", Some("Годинник не синхронізовано, похибка до 10 с"), Some("7")),
        ("F,3", Some("Годинник несправний, час недостовірний"), Some("Джерело часу про неї не повідомляє")),
        // What the standard does not say is shown as it is.
        ("C, x ", Some("C"), Some("x")),
        (",1", None, Some("Додано в цьому записі")),
        (",", None, None),
        ("", None, None),
    ] {
        let mut w = opened(record("2013", &rates, &format!("1\n0,0\n{codes}\n")));
        let all = texts(&mut w);
        assert_eq!((value(&all, "fileparams-time-quality").as_deref(), value(&all, "fileparams-leap-second").as_deref()), (quality, leap), "{codes:?}");
        // The rest is there, every row at a place of its own, the button under them.
        let rows = ["fileparams-start", "fileparams-trigger", "fileparams-time-quality", "fileparams-leap-second", "fileparams-duration", "fileparams-encoding", "btn-close"];
        let tops: Vec<f32> = rows.iter().filter_map(|k| all.iter().find(|t| t.1 == i18n::tr(k)).map(|t| t.0.center().y)).collect();
        assert_eq!(tops.len(), 5 + usize::from(quality.is_some()) + usize::from(leap.is_some()), "{codes:?}");
        assert!(tops.windows(2).all(|w| w[1] - w[0] > 15.0), "{codes:?}: {tops:?}");
    }
    // An older revision says nothing of its clock.
    let mut w = opened(record("1999", &rates, "1\n0,0\n0,0\n"));
    let all = texts(&mut w);
    assert!(value(&all, "fileparams-start").is_some() && value(&all, "fileparams-time-quality").is_none() && value(&all, "fileparams-leap-second").is_none());
    // In English.
    let _own = i18n::isolate();
    assert!(i18n::set_language("en"));
    let mut w = opened(record("2013", &rates, "1\n0,0\n5,2\n"));
    let all = texts(&mut w);
    assert_eq!((value(&all, "fileparams-time-quality").as_deref(), value(&all, "fileparams-leap-second").as_deref()), (Some("Clock not synchronised, error up to 10 µs"), Some("Deleted in this record")));
}

/// A record of several rates has no frequency correction: its list is off, says that none is made and why, and what is stored
/// stays. With one rate all is as it was.
#[test]
fn the_correction_is_off_for_several_rates() {
    for (lines, on) in [(vec![(1000, 100)], true), (vec![(1000, 100), (2000, 200)], false)] {
        let mut w = opened(record("2013", &lines, "1\n0,0\n0,0\n"));
        assert_eq!(w.app.docs[0].osc.freq_sel, 1, "chosen by the open, as in an older file");
        let combo = w.ctx.read_response(egui::Id::new("fv_corr")).expect("the list").rect;
        let shown = |w: &mut Win| texts(w).into_iter().filter(|t| combo.contains(t.0.center())).map(|t| t.1).collect::<Vec<_>>();
        let none = i18n::tr("fileparams-no-correction");
        assert_eq!(shown(&mut w), [if on { "F".to_string() } else { none.clone() }]);
        let why = i18n::tr("fileparams-correction-rates");
        let said = |w: &mut Win| texts(w).iter().any(|t| t.1 == why);
        assert!(!said(&mut w));
        w.run(vec![egui::Event::PointerMoved(combo.center())]);
        w.idle(60);
        assert_eq!(said(&mut w), !on, "{lines:?}: the tip");
        // A click opens it, or nothing. (A lane is called F, too.)
        let count = |w: &mut Win| { let all = texts(w); (all.iter().filter(|t| t.1 == none).count(), all.iter().filter(|t| t.1 == "F").count()) };
        let closed = count(&mut w);
        w.press(egui::PointerButton::Primary, combo.center(), combo.center());
        assert_eq!(count(&mut w), if on { (closed.0 + 1, closed.1 + 1) } else { closed }, "{lines:?}");
        w.key(egui::Key::Enter);
        w.idle(2);
        if on {
            w.key(egui::Key::Enter);
            w.idle(2);
        }
        assert!(!w.app.slots.show_file_params);
        assert_eq!((w.app.docs[0].osc.freq_sel, w.app.docs[0].set.modified), (1, false), "{lines:?}: what is stored stays");
    }
}

/// The skews of the channels, where there are some: from the least to the largest, and what of them does not count, and why.
#[test]
fn the_skew_of_the_channels_is_said() {
    let doc = |skews: &[f64]| {
        let mut cfg = format!("S,D,1999\n{0},{0}A,0D\n", skews.len());
        for (i, s) in skews.iter().enumerate() {
            cfg += &format!("{},U{i},,,V,1,0,{s},-99999,99999,1,1,S\n", i + 1);
        }
        cfg += "50\n1\n1000,100\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n";
        let dat: String = (0..100).map(|k| format!("{},{}{}\n", k + 1, k * 1000, ",5".repeat(skews.len()))).collect();
        Doc::new(parse(&cfg, dat.as_bytes()).unwrap(), "rec".into())
    };
    let say = |skews: &[f64]| value(&texts(&mut opened(doc(skews))), "fileparams-skew");
    for (skews, uk, en) in [
        (&[0.0, 0.0][..], None, None),
        (&[0.0, 200.0, 500.0], Some("0–500 мкс"), Some("0–500 µs")),
        (&[-40.5, 200.0], Some("від −40.5 до 200 мкс"), Some("from −40.5 to 200 µs")),
        (&[125.0, 125.0], Some("125 мкс у всіх каналах, кутів не змінює"), Some("125 µs in all channels, no angle changes")),
        (&[0.0, 50.0, 2e6, 1e300], Some("0–50 мкс; не враховано: 2 (понад період мережі)"), Some("0–50 µs; not counted: 2 (over a network period)")),
        (&[0.0, 2e6], Some("не враховано: 1 (понад період мережі)"), Some("not counted: 1 (over a network period)")),
    ] {
        assert_eq!(say(skews).as_deref(), uk, "{skews:?}");
        let _own = i18n::isolate();
        assert!(i18n::set_language("en"));
        assert_eq!(say(skews).as_deref(), en, "{skews:?}");
    }
    // With the rows of the clock each has its place, and the longest text ends within the window.
    let mut d = doc(&[-1234.567, 50.0, 2e6]);
    (d.osc.stamps.tmq_code, d.osc.stamps.leapsec) = ("5".into(), "3".into());
    let mut w = opened(d);
    let all = texts(&mut w);
    let rows = ["fileparams-trigger", "fileparams-time-quality", "fileparams-leap-second", "fileparams-skew", "fileparams-duration", "fileparams-encoding", "btn-close"];
    let at = |k: &str| all.iter().find(|t| t.1 == i18n::tr(k)).unwrap_or_else(|| panic!("{k}")).0;
    assert!(rows.windows(2).all(|w| at(w[1]).center().y - at(w[0]).center().y > 15.0));
    let long = all.iter().find(|t| t.1.contains("не враховано")).unwrap();
    // (The values have 216 dialog units, 324 px.)
    assert!(long.0.width() <= 324.0, "{long:?}");
}
