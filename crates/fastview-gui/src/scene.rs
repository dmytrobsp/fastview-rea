//! The resolution-free description of a printed page (design of #263, §2.1): a `Scene` is the page's printable area
//! as a list of layers, each one egui capture (its shapes in points, the device scale they were captured at, where
//! the layer sits on the page and how it is clipped). The raster target (`raster::Scene::rasterise`) draws it into a
//! `Canvas`; the vector back ends (later units) walk its shapes.
//!
//! Everything a layer holds is plain data except `raster` (the egui context and textures a raster layer is
//! tessellated with): a `Scene` is `Send`.

use crate::raster::RasterParts;
use eframe::egui::{self, epaint::ClippedShape, Color32, FontDefinitions, Pos2, Rect, Vec2};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// What a page is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // `Vector` is asked for by the vector back ends
pub enum Target {
    /// Shapes only: no raster parts, the painters emit geometry (`vector()`).
    Vector,
    /// Layers that rasterise to today's page picture (the previews, the GDI / PDF / CUPS pages until they go vector).
    Raster,
}

/// One face of a job's fonts: the key of `FontDefinitions.font_data` and the collection index.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[allow(dead_code)] // read by the vector back ends
pub struct FaceKey {
    pub name: String,
    pub index: u32,
}

/// The faces of a job's fonts as egui was given them (`FontDefinitions`), shared by every scene of a job: each face's
/// bytes and, for the vector walker to resolve a glyph's face exactly as egui does, the families' fallback lists and
/// each face's key and tweak. Derefs to the bytes by face (the pinned `HashMap<FaceKey, Arc<[u8]>>`, design §3).
#[derive(Default)]
pub struct FontBytes {
    /// The bytes of each face.
    pub bytes: HashMap<FaceKey, Arc<[u8]>>,
    /// `FontDefinitions.families`: each family's face names, in fallback order.
    #[allow(dead_code)] // read by the vector walker
    pub families: BTreeMap<egui::FontFamily, Vec<String>>,
    /// Each face name's key and tweak (`FontData.tweak`).
    #[allow(dead_code)] // read by the vector walker
    pub faces: HashMap<String, (FaceKey, egui::epaint::text::FontTweak)>,
}

impl std::ops::Deref for FontBytes {
    type Target = HashMap<FaceKey, Arc<[u8]>>;

    fn deref(&self) -> &Self::Target {
        &self.bytes
    }
}

impl FontBytes {
    /// The faces of `defs`.
    pub fn new(defs: &FontDefinitions) -> FontBytes {
        let key = |n: &String, d: &egui::FontData| FaceKey { name: n.clone(), index: d.index };
        FontBytes {
            bytes: defs.font_data.iter().map(|(n, d)| (key(n, d), Arc::from(&*d.font))).collect(),
            families: defs.families.clone(),
            faces: defs.font_data.iter().map(|(n, d)| (n.clone(), (key(n, d), d.tweak))).collect(),
        }
    }
}

/// The faces of `defs`. The last set built is kept (a job's scenes all ask with the same definitions), so a
/// page does not copy the fonts again.
pub fn font_bytes(defs: &FontDefinitions) -> Arc<FontBytes> {
    type Key = (Vec<(String, u32, usize, usize, [u32; 4])>, BTreeMap<egui::FontFamily, Vec<String>>);
    thread_local! {
        static LAST: std::cell::RefCell<Option<(Key, Arc<FontBytes>)>> = const { std::cell::RefCell::new(None) };
    }
    let tweak = |t: &egui::epaint::text::FontTweak| [t.scale, t.y_offset_factor, t.y_offset, t.baseline_offset_factor].map(f32::to_bits);
    let key: Key = (defs.font_data.iter().map(|(n, d)| (n.clone(), d.index, d.font.as_ptr() as usize, d.font.len(), tweak(&d.tweak))).collect(), defs.families.clone());
    LAST.with(|l| {
        if let Some((k, b)) = &*l.borrow() {
            if *k == key {
                return b.clone();
            }
        }
        let bytes = Arc::new(FontBytes::new(defs));
        *l.borrow_mut() = Some((key, bytes.clone()));
        bytes
    })
}

/// A filled polygon egui's tessellator cannot fill (it fills convex shapes only): rings in the layer's points, filled
/// even-odd or non-zero in `fill`. It travels as the payload of a `Shape::Callback` whose rect is the polygon's bounds
/// (a callback is culled by its rect against the clip); the walker downcasts it and the raster target fills it with the
/// scanline code (which fills even-odd only: the one rule the painters use).
#[derive(Debug, Clone, PartialEq)]
pub struct Poly {
    pub rings: Vec<Vec<Pos2>>,
    pub even_odd: bool,
    pub fill: Color32,
}

