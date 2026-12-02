//! The sidebar: the vault's name (it opens the vault switcher), a row of
//! actions, the file tree, and the Tags and Bookmarks sections under it.
//!
//! The tree is a virtual list: only the rows on screen are built, so a
//! 10,000-note vault costs the same per frame as a 10-note one. Rows have
//! file and folder icons, indent guides and note counts on folders; the
//! open note is highlighted and kept in view (`follow`). A row is pressed,
//! then let go: on the same row it's a click (open the note, open or close
//! the folder), over another row it's a drop (the note or folder moves
//! into that folder, or into the vault's root over the vault's name). While
//! a row is held the app listens for the button's release anywhere
//! (`holding`), so a drop outside the tree just ends the drag.
//!
//! What needs the app (opening, moving, deleting, forms) comes back from
//! `update` as an [`Action`]; the glue is `side_panel.rs`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use iced::widget::scrollable::{AbsoluteOffset, Viewport};
use iced::widget::{Id, Space, button, column, container, mouse_area, opaque, row, scrollable, text, tooltip};
use iced::{Background, Border, Color, Element, Fill, Length, Point, Size, Task, Theme};

use obsession_core::bookmarks::Bookmarks;
use obsession_core::vault::{Kind, Vault};

use crate::icons::{Icon, icon};
use crate::{settings, theme};

/// A hover or drop target that isn't a row: the vault's root (its name).
pub const ROOT: u32 = u32::MAX;

/// Each level of nesting.
const INDENT: f32 = 14.0;
/// The tallest a section's list grows before it scrolls.
const SECTION_MAX: f32 = 180.0;

fn tree_id() -> Id {
    Id::new("file-tree")
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The left button went down on a row.
    Press(u32),
    /// The pointer went onto or off a row (or `ROOT`).
    Enter(u32),
    Exit(u32),
    /// The left button was let go anywhere, while a row was held.
    Released,
    /// Right-click on a row, at this window point.
    Menu(u32, Point),
    Pick(MenuItem),
    CloseMenu,
    /// From "Move … to the Recycle Bin?".
    ConfirmDelete(bool),
    Scrolled(Viewport),
    /// The vault's name: open the vault switcher.
    Vaults,
    NewNote,
    NewFolder,
    /// Switch between by name and newest first.
    Sort,
    CollapseAll,
    /// The locate button: keep the open note in view (on or off; turning
    /// it on shows it now).
    Reveal,
    /// The search row: the quick switcher.
    Search,
    /// The panel button in the header: hide the sidebar.
    Hide,
    ToggleTags,
    ToggleBookmarks,
    /// A tag in the Tags section: search for it.
    Tag(String),
    OpenBookmark(Box<str>),
    Unbookmark(Box<str>),
    /// The rail's crew button (the app decides what it shows).
    Crew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Rename,
    NewNoteHere,
    NewFolderHere,
    Bookmark,
    Reveal,
    Delete,
}

/// What the app does after a sidebar message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Open(Box<str>),
    /// Move a note or folder into a folder (`""`: the vault's root).
    Move { from: Box<str>, into: Box<str>, folder: bool },
    Rename { rel: Box<str>, folder: bool },
    /// The new-note box, starting in this folder (`None`: the open
    /// note's, as Ctrl+N).
    NewNote(Option<String>),
    /// The new-folder box, starting in this folder (`None`: the open
    /// note's).
    NewFolder(Option<String>),
    /// Confirmed: move this to the Recycle Bin.
    Delete { rel: Box<str>, folder: bool },
    RevealInExplorer(Box<str>),
    Vaults,
    FindTag(String),
    /// Show the open note (the app knows which it is).
    RevealOpen,
    QuickSwitch,
    HideSidebar,
    /// The rail's crew button.
    Crew,
}

/// The right-click menu: on what, and where.
#[derive(Debug, Clone)]
struct Menu {
    rel: Box<str>,
    folder: bool,
    at: Point,
}

/// Asked before something goes to the Recycle Bin.
#[derive(Debug, Clone)]
struct Deleting {
    rel: Box<str>,
    folder: bool,
    notes: u32,
}

#[derive(Debug, Default)]
pub struct Tree {
    root: PathBuf,
    expanded: HashSet<Box<str>>,
    /// Indexes into `vault.entries` of the rows that are currently shown,
    /// in order.
    visible: Vec<u32>,
    /// Notes under each folder (any depth), by entry index.
    counts: Vec<u32>,
    offset: f32,
    height: f32,
    /// Notes newest first in each folder (folders stay by name).
    sort_modified: bool,
    /// Modified times (ms) of notes saved since the vault was read.
    touched: HashMap<Box<str>, u64>,
    /// The row under the pointer (`ROOT` for the vault's name).
    hover: Option<u32>,
    /// The row the left button went down on, and whether it was dragged
    /// onto another since.
    pressed: Option<Box<str>>,
    dragging: bool,
    menu: Option<Menu>,
    deleting: Option<Deleting>,
    /// The open note last kept in view.
    followed: Option<Box<str>>,
    /// Keep the open note in view as notes open (the locate button).
    auto_reveal: bool,
    /// Which vault the row indexes are for (its address).
    vault_id: usize,
    pub bookmarks: Bookmarks,
    tags: Vec<(String, u32)>,
    tags_open: bool,
    bookmarks_open: bool,
    /// The vault's shown name (from the switcher's list) and its colour.
    name: String,
    color: usize,
}

