//! The open tabs, kept in `.obsessed/workspace.txt` for this machine only,
//! so the app comes back with the same tabs (and the same one in front).
//!
//! ```text
//! # Obsession workspace: the open tabs, written by the app.
//! tab shots/sh010.md
//!   back shots/_nodes.md
//!   back index.md
//!   forward shots/sh020.md
//! tab
//! tab notes/idea.md
//!   preview
//! focus 1
//! ```
//!
//! Each `tab` line names the note it shows (nothing for an empty tab); the
//! indented lines under it are its history, oldest first (`back`), the
//! notes Forward goes to, nearest first (`forward`), and `preview` for a
//! tab the next opened note replaces. `focus` counts tabs from 0. Lines it
//! doesn't understand are skipped, so later versions can add their own
//! (the splits of milestone 12's item 4).
//!
//! The app writes it when the vault closes or the app does, never while
//! idle.

use std::io;
use std::path::{Path, PathBuf};

use crate::log;
use crate::write::atomic_write;

/// The file, in `.obsessed/`.
pub const FILE: &str = "workspace.txt";

const HEADER: &str = "# Obsession workspace: the open tabs, written by the app.";

/// One tab as the file keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabEntry {
    /// The note it shows, or `None` for an empty tab.
    pub rel: Option<String>,
    /// Notes visited before, oldest first.
    pub back: Vec<String>,
    /// Notes Forward goes to, nearest first.
    pub forward: Vec<String>,
    /// A preview tab: the next opened note replaces it.
    pub preview: bool,
}

/// The open tabs and which one is in front.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    pub tabs: Vec<TabEntry>,
    /// Index into `tabs`.
    pub focus: usize,
}

impl Layout {
    /// Reads the file's text.
    pub fn parse(text: &str) -> Self {
        let mut layout = Layout::default();
        for line in text.lines() {
            let indented = line.starts_with([' ', '\t']);
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (word, rest) = line.split_once(' ').map_or((line, ""), |(w, r)| (w, r.trim()));
            let rel = (!rest.is_empty()).then(|| rest.to_owned());
            if !indented {
                match word {
                    "tab" => layout.tabs.push(TabEntry { rel, ..TabEntry::default() }),
                    "focus" => layout.focus = rest.parse().unwrap_or(0),
                    _ => {}
                }
                continue;
            }
            let Some(tab) = layout.tabs.last_mut() else { continue };
            match (word, rel) {
                ("back", Some(rel)) => tab.back.push(rel),
                ("forward", Some(rel)) => tab.forward.push(rel),
                ("preview", _) => tab.preview = true,
                _ => {}
            }
        }
        layout.focus = layout.focus.min(layout.tabs.len().saturating_sub(1));
        layout
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for tab in &self.tabs {
            match &tab.rel {
                Some(rel) => out.push_str(&format!("tab {rel}\n")),
                None => out.push_str("tab\n"),
            }
            for rel in &tab.back {
                out.push_str(&format!("  back {rel}\n"));
            }
            for rel in &tab.forward {
                out.push_str(&format!("  forward {rel}\n"));
            }
            if tab.preview {
                out.push_str("  preview\n");
            }
        }
        if !self.tabs.is_empty() {
            out.push_str(&format!("focus {}\n", self.focus));
        }
        out
    }

    /// Forgets notes that are gone: a tab on one shows nothing, and they
    /// leave every history. Tabs themselves stay, so the focus still counts
    /// right.
    pub fn retain_existing(&mut self, exists: impl Fn(&str) -> bool) {
        for tab in &mut self.tabs {
            if tab.rel.as_deref().is_some_and(|rel| !exists(rel)) {
                tab.rel = None;
            }
            tab.back.retain(|rel| exists(rel));
            tab.forward.retain(|rel| exists(rel));
        }
    }

    pub fn path(root: &Path) -> PathBuf {
        root.join(log::FOLDER).join(FILE)
    }

    /// The vault's tabs, or none if there's no file yet.
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(Self::path(root)).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    /// Writes the file if its text would change (atomically, creating
    /// `.obsessed/` with its `.gitignore` if needed).
    pub fn save(&self, root: &Path) -> io::Result<()> {
        let path = Self::path(root);
        let text = self.to_text();
        if std::fs::read_to_string(&path).is_ok_and(|old| old == text) {
            return Ok(());
        }
        log::ensure(root)?;
        atomic_write(&path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(rel: &str) -> TabEntry {
        TabEntry { rel: Some(rel.to_owned()), ..TabEntry::default() }
    }

    #[test]
    fn round_trip() {
        let layout = Layout {
            tabs: vec![
                TabEntry {
                    rel: Some("shots/sh010.md".into()),
                    back: vec!["shots/_nodes.md".into(), "index.md".into()],
                    forward: vec!["shots/sh020.md".into()],
                    preview: false,
                },
                TabEntry::default(),
                TabEntry { preview: true, ..tab("notes/an idea with spaces.md") },
            ],
            focus: 2,
        };
        let text = layout.to_text();
        assert_eq!(Layout::parse(&text), layout);
        assert!(text.contains("tab notes/an idea with spaces.md\n  preview\n"));
        assert!(text.ends_with("focus 2\n"));
    }

    #[test]
    fn empty() {
        let layout = Layout::default();
        assert_eq!(layout.to_text(), format!("{HEADER}\n"));
        assert_eq!(Layout::parse(&layout.to_text()), layout);
        assert_eq!(Layout::parse(""), layout);
    }

    #[test]
    fn skips_what_it_does_not_know() {
        let text = "# comment\n  back orphan.md\ntab a.md\n  later thing\n  back\npane 1 2\ntab b.md\r\n  forward c.md\r\nfocus x\n";
        let layout = Layout::parse(text);
        assert_eq!(layout.tabs.len(), 2);
        assert_eq!(layout.tabs[0], tab("a.md"));
        assert_eq!(layout.tabs[1].forward, vec!["c.md".to_owned()]);
        assert_eq!(layout.focus, 0);
    }

    #[test]
    fn focus_stays_on_a_tab() {
        let layout = Layout::parse("tab a.md\ntab b.md\nfocus 9\n");
        assert_eq!(layout.focus, 1);
        assert_eq!(Layout::parse("focus 3\n").focus, 0);
    }

    #[test]
    fn forgets_notes_that_are_gone() {
        let mut layout = Layout {
            tabs: vec![
                TabEntry { back: vec!["gone.md".into(), "a.md".into()], forward: vec!["gone.md".into()], ..tab("gone.md") },
                tab("a.md"),
            ],
            focus: 1,
        };
        layout.retain_existing(|rel| rel != "gone.md");
        assert_eq!(layout.tabs[0], TabEntry { back: vec!["a.md".into()], ..TabEntry::default() });
        assert_eq!(layout.tabs[1], tab("a.md"));
        assert_eq!(layout.focus, 1);
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("obsession-workspace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Layout::load(&dir), Layout::default());
        let layout = Layout { tabs: vec![tab("a.md"), tab("b.md")], focus: 1 };
        layout.save(&dir).unwrap();
        assert_eq!(Layout::load(&dir), layout);
        assert!(dir.join(".obsessed").join(".gitignore").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