impl Poly {
    /// The polygon as a shape: a callback over its bounds.
    pub fn shape(self) -> egui::Shape {
        let mut b = Rect::NOTHING;
        for q in self.rings.iter().flatten() {
            b.extend_with(*q);
        }
        egui::Shape::Callback(egui::epaint::PaintCallback { rect: b.expand(1.0), callback: Arc::new(self) })
    }
}

/// One egui capture placed on the page.
pub struct Layer {
    /// egui's output, in points of the layer's own space.
    pub shapes: Vec<ClippedShape>,
    /// Device pixels per point: the layer's device rect is `size × scale` at `offset`.
    pub scale: f32,
    /// The layer's origin on the page, device px.
    pub offset: Vec2,
    /// Where the layer draws, device px; `None`: the whole page.
    pub clip: Option<Rect>,
    /// Captured without feathering (GDI's look: lines and edges cover the pixels whose centres they contain).
    #[allow(dead_code)] // read by the vector back ends
    pub crisp: bool,
    /// The raster target draws the layer at `scale × oversample` and shrinks it keeping ink (a layer under one pixel
    /// a point: a thin line and small text keep their ink, which no capture at that scale can promise). 1: drawn at
    /// `scale`.
    pub oversample: f32,
    /// The layer's size, points (egui's screen at capture).
    pub size: Vec2,
    /// The oscillogram slice of a real print is a bitmap at this many pixels a point stretched onto its rect (the
    /// GDI print's 136 ppi, `0x405970`): captured and drawn at this density, then enlarged without interpolation.
    /// `None` everywhere else. (An addition to the pinned layer: the GDI path still needs it until the vector
    /// printing replaces it.)
    pub bitmap: Option<f32>,
    /// What the raster target draws with; `None` for `Target::Vector`.
    pub raster: Option<RasterParts>,
}

impl Layer {
    /// The density the layer was captured at, pixels a point.
    pub fn density(&self) -> f32 {
        self.bitmap.unwrap_or(self.scale) * self.oversample
    }

    /// Whether the raster target replaces what lies under the layer (an oversampled or bitmap layer is opaque: the
    /// slice paints its own white ground) instead of blending over it.
    pub fn replaces(&self) -> bool {
        self.oversample > 1.0 || self.bitmap.is_some()
    }
}

/// A page: the printable area, its resolution, the fonts the shapes use and the layers, bottom first.
pub struct Scene {
    /// Device px.
    pub size: (usize, usize),
    #[allow(dead_code)] // read by the vector back ends
    pub dpi: f32,
    pub fonts: Arc<FontBytes>,
    pub layers: Vec<Layer>,
}

impl Scene {
    /// One white sheet.
    pub fn white(w: usize, h: usize, dpi: f32) -> Scene {
        Scene { size: (w, h), dpi, fonts: Arc::default(), layers: Vec::new() }
    }
}

thread_local! {
    static VECTOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the painters are making a vector page (geometry instead of pixel-by-pixel emulation of GDI).
pub fn vector() -> bool {
    VECTOR.with(std::cell::Cell::get)
}

/// Run `f` with [`vector`] on.
pub fn with_vector<R>(f: impl FnOnce() -> R) -> R {
    // Restored by a guard: a panic caught further up must not leave the mode on for the thread.
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            VECTOR.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(VECTOR.with(|c| c.replace(true)));
    f()
}

/// A flat layer (`ctx` `None` on the vector target): shapes drawn in device pixels (scale 1) of the whole page, over `ctx`'s run at one pixel a point.
pub fn flat(ctx: Option<&RasterParts>, size: (usize, usize), shapes: Vec<egui::Shape>) -> Layer {
    let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(size.0 as f32, size.1 as f32));
    Layer {
        shapes: shapes.into_iter().map(|shape| ClippedShape { clip_rect: rect, shape }).collect(),
        scale: 1.0,
        offset: Vec2::ZERO,
        clip: None,
        crisp: true,
        oversample: 1.0,
        size: rect.size(),
        bitmap: None,
        raster: ctx.cloned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panic caught above `with_vector` leaves the mode as it was (a thread's screen painting must not turn vector).
    #[test]
    fn the_vector_switch_survives_a_panic() {
        assert!(!vector());
        let r = std::panic::catch_unwind(|| with_vector(|| -> () { assert!(vector()); panic!("a painter failed") }));
        assert!(r.is_err());
        assert!(!vector(), "restored by the guard");
        with_vector(|| {
            let _ = std::panic::catch_unwind(|| with_vector(|| panic!("inner")));
            assert!(vector(), "an inner failure restores the outer mode, not off");
        });
        assert!(!vector());
    }
}