impl Tree {
    pub fn new(vault: &Vault) -> Self {
        let prefs = settings::prefs();
        let mut tree = Self {
            root: vault.root.clone(),
            height: 1200.0,
            sort_modified: prefs.sort_modified,
            tags_open: prefs.tags_open,
            bookmarks_open: prefs.bookmarks_open,
            auto_reveal: prefs.auto_reveal,
            bookmarks: Bookmarks::load(&vault.root),
            ..Self::default()
        };
        tree.set_name(vault);
        tree.refresh(vault);
        tree
    }

    /// Reads the vault's shown name and colour from the switcher's list.
    pub fn set_name(&mut self, vault: &Vault) {
        let list = settings::vaults();
        let known = list.get(&vault.root).cloned().unwrap_or(obsession_core::vaults::Known {
            path: vault.root.clone(),
            name: None,
        });
        self.name = known.shown_name();
        self.color = known.color();
    }

    /// Recomputes which rows are visible after folders open or close, the
    /// sort changes or the vault is read again.
    pub fn refresh(&mut self, vault: &Vault) {
        let id = std::ptr::from_ref(vault) as usize;
        if id != self.vault_id {
            // Row indexes from before mean other rows now.
            self.vault_id = id;
            self.hover = None;
        }
        let entries = &vault.entries;

        // Notes under each folder.
        self.counts.clear();
        self.counts.resize(entries.len(), 0);
        let mut open: Vec<usize> = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            while open.last().is_some_and(|&f| entries[f].depth >= entry.depth) {
                open.pop();
            }
            match entry.kind {
                Kind::Folder => open.push(i),
                Kind::Note => {
                    for &f in &open {
                        self.counts[f] += 1;
                    }
                }
            }
        }

        // The order: as scanned (by name), or each folder's notes newest
        // first. A folder's notes are one run of notes at the same depth.
        let mut order: Vec<u32> = (0..entries.len() as u32).collect();
        if self.sort_modified {
            let time = |i: u32| {
                let entry = &entries[i as usize];
                self.touched.get(&entry.rel).copied().unwrap_or_else(|| vault.modified(i as usize))
            };
            let mut start = 0;
            while start < entries.len() {
                let first = &entries[start];
                let mut end = start + 1;
                if first.kind == Kind::Note {
                    while end < entries.len() && entries[end].kind == Kind::Note && entries[end].depth == first.depth {
                        end += 1;
                    }
                    order[start..end].sort_by_key(|&i| std::cmp::Reverse(time(i)));
                }
                start = end;
            }
        }

