//! The status line while records are being opened (#621): their names and the percentage of all of them together.

use crate::app::App;
use crate::i18n::{tr, tr_args};
use fvb_core::comtrade::{percent_of_all, Progress};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// The opens under way together, from the first of them until none is left.
#[derive(Default)]
pub struct Opening {
    /// Those that are over: they go on counting, as done.
    over: Vec<Arc<Progress>>,
    /// The percentage last shown: it stands while the size of a file added is not known yet.
    percent: Option<u32>,
}

impl Opening {
    /// The open with the counters `p` is over, with its record or an error.
    pub fn ended(&mut self, p: &Arc<Progress>) {
        let total = p.total.load(Relaxed);
        if total > 0 {
            p.pos.store(total, Relaxed);
            self.over.push(p.clone());
        }
    }
}

/// The line for the files `names`, `percent` of them done, as `fits` has room for it, and the whole line. What gives way
/// is the names, never the percentage: the first is kept with the number of the others, then cut; at the last the
/// percentage stands alone.
fn opening_line(names: &[String], percent: Option<u32>, fits: &dyn Fn(&str) -> bool) -> (String, String) {
    let line = |names: String| match percent {
        Some(p) => tr_args("status-opening-percent", &[("names", names.into()), ("percent", p.to_string().into())]),
        None => tr_args("status-opening", &[("names", names.into())]),
    };
    let full = line(names.join(", "));
    let Some(first) = names.first().filter(|_| !fits(&full)) else { return (full.clone(), full) };
    let others = names.len() - 1;
    let with_others = |name: String| if others == 0 { name } else { tr_args("status-opening-more", &[("name", name.into()), ("count", others.into())]) };
    let whole = line(with_others(first.clone()));
    if fits(&whole) {
        return (whole, full);
    }
    // The line's own three dots end a single name's cut; before the number of the others the name needs its own.
    let dots = if others == 0 { "" } else { "…" };
    let cut = |n: usize| line(with_others(first.chars().take(n).collect::<String>() + dots));
    // The most letters that fit: 0 is none.
    let (mut lo, mut hi) = (0, first.chars().count().saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(&cut(mid)) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    match percent {
        _ if lo > 0 => (cut(lo), full),
        Some(p) => (tr_args("status-opening-short", &[("percent", p.to_string().into())]), full),
        None => (full.clone(), full),
    }
}

impl App {
    /// The message at the right end of the status bar as `fits` has room for it, and the whole of it: what is being opened,
    /// with the percentage once the reader knows how much there is; else the last message, else «Готово». A message that
    /// is `new` (its first seconds) goes before the progress.
    pub fn status_message(&mut self, new: bool, fits: &dyn Fn(&str) -> bool) -> (String, String) {
        if !self.loading.is_empty() {
            let all = percent_of_all(self.loading.iter().map(|l| &*l.progress).chain(self.opening.over.iter().map(|p| &**p)));
            self.opening.percent = all.or(self.opening.percent);
        }
        if self.loading.is_empty() || (new && !self.status.is_empty()) {
            let m = if self.status.is_empty() { tr("status-ready") } else { self.status.clone() };
            return (m.clone(), m);
        }
        let names: Vec<String> = self.loading.iter().map(|l| l.path.file_name().unwrap_or(l.path.as_os_str()).to_string_lossy().into_owned()).collect();
        opening_line(&names, self.opening.percent, fits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line in a room of so many letters: whole, the first name with the number of the others, that name cut, the
    /// percentage alone.
    #[test]
    fn the_names_give_way_and_the_percentage_stays() {
        let _l = crate::i18n::isolate();
        let line = |names: &[&str], percent, room: usize| {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            opening_line(&names, percent, &|t| t.chars().count() <= room).0
        };
        assert_eq!(line(&["fault.cfg"], Some(7), 30), "Відкривається: fault.cfg… 7 %");
        assert_eq!(line(&["fault.cfg"], Some(7), 24), "Відкривається: faul… 7 %");
        assert_eq!(line(&["fault.cfg"], Some(7), 19), "7 %");
        assert_eq!(line(&["fault.cfg", "b.cfg", "c.cfg"], Some(7), 44), "Відкривається: fault.cfg, b.cfg, c.cfg… 7 %");
        assert_eq!(line(&["fault.cfg", "b.cfg", "c.cfg"], Some(7), 40), "Відкривається: fault.cfg і ще 2… 7 %");
        assert_eq!(line(&["fault.cfg", "b.cfg", "c.cfg"], Some(7), 32), "Відкривається: faul… і ще 2… 7 %");
        assert_eq!(line(&["fault.cfg"], None, 20), "Відкривається: faul…");
        crate::i18n::set_language("en");
        assert_eq!(line(&["fault.cfg", "b.cfg"], Some(7), 33), "Opening: fault.cfg, b.cfg… 7%");
        assert_eq!(line(&["fault.cfg", "second.cfg"], Some(7), 33), "Opening: fault.cfg and 1 more… 7%");
        assert_eq!(line(&["fault.cfg"], Some(7), 5), "7%");
    }
}
