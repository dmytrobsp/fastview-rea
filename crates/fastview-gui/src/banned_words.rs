//! The words CASTOR must never show, print or copy (names the project no longer uses), for the tests that guard the
//! window, the splash, the printed page and the PDF. The words are held only as FNV-1a 64 hashes, so no file of the
//! crate spells them; a text is checked by hashing every window of its lowercased characters.

/// FNV-1a 64 of a string's UTF-8 bytes.
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// (length in characters, hash) of each word that must never appear. Each entry is the hash of a banned word.
const BANNED: [(usize, u64); 7] = [
    (8, 0x1587_fe64_c6fa_0e7a),  // hash of a banned word
    (9, 0x72b2_d911_203c_7180),  // hash of a banned word
    (10, 0x0dc7_419d_a2db_70ee), // hash of a banned word
    (11, 0xbd3f_03fd_f03b_f95f), // hash of a banned word
    (11, 0xed0d_be89_84c5_7757), // hash of a banned word
    (3, 0x7bfe_6a2a_7699_0b6e),  // hash of a banned word
    (6, 0x2871_3e2d_ec4c_790a),  // hash of a banned word
];

/// Does the lowercased text hold, as a substring, a word whose hash is in `list`?
fn mentions_in(list: &[(usize, u64)], text: &str) -> bool {
    let chars: Vec<char> = text.to_lowercase().chars().collect();
    list.iter().any(|&(n, h)| chars.windows(n).any(|w| fnv(&w.iter().collect::<String>()) == h))
}

/// The first banned word `text` holds (any case, inside other words too), as its index in the list; `None` when the
/// text is clean. The index, not the word, so that a failing test does not print it either (with [`masked`]).
pub fn banned_word_in(text: &str) -> Option<usize> {
    BANNED.iter().position(|e| mentions_in(std::slice::from_ref(e), text))
}

/// `text` lowercased, every character of each banned word in it replaced by `*`: what a failing guard prints, so the
/// message shows where the word is without spelling it.
pub fn masked(text: &str) -> String {
    let chars: Vec<char> = text.to_lowercase().chars().collect();
    let mut hide = vec![false; chars.len()];
    for &(n, h) in &BANNED {
        for (i, w) in chars.windows(n).enumerate() {
            if fnv(&w.iter().collect::<String>()) == h {
                hide[i..i + n].iter_mut().for_each(|x| *x = true);
            }
        }
    }
    chars.iter().zip(&hide).map(|(&c, &m)| if m { '*' } else { c }).collect()
}

/// The number of banned words.
pub const COUNT: usize = BANNED.len();

/// Banned word `i` itself, for a test that builds a text holding it (never for a message).
pub fn word(i: usize) -> String {
    unshift(SHIFTED[i])
}

/// The banned words, each written with every character one code point above the real one (so the file does not hold
/// them), in the order of [`BANNED`].
const SHIFTED: [&str; 7] = [
    "gbtuwjfx",
    "gbtu!wjfx",
    "\u{43d}\u{436}\u{446}\u{431}\u{43e}\u{43f}\u{443}\u{441}\u{43f}\u{43e}",
    "nflibopuspo",
    "nfdibopuspo",
    "\u{43e}\u{443}\u{447}",
    "nusfmf",
];

fn unshift(s: &str) -> String {
    s.chars().map(|c| char::from_u32(c as u32 - 1).unwrap()).collect()
}

/// Asserts that the guard is alive (each guard test calls it first): a harmless text passes, every entry catches its
/// own word in upper case glued to another word, [`masked`] hides it, and only that entry catches it (with it dropped
/// from the list, the word passes).
pub fn assert_guard_alive() {
    assert_eq!(banned_word_in("CASTOR — COMTRADE Analysis & Synthesis Tool for Oscillogram Records"), None);
    assert!(!BANNED.iter().any(|&(n, h)| n == 6 && h == fnv("castor")));
    for (i, shifted) in SHIFTED.iter().enumerate() {
        let word = unshift(shifted);
        assert_eq!(word.chars().count(), BANNED[i].0, "entry {i}");
        assert_eq!(fnv(&word), BANNED[i].1, "entry {i}");
        let text = format!("CASTOR {}record", word.to_uppercase());
        assert_eq!(banned_word_in(&text), Some(i), "entry {i}");
        let shown = masked(&text);
        assert!(shown.starts_with("castor ") && shown.ends_with("record") && !shown.contains(&word), "entry {i} is masked");
        let mut without = BANNED.to_vec();
        without.remove(i);
        assert!(!mentions_in(&without, &text), "entry {i} is the only one that catches its word");
    }
}
