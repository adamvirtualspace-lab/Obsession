//! The sidebar's glue to the app: the icon rail on the window's left edge
//! (Obsidian's ribbon), what the file tree's actions do (open, move by
//! dragging, rename, new note or folder, delete to the Recycle Bin, reveal
//! in Explorer, search a tag), and the vault switcher. Kept apart from
//! `main.rs` so the tree's work stays in one place.

use super::{App, Message, SettingsMessage, Shortcut, Workspace, find, settings, sidebar, theme, timer, trash, vault, vault_switcher};

use iced::widget::{Space, button, column, container, operation, row, text};
use iced::{Element, Fill, Task};
use obsession_core::vault::Vault;

use crate::new_note::NewNote;

use crate::icons::{Icon, icon};
use crate::sidebar::Action;
use crate::vault_switcher::{Outcome, VaultSwitcher};

/// The icon rail's width.
pub const RAIL_WIDTH: f32 = 44.0;

impl App {
    pub(crate) fn sidebar_message(&mut self, message: sidebar::Message) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let tags = matches!(message, sidebar::Message::ToggleTags);
        let action = ws.tree.update(&ws.vault, message);
        if tags {
            ws.tree.set_tags(&ws.links);
        }
        match action {
            Action::None => Task::none(),
            Action::Open(rel) => self.open(rel),
            Action::Move { from, into, folder } => {
                let name = from.rsplit('/').next().unwrap_or(&from);
                let to = if into.is_empty() { name.to_owned() } else { format!("{into}/{name}") };
                let moved = if folder { self.rename_folder(&from, &to) } else { self.rename(&from, &to) };
                match moved {
                    Ok(task) => task,
                    Err(error) => {
                        let what = from.trim_end_matches(".md");
                        let into = if into.is_empty() { "the vault's root" } else { &into };
                        self.status = Some(format!("⚠ Couldn't move {what} into {into}: {error}"));
                        Task::none()
                    }
                }
            }
            Action::Rename { rel, folder: false } => self.start_rename(&rel),
            Action::Rename { rel, folder: true } => self.start_form(NewNote::rename_folder(&rel)),
            Action::NewNote(Some(folder)) => self.start_form(NewNote::new(&folder)),
            Action::NewNote(None) => self.shortcut(Shortcut::NewNote),
            Action::NewFolder(folder) => {
                let folder = folder.unwrap_or_else(|| self.open_folder().to_owned());
                self.start_form(NewNote::new_folder(&folder))
            }
            Action::Delete { rel, folder } => self.delete_path(&rel, folder),
            Action::RevealInExplorer(rel) => {
                if let Err(error) = trash::reveal(&ws.vault.path(&rel)) {
                    self.status = Some(format!("⚠ Couldn't open Explorer: {error}"));
                }
                Task::none()
            }
            Action::Vaults => {
                // Under the vault's name, beside the rail.
                let top = if theme::compact() { 70.0 } else { 88.0 };
                self.vault_switcher = Some(VaultSwitcher::new(&ws.vault.root, RAIL_WIDTH + 6.0, top));
                Task::none()
            }
            Action::FindTag(tag) => {
                let open = self.open_find();
                let (Some(find), Some(ws)) = (&mut self.find, &self.workspace) else {
                    return open;
                };
                let query = find.set_query(ws.search.as_ref(), format!("#{tag}")).map(Message::Find);
                Task::batch([open, query, operation::move_cursor_to_end(find::input_id())])
            }
            Action::QuickSwitch => self.shortcut(Shortcut::QuickSwitch),
            Action::HideSidebar => self.handle(Message::ToggleSidebar),
            Action::RevealOpen => {
                let Some(rel) = ws.tabs.note().map(|n| n.rel.clone()) else {
                    self.status = Some("No note is open".into());
                    return Task::none();
                };
                self.show_in_tree(&rel)
            }
            Action::Crew => {
                if self.show_graph && self.graph.is_some() && !ws.crew.is_empty() {
                    return self.handle(Message::ToggleHand);
                }
                let folder = ws.crew_folder.clone();
                if ws.vault.folder(&folder).is_none() {
                    self.status = Some(format!("No crew folder yet: {folder} (set it in Settings)"));
                    return Task::none();
                }
                ws.tree.expand(&folder);
                self.show_in_tree(&folder)
            }
        }
    }

    /// Shows the file tree if it's hidden, and `rel` in it.
    fn show_in_tree(&mut self, rel: &str) -> Task<Message> {
        if !self.show_sidebar {
            self.show_sidebar = true;
            self.save_sidebar_prefs();
        }
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        ws.tree.refresh(&ws.vault);
        ws.tree.show(&ws.vault, rel)
    }

    /// The open note's folder (`""` for the root or no note).
    fn open_folder(&self) -> &str {
        self.workspace
            .as_ref()
            .and_then(|ws| ws.tabs.note())
            .and_then(|n| n.rel.rsplit_once('/').map(|(dir, _)| dir))
            .unwrap_or("")
    }

    /// Keeps the open note in view in the file tree when another one opens.
    pub(crate) fn follow_open_note(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let open = ws.tabs.note().map(|n| n.rel.clone());
        ws.tree.follow(&ws.vault, open.as_deref())
    }

    /// The new-folder box was submitted: makes the folder, opens it in the
    /// tree and reads the vault again.
    pub(crate) fn create_folder(&mut self) -> Task<Message> {
        let (Some(form), Some(ws)) = (&mut self.new_note, &mut self.workspace) else {
            return Task::none();
        };
        let rel = match vault::folder_rel_from_input(&form.input) {
            Ok(rel) => rel,
            Err(error) => {
                form.error = Some(error.to_owned());
                return Task::none();
            }
        };
        let path = ws.vault.path(&rel);
        if path.exists() {
            form.error = Some("Something with that name is already there".into());
            return Task::none();
        }
        if let Err(error) = std::fs::create_dir_all(&path) {
            form.error = Some(format!("Couldn't create it: {error}"));
            return Task::none();
        }
        self.new_note = None;
        self.status = Some(format!("Created the folder {rel}"));
        ws.tree.reveal(&ws.vault, &rel);
        ws.tree.expand(&rel);
        let root = ws.vault.root.clone();
        Task::perform(timer::on_thread(move || Vault::scan(&root).map_err(|e| e.to_string())), Message::VaultRefreshed)
    }

    /// Moves a note or folder to the Recycle Bin (asked first, in the
    /// tree). Every tab showing a note that goes closes; what's held for the
    /// deleted notes is dropped; links to them stay and show as missing.
    fn delete_path(&mut self, rel: &str, folder: bool) -> Task<Message> {
        self.save_blocking();
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let goes = |r: &str| vault::moved(r, rel, rel).is_some();
        let doomed: Vec<crate::tabs::TabId> =
            ws.tabs.list.iter().filter(|t| t.note.as_ref().is_some_and(|n| goes(&n.rel))).map(|t| t.id).collect();
        let closing = ws.tabs.focused.is_some_and(|f| doomed.contains(&f));
        let path = ws.vault.path(rel);
        if let Err(error) = trash::delete(&path) {
            self.status = Some(format!("⚠ Couldn't move {} to the Recycle Bin: {error}", rel.trim_end_matches(".md")));
            return Task::none();
        }
        // Its tabs close (each saved first, and unpinned).
        let closed: Vec<Task<Message>> = doomed.into_iter().map(|id| self.close_tab(id)).collect();
        let Some(ws) = &mut self.workspace else {
            return Task::batch(closed);
        };
        if closing {
            ws.elsewhere.clear();
        }
        let notes: Vec<Box<str>> = if folder { ws.vault.notes_in(rel).map(|e| e.rel.clone()).collect() } else { vec![rel.into()] };
        for note in &notes {
            ws.store.forget(note);
            ws.links.remove(note);
            if let Some(search) = &mut ws.search {
                search.remove(note);
            }
        }
        ws.tree.deleted(rel);
        let n = notes.len();
        self.status = Some(if folder {
            format!("Moved the folder {rel} ({n} note{}) to the Recycle Bin", if n == 1 { "" } else { "s" })
        } else {
            format!("Moved {} to the Recycle Bin", rel.trim_end_matches(".md"))
        });
        if closing {
            self.editor = None;
            self.picker = None;
            self.completion = None;
            self.menu = None;
        }
        self.refresh_links();
        self.rebuild_graph();
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        let root = ws.vault.root.clone();
        let rescan = Task::perform(timer::on_thread(move || Vault::scan(&root).map_err(|e| e.to_string())), Message::VaultRefreshed);
        Task::batch(closed.into_iter().chain([rescan]))
    }

    /// Closes the open vault (saved first): back to the start page, which
    /// lists the vaults to open.
    fn close_vault(&mut self) -> Task<Message> {
        self.save_blocking();
        let windows = self.close_other_windows();
        self.workspace = None;
        self.graph = None;
        self.editor = None;
        self.picker = None;
        self.find = None;
        self.settings = None;
        self.switcher = None;
        self.new_note = None;
        self.completion = None;
        self.menu = None;
        self.assigning = None;
        self.unlinking = None;
        self.pictures.clear();
        self.status = None;
        windows
    }

    /// The start page's list of vaults opened before (most recent first).
    pub(crate) fn view_recent_vaults(&self) -> Element<'_, Message> {
        let list = settings::vaults();
        let rows = list.vaults.into_iter().filter(|v| v.path.is_dir()).take(8).map(|v| {
            let name = v.shown_name();
            let line = row![
                sidebar::initial_badge(&name, v.color(), 24.0),
                column![
                    text(name).size(theme::TEXT_SIZE).color(theme::HEADING),
                    text(v.path.to_string_lossy().into_owned()).size(11).color(theme::FAINT).wrapping(text::Wrapping::None),
                ]
                .spacing(1),
            ]
            .spacing(12)
            .align_y(iced::Center);
            button(container(line).width(Fill).clip(true))
                .on_press(Message::FolderPicked(Some(v.path.clone())))
                .padding([6, 10])
                .width(Fill)
                .style(theme::row(false))
                .into()
        });
        container(column(rows).spacing(2)).width(iced::Length::Fixed(420.0)).into()
    }

    pub(crate) fn vault_switcher_message(&mut self, message: vault_switcher::Message) -> Task<Message> {
        let Some(switcher) = &mut self.vault_switcher else {
            return Task::none();
        };
        let renaming = matches!(message, vault_switcher::Message::Rename(true));
        match switcher.update(message) {
            Outcome::None if renaming => Task::batch([
                operation::focus(vault_switcher::rename_id()),
                operation::move_cursor_to_end(vault_switcher::rename_id()),
            ]),
            Outcome::None => Task::none(),
            Outcome::Close => {
                self.vault_switcher = None;
                Task::none()
            }
            Outcome::Renamed { close } => {
                if close {
                    self.vault_switcher = None;
                }
                if let Some(ws) = &mut self.workspace {
                    ws.tree.set_name(&ws.vault);
                }
                Task::none()
            }
            Outcome::CloseVault => {
                self.vault_switcher = None;
                self.close_vault()
            }
            Outcome::PickFolder => {
                self.vault_switcher = None;
                self.handle(Message::PickFolder)
            }
            Outcome::Open(path) => {
                self.vault_switcher = None;
                if self.workspace.as_ref().is_some_and(|ws| vault_key(&ws.vault.root) == vault_key(&path)) {
                    return Task::none();
                }
                if !path.is_dir() {
                    self.status = Some(format!("⚠ {} isn't there any more", path.display()));
                    return Task::none();
                }
                let save = self.save_now();
                Task::batch([save, self.scan(path)])
            }
        }
    }

    /// The icon rail: files, search, backlinks, graph, crew, runs; settings
    /// at the bottom. Each opens its view where it always opened.
    pub(crate) fn view_rail<'a>(&'a self, ws: &'a Workspace) -> Element<'a, Message> {
        let graph = self.graph.is_some();
        let crew_tip = if self.show_graph && graph && !ws.crew.is_empty() {
            "Crew: show or hide the hand in the graph"
        } else {
            "Crew: show the crew folder"
        };
        let runs_tip = if ws.runs.running { "Runs (running…)" } else { "Runs: what functions changed, with undo" };
        let rail = column![
            rail_button(Icon::Folder, "Files: show or hide the file tree", Some(Message::ToggleSidebar), self.show_sidebar),
            rail_button(
                Icon::Search,
                "Search the vault (Ctrl+Shift+F)",
                Some(Message::Shortcut(Shortcut::FindInVault)),
                self.find.is_some()
            ),
            rail_button(Icon::Link, "Backlinks", Some(Message::ToggleBacklinks), self.show_backlinks && !ws.runs.show),
            rail_button(
                Icon::Graph,
                if graph { "Graph: the open graph note as a graph or as text" } else { "Graph: open a _nodes.md note first" },
                graph.then_some(Message::ToggleGraph),
                graph && self.show_graph
            ),
            rail_button(Icon::Users, crew_tip, Some(Message::Sidebar(sidebar::Message::Crew)), self.show_hand && self.show_graph && graph),
            rail_button(Icon::Play, runs_tip, Some(Message::ToggleRuns), ws.runs.show),
            Space::new().height(Fill),
            rail_button(Icon::Settings, "Settings", Some(Message::Settings(SettingsMessage::Open)), self.settings.is_some()),
        ]
        .spacing(4)
        .padding([8, 6])
        .align_x(iced::Center);
        container(rail)
            .width(RAIL_WIDTH)
            .height(Fill)
            .style(|_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(theme::PANEL)),
                border: iced::Border { color: theme::LINE, width: 1.0, radius: 0.0.into() },
                ..container::Style::default()
            })
            .into()
    }
}

fn vault_key(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// A rail button: an icon, its words in a tooltip to the right; lit while
/// its view shows, dim when there's nothing to open.
fn rail_button<'a>(glyph: Icon, words: &'a str, message: Option<Message>, active: bool) -> Element<'a, Message> {
    let ink = match (&message, active) {
        (None, _) => theme::FAINT,
        (_, true) => theme::HEADING,
        _ => theme::MUTED,
    };
    let b = button(container(icon(glyph, 16.0, ink)).center(20))
        .on_press_maybe(message)
        .padding(6)
        .style(move |_: &iced::Theme, status| button::Style {
            background: match (active, status) {
                (true, _) => Some(iced::Background::Color(theme::SELECTED)),
                (false, button::Status::Hovered | button::Status::Pressed) => Some(iced::Background::Color(theme::HOVER)),
                _ => None,
            },
            text_color: theme::TEXT,
            border: iced::Border { radius: 6.0.into(), ..iced::Border::default() },
            ..button::Style::default()
        });
    iced::widget::tooltip(
        b,
        container(text(words).size(theme::SMALL).color(theme::TEXT)).padding([4, 8]).style(theme::popup),
        iced::widget::tooltip::Position::Right,
    )
    .gap(6)
    .into()
}
