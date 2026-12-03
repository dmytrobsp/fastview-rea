//! TEMPORARY probe for #335 (never committed): print through ID2D1PrintControl to a named printer, output to a file.
use crate::app::App;
use crate::d2d::D2d;
use crate::printout::printmath;
use crate::scene::Scene;
use crate::vector::{walk, GlyphRun, Rgba8, Sink};
use eframe::egui::{Pos2, Rect, Vec2};
use windows::core::HSTRING;
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F;
use windows::Win32::Storage::Xps::Printing::{IPrintDocumentPackageTarget, IPrintDocumentPackageTargetFactory, PrintDocumentPackageTargetFactory};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IStream, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
}

fn target(printer: &str, out: &str) -> IPrintDocumentPackageTarget {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let f: IPrintDocumentPackageTargetFactory = CoCreateInstance(&PrintDocumentPackageTargetFactory, None, CLSCTX_INPROC_SERVER).unwrap();
        let stream: Option<IStream> = if out.is_empty() {
            None
        } else {
            let w: Vec<u16> = out.encode_utf16().chain(Some(0)).collect();
            let mut raw = std::ptr::null_mut();
            // STGM_CREATE | STGM_WRITE | STGM_SHARE_DENY_WRITE
            let hr = windows_sys::Win32::UI::Shell::SHCreateStreamOnFileEx(w.as_ptr(), 0x1000 | 0x1 | 0x20, 0x80, 1, std::ptr::null_mut(), &mut raw);
            assert_eq!(hr, 0, "stream");
            Some(<IStream as windows::core::Interface>::from_raw(raw as _))
        };
        let ticket: Option<IStream> = std::env::var("FV_TICKET").ok().map(|t| {
            let w: Vec<u16> = t.encode_utf16().chain(Some(0)).collect();
            let mut raw = std::ptr::null_mut();
            let hr = windows_sys::Win32::UI::Shell::SHCreateStreamOnFileEx(w.as_ptr(), 0x20, 0x80, 0, std::ptr::null_mut(), &mut raw);
            assert_eq!(hr, 0, "ticket");
            <IStream as windows::core::Interface>::from_raw(raw as _)
        });
        f.CreateDocumentPackageTargetForPrintJob(&HSTRING::from(printer), &HSTRING::from("probe335"), stream.as_ref(), ticket.as_ref()).unwrap()
    }
}

struct Stats(Vec<(usize, f32, Rect)>);
impl Sink for Stats {
    fn clip(&mut self, _: Option<Rect>) {}
    fn fill_rect(&mut self, _: Rect, _: Rgba8) {}
    fn fill_poly(&mut self, _: &[Vec<Pos2>], _: bool, _: Rgba8) {}
    fn stroke(&mut self, pts: &[Pos2], _: bool, width: f32, _: Rgba8, _: Option<(f32, f32)>) {
        self.0.push((pts.len(), width, Rect::from_points(pts)));
    }
    fn ellipse(&mut self, _: Pos2, _: Vec2, _: Option<Rgba8>, _: Option<(f32, Rgba8)>) {}
    fn bezier(&mut self, _: &[Pos2], _: bool, _: Option<Rgba8>, _: Option<(f32, Rgba8)>) {}
    fn gradient_rect(&mut self, _: Rect, _: Rgba8, _: Rgba8, _: bool) {}
    fn gradient_tri(&mut self, _: [Pos2; 3], _: [Rgba8; 3]) {}
    fn glyph_run(&mut self, _: &GlyphRun) {}
    fn image(&mut self, _: Rect, _: usize, _: usize, _: &[u8]) {}
}

fn device() -> (crate::printout::Device, D2D_SIZE_F) {
    let (w, h) = (793.7f32, 1122.52f32);
    let land = env("FV_LAND", "0") == "1";
    let (w, h) = if land { (h, w) } else { (w, h) };
    let whole = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
    (printmath::ticket_device((w, h), whole, 600), D2D_SIZE_F { width: w, height: h })
}

