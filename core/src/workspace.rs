//! The open panes and tabs, kept in `.obsessed/workspace.txt` for this
//! machine only, so the app comes back with the same splits, the same tabs
//! and the same one in front.
//!
//! ```text
//! # Obsession workspace: the open tabs, written by the app.
//! split side-by-side 0.5
//! pane live
//! tab shots/sh010.md
//!   back shots/_nodes.md
//!   back index.md
//!   forward shots/sh020.md
//! tab
//! front 0
//! pane source
//! tab notes/idea.md
//!   preview
//! front 0
//! focus 1
//! ```
//!
//! The panes are written as a tree, a split before its two sides: `split`
//! says how (`side-by-side` or `stacked`) and how much of the room the
//! first side (left or top) takes. Each `pane` line starts a pane, with its
//! view mode; its tabs follow. Each `tab` line names the note it shows
//! (nothing for an empty tab); the indented lines under it are its history,
//! oldest first (`back`), the notes Forward goes to, nearest first
//! (`forward`), and `preview` for a tab the next opened note replaces.
//! `front` is the pane's tab in front, counted from 0; `focus` the pane
//! with the keyboard, counted from 0 in the order written.
//!
//! A file from before splits has no `pane` lines: its tabs are one pane,
//! and its `focus` counts tabs. Lines it doesn't understand are skipped, so
//! later versions can add their own.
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

/// One pane: its tabs, the one in front, and its view mode (a word the app
/// knows: `live`, `source`, `split`, `reading`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaneEntry {
    pub tabs: Vec<TabEntry>,
    /// Index into `tabs`.
    pub front: usize,
    pub mode: Option<String>,
}

/// The panes: one, or the room split in two.
#[derive(Debug, Clone, PartialEq)]
pub enum Tree {
    Pane(PaneEntry),
    Split {
        /// Side by side (a vertical divider), else one above the other.
        side_by_side: bool,
        /// How much of the room `a` (left or top) takes, 0.1 to 0.9.
        ratio: f32,
        a: Box<Tree>,
        b: Box<Tree>,
    },
}

impl Default for Tree {
    fn default() -> Self {
        Tree::Pane(PaneEntry::default())
    }
}

impl Tree {
    /// The panes, left to right and top to bottom (as written).
    pub fn panes(&self) -> Vec<&PaneEntry> {
        match self {
            Tree::Pane(pane) => vec![pane],
            Tree::Split { a, b, .. } => {
                let mut panes = a.panes();
                panes.extend(b.panes());
                panes
            }
        }
    }

    fn panes_mut(&mut self) -> Vec<&mut PaneEntry> {
        match self {
            Tree::Pane(pane) => vec![pane],
            Tree::Split { a, b, .. } => {
                let mut panes = a.panes_mut();
                panes.extend(b.panes_mut());
                panes
            }
        }
    }

    fn write(&self, out: &mut String) {
        match self {
            Tree::Split { side_by_side, ratio, a, b } => {
                let how = if *side_by_side { "side-by-side" } else { "stacked" };
                out.push_str(&format!("split {how} {}\n", (ratio * 1000.0).round() / 1000.0));
                a.write(out);
                b.write(out);
            }
            Tree::Pane(pane) => {
                match &pane.mode {
                    Some(mode) => out.push_str(&format!("pane {mode}\n")),
                    None => out.push_str("pane\n"),
                }
                for tab in &pane.tabs {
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
                if !pane.tabs.is_empty() {
                    out.push_str(&format!("front {}\n", pane.front));
                }
            }
        }
    }
}

/// The panes and which one has the keyboard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub root: Tree,
    /// Index into `root.panes()`.
    pub focus: usize,
}

/// A line of the file that shapes the tree.
enum Item {
    Split(bool, f32),
    Pane(PaneEntry),
}

/// The tree from its items, a split before its two sides; `None` if they
/// don't make one.
fn build(items: &mut std::vec::IntoIter<Item>) -> Option<Tree> {
    match items.next()? {
        Item::Pane(pane) => Some(Tree::Pane(pane)),
        Item::Split(side_by_side, ratio) => {
            let a = build(items)?;
            let b = build(items)?;
            Some(Tree::Split { side_by_side, ratio, a: Box::new(a), b: Box::new(b) })
        }
    }
}

