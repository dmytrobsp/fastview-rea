//! «Провідник» — the oscillogram finder: a modal dialog that scans a
//! folder (optionally with subfolders) on a worker thread for `.cfg` and `.cff`
//! files (`.osc` is not read, #59), lists them with station, block and start time,
//! filters them live and opens or deletes the selected ones.

use crate::oscgeom::PixelLines;
use crate::outline::Outline;
use crate::app::App;
use crate::i18n::{tr, tr_args};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

/// A start time, ordered by its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Stamp {
    pub y: i32,
    pub mo: u32,
    pub d: u32,
    pub h: u32,
    pub mi: u32,
    pub s: u32,
}

impl Stamp {
    fn date(self) -> String {
        format!("{:02}/{:02}/{:04}", self.d, self.mo, self.y)
    }

    fn time(self) -> String {
        format!("{:02}:{:02}:{:02}", self.h, self.mi, self.s)
    }

    /// 1 January 1970, the date of a zero time stamp.
    pub const EPOCH: Stamp = Stamp { y: 1970, mo: 1, d: 1, h: 0, mi: 0, s: 0 };

    /// The long date as the date pickers show it (the system's long date format), in the interface language:
    /// «23 жовтня 2026 р.» / "October 23, 2026".
    pub fn long_date(self) -> String {
        let month = tr(&format!("finder-month-gen-{}", self.mo.clamp(1, 12)));
        tr_args("finder-long-date", &[("d", self.d.into()), ("month", month.into()), ("y", self.y.into())])
    }

    /// The start of the following day (the inclusive upper bound of «До:»).
    fn next_day(self) -> Stamp {
        let days = month_days(self.y, self.mo);
        let (mut y, mut mo, mut d) = (self.y, self.mo, self.d + 1);
        if d > days {
            d = 1;
            mo += 1;
            if mo > 12 {
                mo = 1;
                y += 1;
            }
        }
        Stamp { y, mo, d, h: 0, mi: 0, s: 0 }
    }
}

/// The days of month `mo` of year `y`.
pub fn month_days(y: i32, mo: u32) -> u32 {
    match mo {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Where the day `day` stands in a long date: the first run of digits that is exactly the day, so a language that
/// puts the year first ("2026 ... 2") does not match inside the year.
fn day_start(text: &str, day: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = text[from..].find(day).map(|i| i + from) {
        let end = i + day.len();
        let digit_before = text[..i].chars().next_back().is_some_and(|c| c.is_ascii_digit());
        let digit_after = text[end..].chars().next().is_some_and(|c| c.is_ascii_digit());
        if !digit_before && !digit_after {
            return Some(i);
        }
        from = i + 1;
    }
    None
}

/// The weekday of a date, Monday 0 … Sunday 6 (Sakamoto's method).
pub fn weekday(y: i32, mo: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if mo < 3 { y - 1 } else { y };
    let sun0 = (y + y / 4 - y / 100 + y / 400 + T[(mo.clamp(1, 12) - 1) as usize] + d as i32).rem_euclid(7);
    ((sun0 + 6) % 7) as u32
}

/// A date picker (SysDateTimePick32, long date, drop-down calendar, no
/// «none» check): the button shows the long date; the calendar browses by
/// month and a day click sets the date, keeping the time of day.
fn date_picker(ui: &mut egui::Ui, at: egui::Rect, id: &str, st: &mut Stamp) -> bool {
    let popup = egui::Id::new(("fv_finder_date", id));
    let browse_id = popup.with("month");
    // Closed: white in a (141) frame, the long date 4 px in, the
    // calendar image and its ▾ at the right (our drawing of the image). On whole pixels: the calendar drops from here,
    // and its arrows are egui's own buttons.
    let at = ui.painter().round_rect_to_pixels(at);
    let r = ui.interact(at, popup.with("field"), egui::Sense::click());
    let focused = crate::dialogs::tab_stop(ui, r.id, crate::dialogs::StopKind::Other);
    {
        use egui::{Pos2, Rect, Vec2};
        let p = ui.painter();
        p.boxed(at, 4.0, crate::theme::WINDOW, egui::Stroke::new(1.0f32, if focused { crate::theme::ACCENT } else { crate::theme::BORDER }));
        let text = st.long_date();
        let t = p.text(Pos2::new(at.left() + 4.0, at.center().y), egui::Align2::LEFT_CENTER, &text, crate::dialogs::dlg_font(), crate::theme::TEXT);
        // With the focus its day field is selected (e.g. Tab onto «З:»).
        if focused {
            // The day leads the date (uk) or follows the month (en): it is the first run of its digits.
            let day = st.d.to_string();
            let before = day_start(&text, &day).map_or("", |i| &text[..i]);
            let width = |t: &str| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), crate::dialogs::dlg_font(), crate::theme::TEXT).size().x);
            let (x0, w) = (t.left() + width(before), width(&day));
            let hl = Rect::from_min_max(Pos2::new(x0 - 1.0, t.top()), Pos2::new(x0 + w + 1.0, t.bottom()));
            p.rect_filled(hl, 2.0, crate::theme::SELECTION);
            p.text(Pos2::new(x0, at.center().y), egui::Align2::LEFT_CENTER, &day, crate::dialogs::dlg_font(), crate::theme::TEXT);
        }
        let cal = Rect::from_min_size(Pos2::new(at.right() - crate::dpi::s(27.0), at.center().y - 6.0), Vec2::new(11.0, 12.0));
        p.boxed(cal, 2.0, crate::theme::WINDOW, egui::Stroke::new(1.0f32, crate::theme::MUTED));
        for k in 0..3 {
            p.px_hline(cal.left() + 2.0..=cal.right() - 2.0, cal.top() + 3.5 + 2.5 * k as f32, egui::Stroke::new(1.0f32, crate::theme::LINE));
        }
        let c = Pos2::new(at.right() - crate::dpi::s(9.0), at.center().y);
        p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-3.0, -1.5), c + Vec2::new(3.0, -1.5), c + Vec2::new(0.0, 1.5)], crate::theme::MUTED, egui::Stroke::NONE));
    }
    if r.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
        ui.data_mut(|d| d.insert_temp(browse_id, (st.y.max(1601), st.mo.clamp(1, 12))));
    }
    let mut changed = false;
    egui::popup_below_widget(ui, popup, &r, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        let (mut y, mut mo) = ui.data(|d| d.get_temp::<(i32, u32)>(browse_id)).unwrap_or((st.y, st.mo.clamp(1, 12)));
        // (From the row's top: centred in it, an arrow's button stands on half a pixel.)
        ui.horizontal_top(|ui| {
            if ui.small_button("◀").clicked() {
                (y, mo) = if mo == 1 { (y - 1, 12) } else { (y, mo - 1) };
            }
            ui.label(format!("{} {y}", tr(&format!("finder-month-{mo}"))));
            if ui.small_button("▶").clicked() {
                (y, mo) = if mo == 12 { (y + 1, 1) } else { (y, mo + 1) };
            }
        });
        egui::Grid::new(("fv_finder_cal", id)).spacing([2.0, 2.0]).show(ui, |ui| {
            for w in 1..=7 {
                ui.label(egui::RichText::new(tr(&format!("finder-weekday-{w}"))).small());
            }
            ui.end_row();
            let lead = weekday(y, mo, 1);
            for _ in 0..lead {
                ui.label("");
            }
            for d in 1..=month_days(y, mo) {
                let on = (st.y, st.mo, st.d) == (y, mo, d);
                if ui.selectable_label(on, format!("{d:>2}")).clicked() {
                    (st.y, st.mo, st.d) = (y, mo, d);
                    changed = true;
                    ui.memory_mut(|m| m.close_popup());
                }
                if (lead + d).is_multiple_of(7) {
                    ui.end_row();
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(browse_id, (y, mo)));
    });
    changed
}

/// One listed file.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    /// The path relative to the scanned folder (col 0).
    pub name: String,
    pub station: String,
    pub block: String,
    pub time: Stamp,
}