/// FV_RECORD=<cfg> FV_PRINTER=<name> FV_OUT=<file> FV_PAGES=0,1,2 FV_PROBE=<variant>
#[test]
#[ignore]
fn probe_real() {
    let rec = env("FV_RECORD", "");
    let mut app = App::new();
    app.persist = false;
    app.load_comtrade_path(std::path::Path::new(&rec));
    while !app.loading.is_empty() {
        app.poll_loading();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let serial = app.docs[0].serial;
    if let Ok(x) = std::env::var("FV_XSCALE") {
        app.docs[0].xscale = x.parse().ok();
        app.docs[0].first = 0;
    }
    let (dev, sheet) = device();
    let job = app.window_job(serial, dev, crate::printout::PageSetup::default().margins, [true, false, false, false, false]).unwrap();
    let pages: Vec<usize> = env("FV_PAGES", "0").split(',').filter_map(|s| s.parse().ok()).collect();
    eprintln!("job pages {}", job.pages.len());
    let place = printmath::placement(&dev);
    let mut d = D2d::new().unwrap();
    let t0 = std::time::Instant::now();
    let tgt = target(&env("FV_PRINTER", "Microsoft Print to PDF"), &env("FV_OUT", ""));
    let pc = d.print_control(&tgt).unwrap();
    for &i in &pages {
        let scene = app.window_scene(serial, &job, i).unwrap();
        if env("FV_STATS", "0") == "1" {
            let mut st = Stats(Vec::new());
            walk(&scene, &mut st);
            let mut big: Vec<_> = st.0.iter().filter(|s| s.0 > 20).collect();
            big.sort_by_key(|s| std::cmp::Reverse(s.0));
            eprintln!("page {i}: {} strokes, {} with >20 pts; dpi {} size {:?}", st.0.len(), big.len(), scene.dpi, scene.size);
            for s in big.iter().take(12) {
                eprintln!("  n={} w={} {:?}", s.0, s.1, s.2);
            }
        }
        let list = d.page_list(&scene, place).unwrap();
        unsafe { pc.AddPage(&list, sheet, None, None, None).unwrap() };
    }
    unsafe { pc.Close().unwrap() };
    eprintln!("made in {:?}", t0.elapsed());
}

/// Synthetic lanes: FV_SYN="k=780,per=60,amp=150,w=6.25,lanes=7,x0=400,x1=4500"
#[test]
#[ignore]
fn probe_synth() {
    let syn = env("FV_SYN", "").replace(';', ",");
    let g = |k: &str, d: f32| -> f32 {
        syn.split(',').find_map(|kv| kv.strip_prefix(&format!("{k}=")).and_then(|v| v.parse().ok())).unwrap_or(d)
    };
    let (dev, sheet) = device();
    let place = printmath::placement(&dev);
    let scene = Scene::white(dev.w, dev.h, dev.dpi);
    let mut d = D2d::new().unwrap();
    let tgt = target(&env("FV_PRINTER", "Microsoft Print to PDF"), &env("FV_OUT", ""));
    let pc = d.print_control(&tgt).unwrap();
    let (k, per, amp, w, lanes, x0, x1, gap) = (g("k", 780.0) as usize, g("per", 30.0), g("amp", 150.0), g("w", 6.25), g("lanes", 7.0) as usize, g("x0", 400.0), g("x1", 4500.0), g("gap", 700.0));
    let pages = g("pages", 1.0) as usize;
    for _ in 0..pages {
        let list = d
            .record(&scene, place, |sink| {
                for l in 0..lanes {
                    let yc = 400.0 + l as f32 * gap;
                    let pts: Vec<Pos2> = (0..k).map(|i| {
                        let t = i as f32 / (k - 1) as f32;
                        Pos2::new(x0 + t * (x1 - x0), yc + amp * (2.0 * std::f32::consts::PI * per * t + 0.37 * l as f32).sin())
                    }).collect();
                    sink.stroke(&pts, false, w, Rgba8 { r: 23, g: 80, b: 160, a: 255 }, None);
                }
            })
            .unwrap();
        unsafe { pc.AddPage(&list, sheet, None, None, None).unwrap() };
    }
    unsafe { pc.Close().unwrap() };
}