impl Layout {
    /// Reads the file's text.
    pub fn parse(text: &str) -> Self {
        let mut items: Vec<Item> = Vec::new();
        let mut focus = 0;
        let mut panes_written = false;
        for line in text.lines() {
            let indented = line.starts_with([' ', '\t']);
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (word, rest) = line.split_once(' ').map_or((line, ""), |(w, r)| (w, r.trim()));
            let rel = (!rest.is_empty()).then(|| rest.to_owned());
            // The pane being read: the last one started.
            let pane = match items.last_mut() {
                Some(Item::Pane(pane)) => Some(pane),
                _ => None,
            };
            if !indented {
                match word {
                    "split" => {
                        let mut words = rest.split_whitespace();
                        let side_by_side = words.next() != Some("stacked");
                        let ratio = words.next().and_then(|r| r.parse::<f32>().ok()).unwrap_or(0.5);
                        let ratio = if ratio.is_finite() { ratio.clamp(0.1, 0.9) } else { 0.5 };
                        items.push(Item::Split(side_by_side, ratio));
                    }
                    "pane" => {
                        panes_written = true;
                        items.push(Item::Pane(PaneEntry { mode: rel, ..PaneEntry::default() }));
                    }
                    "tab" => {
                        let tab = TabEntry { rel, ..TabEntry::default() };
                        match pane {
                            Some(pane) => pane.tabs.push(tab),
                            None => items.push(Item::Pane(PaneEntry { tabs: vec![tab], ..PaneEntry::default() })),
                        }
                    }
                    "front" => {
                        if let Some(pane) = pane {
                            pane.front = rest.parse().unwrap_or(0);
                        }
                    }
                    "focus" => focus = rest.parse().unwrap_or(0),
                    _ => {}
                }
                continue;
            }
            let Some(tab) = pane.and_then(|p| p.tabs.last_mut()) else { continue };
            match (word, rel) {
                ("back", Some(rel)) => tab.back.push(rel),
                ("forward", Some(rel)) => tab.forward.push(rel),
                ("preview", _) => tab.preview = true,
                _ => {}
            }
        }
        // Before splits, `focus` counted tabs.
        if !panes_written {
            if let Some(Item::Pane(pane)) = items.first_mut() {
                pane.front = focus;
            }
            focus = 0;
        }
        let panes: Vec<PaneEntry> = items
            .iter()
            .filter_map(|item| match item {
                Item::Pane(pane) => Some(pane.clone()),
                Item::Split(..) => None,
            })
            .collect();
        let mut iter = items.into_iter();
        let root = match build(&mut iter) {
            Some(root) if iter.next().is_none() => root,
            // Not a tree: every tab in one pane.
            _ => {
                let mut panes = panes.into_iter();
                let mut pane = panes.next().unwrap_or_default();
                for other in panes {
                    pane.tabs.extend(other.tabs);
                }
                focus = 0;
                Tree::Pane(pane)
            }
        };
        let mut layout = Layout { root, focus };
        layout.clamp();
        layout
    }

    /// Keeps `front` and `focus` pointing at something.
    fn clamp(&mut self) {
        let n = self.root.panes().len();
        self.focus = self.focus.min(n.saturating_sub(1));
        for pane in self.root.panes_mut() {
            pane.front = pane.front.min(pane.tabs.len().saturating_sub(1));
        }
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        if *self == Layout::default() {
            return out;
        }
        self.root.write(&mut out);
        out.push_str(&format!("focus {}\n", self.focus));
        out
    }

    /// Forgets notes that are gone: a tab on one shows nothing, and they
    /// leave every history. Tabs themselves stay, so `front` still counts
    /// right.
    pub fn retain_existing(&mut self, exists: impl Fn(&str) -> bool) {
        for pane in self.root.panes_mut() {
            for tab in &mut pane.tabs {
                if tab.rel.as_deref().is_some_and(|rel| !exists(rel)) {
                    tab.rel = None;
                }
                tab.back.retain(|rel| exists(rel));
                tab.forward.retain(|rel| exists(rel));
            }
        }
    }

    pub fn path(root: &Path) -> PathBuf {
        root.join(log::FOLDER).join(FILE)
    }

    /// The vault's panes, or one empty pane if there's no file yet.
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

    fn pane(tabs: Vec<TabEntry>, front: usize, mode: &str) -> Tree {
        Tree::Pane(PaneEntry { tabs, front, mode: Some(mode.to_owned()) })
    }