        self.visible.clear();
        let mut hidden_below: Option<u16> = None;
        for index in order {
            let entry = &entries[index as usize];
            if let Some(depth) = hidden_below {
                if entry.depth > depth {
                    continue;
                }
                hidden_below = None;
            }
            self.visible.push(index);
            if entry.kind == Kind::Folder && !self.expanded.contains(&entry.rel) {
                hidden_below = Some(entry.depth);
            }
        }
    }

    pub fn toggle(&mut self, vault: &Vault, index: u32) {
        let Some(entry) = vault.entries.get(index as usize) else {
            return;
        };
        if !self.expanded.remove(&entry.rel) {
            self.expanded.insert(entry.rel.clone());
        }
        self.refresh(vault);
    }

    /// Opens a folder (before it's in the vault, for a folder just made).
    pub fn expand(&mut self, rel: &str) {
        self.expanded.insert(rel.into());
    }

    /// A note was saved now: it moves up when sorting newest first.
    pub fn touch(&mut self, vault: &Vault, rel: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        self.touched.insert(rel.into(), now);
        if self.sort_modified {
            self.refresh(vault);
        }
    }

    /// A folder or note moved from `from` to `to`: open folders stay open,
    /// bookmarks follow.
    pub fn rename(&mut self, from: &str, to: &str) {
        let moved: Vec<Box<str>> = self
            .expanded
            .iter()
            .filter(|rel| obsession_core::vault::moved(rel, from, to).is_some())
            .cloned()
            .collect();
        for rel in moved {
            self.expanded.remove(&rel);
            if let Some(new) = obsession_core::vault::moved(&rel, from, to) {
                self.expanded.insert(new.into());
            }
        }
        self.bookmarks.rename(from, to);
        let _ = self.bookmarks.save(&self.root);
    }

    /// Something was deleted: its bookmarks go.
    pub fn deleted(&mut self, rel: &str) {
        let gone: Vec<Box<str>> = self
            .bookmarks
            .list()
            .iter()
            .filter(|b| obsession_core::vault::moved(b, rel, rel).is_some())
            .cloned()
            .collect();
        for b in gone {
            self.bookmarks.remove(&b);
        }
        let _ = self.bookmarks.save(&self.root);
    }

    /// Opens every folder above `rel`, so the note shows in the tree.
    pub fn reveal(&mut self, vault: &Vault, rel: &str) {
        let mut changed = false;
        let mut parent = rel;
        while let Some((up, _)) = parent.rsplit_once('/') {
            changed |= self.expanded.insert(up.into());
            parent = up;
        }
        if changed {
            self.refresh(vault);
        }
    }

    /// Shows `rel` in the tree: opens the folders above it and scrolls it
    /// into view if it's off screen.
    pub fn show<M: 'static>(&mut self, vault: &Vault, rel: &str) -> Task<M> {
        self.reveal(vault, rel);
        let Some(row) = self.visible.iter().position(|&i| *vault.entries[i as usize].rel == *rel) else {
            return Task::none();
        };
        let h = row_h();
        let top = row as f32 * h;
        if top >= self.offset && top + h <= self.offset + self.height {
            return Task::none();
        }
        // A third of the way down, as editors do.
        let y = (top - self.height / 3.0).max(0.0);
        self.offset = y;
        iced::widget::operation::scroll_to(tree_id(), AbsoluteOffset { x: 0.0, y })
    }

    /// Keeps the open note in view: when it's another note than last time,
    /// shows it.
    pub fn follow<M: 'static>(&mut self, vault: &Vault, open: Option<&str>) -> Task<M> {
        if self.followed.as_deref() == open {
            return Task::none();
        }
        self.followed = open.map(Into::into);
        match open {
            Some(rel) if self.auto_reveal => self.show(vault, rel),
            _ => Task::none(),
        }
    }

    pub fn scrolled(&mut self, viewport: Viewport) {
        self.offset = viewport.absolute_offset().y;
        self.height = viewport.bounds().height;
    }

    /// A row is held: the app listens for the button's release anywhere.
    pub fn holding(&self) -> bool {
        self.pressed.is_some()
    }

    /// The menu or the delete question shows.
    pub fn has_popup(&self) -> bool {
        self.menu.is_some() || self.deleting.is_some()
    }

    pub fn close_popup(&mut self) {
        self.menu = None;
        self.deleting = None;
    }

    /// The vault's tags changed (or the section opened): counted again,
    /// only while the section shows.
    pub fn set_tags(&mut self, links: &obsession_core::links::LinkIndex) {
        if self.tags_open {
            self.tags = links.tag_counts();
        }
    }

    fn save_prefs(&self) {
        let old = settings::prefs();
        let new = settings::Prefs {
            sort_modified: self.sort_modified,
            tags_open: self.tags_open,
            bookmarks_open: self.bookmarks_open,
            auto_reveal: self.auto_reveal,
            ..old
        };
        if new != old {
            settings::save_prefs(new);
        }
    }

    fn entry<'v>(&self, vault: &'v Vault, index: u32) -> Option<&'v obsession_core::vault::Entry> {
        vault.entries.get(index as usize)
    }

    /// The folder a drop on this row goes into: the folder itself, a
    /// note's folder, or the root.
    fn drop_folder<'v>(&self, vault: &'v Vault, index: u32) -> Option<&'v str> {
        if index == ROOT {
            return Some("");
        }
        let entry = self.entry(vault, index)?;
        Some(match entry.kind {
            Kind::Folder => &entry.rel,
            Kind::Note => entry.parent(),
        })
    }

    /// Where the held row would go if let go now (`None`: nowhere new).
    fn drop_target<'v>(&self, vault: &'v Vault) -> Option<&'v str> {
        if !self.dragging {
            return None;
        }
        let from = self.pressed.as_deref()?;
        let into = self.drop_folder(vault, self.hover?)?;
        let parent = from.rsplit_once('/').map_or("", |(p, _)| p);
        let inside = into.eq_ignore_ascii_case(from) || into.to_lowercase().starts_with(&format!("{}/", from.to_lowercase()));
        (!parent.eq_ignore_ascii_case(into) && !inside).then_some(into)
    }

    pub fn update(&mut self, vault: &Vault, message: Message) -> Action {
        match message {
            Message::Press(index) => {
                self.menu = None;
                self.hover = Some(index);
                self.pressed = self.entry(vault, index).map(|e| e.rel.clone());
                self.dragging = false;
                Action::None
            }
            Message::Enter(index) => {
                self.hover = Some(index);
                if let Some(pressed) = &self.pressed
                    && self.entry(vault, index).is_none_or(|e| e.rel != *pressed)
                {
                    self.dragging = true;
                }
                Action::None
            }
            Message::Exit(index) => {
                if self.hover == Some(index) {
                    self.hover = None;
                }
                Action::None
            }
            Message::Released => {
                let target = self.drop_target(vault).map(Box::from);
                let Some(pressed) = self.pressed.take() else {
                    return Action::None;
                };
                if std::mem::take(&mut self.dragging) {
                    let folder = vault.folder(&pressed).is_some();
                    return match target {
                        Some(into) => Action::Move { from: pressed, into, folder },
                        None => Action::None,
                    };
                }
                // A click: let go on the row it went down on.
                let Some(index) = self.hover else { return Action::None };
                match self.entry(vault, index) {
                    Some(entry) if entry.rel == pressed => match entry.kind {
                        Kind::Folder => {
                            self.toggle(vault, index);
                            Action::None
                        }
                        Kind::Note => Action::Open(pressed),
                    },
                    _ => Action::None,
                }
            }
            Message::Menu(index, at) => {
                self.pressed = None;
                self.dragging = false;
                self.menu = self.entry(vault, index).map(|e| Menu {
                    rel: e.rel.clone(),
                    folder: e.kind == Kind::Folder,
                    at,
                });
                Action::None
            }
            Message::CloseMenu => {
                self.menu = None;
                Action::None
            }
            Message::Pick(item) => {
                let Some(menu) = self.menu.take() else {
                    return Action::None;
                };
                let here = if menu.folder {
                    menu.rel.to_string()
                } else {
                    menu.rel.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_owned())
                };
                match item {
                    MenuItem::Rename => Action::Rename { rel: menu.rel, folder: menu.folder },
                    MenuItem::NewNoteHere => Action::NewNote(Some(here)),
                    MenuItem::NewFolderHere => Action::NewFolder(Some(here)),
                    MenuItem::Bookmark => {
                        self.bookmarks.toggle(&menu.rel);
                        let _ = self.bookmarks.save(&self.root);
                        if !self.bookmarks_open {
                            self.bookmarks_open = true;
                            self.save_prefs();
                        }
                        Action::None
                    }
                    MenuItem::Reveal => Action::RevealInExplorer(menu.rel),
                    MenuItem::Delete => {
                        let notes = if menu.folder {
                            vault.notes_in(&menu.rel).count() as u32
                        } else {
                            1
                        };
                        self.deleting = Some(Deleting { rel: menu.rel, folder: menu.folder, notes });
                        Action::None
                    }
                }
            }
            Message::ConfirmDelete(yes) => match self.deleting.take() {
                Some(d) if yes => Action::Delete { rel: d.rel, folder: d.folder },
                _ => Action::None,
            },
            Message::Scrolled(viewport) => {
                self.scrolled(viewport);
                Action::None
            }
            Message::Vaults => Action::Vaults,
            Message::NewNote => Action::NewNote(None),
            Message::NewFolder => Action::NewFolder(None),
            Message::Crew => Action::Crew,
            Message::Sort => {
                self.sort_modified = !self.sort_modified;
                self.save_prefs();
                self.refresh(vault);
                Action::None
            }
            Message::CollapseAll => {
                self.expanded.clear();
                self.refresh(vault);
                self.offset = 0.0;
                Action::None
            }
            Message::Reveal => {
                self.auto_reveal = !self.auto_reveal;
                self.save_prefs();
                if self.auto_reveal { Action::RevealOpen } else { Action::None }
            }
            Message::Search => Action::QuickSwitch,
            Message::Hide => Action::HideSidebar,
            Message::ToggleTags => {
                self.tags_open = !self.tags_open;
                self.save_prefs();
                Action::None
            }
            Message::ToggleBookmarks => {
                self.bookmarks_open = !self.bookmarks_open;
                self.save_prefs();
                Action::None
            }
            Message::Tag(tag) => Action::FindTag(tag),
            Message::OpenBookmark(rel) => Action::Open(rel),
            Message::Unbookmark(rel) => {
                self.bookmarks.remove(&rel);
                let _ = self.bookmarks.save(&self.root);
                Action::None
            }
        }
    }

    pub fn view<'a>(&'a self, vault: &'a Vault, open: Option<&str>, width: f32) -> Element<'a, Message> {
        let target = self.drop_target(vault);
        column![
            self.view_header(target == Some("")),
            self.view_search(),
            self.view_tree(vault, open, target),
            self.view_bookmarks(vault, open),
            self.view_tags(),
        ]
        .width(Length::Fixed(width))
        .height(Fill)
        .into()
    }

    /// The vault's coloured initial and name (they open the vault menu,
    /// as the chevron does), then new note and the panel button. The row
    /// is also where a dragged row drops into the vault's root.
    fn view_header(&self, drop_here: bool) -> Element<'_, Message> {
        let name = row![
            initial_badge(&self.name, self.color, 24.0),
            container(text(&self.name).size(theme::TEXT_SIZE).font(semibold()).color(theme::HEADING).wrapping(text::Wrapping::None))
                .width(Fill)
                .clip(true),
            icon(Icon::ChevronDown, 10.0, theme::MUTED),
        ]
        .spacing(10)
        .align_y(iced::Center);
        let vault = tip(
            button(name).on_press(Message::Vaults).padding([6, 8]).width(Fill).style(theme::row(drop_here)),
            "Vaults: switch, rename, add",
        );
        let vault = mouse_area(vault).on_enter(Message::Enter(ROOT)).on_exit(Message::Exit(ROOT));
        container(
            row![
                vault,
                flat_icon(Icon::Plus, "New note (Ctrl+N)", Message::NewNote, false),
                flat_icon(Icon::PanelLeft, "Hide the sidebar", Message::Hide, false),
            ]
            .spacing(2)
            .align_y(iced::Center),
        )
        .padding(iced::Padding::new(8.0).bottom(2.0).right(6.0))
        .into()
    }

    /// Search (the quick switcher, with its key), then the tree's actions:
    /// new note, new folder, sort, keep the open note in view, collapse.
    fn view_search(&self) -> Element<'_, Message> {
        let sort_tip = if self.sort_modified {
            "Sorted newest first (click: by name)"
        } else {
            "Sorted by name (click: newest first)"
        };
        let locate_tip = if self.auto_reveal {
            "Keeping the open note in view (click: stop)"
        } else {
            "Show the open note, and keep it in view"
        };
        let key = container(text("Ctrl P").size(10).color(theme::MUTED).wrapping(text::Wrapping::None)).padding([1, 5]).style(|_: &Theme| container::Style {
            background: Some(Background::Color(theme::RAISED)),
            border: Border { color: theme::LINE, width: 1.0, radius: 4.0.into() },
            ..container::Style::default()
        });
        let search = button(
            row![
                icon(Icon::Search, 13.0, theme::MUTED),
                text("Search").size(theme::TEXT_SIZE).color(theme::MUTED).wrapping(text::Wrapping::None),
                Space::new().width(Fill),
                key,
            ]
            .spacing(8)
            .align_y(iced::Center),
        )
        .on_press(Message::Search)
        .padding([5, 8])
        .width(Fill)
        .style(flat(false));
        container(
            row![
                tip(search, "Find a note by name (Ctrl+P)"),
                flat_icon(Icon::FilePlus, "New note", Message::NewNote, false),
                flat_icon(Icon::FolderPlus, "New folder", Message::NewFolder, false),
                flat_icon(Icon::Sort, sort_tip, Message::Sort, self.sort_modified),
                flat_icon(Icon::Locate, locate_tip, Message::Reveal, self.auto_reveal),
                flat_icon(Icon::CollapseAll, "Collapse all folders", Message::CollapseAll, false),
            ]
            .spacing(1)
            .align_y(iced::Center),
        )
        .padding(iced::Padding::new(0.0).left(8.0).right(6.0).bottom(6.0))
        .into()
    }

    fn view_tree<'a>(&'a self, vault: &'a Vault, open: Option<&str>, target: Option<&str>) -> Element<'a, Message> {
        let total = self.visible.len();
        let h = row_h();
        let first = ((self.offset / h).floor() as usize).min(total);
        // One extra row above and below so scrolling never shows a gap.
        let first = first.saturating_sub(1);
        let count = (self.height / h).ceil() as usize + 3;
        let last = (first + count).min(total);
        let held = self.pressed.as_deref().filter(|_| self.dragging);

        let rows = self.visible[first..last].iter().map(|&index| {
            let entry = &vault.entries[index as usize];
            let folder = entry.kind == Kind::Folder;
            let expanded = folder && self.expanded.contains(&entry.rel);
            let selected = open == Some(&*entry.rel);
            let dropping = folder && target == Some(&*entry.rel);
            let lifted = held == Some(&*entry.rel);
            let hovered = self.hover == Some(index) && !self.dragging;

            let mut line = row![].align_y(iced::Center).height(Fill);
            // Indent guides: a faint line under each open folder above.
            for _ in 0..entry.depth {
                line = line.push(
                    container(container(Space::new().width(1).height(Fill)).style(|_: &Theme| container::Style {
                        background: Some(Background::Color(theme::LINE)),
                        ..container::Style::default()
                    }))
                    .center_x(INDENT)
                    .height(Fill),
                );
            }
            // A folder's chevron shows while hovered or open (ZenNotes);
            // its place is kept so names line up.
            let chevron: Element<'_, Message> = if folder && (hovered || expanded) {
                container(icon(if expanded { Icon::ChevronDown } else { Icon::ChevronRight }, 8.0, theme::FAINT))
                    .center_x(INDENT)
                    .into()
            } else {
                Space::new().width(INDENT).into()
            };
            let glyph = match entry.kind {
                Kind::Folder if expanded => Icon::FolderOpen,
                Kind::Folder => Icon::Folder,
                Kind::Note => Icon::File,
            };
            let ink = if lifted {
                theme::FAINT
            } else if selected {
                theme::HEADING
            } else {
                theme::TEXT
            };
            let glyph_ink = if selected { theme::TEXT } else { theme::MUTED };
            let title = text(entry.title()).size(theme::TEXT_SIZE).color(ink).wrapping(text::Wrapping::None);
            let title = if selected { title.font(semibold()) } else { title };
            line = line
                .push(chevron)
                .push(container(icon(glyph, 13.0, glyph_ink)).center_x(18))
                .push(Space::new().width(6))
                // One line per row: a long name is cut off at the panel
                // edge instead of wrapping into the rows below.
                .push(container(title).width(Fill).clip(true));
            let notes = self.counts.get(index as usize).copied().unwrap_or(0);
            if folder && notes > 0 {
                line = line.push(text(notes.to_string()).size(11).color(theme::COUNT).wrapping(text::Wrapping::None));
            }
            let body = container(line)
                .padding(iced::Padding::new(0.0).left(2).right(8))
                .width(Fill)
                .height(h)
                .style(move |_: &Theme| row_style(selected, hovered, dropping));
            let area = mouse_area(body)
                .on_press(Message::Press(index))
                .on_enter(Message::Enter(index))
                .on_exit(Message::Exit(index))
                .interaction(if self.dragging { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Pointer });
            crate::right_click::right_click(area, move |_, at| Message::Menu(index, at)).into()
        });

        let above = first as f32 * h;
        let below = (total - last) as f32 * h;
        let list = column![Space::new().height(above)]
            .extend(rows)
            .push(Space::new().height(below))
            .padding(iced::Padding::new(0.0).left(8.0).right(10.0));

        if total == 0 {
            container(text("No notes in this folder yet.").size(theme::SMALL).color(theme::MUTED))
                .padding(16)
                .height(Fill)
                .into()
        } else {
            scrollable(list)
                .id(tree_id())
                .on_scroll(Message::Scrolled)
                .direction(thin_scrollbar())
                .height(Fill)
                .into()
        }
    }

    /// A section's heading, as ZenNotes': small capitals and a count; a
    /// click folds it.
    fn section_title(label: &'static str, open: bool, count: usize, message: Message) -> Element<'static, Message> {
        let heading = row![
            text(label).size(11).font(semibold()).color(theme::FAINT),
            text(if count > 0 { count.to_string() } else { String::new() }).size(11).color(theme::FAINT),
            Space::new().width(Fill),
            icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, 8.0, theme::FAINT),
        ]
        .spacing(8)
        .align_y(iced::Center);
        button(heading).on_press(message).padding([6, 10]).width(Fill).style(flat(false)).into()
    }

    /// Tags as chips with their counts, wrapping; a click searches.
    fn view_tags(&self) -> Element<'_, Message> {
        let title = Self::section_title("TAGS", self.tags_open, if self.tags_open { self.tags.len() } else { 0 }, Message::ToggleTags);
        let mut body = column![title];
        if self.tags_open {
            let list: Element<'_, Message> = if self.tags.is_empty() {
                container(text("No #tags in this vault yet.").size(theme::SMALL).color(theme::FAINT))
                    .padding(iced::Padding::new(2.0).left(12.0))
                    .into()
            } else {
                let chips = self.tags.iter().map(|(tag, n)| {
                    button(
                        row![
                            text(format!("#{tag}")).size(theme::SMALL).color(theme::TEXT).wrapping(text::Wrapping::None),
                            text(n.to_string()).size(10).color(theme::FAINT),
                        ]
                        .spacing(5)
                        .align_y(iced::Center),
                    )
                    .on_press(Message::Tag(tag.clone()))
                    .padding([3, 8])
                    .style(chip)
                    .into()
                });
                scrollable(container(row(chips).spacing(6).wrap().vertical_spacing(6)).padding(iced::Padding::new(2.0).left(10.0).right(10.0)))
                    .direction(thin_scrollbar())
                    .height(Length::Shrink)
                    .into()
            };
            body = body.push(container(list).max_height(SECTION_MAX));
        }
        container(body).padding(iced::Padding::new(4.0).left(6.0).right(6.0).bottom(10.0)).into()
    }

    /// Pinned notes, each a row like the tree's.
    fn view_bookmarks<'a>(&'a self, vault: &'a Vault, open: Option<&str>) -> Element<'a, Message> {
        // Only bookmarks whose note is there now.
        let shown: Vec<&str> = self.bookmarks.list().iter().filter(|r| vault.note(r).is_some()).map(|r| &**r).collect();
        let title = Self::section_title("BOOKMARKS", self.bookmarks_open, shown.len(), Message::ToggleBookmarks);
        let mut body = column![title];
        if self.bookmarks_open {
            let list: Element<'_, Message> = if shown.is_empty() {
                container(text("Right-click a note to bookmark it.").size(theme::SMALL).color(theme::FAINT))
                    .padding(iced::Padding::new(2.0).left(12.0))
                    .into()
            } else {
                let rows = shown.into_iter().map(|rel| {
                    let title = rel.rsplit('/').next().unwrap_or(rel).trim_end_matches(".md");
                    let selected = open == Some(rel);
                    let rel: Box<str> = rel.into();
                    let words = text(title.to_owned()).size(theme::TEXT_SIZE).wrapping(text::Wrapping::None);
                    let words = if selected { words.font(semibold()).color(theme::HEADING) } else { words.color(theme::TEXT) };
                    row![
                        button(
                            row![icon(Icon::Bookmark, 12.0, theme::MUTED), container(words).width(Fill).clip(true)]
                                .spacing(10)
                                .align_y(iced::Center),
                        )
                        .on_press(Message::OpenBookmark(rel.clone()))
                        .padding([5, 8])
                        .width(Fill)
                        .style(move |t: &Theme, status| tree_button(t, status, selected)),
                        tip(
                            button(icon(Icon::X, 9.0, theme::FAINT))
                                .on_press(Message::Unbookmark(rel))
                                .padding([4, 6])
                                .style(flat(false)),
                            "Remove the bookmark",
                        ),
                    ]
                    .align_y(iced::Center)
                    .into()
                });
                scrollable(column(rows).spacing(2).padding(iced::Padding::new(0.0).left(4.0).right(4.0)))
                    .direction(thin_scrollbar())
                    .height(Length::Shrink)
                    .into()
            };
            body = body.push(container(list).max_height(SECTION_MAX));
        }
        container(body)
            .padding(iced::Padding::new(4.0).left(6.0).right(6.0))
            .style(|_: &Theme| container::Style {
                border: Border { color: theme::LINE, width: 0.0, radius: 0.0.into() },
                ..container::Style::default()
            })
            .into()
    }

    /// The right-click menu or the delete question, over the window.
    pub fn overlay<'a>(&'a self, vault: &'a Vault, window: Size) -> Option<Element<'a, Message>> {
        if let Some(d) = &self.deleting {
            let name = d.rel.rsplit('/').next().unwrap_or(&d.rel).trim_end_matches(".md");
            let question = if d.folder {
                let n = d.notes;
                format!("Move the folder {name} and its {n} note{} to the Recycle Bin?", if n == 1 { "" } else { "s" })
            } else {
                format!("Move {name} to the Recycle Bin?")
            };
            let buttons = row![
                Space::new().width(Fill),
                button(text("Cancel").size(theme::SMALL)).padding([5, 12]).style(theme::tool(false)).on_press(Message::ConfirmDelete(false)),
                button(text("Move to the Recycle Bin").size(theme::SMALL).color(Color::WHITE))
                    .padding([5, 12])
                    .style(danger)
                    .on_press(Message::ConfirmDelete(true)),
            ]
            .spacing(8);
            let body = column![
                text(question).size(theme::TEXT_SIZE).color(theme::HEADING),
                text("Links to it stay as they are and show as missing. It can be put back from the Recycle Bin.")
                    .size(theme::SMALL)
                    .color(theme::FAINT),
                buttons,
            ]
            .spacing(10);
            let popup = container(body).padding(16).width(Length::Fixed(460.0)).style(theme::popup);
            let backdrop = mouse_area(
                container(opaque(popup))
                    .padding(iced::Padding::new(0.0).top(120.0))
                    .center_x(Fill)
                    .height(Fill)
                    .style(theme::backdrop),
            )
            .on_press(Message::ConfirmDelete(false));
            return Some(opaque(backdrop));
        }
        let menu = self.menu.as_ref()?;
        let item = |glyph: Icon, label: &'a str, pick: MenuItem, ink: Color| {
            button(
                row![icon(glyph, 12.0, ink), text(label).size(theme::SMALL).color(ink)]
                    .spacing(10)
                    .align_y(iced::Center),
            )
            .on_press(Message::Pick(pick))
            .padding([5, 10])
            .width(Fill)
            .style(theme::row(false))
        };
        let marked = !menu.folder && self.bookmarks.contains(&menu.rel);
        let mut list = column![].spacing(1);
        list = list.push(item(Icon::Pencil, if menu.folder { "Rename folder" } else { "Rename" }, MenuItem::Rename, theme::TEXT));
        list = list.push(item(Icon::FilePlus, "New note here", MenuItem::NewNoteHere, theme::TEXT));
        list = list.push(item(Icon::FolderPlus, "New folder here", MenuItem::NewFolderHere, theme::TEXT));
        if !menu.folder {
            list = list.push(item(Icon::Bookmark, if marked { "Remove bookmark" } else { "Bookmark" }, MenuItem::Bookmark, theme::TEXT));
        }
        list = list.push(item(Icon::ExternalLink, "Reveal in Explorer", MenuItem::Reveal, theme::TEXT));
        list = list.push(
            container(container(Space::new().height(1).width(Fill)).style(|_: &Theme| container::Style {
                background: Some(Background::Color(theme::LINE)),
                ..container::Style::default()
            }))
            .padding([4, 6]),
        );
        list = list.push(item(Icon::Trash, "Delete", MenuItem::Delete, theme::DANGER));
        let width = 210.0;
        let tall = if menu.folder { 196.0 } else { 224.0 };
        let x = menu.at.x.min(window.width - width - 8.0).max(0.0);
        let y = menu.at.y.min(window.height - tall - 8.0).max(0.0);
        let _ = vault;
        let popup = container(list).padding(4).width(Length::Fixed(width)).style(theme::popup);
        let backdrop = mouse_area(
            container(opaque(popup)).padding(iced::Padding::new(0.0).left(x).top(y)).width(Fill).height(Fill),
        )
        .on_press(Message::CloseMenu)
        .on_right_press(Message::CloseMenu);
        Some(opaque(backdrop))
    }
}