/// Header text: UTF-8 when valid, else Windows-1251 (Cyrillic letters).
fn decode(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    bytes
        .iter()
        .map(|&b| match b {
            0..=0x7f => b as char,
            0xc0..=0xff => char::from_u32(0x410 + u32::from(b - 0xc0)).unwrap_or('?'),
            0xa8 => 'Ё', // not translated: Windows-1251 letters of a record's header text
            0xb8 => 'ё', // not translated: Windows-1251 letters of a record's header text
            _ => '?',
        })
        .collect()
}

/// The COMTRADE header reader: station and block from line 1
/// (block «-» without a second token), the start time from the line after
/// the channel, frequency and rate lines, its date read as the record's own
/// reader does ([`fvb_core::comtrade::stamp_date`]): by the revision in line 1.
pub fn read_comtrade_header(text: &str, cff: bool) -> Option<(String, String, Stamp)> {
    let lines: Vec<&str> = text.lines().filter(|l| !(cff && l.trim_start().starts_with("---"))).collect();
    let first: Vec<&str> = lines.first()?.split(',').collect();
    let station = first.first()?.trim().to_string();
    let block = first.get(1).map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).unwrap_or_else(|| "-".into());
    let rev = first.get(2).and_then(|r| r.trim().parse().ok()).unwrap_or(1991);
    let total: usize = lines.get(1)?.split(',').next()?.trim().parse().ok()?;
    let mut at = 2 + total + 1;
    let nrates: usize = lines.get(at)?.trim().parse().ok()?;
    at += 1 + nrates.max(1);
    let start = lines.get(at)?;
    let nums: Vec<i64> = start.split([',', '/', ':', '.']).filter_map(|t| t.trim().parse().ok()).collect();
    if nums.len() < 7 {
        return None;
    }
    let (y, mo, d) = fvb_core::comtrade::stamp_date(&format!("{}/{}/{}", nums[0], nums[1], nums[2]), rev)?;
    Some((station, block, Stamp { y: y as i32, mo: mo as u32, d: d as u32, h: nums[3] as u32, mi: nums[4] as u32, s: nums[5] as u32 }))
}

/// Read one file by its last three characters, lower-cased.
fn read_entry(path: &Path, root: &Path) -> Option<Found> {
    let s = path.to_string_lossy().to_lowercase();
    let ext = &s[s.len().saturating_sub(3)..];
    let bytes = || std::fs::read(path).ok();
    let (station, block, time) = match ext {
        "cfg" => {
            let (a, b, t) = read_comtrade_header(&decode(&bytes()?), false)?;
            (a, b, t)
        }
        "cff" => {
            let (a, b, t) = read_comtrade_header(&decode(&bytes()?), true)?;
            (a, b, t)
        }
        _ => return None,
    };
    let name = path.strip_prefix(root).unwrap_or(path).to_string_lossy().into_owned();
    Some(Found { path: path.to_path_buf(), name, station, block, time })
}

/// Walk `root` (recursively when asked), checking `cancel` at every step.
pub fn scan(root: &Path, recursive: bool, cancel: &AtomicBool) -> Vec<Found> {
    // FindFirstFile / FindNextFile with the recursion inline:
    // a subfolder's files come where the subfolder is met.
    fn walk(dir: &Path, root: &Path, recursive: bool, cancel: &AtomicBool, out: &mut Vec<Found>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if p.is_dir() {
                if recursive {
                    walk(&p, root, recursive, cancel, out);
                }
            } else if let Some(f) = read_entry(&p, root) {
                out.push(f);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, recursive, cancel, &mut out);
    out
}

/// The files deleted with all the records `chosen`, each once.
pub fn companions_of_all(chosen: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in chosen.iter().flat_map(|p| companions_with(p, chosen)) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Files deleted together with `path`: the existing companions
/// of its kind, and of the settings those of this record, not of another one of the name (#650).
#[cfg(test)]
pub fn companions(path: &Path) -> Vec<PathBuf> {
    companions_with(path, &[])
}

/// The existing companions of `path`, with the settings that are the other record's of the name too when that one is among
/// the `chosen`.
fn companions_with(path: &Path, chosen: &[PathBuf]) -> Vec<PathBuf> {
    let s = path.to_string_lossy().to_lowercase();
    let exts: &[&str] = match &s[s.len().saturating_sub(4)..] {
        ".cfg" => &["dat", "hdr", "ini", "inf", "set"],
        ".cff" => &["set"],
        ".sto" => &["dst"],
        _ => &[],
    };
    // The files that are actually there (by directory entry, so a
    // case-insensitive file system does not list one file twice), with the
    // same stem and a companion extension in either case.
    let mut out = vec![path.to_path_buf()];
    let (Some(dir), Some(stem)) = (path.parent(), path.file_stem()) else { return out };
    let Ok(entries) = std::fs::read_dir(if dir.as_os_str().is_empty() { Path::new(".") } else { dir }) else { return out };
    let sets = fvb_core::recset::SetFiles::of(path);
    let both = sets.other().is_some_and(|o| chosen.iter().any(|c| crate::app::same_file(c, o)));
    let of_other = |p: &PathBuf| !both && sets.of_other().is_some_and(|s| crate::app::same_file(s, p));
    let mut found: Vec<(usize, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.file_stem() == Some(stem) && p.is_file())
        .filter_map(|p| {
            let ext = p.extension()?.to_string_lossy().to_lowercase();
            exts.iter().position(|e| *e == ext).map(|i| (i, p))
        })
        .filter(|(i, p)| exts[*i] != "set" || !of_other(p))
        .collect();
    found.sort();
    out.extend(found.into_iter().map(|(_, p)| p).chain(sets.named().map(Path::to_path_buf)));
    out
}

/// The finder's shell delete: one `SHFileOperationW` FO_DELETE over
/// all `paths` (double-NUL list, no owner window), `FOF_ALLOWUNDO` (the
/// recycle bin) unless `permanent` (Shift held) — the shell shows its own
/// confirmation, progress and errors. True when it returns 0 (then the
/// finder rescans; `fAnyOperationsAborted` is not looked at).
#[cfg(windows)]
pub fn shell_delete(paths: &[PathBuf], permanent: bool) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FO_DELETE, SHFILEOPSTRUCTW};
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: if permanent { 0 } else { FOF_ALLOWUNDO as u16 },
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    // SAFETY: `from` is a double-NUL-terminated UTF-16 list that outlives
    // the call; the other pointers are null as the API allows.
    unsafe { SHFileOperationW(&mut op) == 0 }
}

/// Elsewhere: to the desktop's trash, or removed when `permanent`.
#[cfg(not(windows))]
pub fn shell_delete(paths: &[PathBuf], permanent: bool) -> bool {
    if permanent {
        paths.iter().filter(|p| std::fs::remove_file(p).is_err()).count() == 0
    } else {
        trash::delete_all(paths).is_ok()
    }
}

/// Sortable columns (a header click: ascending, again descending).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Name,
    Station,
    Block,
    Date,
    Time,
}

/// Whether `f` passes the station / block / date filters:
/// exact case-sensitive or all, `from ≤ t ≤ (to + 1 day)` at 00:00.
pub fn passes(f: &Found, station: &Pick, block: &Pick, from: Stamp, to: Stamp) -> bool {
    station.matches(&f.station) && block.matches(&f.block) && from <= f.time && f.time <= to.next_day()
}

/// A station or block choice of the filter: every one, or the one named. «All» is a state, never a text: its label
/// is the interface language's and the file names no such station.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    All,
    Name(String),
}

