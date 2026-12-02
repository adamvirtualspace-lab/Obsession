//! Bookmarks: notes pinned to the sidebar's Bookmarks section, kept in
//! `.obsessed/bookmarks.txt`, one path from the vault root per line, in the
//! order they were added. A bookmark whose note is gone stays in the file
//! (the note may come back, from git or the trash) but isn't shown.

use std::io;
use std::path::{Path, PathBuf};

use crate::log;
use crate::write::atomic_write;

/// The file's name in `.obsessed/`.
pub const FILE: &str = "bookmarks.txt";

const HEADER: &str = "# Obsession bookmarks: one note per line, from the vault root.";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bookmarks {
    list: Vec<Box<str>>,
    /// Changed since it was read or written.
    dirty: bool,
}

impl Bookmarks {
    /// Reads the file's text: blank lines and `#` lines are skipped, and a
    /// note listed twice (in any case) counts once.
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let rel = line.trim();
            if rel.is_empty() || rel.starts_with('#') {
                continue;
            }
            let rel = rel.replace('\\', "/");
            if !out.contains(&rel) {
                out.list.push(rel.into());
            }
        }
        out
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for rel in &self.list {
            out.push_str(rel);
            out.push('\n');
        }
        out
    }

    /// The bookmarked notes, oldest first.
    pub fn list(&self) -> &[Box<str>] {
        &self.list
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn contains(&self, rel: &str) -> bool {
        self.list.iter().any(|r| r.eq_ignore_ascii_case(rel))
    }

    /// Adds `rel` at the end, or takes it off. Returns whether it's
    /// bookmarked now.
    pub fn toggle(&mut self, rel: &str) -> bool {
        self.dirty = true;
        if self.remove_quiet(rel) {
            return false;
        }
        self.list.push(rel.into());
        true
    }

    /// Takes `rel` off. Returns whether it was there.
    pub fn remove(&mut self, rel: &str) -> bool {
        let removed = self.remove_quiet(rel);
        self.dirty |= removed;
        removed
    }

    fn remove_quiet(&mut self, rel: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|r| !r.eq_ignore_ascii_case(rel));
        self.list.len() != before
    }

    /// A note or folder moved from `from` to `to`: bookmarks on what moved
    /// follow it, in their places.
    pub fn rename(&mut self, from: &str, to: &str) {
        for rel in &mut self.list {
            if let Some(new) = crate::vault::moved(rel, from, to) {
                *rel = new.into();
                self.dirty = true;
            }
        }
    }

    pub fn path(root: &Path) -> PathBuf {
        root.join(log::FOLDER).join(FILE)
    }

    /// The vault's bookmarks, or none if there's no file yet.
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(Self::path(root)).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    /// Writes the file if anything changed (atomically, creating
    /// `.obsessed/` with its `.gitignore` if needed).
    pub fn save(&mut self, root: &Path) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        log::ensure(root)?;
        atomic_write(&Self::path(root), self.to_text().as_bytes())?;
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_skips_comments_blanks_and_repeats() {
        let b = Bookmarks::parse("# header\n\nanim/sh040.md\r\n  Ideas.md  \nANIM/SH040.md\nrefs\\look.md\n");
        assert_eq!(b.list(), ["anim/sh040.md".into(), "Ideas.md".into(), "refs/look.md".into()]);
        assert!(!b.is_dirty());
        assert_eq!(Bookmarks::parse(&b.to_text()), b);
    }

    #[test]
    fn toggle_adds_at_the_end_and_takes_off() {
        let mut b = Bookmarks::default();
        assert!(b.toggle("a.md"));
        assert!(b.toggle("b.md"));
        assert!(b.contains("A.md"));
        assert!(!b.toggle("A.MD"));
        assert_eq!(b.list(), ["b.md".into()]);
        assert!(b.is_dirty());
        assert!(!b.remove("zzz.md"));
        assert!(b.remove("b.md"));
        assert!(b.list().is_empty());
    }

    #[test]
    fn follows_moved_notes_and_folders() {
        let mut b = Bookmarks::parse("anim/sh040.md\nanim/deep/sh050.md\nanimals.md\nother.md\n");
        b.rename("anim", "shots/anim");
        assert_eq!(
            b.list(),
            ["shots/anim/sh040.md".into(), "shots/anim/deep/sh050.md".into(), "animals.md".into(), "other.md".into()]
        );
        assert!(b.is_dirty());
        let mut b = Bookmarks::parse("other.md\n");
        b.rename("x.md", "y.md");
        assert!(!b.is_dirty(), "nothing moved, nothing to write");
        b.rename("other.md", "Other2.md");
        assert_eq!(b.list(), ["Other2.md".into()]);
    }

    #[test]
    fn saves_only_when_changed_and_reads_back() {
        let root = std::env::temp_dir().join(format!("obsession-bookmarks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut b = Bookmarks::load(&root);
        assert!(b.list().is_empty());
        b.save(&root).unwrap();
        assert!(!Bookmarks::path(&root).exists(), "nothing changed, nothing written");
        b.toggle("notes/a b.md");
        b.save(&root).unwrap();
        assert!(!b.is_dirty());
        assert!(root.join(log::FOLDER).join(".gitignore").exists());
        assert_eq!(Bookmarks::load(&root).list(), ["notes/a b.md".into()]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