/// A vault's coloured initial, as the switcher and the sidebar show it.
pub fn initial_badge<'a, M: 'a>(name: &str, color: usize, size: f32) -> Element<'a, M> {
    let known = obsession_core::vaults::Known { path: PathBuf::new(), name: Some(name.to_owned()) };
    let fill = theme::VAULT_COLORS[color % theme::VAULT_COLORS.len()];
    container(text(known.initial()).size(size * 0.6).color(Color::WHITE).line_height(1.0))
        .center(size)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border { radius: (size * 0.25).into(), ..Border::default() },
            ..container::Style::default()
        })
        .into()
}

/// A tree row's height: a little taller than a list row, as both apps.
fn row_h() -> f32 {
    theme::row_height() + 6.0
}

/// The UI font, a little heavier: the open note and section headings.
fn semibold() -> iced::Font {
    iced::Font { weight: iced::font::Weight::Semibold, ..theme::UI_FONT }
}

/// A tree row: the open note filled and outlined (ZenNotes), a drop
/// target lit, a hovered row faintly filled.
fn row_style(selected: bool, hovered: bool, dropping: bool) -> container::Style {
    let (background, border) = if dropping {
        (Some(Color { a: 0.30, ..theme::ACCENT }), theme::ACCENT)
    } else if selected {
        (Some(theme::SELECTED), Color { a: 0.85, ..theme::ACCENT })
    } else if hovered {
        (Some(theme::HOVER), Color::TRANSPARENT)
    } else {
        (None, Color::TRANSPARENT)
    };
    container::Style {
        background: background.map(Background::Color),
        border: Border {
            radius: 6.0.into(),
            color: border,
            width: if dropping || selected { 1.0 } else { 0.0 },
        },
        ..container::Style::default()
    }
}

