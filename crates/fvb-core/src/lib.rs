//! `fvb-core` — the engine of CASTOR: readers and writers for COMTRADE
//! records and `.cff`, the formula language, signal maths, and the `.fvb`
//! relay-protection characteristic engine.
//!
//! Pipeline: decode bytes -> [`parse::parse_library`] -> [`model::Library`];
//! then for a chosen [`model::Characteristic`] build a [`expr::Context`] from
//! settings and evaluate it into drawable geometry with [`geom::evaluate`].
//!
//! The crate is pure Rust with no platform dependencies, so it builds and runs
//! identically on Linux, Windows and macOS.

pub mod addformula;
pub mod analysis;
pub mod channels;
pub mod clipdata;
pub mod comtrade;
pub mod expr;
pub mod freqcorr;
pub mod gaps;
pub mod geom;
pub mod harmonic;
pub mod merge;
pub mod model;
pub mod parse;
pub mod quick;
pub mod recset;
pub mod series;
pub mod settree;
pub mod signal;
pub mod trig;
pub mod units;
pub mod views;
pub mod wave;

pub use series::Series;

/// The language service the texts of this crate go through: an interface key in, its text out. `fvb-core` does not
/// know the interface languages (design 6.1); the GUI passes its translator where a function makes text for the screen
/// or for a file it writes.
pub type Tr<'a> = &'a dyn Fn(&str) -> String;

/// [`Tr`] with named arguments (#375): an interface key and its parameters (name, text) in, the message out. A text
/// composed of parts (a value and its label, a formula and its error) is one message with placeables (`{ $formula }`),
/// so each language puts the parts in its own order. Numeric parameters are numbers ([`TrArg::Num`]).
pub type TrArgs<'a> = &'a dyn Fn(&str, &[(&str, TrArg)]) -> String;

/// A parameter of a [`TrArgs`] message: a text, or a number (a count, an arm's number), so that a language may choose
/// a plural or number variant by it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrArg<'a> {
    Str(&'a str),
    Num(f64),
}

impl<'a> From<&'a str> for TrArg<'a> {
    fn from(s: &'a str) -> Self {
        TrArg::Str(s)
    }
}

impl From<usize> for TrArg<'_> {
    fn from(n: usize) -> Self {
        TrArg::Num(n as f64)
    }
}

impl std::fmt::Display for TrArg<'_> {
    /// As a message shows it: the text, or the number as Fluent writes it without options (`1`, `2.5`).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrArg::Str(s) => f.write_str(s),
            TrArg::Num(n) => write!(f, "{n}"),
        }
    }
}

pub use comtrade::{AnalogChannel, DigitalChannel, Oscillogram};
pub use expr::{Context, Expr, ExprError, FormulaError};
pub use geom::{evaluate, evaluate_block, CharGeometry, FigureValues, ModeGeometry, Shape};
pub use model::{
    Block, Characteristic, Combine, Dimension, Library, LineKind, Mode, Parameter, Primitive, Settings, Var,
};
pub use parse::{parse_library, ParseError};

/// Decode a `.fvb` byte stream (UTF-16 LE/BE with BOM, or UTF-8) to a String.
pub fn decode_fvb(bytes: &[u8]) -> String {
    if bytes.len() >= 2 {
        match (bytes[0], bytes[1]) {
            (0xFF, 0xFE) => return decode_utf16(&bytes[2..], false),
            (0xFE, 0xFF) => return decode_utf16(&bytes[2..], true),
            _ => {}
        }
    }
    // Strip a UTF-8 BOM if present.
    let s = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };
    String::from_utf8_lossy(s).into_owned()
}

// `chunks_exact(2)` is portable; the suggested `as_chunks` would raise the MSRV.
#[allow(clippy::chunks_exact_to_as_chunks)]
fn decode_utf16(bytes: &[u8], big_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| {
            if big_endian {
                u16::from_be_bytes([c[0], c[1]])
            } else {
                u16::from_le_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decode and parse a `.fvb` byte stream into a [`Library`].
pub fn load_fvb_bytes(bytes: &[u8]) -> Result<Library, ParseError> {
    parse_library(&decode_fvb(bytes))
}