    #[test]
    fn round_trip() {
        let layout = Layout {
            root: Tree::Split {
                side_by_side: true,
                ratio: 0.4,
                a: Box::new(pane(
                    vec![
                        TabEntry {
                            rel: Some("shots/sh010.md".into()),
                            back: vec!["shots/_nodes.md".into(), "index.md".into()],
                            forward: vec!["shots/sh020.md".into()],
                            preview: false,
                        },
                        TabEntry::default(),
                    ],
                    1,
                    "live",
                )),
                b: Box::new(Tree::Split {
                    side_by_side: false,
                    ratio: 0.75,
                    a: Box::new(pane(vec![TabEntry { preview: true, ..tab("notes/an idea with spaces.md") }], 0, "source")),
                    b: Box::new(pane(vec![], 0, "reading")),
                }),
            },
            focus: 2,
        };
        let text = layout.to_text();
        assert_eq!(Layout::parse(&text), layout);
        assert!(text.contains("split side-by-side 0.4\npane live\ntab shots/sh010.md\n"));
        assert!(text.contains("split stacked 0.75\npane source\ntab notes/an idea with spaces.md\n  preview\nfront 0\n"));
        assert!(text.ends_with("pane reading\nfocus 2\n"));
        assert_eq!(layout.root.panes().len(), 3);
    }

    #[test]
    fn empty() {
        let layout = Layout::default();
        assert_eq!(layout.to_text(), format!("{HEADER}\n"));
        assert_eq!(Layout::parse(&layout.to_text()), layout);
        assert_eq!(Layout::parse(""), layout);
    }

    #[test]
    fn reads_a_file_from_before_splits() {
        let layout = Layout::parse("tab a.md\n  back z.md\ntab b.md\n  preview\nfocus 1\n");
        let Tree::Pane(only) = &layout.root else { panic!("one pane") };
        assert_eq!(only.tabs.len(), 2);
        assert_eq!(only.tabs[0].back, vec!["z.md".to_owned()]);
        assert!(only.tabs[1].preview);
        assert_eq!(only.front, 1);
        assert_eq!(only.mode, None);
        assert_eq!(layout.focus, 0);
    }

    #[test]
    fn skips_what_it_does_not_know() {
        let text = "# comment\n  back orphan.md\ntab a.md\n  later thing\n  back\nwindow 1 2\ntab b.md\r\n  forward c.md\r\nfocus x\n";
        let layout = Layout::parse(text);
        let panes = layout.root.panes();
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0].tabs.len(), 2);
        assert_eq!(panes[0].tabs[0], tab("a.md"));
        assert_eq!(panes[0].tabs[1].forward, vec!["c.md".to_owned()]);
        assert_eq!(panes[0].front, 0);
    }

    #[test]
    fn front_and_focus_stay_in_range() {
        let layout = Layout::parse("tab a.md\ntab b.md\nfocus 9\n");
        assert_eq!(layout.root.panes()[0].front, 1);
        let layout = Layout::parse("split stacked 7\npane\ntab a.md\nfront 4\npane\nfocus 5\n");
        let Tree::Split { ratio, side_by_side, .. } = &layout.root else { panic!("a split") };
        assert_eq!((*ratio, *side_by_side), (0.9, false));
        assert_eq!(layout.root.panes()[0].front, 0);
        assert_eq!(layout.focus, 1);
    }

    #[test]
    fn a_broken_tree_is_one_pane() {
        // A split with one side missing.
        let layout = Layout::parse("split side-by-side 0.5\npane live\ntab a.md\nsplit stacked 0.5\npane\ntab b.md\nfocus 1\n");
        let Tree::Pane(only) = &layout.root else { panic!("one pane") };
        assert_eq!(only.tabs, vec![tab("a.md"), tab("b.md")]);
        assert_eq!(only.mode.as_deref(), Some("live"));
        assert_eq!(layout.focus, 0);
    }

    #[test]
    fn forgets_notes_that_are_gone() {
        let mut layout = Layout {
            root: Tree::Split {
                side_by_side: true,
                ratio: 0.5,
                a: Box::new(pane(
                    vec![TabEntry { back: vec!["gone.md".into(), "a.md".into()], forward: vec!["gone.md".into()], ..tab("gone.md") }],
                    0,
                    "live",
                )),
                b: Box::new(pane(vec![tab("a.md")], 0, "live")),
            },
            focus: 1,
        };
        layout.retain_existing(|rel| rel != "gone.md");
        let panes = layout.root.panes();
        assert_eq!(panes[0].tabs[0], TabEntry { back: vec!["a.md".into()], ..TabEntry::default() });
        assert_eq!(panes[1].tabs[0], tab("a.md"));
        assert_eq!(layout.focus, 1);
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("obsession-workspace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Layout::load(&dir), Layout::default());
        let layout = Layout { root: pane(vec![tab("a.md"), tab("b.md")], 1, "live"), focus: 0 };
        layout.save(&dir).unwrap();
        assert_eq!(Layout::load(&dir), layout);
        assert!(dir.join(".obsessed").join(".gitignore").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