impl Pick {
    /// The saved text of the settings file: «Все» is how the settings have always written «All» (file syntax).
    const SAVED_ALL: &'static str = "Все"; // not translated: the settings file's own value

    /// A saved setting's value.
    pub fn from_saved(text: String) -> Pick {
        if text == Pick::SAVED_ALL {
            Pick::All
        } else {
            Pick::Name(text)
        }
    }

    /// The value the settings file keeps.
    pub fn saved(&self) -> String {
        match self {
            Pick::All => Pick::SAVED_ALL.to_owned(),
            Pick::Name(n) => n.clone(),
        }
    }

    fn matches(&self, v: &str) -> bool {
        match self {
            Pick::All => true,
            Pick::Name(n) => n == v,
        }
    }
}

/// A node of the folder pane: the
/// Desktop root, the computer, or a folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Node {
    Desktop,
    Computer,
    Dir(PathBuf),
}

impl Node {
    /// The shown name: a folder's own name, a root's path whole.
    pub fn label(&self) -> String {
        match self {
            Node::Desktop => tr("finder-desktop"),
            Node::Computer => tr("finder-computer"),
            Node::Dir(p) => p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned()),
        }
    }
}

/// The folder pane: one Desktop root, folders only, hidden ones left
/// out, children read when a node is expanded, opened down to the
/// scanned folder at start. Its selection is not the scanned folder: only «Вибрати»
/// takes it.
pub struct FolderTree {
    pub selected: Node,
    /// The nodes `open_to` expanded, in order, until the tree is first
    /// drawn and scrolled as the TreeView scrolls for them.
    reveal: Vec<Node>,
    expanded: std::collections::HashSet<Node>,
    children: std::collections::HashMap<Node, Vec<Node>>,
    has_sub: std::collections::HashMap<Node, bool>,
    /// Where the children come from (the file system; a stand-in in tests).
    list: fn(&Node) -> Vec<Node>,
}

/// A node's children on this system: under the Desktop the computer, the
/// user's folder and the desktop's folders; under the computer its drives
/// (the file system root off Windows); under a folder its non-hidden
/// subfolders, by name ignoring case.
pub fn fs_children(n: &Node) -> Vec<Node> {
    match n {
        Node::Desktop => {
            let mut v = vec![Node::Computer];
            if let Some(home) = home_dir() {
                v.push(Node::Dir(home.clone()));
                v.extend(subfolders(&home.join("Desktop")));
            }
            v
        }
        Node::Computer => roots().into_iter().map(Node::Dir).collect(),
        Node::Dir(p) => subfolders(p),
    }
}

fn subfolders(p: &Path) -> Vec<Node> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).map(|rd| rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !hidden(e)).map(|e| e.path()).collect()).unwrap_or_default();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    v.into_iter().map(Node::Dir).collect()
}

#[cfg(windows)]
fn hidden(e: &std::fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    e.metadata().is_ok_and(|m| m.file_attributes() & 0x2 != 0)
}

#[cfg(not(windows))]
fn hidden(e: &std::fs::DirEntry) -> bool {
    e.file_name().to_string_lossy().starts_with('.')
}

#[cfg(windows)]
fn roots() -> Vec<PathBuf> {
    (b'A'..=b'Z').map(|c| PathBuf::from(format!("{}:\\", c as char))).filter(|p| p.exists()).collect()
}

