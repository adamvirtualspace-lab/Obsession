//! App-level settings that live outside any vault, in
//! `%APPDATA%\Obsession`: the last vault, the vaults opened before (for the
//! vault switcher, `vaults.txt`), and this computer's preferences (compact
//! mode, the file tree's width, whether it shows, its sort and which of its
//! sections are open). Written when they change, never while idle.

use std::fs;
use std::path::PathBuf;

use obsession_core::vaults::VaultList;

fn vaults_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Obsession").join("vaults.txt"))
}

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Obsession").join("last_vault.txt"))
}

fn prefs_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Obsession").join("prefs.txt"))
}

/// The file tree's width when nothing is saved.
pub const SIDEBAR_WIDTH: u32 = 260;

/// This computer's preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefs {
    pub compact: bool,
    /// The file tree's width in logical pixels.
    pub sidebar_width: u32,
    pub sidebar_hidden: bool,
    /// The file tree lists notes newest first (folders stay by name).
    pub sort_modified: bool,
    /// The Tags and Bookmarks sections under the tree are open.
    pub tags_open: bool,
    pub bookmarks_open: bool,
    /// The file tree keeps the open note in view (its locate button).
    pub auto_reveal: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            compact: false,
            sidebar_width: SIDEBAR_WIDTH,
            sidebar_hidden: false,
            sort_modified: false,
            tags_open: false,
            bookmarks_open: true,
            auto_reveal: true,
        }
    }
}

pub fn prefs() -> Prefs {
    let text = prefs_file().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default();
    let mut prefs = Prefs::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        match key.trim() {
            "compact" => prefs.compact = value == "true",
            "sidebar_width" => prefs.sidebar_width = value.parse().unwrap_or(SIDEBAR_WIDTH),
            "sidebar" => prefs.sidebar_hidden = value == "hidden",
            "sort" => prefs.sort_modified = value == "modified",
            "tags" => prefs.tags_open = value == "open",
            "bookmarks" => prefs.bookmarks_open = value == "open",
            "reveal" => prefs.auto_reveal = value != "off",
            _ => {}
        }
    }
    prefs
}

pub fn save_prefs(prefs: Prefs) {
    let Some(file) = prefs_file() else { return };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let open = |on: bool| if on { "open" } else { "closed" };
    let text = format!(
        "compact={}\nsidebar_width={}\nsidebar={}\nsort={}\ntags={}\nbookmarks={}\nreveal={}\n",
        prefs.compact,
        prefs.sidebar_width,
        if prefs.sidebar_hidden { "hidden" } else { "shown" },
        if prefs.sort_modified { "modified" } else { "name" },
        open(prefs.tags_open),
        open(prefs.bookmarks_open),
        if prefs.auto_reveal { "auto" } else { "off" },
    );
    let _ = obsession_core::write::atomic_write(&file, text.as_bytes());
}

pub fn last_vault() -> Option<PathBuf> {
    let path = fs::read_to_string(file()?).ok()?;
    let path = PathBuf::from(path.trim());
    path.is_dir().then_some(path)
}

/// The vaults opened before, most recent first. The first time, the last
/// vault starts the list.
pub fn vaults() -> VaultList {
    match vaults_file().and_then(|f| fs::read_to_string(f).ok()) {
        Some(text) => VaultList::parse(&text),
        None => {
            let mut list = VaultList::default();
            if let Some(last) = last_vault() {
                list.opened(&last);
            }
            list
        }
    }
}

pub fn save_vaults(list: &VaultList) {
    let Some(file) = vaults_file() else { return };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = obsession_core::write::atomic_write(&file, list.to_text().as_bytes());
}

/// `vault` was opened: it's the last vault, and first in the list.
pub fn remember_vault(vault: &std::path::Path) {
    let mut list = vaults();
    if list.opened(vault) || vaults_file().is_some_and(|f| !f.exists()) {
        save_vaults(&list);
    }
    let Some(file) = file() else { return };
    let text = vault.to_string_lossy();
    if fs::read_to_string(&file).is_ok_and(|old| old.trim() == text) {
        return;
    }
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = obsession_core::write::atomic_write(&file, text.as_bytes());
}
