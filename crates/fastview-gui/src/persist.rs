//! The program's own settings across runs (in sections named like
//! registry keys: `View`, `Settings Parameters`, the workspace, the MRU …), in a
//! tab-separated text file in the platform configuration directory. The
//! circle / differential block state is not here: it is each record's, in
//! its `.set`.

use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Store {
    /// The program-wide view settings, under `Section/Key` names: `View/AreaScale`, `View/BindVisors`, the recent files
    /// (`MRU/<n>`), the workspace (`Workspace/…`), the print setup (`Print Parameters/…`), the file finder's (`FileFinder/…`), the
    /// planes' characteristics shown or not (`Diagrams/CharacteristicsShown`) and `ChannelsDialog/Formatting`. A record's own
    /// view (XScale, YAnalogSize, RulerState, Sells, PanelWidth) is in its `.set`, not here.
    pub view: HashMap<String, String>,
    /// `Settings Parameters`: Dst folder,
    /// UTC for Comtrade2013, Display Encoding.
    pub settings: HashMap<String, String>,
}

/// `View/RulerState` codes: 0 µs, 1 ms, 2 s, 3 absolute, 4 samples.
pub fn ruler_state(u: crate::app::TimeUnit) -> u8 {
    use crate::app::TimeUnit::*;
    match u {
        Micro => 0,
        Milli => 1,
        Sec => 2,
        Absolute => 3,
        Samples => 4,
    }
}

pub fn time_unit(code: u8) -> Option<crate::app::TimeUnit> {
    use crate::app::TimeUnit::*;
    match code {
        0 => Some(Micro),
        1 => Some(Milli),
        2 => Some(Sec),
        3 => Some(Absolute),
        4 => Some(Samples),
        _ => None,
    }
}

const FILE: &str = "characteristics.tsv";

fn config_file() -> Option<PathBuf> {
    Some(crate::instance::default_dir()?.join(FILE))
}

/// The settings file of the program's earlier name: the new location is read from it, once, while it has no file
/// of its own (the next save writes the new one; the old stays untouched).
fn legacy_file() -> Option<PathBuf> {
    Some(crate::instance::legacy_dir()?.join(FILE))
}

/// Tabs and line breaks cannot appear in a field.
fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

impl Store {
    pub fn parse(text: &str) -> Store {
        let mut st = Store::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["view", k, v] => {
                    st.view.insert(k.to_string(), v.to_string());
                }
                ["settings", k, v] => {
                    st.settings.insert(k.to_string(), v.to_string());
                }
                _ => {}
            }
        }
        st
    }

    /// Keys no longer used: dropped after a load, so the next save does not write them back (the `ApplicationLook`
    /// of the removed looks; the heights of the property grids that stood over the planes).
    pub fn drop_retired(&mut self) {
        for k in ["ApplicationLook", "Circle Diagram\\Properties Height", "Diff Diagram\\Properties Height"] {
            self.view.remove(k);
        }
    }

    pub fn serialize(&self) -> String {
        let mut lines = Vec::new();
        for (k, v) in &self.view {
            lines.push(format!("view\t{}\t{}", clean(k), clean(v)));
        }
        for (k, v) in &self.settings {
            lines.push(format!("settings\t{}\t{}", clean(k), clean(v)));
        }
        lines.sort();
        lines.join("\n") + "\n"
    }

    pub fn load() -> Store {
        Store::load_from(config_file(), legacy_file())
    }

    /// The settings of `current`; when that file is missing, those of `legacy` (the earlier name's location).
    fn load_from(current: Option<PathBuf>, legacy: Option<PathBuf>) -> Store {
        let text = match current {
            Some(c) if c.exists() => std::fs::read_to_string(c).ok(),
            _ => legacy.and_then(|l| std::fs::read_to_string(l).ok()),
        };
        text
            .map(|t| Store::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        #[cfg(test)]
        SAVES.with(|c| c.set(c.get() + 1));
        // Tests count the saves and never write the user's settings file.
        if cfg!(test) {
            return;
        }
        if let Some(p) = config_file() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, self.serialize());
        }
    }
}

#[cfg(test)]
thread_local! {
    /// [`Store::save`] calls on this thread.
    pub static SAVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The retired `ApplicationLook` of the old looks and the grids' heights are ignored when read and not written back.
    #[test]
    fn the_retired_keys_are_dropped() {
        let mut st = Store::parse("view	ApplicationLook	215
view	Circle Diagram\\Properties Height	450
view	Diff Diagram\\Properties Height	120
view	YAnalogSize	121
");
        assert!(st.serialize().contains("ApplicationLook"), "parsed like any key");
        st.drop_retired();
        assert!(!st.serialize().contains("ApplicationLook") && !st.serialize().contains("Properties Height"));
        assert!(st.serialize().contains("YAnalogSize"));
    }

    #[test]
    fn round_trip() {
        let mut st = Store::default();
        st.view.insert("YAnalogSize".into(), "121".into());
        st.settings.insert("Dst folder".into(), "/data/dst".into());
        assert_eq!(Store::parse(&st.serialize()), st);
    }

    /// The settings of the earlier name are read once: while the new location has no file, and never after it has one.
    #[test]
    fn settings_of_the_old_location_are_carried_over_once() {
        let root = std::env::temp_dir().join(format!("castor-carry-{}", std::process::id()));
        let (new, old) = (root.join("castor").join(FILE), root.join("fastview-rea").join(FILE));
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "view\tYAnalogSize\t121\nsettings\tDst folder\t/data/dst\n").unwrap();
        let carried = Store::load_from(Some(new.clone()), Some(old.clone()));
        assert_eq!(carried.view.get("YAnalogSize").map(String::as_str), Some("121"));
        assert_eq!(carried.settings.get("Dst folder").map(String::as_str), Some("/data/dst"));
        // The new location written (as `save` does): it alone speaks from then on.
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        let mut now = Store::default();
        now.view.insert("YAnalogSize".into(), "99".into());
        std::fs::write(&new, now.serialize()).unwrap();
        let after = Store::load_from(Some(new.clone()), Some(old.clone()));
        assert_eq!(after.view.get("YAnalogSize").map(String::as_str), Some("99"));
        assert!(after.settings.is_empty(), "the old file is not merged in again");
        assert!(Store::load_from(Some(root.join("none").join(FILE)), None).view.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