#[cfg(not(windows))]
fn roots() -> Vec<PathBuf> {
    vec![PathBuf::from("/")]
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// The finder's default folder: My Documents (CSIDL_PERSONAL);
/// off Windows `~/Documents` when it exists, else the home folder.
pub fn documents_dir() -> Option<PathBuf> {
    let home = home_dir()?;
    let docs = home.join("Documents");
    Some(if docs.is_dir() { docs } else { home })
}

impl FolderTree {
    pub fn new(start: &Path, list: fn(&Node) -> Vec<Node>) -> FolderTree {
        let mut t = FolderTree { selected: Node::Desktop, reveal: Vec::new(), expanded: Default::default(), children: Default::default(), has_sub: Default::default(), list };
        t.open_to(start);
        t
    }

    /// Whether a node shows an expand box before it is opened, asked once
    /// (the shell's SFGAO_HASSUBFOLDER, which the file system answers for
    /// any folder that is not empty, hidden entries counted: e.g. «out» with
    /// only records in it and «Contacts» with only its desktop.ini have
    /// one, the empty «WindowsPowerShell» none); the virtual nodes always.
    /// Opened, the box stays only with subfolders.
    fn has_sub(&mut self, n: &Node) -> bool {
        let Node::Dir(p) = n else { return true };
        *self.has_sub.entry(n.clone()).or_insert_with(|| std::fs::read_dir(p).is_ok_and(|mut rd| rd.next().is_some()))
    }

    /// The node's children, read once.
    fn kids(&mut self, n: &Node) -> &[Node] {
        let list = self.list;
        self.children.entry(n.clone()).or_insert_with(|| list(n))
    }

    /// Expand the tree down to `path` and select it (`SelectPath`); a path
    /// not found leaves the Desktop expanded and selected.
    pub fn open_to(&mut self, path: &Path) {
        self.expanded.insert(Node::Desktop);
        self.selected = Node::Desktop;
        let ancestors: Vec<PathBuf> = path.ancestors().map(Path::to_path_buf).collect();
        let Some(root) = ancestors.last().cloned() else { return };
        if !self.kids(&Node::Computer).contains(&Node::Dir(root.clone())) {
            return;
        }
        // All or nothing: a path the shell cannot parse selects nothing.
        let mut opened = vec![Node::Computer];
        let mut at = Node::Dir(root);
        for p in ancestors.iter().rev().skip(1) {
            let next = Node::Dir(p.clone());
            if !self.kids(&at).contains(&next) {
                return;
            }
            opened.push(at);
            at = next;
        }
        // `SelectPath` expands the folder it selects too (e.g. Documents
        // opened on its subfolder).
        opened.push(at.clone());
        self.expanded.extend(opened.iter().cloned());
        self.reveal = opened;
        self.selected = at;
    }

    /// The first row to show once `open_to` has expanded its path, as the
    /// Win32 TreeView scrolls: each expansion in turn brings its last
    /// child into view without taking the expanded folder above the top,
    /// then the selection is made visible. `None` after the first call.
    pub fn take_reveal(&mut self, visible: usize) -> Option<usize> {
        if self.reveal.is_empty() {
            return None;
        }
        let order = std::mem::take(&mut self.reveal);
        let rows = self.rows();
        Some(reveal_top(&rows, &order, &self.selected, visible.max(1)))
    }

    pub fn toggle(&mut self, n: &Node) {
        if !self.expanded.remove(n) {
            self.expanded.insert(n.clone());
        }
    }

    /// The rows shown: (node, depth, expanded, may have children).
    pub fn rows(&mut self) -> Vec<(Node, usize, bool, bool)> {
        let mut out = Vec::new();
        let mut stack = vec![(Node::Desktop, 0usize)];
        while let Some((n, d)) = stack.pop() {
            let open = self.expanded.contains(&n);
            // An unread folder shows its button by the shell's
            // has-subfolder mark (SFGAO_HASSUBFOLDER: no button on a
            // folder without subfolders); a read one when it has some.
            let more = if open || self.children.contains_key(&n) { !self.kids(&n).is_empty() } else { self.has_sub(&n) };
            if open {
                for k in self.kids(&n).to_vec().into_iter().rev() {
                    stack.push((k, d + 1));
                }
            }
            out.push((n, d, open, more));
        }
        out
    }

    /// «Вибрати»'s folder: the selected node's path (none for the virtual
    /// Desktop / computer nodes — GetItemPath fails there).
    pub fn chosen(&self) -> Option<&Path> {
        match &self.selected {
            Node::Dir(p) => Some(p),
            _ => None,
        }
    }
}

/// [`FolderTree::take_reveal`]'s scrolling over `rows`.
fn reveal_top(rows: &[(Node, usize, bool, bool)], order: &[Node], selected: &Node, visible: usize) -> usize {
    let mut top = 0;
    for n in order {
        let Some(r) = rows.iter().position(|x| x.0 == *n) else { continue };
        let d = rows[r].1;
        let last = rows[r + 1..].iter().take_while(|x| x.1 > d).enumerate().filter(|(_, x)| x.1 == d + 1).map(|(k, _)| r + 1 + k).last().unwrap_or(r);
        if last >= top + visible {
            top = r.min(last + 1 - visible);
        }
    }
    if let Some(s) = rows.iter().position(|x| x.0 == *selected) {
        if s < top {
            top = s;
        } else if s >= top + visible {
            top = s + 1 - visible;
        }
    }
    top
}

/// A running scan: its cancel flag, result channel and worker thread.
type Scan = (Arc<AtomicBool>, mpsc::Receiver<Vec<Found>>, std::thread::JoinHandle<()>);

/// The dialog's state.
pub struct Finder {
    /// The scanned folder (Path): set only by «Вибрати».
    pub folder: PathBuf,
    pub tree: FolderTree,
    pub recursive: bool,
    pub station: Pick,
    pub block: Pick,
    pub from: Stamp,
    pub to: Stamp,
    pub files: Vec<Found>,
    pub selected: Vec<usize>,
    pub sort: (Column, bool),
    /// The list's order after a header click, for the filter it was made
    /// under: the refill (after a scan or a filter change)
    /// lists the matches in scan order and nothing re-sorts them — only a
    /// header click sorts (LVM_SORTITEMS).
    sorted: Option<(Filter, Vec<usize>)>,
    /// Off Windows: the files awaiting our stand-in for the shell's delete
    /// prompt, and whether Shift was held (permanent).
    pub confirm_delete: Option<(Vec<PathBuf>, bool)>,
    scanning: Option<Scan>,
}

impl Finder {
    pub fn new(folder: PathBuf, recursive: bool, station: String, block: String) -> Finder {
        let mut f = Finder {
            tree: FolderTree::new(&folder, fs_children),
            folder,
            recursive,
            station: Pick::from_saved(station),
            block: Pick::from_saved(block),
            // Both pickers start at the members' zero time — 1 January 1970
            // (with no file found they show «1 січня 1970 р.»; a scan
            // that finds files sets the files' earliest / latest, `poll`).
            from: Stamp::EPOCH,
            to: Stamp::EPOCH,
            files: Vec::new(),
            selected: Vec::new(),
            // The opening sort — Дата ascending — runs before the scan
            // fills the list, so it sorts nothing but sets the arrow.
            sort: (Column::Date, false),
            sorted: None,
            confirm_delete: None,
            scanning: None,
        };
        f.rescan();
        f
    }

    /// Start a scan, cancelling and joining a running one first.
    pub fn rescan(&mut self) {
        self.stop();
        let (cancel, (tx, rx)) = (Arc::new(AtomicBool::new(false)), mpsc::channel());
        let (root, rec, c) = (self.folder.clone(), self.recursive, cancel.clone());
        let handle = std::thread::spawn(move || {
            let _ = tx.send(scan(&root, rec, &c));
        });
        self.files.clear();
        self.selected.clear();
        self.sorted = None;
        self.scanning = Some((cancel, rx, handle));
    }

    pub fn stop(&mut self) {
        if let Some((cancel, _, handle)) = self.scanning.take() {
            cancel.store(true, Ordering::Relaxed);
            let _ = handle.join();
        }
    }

    pub fn busy(&self) -> bool {
        self.scanning.is_some()
    }

    /// Collect a finished scan: the date range becomes the files' earliest /
    /// latest times; a saved station / block survives when still listed
    /// (prefix match), else «Усі».
    pub fn poll(&mut self) {
        let Some((_, rx, _)) = &self.scanning else { return };
        let Ok(files) = rx.try_recv() else { return };
        self.stop();
        self.files = files;
        if let (Some(lo), Some(hi)) = (self.files.iter().map(|f| f.time).min(), self.files.iter().map(|f| f.time).max()) {
            self.from = lo;
            self.to = hi;
        }
        let (stations, blocks) = (self.stations(), self.blocks());
        // The saved text re-picked by CB_FINDSTRING: a
        // case-insensitive prefix, searched from after «Усі» and wrapping to
        // it last — an empty text takes the first real entry; no match «Усі».
        for (cur, list) in [(&mut self.station, stations), (&mut self.block, blocks)] {
            // «All» stays; a saved name is looked for (an empty one takes the first entry).
            if let Pick::Name(name) = cur {
                let want = name.to_lowercase();
                *cur = list.iter().find(|v| v.to_lowercase().starts_with(&want)).cloned().map_or(Pick::All, Pick::Name);
            }
        }
        self.sorted = None;
    }

    fn uniq(&self, f: impl Fn(&Found) -> &str) -> Vec<String> {
        let set: std::collections::BTreeSet<String> = self.files.iter().map(|x| f(x).to_string()).collect();
        set.into_iter().collect()
    }

    pub fn stations(&self) -> Vec<String> {
        self.uniq(|f| &f.station)
    }

    pub fn blocks(&self) -> Vec<String> {
        self.uniq(|f| &f.block)
    }

    fn filter(&self) -> Filter {
        (self.station.clone(), self.block.clone(), self.from, self.to)
    }

    /// Indices of the listed rows: the matches in scan order, or the order
    /// of the last header click while the filter is unchanged.
    pub fn rows(&self) -> Vec<usize> {
        if let Some((f, v)) = &self.sorted {
            if *f == self.filter() {
                return v.clone();
            }
        }
        (0..self.files.len()).filter(|&i| passes(&self.files[i], &self.station, &self.block, self.from, self.to)).collect()
    }

    /// A header click: the column ascending, again
    /// descending; the listed rows sorted by it — descending with the
    /// comparison reversed, so equal keys keep their order.
    pub fn click_sort(&mut self, col: Column) {
        self.sort = if self.sort.0 == col { (col, !self.sort.1) } else { (col, false) };
        let key = |i: usize| {
            let f = &self.files[i];
            match col {
                Column::Name => (f.name.clone(), Stamp::default()),
                Column::Station => (f.station.clone(), Stamp::default()),
                Column::Block => (f.block.clone(), Stamp::default()),
                Column::Date => (String::new(), f.time),
                // «Час» sorts by the time of day only.
                Column::Time => (String::new(), Stamp { h: f.time.h, mi: f.time.mi, s: f.time.s, ..Default::default() }),
            }
        };
        let mut v = self.rows();
        let desc = self.sort.1;
        v.sort_by(|&a, &b| if desc { key(b).cmp(&key(a)) } else { key(a).cmp(&key(b)) });
        self.sorted = Some((self.filter(), v));
    }

    /// `FileFinder/SortMode`: 2 × column + 1 when descending.
    pub fn sort_mode(&self) -> u32 {
        2 * self.sort.0 as u32 + u32::from(self.sort.1)
    }
}

/// The filter a sorted order was made under: station, block, «З:», «До:».
type Filter = (Pick, Pick, Stamp, Stamp);

impl Drop for Finder {
    fn drop(&mut self) {
        self.stop();
    }
}

impl App {
    /// Open the finder (`Command::ToggleExplorer`), from the settings saved at its last close.
    pub fn open_finder(&mut self) {
        let v = &self.store.view;
        let folder = v.get("FileFinder/Path").map(PathBuf::from).or_else(documents_dir).unwrap_or_else(|| self.explorer_dir.clone());
        let recursive = v.get("FileFinder/IncludeSubdirs").is_some_and(|x| x == "1");
        let station = v.get("FileFinder/StationName").cloned().unwrap_or_default();
        let block = v.get("FileFinder/StationID").cloned().unwrap_or_default();
        self.slots.finder = Some(Finder::new(folder, recursive, station, block));
    }

    /// The finder's «Видалити файли»: the shell's delete (its dialogs of its own) outside the frame; the
    /// list is rescanned once it has finished.
    pub fn finder_delete(&mut self, paths: Vec<PathBuf>, permanent: bool) {
        self.pick(crate::sysdlg::Job::Task(Box::new(move || shell_delete(&paths, permanent))), |app, _, done| {
            if done.is_some() {
                if let Some(f) = app.slots.finder.as_mut() {
                    f.rescan();
                }
            }
        });
    }

    fn close_finder(&mut self) {
        if let Some(mut f) = self.slots.finder.take() {
            f.stop();
            let v = &mut self.store.view;
            v.insert("FileFinder/Path".into(), f.folder.to_string_lossy().into_owned());
            v.insert("FileFinder/IncludeSubdirs".into(), u8::from(f.recursive).to_string());
            v.insert("FileFinder/StationName".into(), f.station.saved());
            v.insert("FileFinder/StationID".into(), f.block.saved());
            v.insert("FileFinder/SortMode".into(), f.sort_mode().to_string());
            self.explorer_dir = f.folder.clone();
            if self.persist {
                self.store.save();
            }
        }
    }

    pub fn finder_window(&mut self, ctx: &egui::Context) {
        // «Відкрити файли» is the default button: Enter presses it,
        // Esc cancels.
        let keys = self.dialog_keys(ctx);
        let Some(f) = self.slots.finder.as_mut() else { return };
        let keys = keys.filter(|_| f.confirm_delete.is_none());
        f.poll();
        if f.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut open_files: Vec<PathBuf> = Vec::new();
        let mut close = keys.is_some();
        if keys == Some(true) {
            open_files = f.selected.iter().map(|&i| f.files[i].path.clone()).collect();
        }
        let mut delete_req: Option<(Vec<PathBuf>, bool)> = None;
        let mut rescan = false;
        let mut open = true;
        // The template's caption, not the menu item's; its
        // 739 × 354 DLU (1109 × 575 px), every control at its rectangle.
        crate::dialogs::dlg(ctx, tr("finder-title"))
            .id(egui::Id::new("fv_finder"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                use crate::dialogs::{dlu, win_button, win_check, win_combo_list, win_label_fit, win_tree, TreeRow, dlg_font};
                use egui::{Pos2, Rect, Stroke, Vec2};
                let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(739, 354), egui::Sense::hover());
                let r = |x, y, w, h| dlu(client, x, y, w, h);
                win_label_fit(ui, r(12, 36, 174, 8), &tr("finder-choose-folder"), false, true);
                // The shell tree (lines, buttons, no lines at the
                // root), in a flat `border` frame on white.
                let tree_r = r(8, 57, 177, 243);
                let rows_t = f.tree.rows();
                let rows: Vec<TreeRow> = rows_t.iter().map(|(node, depth, open, more)| TreeRow { depth: *depth, label: node.label(), has_children: *more, expanded: *open, selected: f.tree.selected == *node }).collect();
                // 16 px rows inside the tree's 1 px frame.
                let top_row = f.tree.take_reveal(((tree_r.shrink(4.0).height() - 2.0) / crate::dialogs::tree_row_h()).floor() as usize);
                // The tab order is the template's: «Відкрити файли»,
                // «Закрити», «Видалити файли», «З:», «До:», «Станція:», «Блок:»,
                // «Вибрати», the list, the check box, the tree.
                crate::dialogs::tab_index(ui, 10);
                let ev = win_tree(ui, tree_r.shrink(4.0), egui::Id::new("finder_tree"), &rows, false, top_row, false, true, &mut |p, cell, k| {
                    let c = cell.center();
                    match rows_t[k].0 {
                        Node::Dir(_) => {
                            let fill = crate::theme::WARNING.gamma_multiply(0.45);
                            p.rect_filled(Rect::from_min_size(c + Vec2::new(-7.0, -4.0), Vec2::new(6.0, 3.0)), 1.0f32, fill);
                            p.rect(Rect::from_min_size(c + Vec2::new(-7.0, -2.0), Vec2::new(14.0, 9.0)), 1.0f32, fill, Stroke::new(1.0f32, crate::theme::WARNING));
                        }
                        _ => {
                            let blue = crate::theme::ACCENT;
                            p.rect(Rect::from_min_size(c + Vec2::new(-7.0, -6.0), Vec2::new(14.0, 9.0)), 1.0f32, crate::theme::CHECKED, Stroke::new(1.0f32, blue));
                            p.hline((c.x - 4.0)..=(c.x + 4.0), c.y + 6.0, Stroke::new(1.5f32, blue));
                        }
                    }
                });
                if let Some(k) = ev.toggled.or(ev.double_clicked.filter(|&k| rows_t[k].3)) {
                    f.tree.toggle(&rows_t[k].0);
                }
                if let Some(k) = ev.clicked {
                    f.tree.selected = rows_t[k].0.clone();
                }
                // «Вибрати»: the tree's folder, rescanned
                // only when it differs (case-sensitively); a virtual node
                // does nothing.
                crate::dialogs::tab_index(ui, 7);
                // The folder text's static (WS_GROUP) begins the span of «Вибрати» and the check box: the
                // wrap from the check box reaches it and stays.
                crate::dialogs::group_static(ui, true, true);
                if win_button(ui, r(12, 306, 40, 13), &tr("finder-select"), false).clicked() {
                    if let Some(p) = f.tree.chosen().filter(|p| p.as_os_str() != f.folder.as_os_str()).map(Path::to_path_buf) {
                        f.folder = p;
                        rescan = true;
                    }
                }
                crate::dialogs::group_continue(ui);
                crate::dialogs::tab_index(ui, 9);
                if win_check(ui, r(72, 307, 111, 11), &tr("finder-recursive"), f.recursive) {
                    f.recursive = !f.recursive;
                    rescan = true;
                }
                // «Папка:» and the folder text's static with its static edge ((160)
                // top and left, white bottom and right).
                win_label_fit(ui, r(195, 12, 36, 11), &tr("finder-folder"), false, true);
                let pr = r(233, 10, 330, 12);
                {
                    let p = ui.painter();
                    p.boxed(pr, 0.0, crate::theme::SUNKEN, egui::Stroke::new(1.0f32, crate::theme::BORDER));
                    p.with_clip_rect(pr.shrink(1.0)).text(Pos2::new(pr.left() + 3.0, pr.center().y), egui::Align2::LEFT_CENTER, f.folder.display().to_string(), dlg_font(), crate::theme::TEXT);
                }
                for (k, (lr, cr)) in [((194, 36, 36, 11), (233, 34, 118, 265)), ((354, 36, 25, 11), (380, 34, 116, 265))].into_iter().enumerate() {
                    let (label, value) = if k == 0 { (tr("finder-station"), &mut f.station) } else { (tr("finder-block"), &mut f.block) };
                    win_label_fit(ui, r(lr.0, lr.1, lr.2, lr.3), &label, false, true);
                    let mut items = vec![tr("finder-all")];
                    let list: std::collections::BTreeSet<String> = f.files.iter().map(|x| if k == 0 { x.station.clone() } else { x.block.clone() }).collect();
                    items.extend(list);
                    let at = match &*value {
                        Pick::All => 0,
                        Pick::Name(n) => items.iter().skip(1).position(|it| it == n).map_or(0, |i| i + 1),
                    };
                    crate::dialogs::group_continue(ui);
                    crate::dialogs::tab_index(ui, 5 + k as u32);
                    if let Some(pick) = win_combo_list(ui, r(cr.0, cr.1, cr.2, cr.3), egui::Id::new(("finder_combo", k)), &items, at, true) {
                        *value = if pick == 0 { Pick::All } else { Pick::Name(items[pick].clone()) };
                    }
                }
                // A date change refilters.
                win_label_fit(ui, r(496, 36, 20, 9), &tr("finder-from"), true, true);
                // One span from «Відкрити файли» to the second combo box (the template).
                crate::dialogs::group_continue(ui);
                crate::dialogs::tab_index(ui, 3);
                date_picker(ui, r(517, 34, 94, 12), "from", &mut f.from);
                win_label_fit(ui, r(612, 36, 22, 9), &tr("finder-to"), true, true);
                crate::dialogs::group_continue(ui);
                crate::dialogs::tab_index(ui, 4);
                date_picker(ui, r(636, 34, 94, 12), "to", &mut f.to);
                // The list (report, grid lines): a `border` frame, a
                // 24 px header with `border` separators 2 px inside each column
                // and the sort image after its column's text, columns 257,
                // 256, 85, 85, 85 px, 17 px rows ruled in `sunken` down the
                // whole list; the file's image at +4, its name at +18.
                let lr = r(198, 57, 532, 243);
                let inner = lr.shrink(1.0);
                let rows = f.rows();
                {
                    let p = ui.painter();
                    p.boxed(lr, 0.0, crate::theme::WINDOW, egui::Stroke::new(1.0f32, crate::theme::BORDER));
                }
                // At > 100 % the columns at the base units, the header and
                // rows from the font's height (24 / 17 px at 100 %).
                use crate::dpi::dx;
                let cols = [
                    (Column::Name, tr("finder-col-name"), dx(257.0)),
                    (Column::Station, tr("finder-col-station"), dx(256.0)),
                    (Column::Block, tr("finder-col-block"), dx(85.0)),
                    (Column::Date, tr("finder-col-date"), dx(85.0)),
                    (Column::Time, tr("finder-col-time"), dx(85.0)),
                ];
                let by = crate::dpi::base_units().1 as f32;
                let (hdr_h, row_h) = (by + 11.0, by + 4.0);
                let grid = Stroke::new(1.0f32, crate::theme::SUNKEN);
                let mut x = inner.left();
                let mut xs = Vec::new();
                for (col, label, w) in cols {
                    let h = Rect::from_min_size(Pos2::new(x, inner.top()), Vec2::new(w, hdr_h));
                    xs.push((x, w));
                    let p = ui.painter();
                    p.vline(h.right() - 1.5, h.y_range(), Stroke::new(1.0f32, crate::theme::BORDER));
                    p.vline(h.right() - 0.5, h.bottom()..=inner.bottom(), grid);
                    // The text's room: the column less its inset and the sort image (registered as slots).
                    let (shown, font) = crate::dialogs::fit_dlg(ui, &label, w - 6.0 - 27.0);
                    let p = ui.painter();
                    let t = p.with_clip_rect(h).text(Pos2::new(h.left() + 6.0, h.center().y), egui::Align2::LEFT_CENTER, shown, font, crate::theme::TEXT);
                    if f.sort.0 == col {
                        // The sort image (ours: a pale box with a
                        // triangle) after the text.
                        let b = Rect::from_min_size(Pos2::new(t.right() + 13.0, h.center().y - 6.0), Vec2::splat(12.0));
                        p.rect_filled(b, 3.0, crate::theme::SUNKEN);
                        let c = b.center();
                        // Ascending points down (e.g. SortMode 6, Дата ascending).
                        let s = if f.sort.1 { -1.0 } else { 1.0 };
                        p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-3.0, -1.5 * s), c + Vec2::new(3.0, -1.5 * s), c + Vec2::new(0.0, 1.5 * s)], crate::theme::ACCENT, Stroke::NONE));
                    }
                    if ui.interact(h, ui.id().with(("finder_hdr", col as u32)), egui::Sense::click()).clicked() {
                        f.click_sort(col);
                    }
                    x += w;
                }
                let mut y = inner.top() + hdr_h + row_h - 0.5;
                while y < inner.bottom() {
                    ui.painter().hline(inner.x_range(), y, grid);
                    y += row_h;
                }
                let list_id = egui::Id::new("finder_list");
                ui.interact(Rect::from_min_max(Pos2::new(inner.left(), inner.top() + hdr_h), inner.max), list_id, egui::Sense::click());
                // «Вибрати», the list and the check box are one span (the template).
                crate::dialogs::group_continue(ui);
                crate::dialogs::tab_index(ui, 8);
                crate::dialogs::tab_stop(ui, list_id, crate::dialogs::StopKind::Other);
                if f.busy() {
                    win_label_fit(ui, r(431, 180, 150, 10), &tr("finder-searching"), false, true);
                }
                let (ctrl, shift) = ui.input(|i| (i.modifiers.command || i.modifiers.ctrl, i.modifiers.shift));
                let body = Rect::from_min_max(Pos2::new(inner.left(), inner.top() + hdr_h), inner.max);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| {
                    egui::ScrollArea::vertical().id_salt("finder_list").show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        for &i in &rows {
                            let (row, resp) = ui.allocate_exact_size(Vec2::new(body.width(), row_h), egui::Sense::click());
                            let x = &f.files[i];
                            let sel = f.selected.contains(&i);
                            let p = ui.painter();
                            if sel {
                                p.rect_filled(Rect::from_min_size(row.min, Vec2::new(xs[4].0 + xs[4].1 - inner.left() - 1.0, row_h - 1.0)), 3.0, crate::theme::CHECKED);
                            }
                            let ink = if sel { crate::theme::ACCENT } else { crate::theme::TEXT };
                            // The file's image: a page, green for an
                            // oscillogram description.
                            let ic = Rect::from_min_size(row.min + Vec2::new(4.0, 0.5 + ((row_h - 17.0) / 2.0).floor()), Vec2::new(12.0, 15.0));
                            p.rect(ic, 1.0, crate::theme::WINDOW, Stroke::new(1.0f32, crate::theme::MUTED));
                            let texts = [x.name.clone(), x.station.clone(), x.block.clone(), x.time.date(), x.time.time()];
                            for (k, t) in texts.into_iter().enumerate() {
                                let (cx, cw) = xs[k];
                                let cell = Rect::from_min_size(Pos2::new(cx, row.top()), Vec2::new(cw - 1.0, row_h - 1.0));
                                let at = Pos2::new(cx + if k == 0 { 18.0 } else { 6.0 }, row.top() + ((row_h - 1.0) / 2.0).floor());
                                p.with_clip_rect(cell).text(at, egui::Align2::LEFT_CENTER, t, dlg_font(), ink);
                            }
                            // A double click with a selection acts as the open
                            // button — every selected file opens (the first click of
                            // the double-click has set the selection).
                            if resp.double_clicked() {
                                if !f.selected.contains(&i) {
                                    f.selected = vec![i];
                                }
                                open_files = f.selected.iter().map(|&j| f.files[j].path.clone()).collect();
                            } else if resp.clicked() {
                                if ctrl {
                                    if sel {
                                        f.selected.retain(|&j| j != i);
                                    } else {
                                        f.selected.push(i);
                                    }
                                } else if shift && !f.selected.is_empty() {
                                    let last = *f.selected.last().unwrap();
                                    let (a, b) = (rows.iter().position(|&j| j == last).unwrap_or(0), rows.iter().position(|&j| j == i).unwrap_or(0));
                                    f.selected = rows[a.min(b)..=a.max(b)].to_vec();
                                } else {
                                    f.selected = vec![i];
                                }
                            }
                        }
                    });
                });
                // Neither button is ever greyed (the finder only enables
                // and disables its list).
                crate::dialogs::tab_index(ui, 2);
                if win_button(ui, r(198, 306, 83, 14), &tr("finder-delete"), false).clicked() && !f.selected.is_empty() {
                    // Every selected file and its companions in
                    // one shell delete — to the recycle bin unless Shift is
                    // held; the shell asks, not the program.
                    let paths: Vec<PathBuf> = companions_of_all(&f.selected.iter().map(|&i| f.files[i].path.clone()).collect::<Vec<_>>());
                    let permanent = ui.input(|i| i.modifiers.shift);
                    if cfg!(windows) {
                        delete_req = Some((paths, permanent));
                    } else {
                        f.confirm_delete = Some((paths, permanent));
                    }
                }
                // The open button: stop the scan, open every selected file, close —
                // with nothing selected it only closes.
                crate::dialogs::tab_index(ui, 0);
                if win_button(ui, r(552, 306, 83, 14), &tr("finder-open"), true).clicked() {
                    open_files = f.selected.iter().map(|&i| f.files[i].path.clone()).collect();
                    close = true;
                }
                crate::dialogs::tab_index(ui, 1);
                if win_button(ui, r(648, 306, 83, 14), &tr("finder-close"), false).clicked() {
                    close = true;
                }
            });
        // Off Windows there is no shell prompt: ours stands in, a message
        // box over the finder.
        if let Some(f) = self.slots.finder.as_mut() {
            if let Some((paths, permanent)) = f.confirm_delete.clone() {
                let text = tr_args(if permanent { "finder-confirm-permanent" } else { "finder-confirm-trash" }, &[("count", paths.len().into())]);
                let (yes, no) = (tr("finder-yes"), tr("finder-no"));
                crate::dialogs::dlg(ctx, crate::app::APP_TITLE).id(egui::Id::new("finder_confirm")).margin(0.0).collapsible(false).resizable(false).order(egui::Order::Foreground).show(ctx, |ui| {
                    match crate::dialogs::message_box(ui, crate::dialogs::MsgIcon::Question, &text, &[&yes, &no]) {
                        Some(0) => {
                            delete_req = Some((paths, permanent));
                            f.confirm_delete = None;
                        }
                        Some(_) => f.confirm_delete = None,
                        None => {}
                    }
                });
            }
        }
        // The shell's delete shows dialogs of its own: outside the frame (#190); the list is rescanned once it ends.
        if let Some((paths, permanent)) = delete_req {
            self.finder_delete(paths, permanent);
        }
        if rescan {
            if let Some(f) = self.slots.finder.as_mut() {
                f.rescan();
            }
        }
        if !open || close || !open_files.is_empty() {
            self.close_finder();
        }
        for p in open_files {
            self.load_comtrade_path(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "ПС Заря,Рег-1,1999\n2,1A,1D\n1,Ia,a,,A,1,0,0,-1,1,1,1,S\n1,D1,,,0\n50\n1\n1000,10\n17/08/2008,13:59:10.322588\n17/08/2008,13:59:10.422588\nASCII\n1\n";

    #[test]
    fn long_dates_and_weekdays() {
        let _iso = crate::i18n::isolate();
        let st = Stamp { y: 2026, mo: 10, d: 23, h: 14, mi: 5, s: 0 };
        assert_eq!(st.long_date(), "23 жовтня 2026 р.");
        crate::i18n::set_language("en");
        assert_eq!(st.long_date(), "October 23, 2026");
        assert_eq!((tr("finder-weekday-5"), tr("finder-month-3")), ("Fri".to_owned(), "March".to_owned()));
        assert_eq!(weekday(2026, 10, 23), 4, "a Friday");
        assert_eq!(weekday(2024, 2, 29), 3, "a Thursday");
        assert_eq!((month_days(2024, 2), month_days(1900, 2), month_days(2000, 2)), (29, 28, 29));
    }

    /// The focused date field highlights the day, never digits of the year, whichever comes first.
    #[test]
    fn the_day_is_found_outside_the_year() {
        assert_eq!(day_start("23 жовтня 2026 р.", "23"), Some(0));
        assert_eq!(day_start("October 23, 2026", "23"), Some(8));
        assert_eq!(day_start("2026 October 2", "2"), Some(13), "the year's digits are not the day");
        assert_eq!(day_start("2020, 20 May", "20"), Some(6));
        assert_eq!(day_start("May 2026", "7"), None);
    }

    /// The folder pane: opened down to the start folder, children read on
    /// expanding, the virtual nodes not choosable.
    #[test]
    fn folder_tree_opens_to_the_start_folder() {
        fn list(n: &Node) -> Vec<Node> {
            let d = |s: &str| Node::Dir(PathBuf::from(s));
            match n {
                Node::Desktop => vec![Node::Computer, d("/home/u")],
                Node::Computer => vec![d("/")],
                Node::Dir(p) if p == Path::new("/") => vec![d("/data"), d("/home")],
                Node::Dir(p) if p == Path::new("/data") => vec![d("/data/rec")],
                _ => vec![],
            }
        }
        let mut t = FolderTree::new(Path::new("/data/rec"), list);
        assert_eq!(t.selected, Node::Dir(PathBuf::from("/data/rec")));
        let rows: Vec<(String, usize)> = t.rows().into_iter().map(|(n, d, ..)| (n.label(), d)).collect();
        assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), [tr("finder-desktop").as_str(), tr("finder-computer").as_str(), "/", "data", "rec", "home", "u"]);
        assert_eq!(rows[4].1, 4, "rec under data under / under the computer");
        t.selected = Node::Computer;
        assert_eq!(t.chosen(), None, "GetItemPath fails on a virtual node");
        // A folder not reachable: the Desktop.
        let t = FolderTree::new(Path::new("/nowhere/x"), list);
        assert_eq!(t.selected, Node::Desktop);
    }

    /// A tree measured on Windows: opened to C:\Users\devuser\Documents (the 18th of
    /// devuser's 30 folders) with 24 rows shown, devuser's expansion scrolls
    /// it to the top row; Documents is expanded on its subfolder and in view.
    #[test]
    fn the_tree_scrolls_as_the_treeview_opening_its_path() {
        fn list(n: &Node) -> Vec<Node> {
            let d = |s: &str| Node::Dir(PathBuf::from(s));
            match n {
                Node::Desktop => vec![Node::Computer],
                Node::Computer => vec![d("/")],
                Node::Dir(p) if p == Path::new("/") => ["inetpub", "PerfLogs", "Program Files", "Program Files (x86)", "Users"].iter().map(|x| d(&format!("/{x}"))).collect(),
                Node::Dir(p) if p == Path::new("/Users") => ["a", "b", "c", "devuser"].iter().map(|x| d(&format!("/Users/{x}"))).collect(),
                Node::Dir(p) if p == Path::new("/Users/devuser") => (0..30).map(|k| d(&format!("/Users/devuser/{}", if k == 17 { "Documents".to_string() } else { format!("f{k:02}") }))).collect(),
                Node::Dir(p) if p == Path::new("/Users/devuser/Documents") => vec![d("/Users/devuser/Documents/WindowsPowerShell")],
                _ => vec![],
            }
        }
        let mut t = FolderTree::new(Path::new("/Users/devuser/Documents"), list);
        let top = t.take_reveal(24).expect("scrolled once");
        let rows = t.rows();
        assert_eq!(rows[top].0.label(), "devuser");
        let docs = rows.iter().position(|r| r.0.label() == "Documents").unwrap();
        assert!(rows[docs].2 && rows[docs + 1].0.label() == "WindowsPowerShell", "the selected folder expanded");
        assert!(docs < top + 24);
        assert_eq!(t.take_reveal(24), None, "only on opening");
    }

    #[test]
    fn comtrade_header_dates_go_by_the_revision() {
        // `.cfg`: 17/08 → month 17 > 12 → swapped to 17 August.
        let (st, bl, t) = read_comtrade_header(CFG, false).unwrap();
        assert_eq!((st.as_str(), bl.as_str()), ("ПС Заря", "Рег-1"));
        assert_eq!((t.y, t.mo, t.d, t.h, t.mi, t.s), (2008, 8, 17, 13, 59, 10));
        let cfg = CFG.replace("17/08/2008,13", "03/04/08,13");
        for (rev, month) in [(",1991", 3), ("", 3), (",1999", 4), (",2013", 4)] {
            let cfg = cfg.replace(",1999", rev);
            let cff = format!("--- file type: CFG ---\r\n{cfg}");
            for t in [read_comtrade_header(&cfg, false), read_comtrade_header(&cff, true)] {
                let t = t.unwrap().2;
                assert_eq!((t.y, t.mo, t.d), (2008, month, 7 - month), "{rev}");
            }
        }
        assert_eq!(read_comtrade_header(&cfg.replace("03/04/08", "03/04/98"), false).unwrap().2.y, 1998);
        let no_block = CFG.replace("ПС Заря,Рег-1,1999", "ПС Заря");
        assert_eq!(read_comtrade_header(&no_block, false).unwrap().1, "-");
    }

    #[test]
    fn day_filters() {
        let t = Stamp { y: 2021, mo: 2, d: 1, h: 9, mi: 15, s: 30 };
        let f = Found { path: "x".into(), name: "x".into(), station: "Версия 2.6".into(), block: "-".into(), time: t };
        let day = |d| Stamp { y: 2021, mo: 2, d, ..Default::default() };
        assert!(passes(&f, &Pick::All, &Pick::All, day(1), day(1)), "the whole last day is included");
        assert!(!passes(&f, &Pick::All, &Pick::All, day(2), day(3)));
        assert!(!passes(&f, &Pick::Name("другая".into()), &Pick::All, day(1), day(1)));
        assert_eq!(day(28).next_day(), Stamp { y: 2021, mo: 3, d: 1, ..Default::default() });
    }

    /// «All» is a state: the settings file still writes and reads «Все» for it (old files load), a name is kept
    /// as it is, and the combo's label «All» is the interface language's, never compared as text.
    #[test]
    fn all_is_a_state_with_the_settings_files_old_spelling() {
        let _iso = crate::i18n::isolate();
        assert_eq!(Pick::from_saved("Все".into()), Pick::All);
        assert_eq!(Pick::from_saved("Станція 1".into()), Pick::Name("Станція 1".into()));
        assert_eq!((Pick::All.saved(), Pick::Name("S".into()).saved()), ("Все".to_owned(), "S".to_owned()));
        let f = Found { path: "x".into(), name: "x".into(), station: "Все".into(), block: "-".into(), time: Stamp::EPOCH };
        let day = Stamp::EPOCH;
        assert!(passes(&f, &Pick::All, &Pick::All, day, day));
        assert!(passes(&f, &Pick::Name("Все".into()), &Pick::All, day, day), "a station really named so is a name");
        assert_eq!((tr("finder-all"), { crate::i18n::set_language("en"); tr("finder-all") }), ("Усі".to_owned(), "All".to_owned()));
    }

    /// The list keeps the scan order until a header click sorts it; a
    /// filter change (a refill) brings the scan order back; `SortMode` is
    /// 2 × column + descending.
    #[test]
    fn sorted_only_by_a_header_click() {
        let dir = std::env::temp_dir().join(format!("fv_finder_sort_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut f = Finder::new(dir.clone(), false, String::new(), String::new());
        while f.busy() {
            f.poll();
        }
        let stamp = |d: u32| Stamp { y: 2024, mo: 1, d, ..Default::default() };
        let found = |name: &str, st: &str, d: u32| Found { path: name.into(), name: name.into(), station: st.into(), block: String::new(), time: stamp(d) };
        f.files = vec![found("b", "S1", 3), found("a", "S2", 1), found("c", "S1", 2)];
        (f.station, f.block, f.from, f.to) = (Pick::All, Pick::All, stamp(1), stamp(3));
        assert_eq!(f.rows(), [0, 1, 2], "scan order, though the arrow says Date ▲");
        f.click_sort(Column::Name);
        assert_eq!(f.rows(), [1, 0, 2]);
        f.click_sort(Column::Name);
        assert_eq!((f.rows(), f.sort_mode()), (vec![2, 0, 1], 1));
        f.station = Pick::Name("S1".into());
        assert_eq!(f.rows(), [0, 2], "a refill lists in scan order");
        f.click_sort(Column::Date);
        assert_eq!((f.rows(), f.sort_mode()), (vec![2, 0], 6));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn scan_finds_known_kinds_and_companions() {
        let dir = std::env::temp_dir().join(format!("fv_finder_{}", std::process::id()));
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("a.cfg"), CFG).unwrap();
        std::fs::write(dir.join("a.dat"), "1,0,0,0\n").unwrap();
        std::fs::write(dir.join("a.hdr"), "").unwrap();
        std::fs::write(sub.join("b.CFG"), CFG).unwrap();
        std::fs::write(dir.join("c.txt"), "x").unwrap();
        // An OSC2 file is not listed (#59): it cannot be opened.
        let mut osc = vec![2u8, 6, 1];
        osc.resize(128, 0);
        osc.extend([0, 0, 0, 0, 0, 0x45, 0x30, 0x15, 0x09, 0x01, 0x02, 0x21]);
        osc.resize(256, 0);
        std::fs::write(dir.join("d.osc"), osc).unwrap();
        let none = AtomicBool::new(false);
        assert_eq!(scan(&dir, false, &none).len(), 1);
        let all = scan(&dir, true, &none);
        assert_eq!(all.len(), 2, "subfolders only when asked; .txt ignored");
        let c = companions(&dir.join("a.cfg"));
        assert_eq!(c.len(), 3, "{c:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Shift+delete removes the file and its companions for good (the
    /// recycle-bin path goes through the desktop's trash, not tested here).
    #[cfg(not(windows))]
    #[test]
    fn shift_delete_removes_the_companions() {
        let dir = std::env::temp_dir().join(format!("fv_finder_del_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.cfg"), CFG).unwrap();
        std::fs::write(dir.join("a.dat"), "1,0,0,0\n").unwrap();
        std::fs::write(dir.join("b.cfg"), CFG).unwrap();
        assert!(shell_delete(&companions(&dir.join("a.cfg")), true));
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["b.cfg"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shell delete is a request: it returns at once, and the list is rescanned only after the
    /// delete has finished.
    #[test]
    fn the_shell_delete_runs_outside_the_frame_and_rescans_after() {
        let (_guard, answer) = crate::sysdlg::testing::gate();
        let ctx = egui::Context::default();
        let mut app = crate::app::App::new();
        app.persist = false;
        app.open_finder();
        app.slots.finder.as_mut().unwrap().stop();
        app.finder_delete(vec![PathBuf::from("synthetic.cfg")], true);
        assert!(app.sysdlg_busy(), "the delete is pending");
        assert!(!app.slots.finder.as_ref().unwrap().busy(), "no rescan before it finished");
        answer.send(Some((PathBuf::new(), None))).unwrap();
        for _ in 0..400 {
            app.poll_sysdlg(&ctx);
            if !app.sysdlg_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.slots.finder.as_ref().unwrap().busy(), "rescanning after");
        app.slots.finder.as_mut().unwrap().stop();
    }
}
