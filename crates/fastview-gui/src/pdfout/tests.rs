//! The PDF back end's tests: our output is parsed here with flate2 only (objects, inflated streams, the content
//! operators, the fonts' ToUnicode maps), so the claims are about the file and not about a viewer.

use super::*;
use crate::app::{App, Command};
use crate::printout::PageSetup;
use crate::scene::Target;
use std::collections::BTreeMap;

// ---- A small PDF reader ---------------------------------------------------------------------------------------------

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| char::from(c)).collect()
}

fn inflate(b: &[u8]) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(b).read_to_end(&mut out).expect("a flate stream");
    out
}

/// The number right after `key` in `dict` (`/Length 10`, `/Contents 12 0 R`).
fn number_after(dict: &str, key: &str) -> Option<f64> {
    let rest = dict[dict.find(key)? + key.len()..].trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// The text each page of a PDF shows, as a viewer extracts it (for other modules' tests).
pub(crate) fn page_texts(bytes: &[u8]) -> Vec<Vec<String>> {
    let pdf = Pdf::parse(bytes);
    pdf.pages().into_iter().map(|p| pdf.shown_text(p)).collect()
}

struct Pdf {
    /// Object number → (its dictionary text, its stream as stored).
    objs: BTreeMap<u32, (String, Vec<u8>)>,
}

impl Pdf {
    fn parse(b: &[u8]) -> Pdf {
        let mut objs = BTreeMap::new();
        let mut at = 0;
        while let Some(i) = find(&b[at..], b" 0 obj\n").map(|i| i + at) {
            let mut j = i;
            while j > 0 && b[j - 1].is_ascii_digit() {
                j -= 1;
            }
            let n: u32 = latin1(&b[j..i]).parse().expect("an object number");
            let body = i + 7;
            let end = find(&b[body..], b"\nendobj").map(|e| e + body).expect("endobj");
            let (dict, stream, next) = match find(&b[body..end], b"\nstream\n") {
                Some(s) => {
                    let dict = latin1(&b[body..body + s]);
                    let len = number_after(&dict, "/Length").expect("a stream's length") as usize;
                    let from = body + s + 8;
                    (dict, b[from..from + len].to_vec(), find(&b[from + len..], b"\nendobj").unwrap() + from + len)
                }
                None => (latin1(&b[body..end]), Vec::new(), end),
            };
            objs.insert(n, (dict, stream));
            at = next + 7;
        }
        Pdf { objs }
    }

    fn dict(&self, n: u32) -> &str {
        &self.objs[&n].0
    }

    /// The stream of object `n`, inflated when it is.
    fn stream(&self, n: u32) -> Vec<u8> {
        let (d, s) = &self.objs[&n];
        if d.contains("/FlateDecode") {
            inflate(s)
        } else {
            s.clone()
        }
    }

    fn reference(dict: &str, key: &str) -> Option<u32> {
        number_after(dict, key).map(|n| n as u32)
    }

    /// The pages' object numbers, in order.
    fn pages(&self) -> Vec<u32> {
        let (_, (d, _)) = self.objs.iter().find(|(_, (d, _))| d.contains("/Type/Pages")).expect("a page tree");
        let kids = &d[d.find("/Kids[").unwrap() + 6..];
        kids[..kids.find(']').unwrap()].split(" 0 R").filter_map(|t| t.trim().parse().ok()).collect()
    }

    fn content(&self, page: u32) -> Vec<u8> {
        match Self::reference(self.dict(page), "/Contents") {
            Some(c) => self.stream(c),
            None => Vec::new(),
        }
    }

    /// The page's font resources: name → font object.
    fn fonts(&self, page: u32) -> BTreeMap<String, u32> {
        let res = Self::reference(self.dict(page), "/Resources").map_or(self.dict(page), |r| self.dict(r));
        let Some(i) = res.find("/Font<<") else { return BTreeMap::new() };
        let list = &res[i + 7..];
        let list = &list[..list.find(">>").unwrap()];
        list.split('/').filter(|t| !t.is_empty()).filter_map(|t| t.split_once(' ').map(|(n, r)| (n.to_string(), r.trim_end_matches(" 0 R").trim().parse().unwrap()))).collect()
    }

    /// A font's ToUnicode: code → text.
    fn to_unicode(&self, font: u32) -> BTreeMap<u32, String> {
        let cmap = latin1(&self.stream(Self::reference(self.dict(font), "/ToUnicode").expect("a ToUnicode map")));
        let hex = |t: &str| u32::from_str_radix(t.trim_matches(['<', '>']), 16).unwrap();
        let text = |t: &str| {
            let t = t.trim_matches(['<', '>']);
            let units: Vec<u16> = (0..t.len()).step_by(4).map(|i| u16::from_str_radix(&t[i..i + 4], 16).unwrap()).collect();
            String::from_utf16(&units).unwrap()
        };
        let mut map = BTreeMap::new();
        let mut mode = "";
        for line in cmap.lines() {
            match line.trim() {
                l if l.ends_with("beginbfchar") => mode = "char",
                l if l.ends_with("beginbfrange") => mode = "range",
                l if l.starts_with("end") => mode = "",
                l if !mode.is_empty() => {
                    let t: Vec<&str> = l.split_whitespace().collect();
                    if mode == "char" && t.len() == 2 {
                        map.insert(hex(t[0]), text(t[1]));
                    } else if mode == "range" && t.len() == 3 {
                        let first = text(t[2]).chars().next().unwrap() as u32;
                        for (k, code) in (hex(t[0])..=hex(t[1])).enumerate() {
                            map.insert(code, char::from_u32(first + k as u32).unwrap().to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        map
    }

    /// The text each show operator of the page draws, as a viewer extracts it: the font's ToUnicode, and an
    /// `/ActualText` span in place of the glyphs it covers.
    fn shown_text(&self, page: u32) -> Vec<String> {
        let fonts = self.fonts(page);
        let maps: BTreeMap<String, BTreeMap<u32, String>> = fonts.iter().map(|(n, f)| (n.clone(), self.to_unicode(*f))).collect();
        let (mut out, mut font, mut actual, mut in_actual) = (Vec::new(), String::new(), None::<String>, false);
        let mut shown = String::new();
        let toks = tokens(&self.content(page));
        for (i, t) in toks.iter().enumerate() {
            match t {
                Tok::Name(n) if n == "ActualText" => {
                    if let Some(Tok::Str(s)) = toks.get(i + 1) {
                        // UTF-16BE with a byte order mark.
                        let units: Vec<u16> = s[2..].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                        actual = Some(String::from_utf16(&units).unwrap());
                    }
                }
                Tok::Op(o) if o == "BDC" => {
                    if let Some(a) = actual.take() {
                        out.push(a);
                        in_actual = true;
                    }
                }
                Tok::Op(o) if o == "EMC" => in_actual = false,
                Tok::Op(o) if o == "Tf" => {
                    if let Some(Tok::Name(n)) = toks.get(i.wrapping_sub(2)) {
                        font = n.clone();
                    }
                }
                Tok::Str(s) if !in_actual && !matches!(toks.get(i.wrapping_sub(1)), Some(Tok::Name(n)) if n == "ActualText") => {
                    for c in s.chunks(2) {
                        let code = u32::from(c[0]) << 8 | u32::from(c.get(1).copied().unwrap_or(0));
                        shown.push_str(maps[&font].get(&code).map_or("\u{fffd}", String::as_str));
                    }
                }
                Tok::Op(o) if o == "TJ" || o == "Tj" => out.push(std::mem::take(&mut shown)),
                _ => {}
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Num(f64),
    Str(Vec<u8>),
    Op(String),
}

fn tokens(s: &[u8]) -> Vec<Tok> {
    let delim = |c: u8| c.is_ascii_whitespace() || b"()<>[]/".contains(&c);
    let (mut out, mut i) = (Vec::new(), 0);
    while i < s.len() {
        match s[i] {
            c if c.is_ascii_whitespace() => i += 1,
            b'/' => {
                let j = (i + 1..s.len()).find(|&j| delim(s[j])).unwrap_or(s.len());
                out.push(Tok::Name(latin1(&s[i + 1..j])));
                i = j;
            }
            b'(' => {
                let (mut depth, mut j, mut v) = (1, i + 1, Vec::new());
                while depth > 0 {
                    match s[j] {
                        b'\\' => {
                            j += 1;
                            match s[j] {
                                b'n' => v.push(b'\n'),
                                b'r' => v.push(b'\r'),
                                b't' => v.push(b'\t'),
                                b'b' => v.push(8),
                                b'f' => v.push(12),
                                d if d.is_ascii_digit() => {
                                    let (mut n, mut k) = (0u32, 0);
                                    while k < 3 && s[j].is_ascii_digit() {
                                        n = n * 8 + u32::from(s[j] - b'0');
                                        j += 1;
                                        k += 1;
                                    }
                                    j -= 1;
                                    v.push(n as u8);
                                }
                                other => v.push(other),
                            }
                        }
                        b'(' => {
                            depth += 1;
                            v.push(b'(');
                        }
                        b')' => {
                            depth -= 1;
                            if depth > 0 {
                                v.push(b')');
                            }
                        }
                        c => v.push(c),
                    }
                    j += 1;
                }
                out.push(Tok::Str(v));
                i = j;
            }
            b'<' if !s[i..].starts_with(b"<<") => {
                let j = (i..s.len()).find(|&j| s[j] == b'>').unwrap();
                let digits: Vec<u8> = s[i + 1..j].iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
                out.push(Tok::Str(digits.chunks(2).map(|h| u8::from_str_radix(&latin1(h), 16).unwrap()).collect()));
                i = j + 1;
            }
            b'<' | b'>' | b'[' | b']' => i += if s[i..].starts_with(b"<<") || s[i..].starts_with(b">>") { 2 } else { 1 },
            _ => {
                let j = (i..s.len()).find(|&j| delim(s[j])).unwrap_or(s.len());
                let t = latin1(&s[i..j]);
                out.push(t.parse().map_or(Tok::Op(t), Tok::Num));
                i = j;
            }
        }
    }
    out
}

fn ops(content: &[u8]) -> Vec<String> {
    tokens(content).into_iter().filter_map(|t| if let Tok::Op(o) = t { Some(o) } else { None }).collect()
}

/// The numbers before each `op`.
fn operands(content: &[u8], op: &str) -> Vec<Vec<f64>> {
    let toks = tokens(content);
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if *t == Tok::Op(op.into()) {
            let mut v: Vec<f64> = toks[..i].iter().rev().map_while(|t| if let Tok::Num(n) = t { Some(*n) } else { None }).collect();
            v.reverse();
            out.push(v);
        }
    }
    out
}

/// The boxes (xmin, ymin, xmax, ymax in the page's own space, y up) of the paths the fill operators paint, through the
/// transforms in force (the corner points of `re`, `m`, `l` and `c`).
fn boxes(content: &[u8]) -> Vec<[f64; 4]> {
    type M = [f64; 6];
    let mul = |a: M, b: M| -> M { [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]] };
    let toks = tokens(content);
    let (mut ctm, mut stack, mut out): (M, Vec<M>, Vec<[f64; 4]>) = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], Vec::new(), Vec::new());
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let Tok::Op(o) = t else { continue };
        let mut args: Vec<f64> = toks[..i].iter().rev().map_while(|t| if let Tok::Num(n) = t { Some(*n) } else { None }).collect();
        args.reverse();
        let at = |x: f64, y: f64| (ctm[0] * x + ctm[2] * y + ctm[4], ctm[1] * x + ctm[3] * y + ctm[5]);
        match o.as_str() {
            "q" => stack.push(ctm),
            "Q" => ctm = stack.pop().unwrap(),
            "cm" => ctm = mul([args[0], args[1], args[2], args[3], args[4], args[5]], ctm),
            "m" | "l" => pts.push(at(args[0], args[1])),
            "c" => pts.extend([at(args[0], args[1]), at(args[2], args[3]), at(args[4], args[5])]),
            "re" => pts.extend([at(args[0], args[1]), at(args[0] + args[2], args[1] + args[3])]),
            "f" | "f*" | "B" | "B*" => {
                let lo = |f: fn(&(f64, f64)) -> f64| pts.iter().map(f).fold(f64::MAX, f64::min);
                let hi = |f: fn(&(f64, f64)) -> f64| pts.iter().map(f).fold(f64::MIN, f64::max);
                out.push([lo(|q| q.0), lo(|q| q.1), hi(|q| q.0), hi(|q| q.1)]);
                pts.clear();
            }
            "S" | "s" | "n" | "b" | "b*" => pts.clear(),
            _ => {}
        }
    }
    out
}

/// The box of the first fill of a one-page document (for the placement tests of other modules).
pub(crate) fn first_fill_box(pdf: &[u8]) -> [f64; 4] {
    let pdf = Pdf::parse(pdf);
    boxes(&pdf.content(pdf.pages()[0]))[0]
}

// ---- Fixtures --------------------------------------------------------------------------------------------------------

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba8 {
    Rgba8 { r, g, b, a }
}

fn px(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

fn a4(dpi: f32) -> Device {
    Device::sheet(&PageSetup::default(), dpi)
}

/// A blank scene with the app's fonts, for a page drawn by hand.
fn blank(dev: &Device) -> Scene {
    let mut scene = Scene::white(dev.w, dev.h, dev.dpi);
    scene.fonts = crate::scene::font_bytes(&crate::app_fonts());
    scene
}

/// The one page drawn by `draw`, parsed.
fn one_page(dev: &Device, draw: impl FnOnce(&mut PdfSink)) -> (Pdf, Vec<u8>) {
    let mut w = Writer::new(dev);
    let scene = blank(dev);
    w.draw_page(&scene, draw);
    let bytes = w.finish().unwrap();
    let pdf = Pdf::parse(&bytes);
    let content = pdf.content(pdf.pages()[0]);
    (pdf, content)
}

fn inter() -> FaceKey {
    FaceKey { name: "inter".into(), index: 0 }
}

/// A run in Inter at 12 px an em: each char's glyph from the cmap (`stand_for` overrides the glyph of chosen chars,
/// as the walker does for a tab or a missing char), advances of the font's own width plus a little.
fn run(scene: &Scene, text: &str, angle: f32, stand_for: &[(char, char)]) -> GlyphRun {
    let key = inter();
    let face = ttf_parser::Face::parse(&scene.fonts.bytes[&key], 0).unwrap();
    let em = 12.0;
    let k = em / f32::from(face.units_per_em());
    let (mut x, mut ids, mut xs) = (20.0, Vec::new(), Vec::new());
    for c in text.chars() {
        let from = stand_for.iter().find(|(a, _)| *a == c).map_or(c, |(_, b)| *b);
        let g = face.glyph_index(from).unwrap_or(ttf_parser::GlyphId(0));
        ids.push(g.0);
        xs.push(x);
        x += f32::from(face.glyph_hor_advance(g).unwrap_or(0)) * k + 0.37;
    }
    GlyphRun { face: key, em, color: rgba(10, 20, 30, 255), origin: px(20.0, 60.0), angle, pivot: px(20.0, 40.0), glyph_ids: ids, x: xs, text: text.to_string() }
}

// ---- The tests ------------------------------------------------------------------------------------------------------

/// A two-page job of a synthetic record: vector pages (no image of any kind), the header's Cyrillic extracts exactly
/// as drawn, the fonts are embedded as subsets, and the sheet is A4 in points.
#[test]
fn a_two_page_job_is_vector_pages_whose_text_extracts() {
    let defs = crate::app_fonts();
    let mut app = App::new();
    app.dispatch(Command::Demo);
    app.docs[0].print_ticks = [true, false, false, true, false];
    let setup = PageSetup::default();
    let dev = Device::sheet(&setup, 300.0);
    let job = app.print_job(0, dev, setup);
    assert!(job.pages.len() >= 2, "an oscillogram page and a diagram page");
    let mut w = Writer::new(&dev);
    for i in 0..2 {
        w.page(&app.page_scene(&defs, &job, i, false, Target::Vector));
    }
    assert_eq!(w.pages(), 2);
    let bytes = w.finish().unwrap();
    let pdf = Pdf::parse(&bytes);
    let pages = pdf.pages();
    assert_eq!(pages.len(), 2);
    assert!(!pdf.objs.values().any(|(d, _)| d.contains("/Subtype/Image")), "no image XObject on a plain page");
    for &p in &pages {
        assert!(!ops(&pdf.content(p)).iter().any(|o| o == "Do"), "nothing placed as an XObject");
        let d = pdf.dict(p);
        let media = &d[d.find("/MediaBox[").unwrap() + 10..];
        let m: Vec<f64> = media[..media.find(']').unwrap()].split_whitespace().map(|v| v.parse().unwrap()).collect();
        assert!((m[2] - 595.2756).abs() < 0.01 && (m[3] - 841.89).abs() < 0.01 && m[0] == 0.0 && m[1] == 0.0, "A4 in points: {m:?}");
    }
    // The text: Cyrillic as the header spells it.
    let text: String = pdf.shown_text(pages[0]).concat();
    for words in ["Назва осцилограми", "Початок запису", crate::printout::report_line().as_str(), "CASTOR"] {
        assert!(text.contains(words), "{words:?} in {}", crate::banned_words::masked(&text));
    }
    crate::banned_words::assert_guard_alive();
    let found = crate::banned_words::banned_word_in(&text);
    assert_eq!(found, None, "no name the project no longer uses: banned word {found:?} in {}", crate::banned_words::masked(&text));
    // Fonts: embedded, subset (a tag before the name, a fraction of Inter's size).
    let faces: Vec<u32> = pdf.objs.iter().filter(|(_, (d, _))| d.contains("/FontFile2")).map(|(n, _)| *n).collect();
    assert!(!faces.is_empty());
    for n in faces {
        let name = pdf.dict(n);
        assert!(name.contains('+') && name.contains("/FontName/"), "a subset tag: {name}");
        let file = Pdf::reference(name, "/FontFile2").unwrap();
        assert!(pdf.stream(file).len() < crate::INTER.len() / 4, "{} bytes of {}", pdf.stream(file).len(), crate::INTER.len());
    }
}

/// The printable area sits on the sheet at the device's offset, device px becoming points by 72 / dpi, y going down
/// from the sheet's top.
#[test]
fn the_page_is_placed_by_the_devices_offset_and_resolution() {
    let setup = PageSetup::default();
    let dev = Device::printable(setup.oriented((210.0, 297.0)), [6.35, 12.7, 6.45, 12.0], 300.0);
    assert!(dev.offset.0 > 0 && dev.offset.1 > 0);
    let (_, content) = one_page(&dev, |s| s.fill_rect(Rect::from_min_max(px(100.0, 200.0), px(300.0, 260.0)), rgba(0, 0, 0, 255)));
    let k = 72.0 / 300.0;
    let sheet_h = 297.0 / 25.4 * 72.0;
    let got = boxes(&content)[0];
    let want = [(dev.offset.0 as f64 + 100.0) * k, sheet_h - (dev.offset.1 as f64 + 260.0) * k, (dev.offset.0 as f64 + 300.0) * k, sheet_h - (dev.offset.1 as f64 + 200.0) * k];
    assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.02), "{got:?} against {want:?}");
}

/// A translucent fill keeps its alpha, an even-odd region is filled even-odd, a clip is a clip path and is replaced
/// (not stacked) by the next, strokes are centred with round joins and butt caps, and the stack balances.
#[test]
fn alpha_even_odd_clips_and_strokes() {
    let dev = a4(150.0);
    let outer: Vec<Pos2> = vec![px(10.0, 10.0), px(110.0, 12.0), px(108.0, 99.0), px(12.0, 101.0)];
    let hole: Vec<Pos2> = vec![px(40.0, 40.0), px(70.0, 41.0), px(69.0, 70.0), px(41.0, 69.0)];
    let (pdf, content) = one_page(&dev, |s| {
        s.clip(Some(Rect::from_min_max(px(5.0, 5.0), px(400.0, 300.0))));
        s.fill_rect(Rect::from_min_max(px(20.0, 20.0), px(100.0, 100.0)), rgba(12, 130, 240, 77));
        s.fill_poly(&[outer, hole], true, rgba(200, 30, 40, 255));
        s.clip(Some(Rect::from_min_max(px(50.0, 50.0), px(90.0, 90.0))));
        s.stroke(&[px(0.0, 0.0), px(80.0, 20.0), px(10.0, 30.0)], false, 1.7, rgba(0, 0, 0, 255), None);
        s.clip(None);
        s.stroke(&[px(1.0, 1.0), px(50.0, 2.0), px(30.0, 40.0)], true, 2.5, rgba(0, 0, 0, 255), Some((3.0, 2.0)));
    });
    let o = ops(&content);
    let count = |op: &str| o.iter().filter(|x| *x == op).count();
    assert_eq!(count("f*"), 1, "the region is filled even-odd: {o:?}");
    assert_eq!(count("W"), 2, "two clips, the second replacing the first");
    assert_eq!(count("q"), count("Q"), "the graphics stack balances");
    // Stroke width, round join (1 j), butt cap (0 J), and the dash.
    assert!(operands(&content, "w").iter().any(|a| (a[0] - 1.7).abs() < 1e-3));
    assert!(count("j") >= 1 && operands(&content, "j").iter().all(|a| a[0] == 1.0), "round joins");
    assert!(operands(&content, "J").iter().all(|a| a[0] == 0.0), "butt caps");
    assert!(count("d") >= 1 && tokens(&content).contains(&Tok::Num(3.0)), "the dash pattern: {o:?}");
    // The translucent fill's constant alpha, in an ExtGState.
    let alphas: Vec<f64> = pdf.objs.values().filter_map(|(d, _)| number_after(d, "/ca")).collect();
    assert!(alphas.iter().any(|a| (a - 77.0 / 255.0).abs() < 1e-3), "{alphas:?}");
}

/// A clip with nothing inside it draws nothing, and the next clip draws again.
#[test]
fn an_empty_clip_hides_what_follows() {
    let dev = a4(100.0);
    let hidden_run = run(&blank(&dev), "Скрыто", 0.0, &[]);
    let (_, content) = one_page(&dev, |s| {
        s.clip(Some(Rect::from_min_max(px(10.0, 10.0), px(10.0, 50.0))));
        s.fill_rect(Rect::from_min_max(px(0.0, 0.0), px(90.0, 90.0)), rgba(1, 2, 3, 255));
        s.stroke(&[px(0.0, 0.0), px(9.0, 9.0)], false, 1.0, rgba(1, 2, 3, 255), None);
        s.glyph_run(&hidden_run);
        s.image(Rect::from_min_max(px(10.0, 20.0), px(50.0, 60.0)), 1, 1, &[1, 2, 3, 255]);
        s.clip(None);
        s.fill_rect(Rect::from_min_max(px(0.0, 0.0), px(9.0, 9.0)), rgba(1, 2, 3, 255));
    });
    assert_eq!(boxes(&content).len(), 1, "only the unclipped fill");
    let o = ops(&content);
    assert!(!o.iter().any(|o| o == "S" || o == "TJ" || o == "Tj" || o == "Do"), "no stroke, text or image inside the empty clip: {o:?}");
}

/// Text: every run's text extracts exactly — Cyrillic, glyphs that stand for different text (the space glyph for a
/// tab and a thin space), a replacement glyph for a char no face has, a char outside the BMP — and a turned run is
/// turned by a clockwise rotation about its pivot.
#[test]
fn every_runs_text_extracts_exactly() {
    let dev = a4(150.0);
    let scene = blank(&dev);
    let thin = '\u{2009}';
    let runs = [
        run(&scene, "Частота, Гц: Ua, кВ", 0.0, &[]),
        run(&scene, "a b\tc d", 0.0, &[('\t', ' ')]),
        run(&scene, &format!("x{thin}y z"), 0.0, &[(thin, ' ')]),
        run(&scene, "a\u{6f22}b", 0.0, &[('\u{6f22}', '?')]),
        run(&scene, "p\u{1d538}q", 0.0, &[('\u{1d538}', '?')]),
        run(&scene, "Поворот", std::f32::consts::FRAC_PI_2, &[]),
    ];
    let (pdf, content) = one_page(&dev, |s| {
        for r in &runs {
            s.glyph_run(r);
        }
    });
    let got = pdf.shown_text(pdf.pages()[0]);
    let all = got.concat();
    for r in &runs {
        assert!(all.contains(&r.text), "{:?} not extracted from {got:?}", r.text);
    }
    assert!(!all.contains('\u{fffd}'), "a glyph without a mapping: {got:?}");
    // The turned run: its matrix takes the text's x axis down the page (clockwise a quarter turn), at the page's scale,
    // and keeps the pivot (20, 40) where the page transform puts it: (20, 40) px at 150 dpi is (9.6, sheet_h - 19.2) pt.
    let cms = operands(&content, "cm");
    let k = 72.0 / 150.0;
    let sheet_h = 297.0 / 25.4 * 72.0;
    let turned = |m: &&Vec<f64>| m[0].abs() < 1e-4 && (m[1] + k).abs() < 1e-4 && (m[2] + k).abs() < 1e-4 && m[3].abs() < 1e-4;
    let m = cms.iter().find(turned).unwrap_or_else(|| panic!("{cms:?}"));
    let pivot = (m[0] * 20.0 + m[2] * 40.0 + m[4], m[1] * 20.0 + m[3] * 40.0 + m[5]);
    assert!((pivot.0 - 9.6).abs() < 0.01 && (pivot.1 - (sheet_h - 19.2)).abs() < 0.01, "the pivot stays put: {pivot:?} from {m:?}");
    // Advances are ours: a TJ carries the adjustments between the font's widths and ours.
    assert!(ops(&content).iter().any(|o| o == "TJ"));
}

/// An image is an image XObject at its rectangle; a gradient is an axial shading.
#[test]
fn an_image_and_a_gradient_are_drawn() {
    let dev = a4(100.0);
    let pixels: Vec<u8> = (0..16).map(|i| (i * 16) as u8).collect();
    let (pdf, content) = one_page(&dev, |s| {
        s.image(Rect::from_min_max(px(10.0, 20.0), px(50.0, 60.0)), 2, 2, &pixels);
        s.gradient_rect(Rect::from_min_max(px(0.0, 0.0), px(40.0, 30.0)), rgba(255, 0, 0, 255), rgba(0, 0, 255, 255), true);
        s.gradient_tri([px(0.0, 0.0), px(50.0, 0.0), px(0.0, 50.0)], [rgba(0, 0, 0, 255), rgba(0, 0, 0, 0), rgba(0, 0, 0, 255)]);
    });
    assert!(pdf.objs.values().any(|(d, _)| d.contains("/Subtype/Image")), "the image");
    assert!(ops(&content).iter().any(|o| o == "Do"));
    assert!(pdf.objs.values().any(|(d, _)| d.contains("/ShadingType 2")), "an axial shading");
}

/// A fade-out does not darken half way, and two colours of different alpha blend premultiplied.
#[test]
fn gradient_stops_interpolate_premultiplied() {
    let red = rgba(255, 0, 0, 255);
    let fade = gradient_stops(&[(0.0, red), (1.0, rgba(0, 0, 0, 0))]);
    assert_eq!(fade.len(), 2);
    let e = |s: &Stop| format!("{:?}", s.color);
    assert_eq!(e(&fade[0]), e(&fade[1]), "the transparent end takes the red");
    assert_eq!(fade[1].opacity, NormalizedF32::ZERO);
    let mixed = gradient_stops(&[(0.0, red), (1.0, rgba(0, 0, 255, 128))]);
    assert_eq!(mixed.len(), FADE_STEPS + 1);
    // Half way: alpha 191.5, red 255 × 255 × ½ / 191.5 = 170, blue 255 × 128 × ½ / 191.5 = 85.
    let mid = &mixed[FADE_STEPS / 2];
    assert_eq!(format!("{:?}", mid.color), format!("{:?}", krilla::color::Color::from(rgb::Color::new(170, 0, 85))));
    assert!((mid.opacity.get() - 191.5 / 255.0).abs() < 0.01);
}

/// A document with no page is one empty sheet.
#[test]
fn an_empty_document_is_one_empty_sheet() {
    let bytes = Writer::new(&a4(150.0)).finish().unwrap();
    let pdf = Pdf::parse(&bytes);
    assert_eq!(pdf.pages().len(), 1);
    assert!(ops(&pdf.content(pdf.pages()[0])).is_empty());
}
