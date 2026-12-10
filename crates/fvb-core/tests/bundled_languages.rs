//! The bundled characteristics library in two languages (#348, design 6.4): the same blocks and characteristics with
//! the names translated, every one carrying the stable id that settings files are keyed by.

use fvb_core::*;

const UK: &[u8] = include_bytes!("../../../assets/library.uk.fvb");
const EN: &[u8] = include_bytes!("../../../assets/library.en.fvb");

fn lib(xml: &str) -> Library {
    parse_library(xml).unwrap()
}

/// Without an `id` attribute the id is the name; with one, it is kept apart from the name.
#[test]
fn the_id_defaults_to_the_name() {
    let l = lib(r#"<blocks><block name="A"><characteristic name="c1" dimension="OHM"/></block><block id="Old" name="New"><characteristic id="oc" name="nc" dimension="OHM"/></block></blocks>"#);
    assert_eq!((l.blocks[0].id.as_str(), l.blocks[0].characteristics[0].id.as_str()), ("A", "c1"));
    assert_eq!((l.blocks[1].id.as_str(), l.blocks[1].name.as_str()), ("Old", "New"));
    assert_eq!(l.blocks[1].characteristics[0].id, "oc");
    // `block` finds by the name and by the id.
    assert!(l.block("New").is_some() && l.block("Old").is_some() && l.block("A").is_some() && l.block("nope").is_none());
}

/// The two shipped versions have the same structure (same ids in the same places, the same parameters: a record's
/// settings are keyed by them) and differ in names only; no name is left empty and every name is its language's.
#[test]
fn the_two_versions_differ_in_names_only() {
    let (uk, en) = (load_fvb_bytes(UK).unwrap(), load_fvb_bytes(EN).unwrap());
    assert_eq!(uk.blocks.len(), en.blocks.len());
    for (u, e) in uk.blocks.iter().zip(&en.blocks) {
        assert_eq!(u.id, e.id);
        assert!(!u.name.is_empty() && !e.name.is_empty());
        assert_ne!(u.name, u.id, "{}: the Ukrainian name is a translation of the id", u.id);
        assert!(e.name.chars().all(|c| c.is_ascii() || c == '×'), "{}: the English name is Latin (the multiplication sign aside): {}", u.id, e.name);
        assert_eq!(u.characteristics.len(), e.characteristics.len(), "{}", u.id);
        for (uc, ec) in u.characteristics.iter().zip(&e.characteristics) {
            assert_eq!(uc.id, ec.id);
            assert!(!ec.name.is_empty() && !uc.name.is_empty());
            assert_eq!(uc.dimension, ec.dimension);
            let params = |c: &Characteristic| c.parameters.iter().map(|p| (p.name.clone(), p.default.source().to_string())).collect::<Vec<_>>();
            assert_eq!(params(uc), params(ec), "{}: the parameters are data and are the same", uc.id);
            assert_eq!(uc.vars.len(), ec.vars.len());
            assert_eq!(uc.primitives.len(), ec.primitives.len());
        }
    }
}

/// `localize` renames by id and leaves the structure alone: the Ukrainian library becomes the English one name for name,
/// also on a copy filtered to one plane, where two blocks share an id (`Защита генераторов` is a circle block and a
/// differential one).
#[test]
fn localize_swaps_names_by_id_even_for_a_shared_id() {
    let (uk, en) = (load_fvb_bytes(UK).unwrap(), load_fvb_bytes(EN).unwrap());
    let mut full = uk.clone();
    full.localize(&en);
    for (a, b) in full.blocks.iter().zip(&en.blocks) {
        assert_eq!(a.name, b.name);
        for (ac, bc) in a.characteristics.iter().zip(&b.characteristics) {
            assert_eq!(ac.name, bc.name);
        }
    }
    for dim in [Dimension::Ohm, Dimension::Dif] {
        let mut plane = uk.for_dimension(dim);
        let want = en.for_dimension(dim);
        plane.localize(&en);
        assert_eq!(plane.blocks.len(), want.blocks.len());
        for (a, b) in plane.blocks.iter().zip(&want.blocks) {
            assert_eq!((a.name.as_str(), a.id.as_str()), (b.name.as_str(), b.id.as_str()));
            assert!(a.characteristics.iter().zip(&b.characteristics).all(|(x, y)| x.name == y.name), "{}", a.id);
        }
    }
    // And back.
    full.localize(&uk);
    assert!(full.blocks.iter().zip(&uk.blocks).all(|(a, b)| a.name == b.name));
}

/// Two blocks of one id are told apart by their characteristics, in either order of the other library.
#[test]
fn a_shared_id_is_resolved_by_the_characteristics() {
    let a = lib(r#"<blocks><block id="X" name="a1"><characteristic id="p" name="a-p" dimension="OHM"/></block><block id="X" name="a2"><characteristic id="q" name="a-q" dimension="DIF"/></block></blocks>"#);
    let b = lib(r#"<blocks><block id="X" name="b2"><characteristic id="q" name="b-q" dimension="DIF"/></block><block id="X" name="b1"><characteristic id="p" name="b-p" dimension="OHM"/></block></blocks>"#);
    let mut l = a.clone();
    l.localize(&b);
    assert_eq!(
        l.blocks.iter().map(|x| (x.name.as_str(), x.characteristics[0].name.as_str())).collect::<Vec<_>>(),
        [("b1", "b-p"), ("b2", "b-q")]
    );
}