/// A row button outside the tree (bookmarks), styled as the tree's rows.
fn tree_button(_: &Theme, status: button::Status, selected: bool) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let row = row_style(selected, hovered, false);
    button::Style {
        background: row.background,
        text_color: theme::TEXT,
        border: row.border,
        ..button::Style::default()
    }
}

/// A tag chip.
fn chip(_: &Theme, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered | button::Status::Pressed => theme::HOVER,
        _ => theme::RAISED,
    };
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: theme::TEXT,
        border: Border { color: theme::LINE, width: 1.0, radius: 9.0.into() },
        ..button::Style::default()
    }
}

/// A flat button: no box until hovered.
fn flat(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match (active, status) {
            (true, _) => Some(Background::Color(theme::SELECTED)),
            (false, button::Status::Hovered | button::Status::Pressed) => Some(Background::Color(theme::HOVER)),
            _ => None,
        },
        text_color: theme::TEXT,
        border: Border { radius: 5.0.into(), ..Border::default() },
        ..button::Style::default()
    }
}

fn danger(_: &Theme, status: button::Status) -> button::Style {
    let fill = match status {
        button::Status::Hovered | button::Status::Pressed => Color { a: 0.9, ..theme::DANGER },
        _ => Color { a: 0.75, ..theme::DANGER },
    };
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: Color::WHITE,
        border: Border { radius: 6.0.into(), ..Border::default() },
        ..button::Style::default()
    }
}

/// A small flat icon button with its words in a tooltip.
fn flat_icon<'a>(glyph: Icon, words: &'a str, message: Message, active: bool) -> Element<'a, Message> {
    tip(
        button(container(icon(glyph, 13.0, if active { theme::TEXT } else { theme::MUTED })).center(18))
            .on_press(message)
            .padding(4)
            .style(flat(active)),
        words,
    )
}

pub fn tip<'a, M: 'a>(content: impl Into<Element<'a, M>>, words: &'a str) -> Element<'a, M> {
    tooltip(
        content,
        container(text(words).size(theme::SMALL).color(theme::TEXT)).padding([4, 8]).style(theme::popup),
        tooltip::Position::Bottom,
    )
    .gap(4)
    .into()
}

fn thin_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(4).margin(1))
}
