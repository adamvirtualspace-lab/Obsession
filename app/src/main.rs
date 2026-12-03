// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backlinks;
#[cfg(debug_assertions)]
mod dev;
mod find;
mod func_editor;
mod graph;
mod source_scroll;
mod highlight;
mod icons;
mod live;
mod live_text;
mod new_note;
mod note;
mod panes;
mod pictures;
mod right_click;
mod runs;
mod settings;
mod side_panel;
mod sidebar;
mod smooth;
mod status_menu;
mod switcher;
mod tabs;
mod theme;
mod timer;
mod trash;
mod vault_switcher;
mod watch;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use iced::keyboard::{self, Key, key::Named};
use iced::widget::{
    Space, button, column, container, operation, row, rule, stack, text, text_editor,
};
use iced::{Element, Fill, Point, Size, Subscription, Task, event, window};

use obsession_core::status::{self, Format, Source};
use obsession_core::store::{SaveResult, Store};
use obsession_core::links::{self, LinkIndex};
use obsession_core::crew::{self, Member};
use obsession_core::func::{self, Library, Origin};
use obsession_core::func::eval::Bind;
use obsession_core::nodes::{self, End, Section};
use obsession_core::runner::{self, Change, Index, Outcome};
use obsession_core::views::{self, Views};
use obsession_core::history::{self, Elsewhere};
use obsession_core::store::Outside;

use crate::highlight::LinkStates;
use obsession_core::vault::{self, Kind, Resolved, Vault};

use func_editor::{Context, Editor, Picker};
use new_note::NewNote;
use note::{Mode, Note, Timer};
use pictures::Pictures;
use sidebar::Tree;
use status_menu::StatusMenu;
use switcher::Switcher;
use panes::Panes;
use tabs::{Tab, TabId, Tabs};

pub fn main() -> iced::Result {
    graphics_defaults();
    // A daemon: the app opens its own windows (the main one at boot, more
    // when a tab is dragged out) and ends when the main one closes.
    iced::daemon(App::boot, App::update, App::view)
        .title(App::title)
        .theme(|_: &App, _| theme::theme())
        .subscription(App::subscription)
        .default_font(theme::UI_FONT)
        .font(icons::FONT_BYTES)
        .antialiasing(dev_msaa())
        .run()
}

#[derive(Debug, Clone)]
enum Message {
    /// The window's scale factor (at start, and when it moves to another
    /// screen), for decoding pictures sharp.
    ScaleFactor(f32),
    /// A picture finished decoding (for the store's generation then).
    PictureLoaded(pictures::Key, u64, Result<pictures::Decoded, String>),
    PickFolder,
    FolderPicked(Option<PathBuf>),
    Scanned(Result<Vault, String>),
    /// The vault's links were read (for the vault at this root).
    Indexed(PathBuf, Arc<LinkIndex>),
    Backlinks(backlinks::Message),
    ToggleBacklinks,
    Graph(graph::Message),
    /// Show the open `_nodes.md` as a graph (or as text).
    ToggleGraph,
    ToggleLinkWires,
    /// Show or hide the crew hand in the graph.
    ToggleHand,
    Settings(SettingsMessage),
    Find(find::Message),
    /// The vault search index is ready (for the vault at this root).
    SearchBuilt(PathBuf, Built),
    /// From the "assign to which task" box: (node card, task row), or close.
    AssignTo(Option<(usize, usize)>),
    /// From "Remove the link?": remove it, or keep it.
    Unlink(bool),
    /// Pick a note to add to the open graph.
    AddNode,
    /// Pick a function to add to the open graph as a node.
    AddFunctionNode,
    Editor(func_editor::Message),
    Picker(func_editor::PickerMessage),
    /// Nothing to do; just lays the window out again.
    Settle,
    /// The vault was scanned again after a note was created; open `rel`.
    Rescanned(Result<Vault, String>, Box<str>),
    NewNote(new_note::Message),
    StartNewNote,
    Sidebar(sidebar::Message),
    VaultSwitcher(vault_switcher::Message),
    /// The toolbar's panel button: hide or show the file tree.
    ToggleSidebar,
    /// The pointer went onto (`true`) or off the file tree's edge.
    SidebarEdgeHover(bool),
    /// Pressed on the file tree's edge: dragging it sets the width.
    SidebarGrab,
    /// While resizing: the pointer's x in the window.
    SidebarDrag(f32),
    SidebarRelease,
    /// The left button went up, anywhere in the window: ends a press on a
    /// file tree row, a drag of its edge, and a selection in Live Preview.
    /// Always listened for, so a quick click can't let go before a listener
    /// started by the press exists.
    LeftUp,
    Edit(text_editor::Action),
    Timer(u64, Timer),
    Saved(SaveResult),
    SetMode(Mode),
    Shortcut(Shortcut),
    Switcher(switcher::Message),
    Live(live::Message),
    /// Right-click in the editor: (editor-local point, window point).
    EditorRightClick(Point, Point),
    StatusMenu(status_menu::Message),
    Resized(Size),
    CloseRequested(window::Id),
    /// A window was moved, resized, opened or focused.
    Window(window::Id, window::Event),
    /// Where a window just opened is (its outer top-left corner).
    Placed(window::Id, Option<Point>),
    /// The watcher saw files change.
    Fs(Vec<runs::FsEvent>),
    /// Read the next slice of notes changed in other apps.
    DrainOutside,
    /// Notes changed in other apps, read off the UI thread: each one's text,
    /// or `Err(true)` when it's gone.
    OutsideRead(Vec<(String, Result<String, bool>)>),
    /// Read the vault folder again (a delayed, coalesced rescan).
    Rescan,
    /// The vault's list was read again after files came or went.
    VaultRefreshed(Result<Vault, String>),
    /// Time for the pending run.
    RunNow,
    RunDone(Arc<RunResult>),
    IndexBuilt(Arc<runs::IndexBuilt>),
    Checked(Arc<runs::Checked>),
    Runs(runs::Message),
    ToggleRuns,
    /// Complete the `@name` being typed (with this crew key, or the first
    /// suggestion).
    CompleteMention(Option<String>),
    /// Run the open graph's out-of-date functions.
    RunGraph,
    /// A message from the page of the tab with this id (the note's view,
    /// its graph, its function editor).
    InTab(TabId, Box<Message>),
    /// From the focused pane's tab strip (the dev hooks send it).
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    Tab(tabs::Message),
    /// The panes: a click, a divider dragged, a strip, a tab dragged.
    Pane(panes::Message),
    /// Ctrl, Shift or Alt went down or up (Ctrl+click opens in a new tab).
    Modifiers(keyboard::Modifiers),
    #[cfg(debug_assertions)]
    Dev(dev::Step),
}

/// Where `App::open_in` opens a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The front tab if it's a preview or empty, else the preview tab, else
    /// a new preview tab.
    Auto,
    /// A new tab, kept (Ctrl+click).
    NewTab,
}

/// How a note comes into a tab, for its history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy)]
enum Shortcut {
    OpenFolder,
    NewNote,
    QuickSwitch,
    CycleMode,
    Save,
    Undo,
    Redo,
    Rename,
    FindInVault,
    Up,
    Down,
    Escape,
    /// Tab that no widget used: completes an `@name` if suggestions show.
    Tab,
    /// Ctrl+C that no text box used: copies a selection made in Reading.
    Copy,
    NewTab,
    CloseTab,
    /// Ctrl+Tab (`true`) or Ctrl+Shift+Tab.
    CycleTab(bool),
    /// Alt+← or the mouse's back button (`false`); Alt+→ or forward.
    History(bool),
}

struct Workspace {
    /// Shared with background work (the function index), never changed in
    /// place: a rescan puts a new one here.
    vault: Arc<Vault>,
    store: Store,
    tree: Tree,
    /// The open tabs, every pane's; the focused one's note is "the open
    /// note".
    tabs: Tabs,
    /// The splits of the page area (`panes.rs`).
    panes: Panes,
    /// `statuses:` from `_settings.md`, the team default.
    team: Option<Format>,
    /// Who links to whom (empty until `indexed`).
    links: LinkIndex,
    indexed: bool,
    /// Links to the open note.
    backlinks: backlinks::Panel,
    /// Functions: what runs when, and the run log.
    runs: runs::Runs,
    /// The link index changed since its cache was written.
    links_dirty: bool,
    /// Vault search, once it's been used.
    search: Option<obsession_core::search::SearchIndex>,
    search_building: bool,
    /// The crew folder (`crew:` in `_settings.md`, else `_crew`).
    crew_folder: String,
    /// Where each graph and function was last looked at
    /// (`.obsessed/views.txt`), written on leaving a graph and on close.
    views: Views,
    /// Undo for what the open note's view changed in other notes (a link
    /// removed from the graph, a crew card dropped on a task). Each tab
    /// keeps its own (`Tab::elsewhere`) while another is in front.
    elsewhere: Elsewhere,
    /// The crew, by name: cards in the crew folder, and people's folders.
    crew: Vec<Member>,
    /// Open `@mentions` per person across the vault.
    mentions: HashMap<String, u32>,
    /// Notes changed in other apps, waiting to be read a slice at a time.
    outside: OutsideQueue,
    /// Rescans of the vault folder, throttled (`App::rescan`).
    rescans: Rescans,
}

#[derive(Default)]
struct Rescans {
    running: bool,
    /// Asked for while one was running.
    again: bool,
    /// One is waiting for the gap to pass.
    scheduled: bool,
    last: Option<std::time::Instant>,
}

/// A burst of outside changes being read (`App::drain_outside`).
#[derive(Default)]
struct OutsideQueue {
    queue: std::collections::VecDeque<PathBuf>,
    /// What's in `queue`, so a note changed twice is read once.
    queued: std::collections::HashSet<PathBuf>,
    /// A slice is scheduled.
    draining: bool,
    /// Read so far in this burst, and warnings to show at its end.
    changed: Vec<String>,
    warnings: Vec<String>,
    /// The queue has been empty since then (the burst ends after
    /// `OUTSIDE_QUIET` of that).
    quiet_since: Option<std::time::Instant>,
    /// For the dev timing: when the burst started, slices, notes looked at.
    started: Option<std::time::Instant>,
    slices: u32,
    read: usize,
}

/// How long one slice of outside changes may take, and the pause after it.
const OUTSIDE_SLICE: std::time::Duration = std::time::Duration::from_millis(4);
const OUTSIDE_PAUSE: std::time::Duration = std::time::Duration::from_millis(12);
/// Notes the store doesn't hold, read off the UI thread per slice.
const OUTSIDE_BATCH: usize = 64;
/// A burst ends when no change has come for this long.
const OUTSIDE_QUIET: std::time::Duration = std::time::Duration::from_millis(150);
/// Rescans of the vault folder start at most this often.
const RESCAN_GAP: std::time::Duration = std::time::Duration::from_millis(250);

impl Workspace {
    /// Reads the crew folder: each card note in it (through the store),
    /// and each person's folder (with or without its card yet).
    fn load_crew(&mut self) {
        let seats = crew::seats(
            &self.crew_folder,
            self.vault.entries.iter().map(|e| (&*e.rel, e.kind == Kind::Folder)),
        );
        let mut crew: Vec<Member> = Vec::new();
        for seat in seats {
            let exists = self.vault.note(&seat.card).is_some();
            let text = if exists { self.store.get(&seat.card).ok().map(str::to_owned) } else { None };
            let mut m = match text {
                Some(text) => crew::card(&seat.card, &text),
                None => {
                    let mut m = crew::card(&seat.card, "");
                    m.exists = false;
                    m
                }
            };
            // A person's folder names them unless their card does.
            if let Some(folder) = &seat.folder_name
                && m.name.eq_ignore_ascii_case(folder)
            {
                m.name = folder.clone();
            }
            m.key = seat.key;
            crew.push(m);
        }
        crew.sort_by_key(|m| m.name.to_lowercase());
        self.crew = crew;
    }

    /// Whether people in the crew folder have folders of their own.
    fn crew_as_folders(&self) -> bool {
        self.crew.iter().any(|m| m.rel.matches('/').count() > self.crew_folder.matches('/').count() + 1)
    }

    /// Each crew member's badge from vault-wide open mentions.
    fn vault_badges(&self) -> Vec<Option<crew::Badge>> {
        let counts: Vec<u32> = self.crew.iter().map(|m| self.mentions.get(&m.key).copied().unwrap_or(0)).collect();
        crew::badges(&counts)
    }
}

/// `@name` suggestions while typing.
struct Completion {
    typed: String,
    /// (key, name, role)
    matches: Vec<(String, String, String)>,
}

/// A finished run, with its summary (made against the index it ran on).
#[derive(Debug)]
pub struct RunResult {
    outcome: Outcome,
    summary: String,
    /// What each blocked job is (for messages).
    names: HashMap<usize, String>,
    /// (graph, line) of each job that ran, for the glow.
    ran: Vec<(String, usize)>,
}

/// The note texts a run reads: every note the index touches.
fn run_files(ws: &mut Workspace) -> HashMap<String, String> {
    let open = ws.tabs.note().map(|n| (n.rel.to_string(), n.text()));
    ws.runs
        .index
        .files()
        .into_iter()
        .filter_map(|rel| {
            let text = match &open {
                Some((r, t)) if *r == rel => t.clone(),
                _ => ws.store.get(&rel).ok()?.to_owned(),
            };
            Some((rel, text))
        })
        .collect()
}

/// Each `@name` in `text`, keyed as the link states look it up: `Ok` with
/// a crew card, `Missing` without (drawn amber).
fn mention_states(text: &str, crew: &[Member]) -> Vec<(String, links::LinkState)> {
    let mut out: Vec<(String, links::LinkState)> = Vec::new();
    for line in text.lines() {
        for (_, name) in crew::mentions(line) {
            let key = format!("@{name}");
            if out.iter().any(|(k, _)| *k == key) {
                continue;
            }
            let known = crew.iter().any(|m| m.key == name);
            out.push((key, if known { links::LinkState::Ok } else { links::LinkState::Missing }));
        }
    }
    out
}

/// The vault-root settings note.
const SETTINGS_NOTE: &str = "_settings.md";

impl Workspace {
    /// Reads the team format from `_settings.md` (through the store, so the
    /// file is read at most once). Returns its warnings.
    fn load_team(&mut self) -> Vec<String> {
        let has_settings = self.vault.notes().any(|e| &*e.rel == SETTINGS_NOTE);
        let lookup = if has_settings {
            self.store
                .get(SETTINGS_NOTE)
                .ok()
                .and_then(|text| status::from_frontmatter(text.lines()))
        } else {
            None
        };
        let lookup = lookup.unwrap_or_default();
        self.team = lookup.format;
        self.crew_folder = if has_settings {
            self.store.get(SETTINGS_NOTE).map(crew::folder_setting).unwrap_or_else(|_| crew::FOLDER.to_owned())
        } else {
            crew::FOLDER.to_owned()
        };
        lookup.warnings
    }
}

struct App {
    workspace: Option<Workspace>,
    mode: Mode,
    switcher: Option<Switcher>,
    new_note: Option<NewNote>,
    menu: Option<StatusMenu>,
    window: Size,
    status: Option<String>,
    scanning: bool,
    next_note_id: u64,
    show_backlinks: bool,
    /// The open `_nodes.md`, as a graph.
    graph: Option<graph::Graph>,
    show_graph: bool,
    /// The file tree's width (logical pixels) and whether it shows; this
    /// computer's preferences.
    sidebar_width: f32,
    show_sidebar: bool,
    /// The pointer is on the tree's edge, or dragging it.
    sidebar_edge: bool,
    resizing_sidebar: bool,
    /// A tab held by its title (a click, or a drag to another place).
    tab_drag: Option<panes::TabDrag>,
    /// A tab's right-click menu.
    tab_menu: Option<panes::TabMenu>,
    /// The main window (closing it ends the app).
    main_window: window::Id,
    /// Each window's outer top-left corner and inner size, as last
    /// reported (logical pixels).
    geometry: HashMap<window::Id, (Option<Point>, Size)>,
    show_link_wires: bool,
    /// The quick switcher is picking a note for the graph, not opening one.
    adding_node: bool,
    /// Bumped when a different graph opens, so the view fits it.
    graph_fit: u64,
    /// The open graph's functions and the saved ones.
    functions: Library,
    /// The function being edited (shown instead of the graph).
    editor: Option<Editor>,
    editor_fit: u64,
    /// Choosing a function for a wire or a function node.
    picker: Option<(Picker, PickTarget)>,
    /// `@name` suggestions for what's being typed.
    completion: Option<Completion>,
    show_hand: bool,
    /// A crew card dropped on a node: choosing which task.
    assigning: Option<Assigning>,
    /// "Remove the link to [[b]] from a?", asked before a link wire goes.
    unlinking: Option<Unlinking>,
    /// The Settings page, while open.
    settings: Option<SettingsForm>,
    /// Vault search, while open.
    find: Option<find::Find>,
    /// The vault switcher, while open.
    vault_switcher: Option<vault_switcher::VaultSwitcher>,
    /// Decoded pictures for the note on screen (and recent ones).
    pictures: Pictures,
    /// Ctrl, Shift, Alt as they are now.
    modifiers: keyboard::Modifiers,
}

/// A search index built in the background, handed over once.
#[derive(Clone)]
pub struct Built(Arc<std::sync::Mutex<Option<obsession_core::search::SearchIndex>>>);

impl std::fmt::Debug for Built {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Built")
    }
}

/// The Settings page: vault-wide settings, saved in `_settings.md`.
struct SettingsForm {
    crew: String,
    compact: bool,
    /// Why the picked folder can't be used.
    error: Option<String>,
    /// The team's status format as typed, in click order (empty: the
    /// built-in `[ ]` / `[x]`).
    statuses: Vec<StatusRow>,
    /// Why the statuses can't be saved as they are.
    statuses_error: Option<String>,
}

/// One status on the Settings page, as typed.
#[derive(Debug, Clone, Default)]
struct StatusRow {
    ch: String,
    symbol: String,
    label: String,
}

impl StatusRow {
    fn from(status: &status::Status) -> Self {
        Self { ch: status.ch.to_string(), symbol: status.symbol.to_string(), label: status.label.to_string() }
    }
}

/// The rows as statuses, or a sentence saying which one isn't usable.
fn statuses_from(rows: &[StatusRow]) -> Result<Vec<status::Status>, String> {
    let mut out: Vec<status::Status> = Vec::new();
    for (n, row) in rows.iter().enumerate() {
        let which = n + 1;
        let mut chars = row.ch.chars();
        let ch = match (chars.next(), chars.next()) {
            (Some(c), None) if !matches!(c, '[' | ']') => c,
            (None, _) => return Err(format!("Status {which} needs the character between the brackets (a space for [ ])")),
            _ => return Err(format!("Status {which}: one character between the brackets, not [ or ]")),
        };
        let symbol = row.symbol.trim();
        if symbol.is_empty() || symbol.contains(char::is_whitespace) {
            return Err(format!("Status [{ch}] needs one symbol, like ✅ (no spaces)"));
        }
        if out.iter().any(|s| s.ch == ch) {
            return Err(format!("[{ch}] is listed twice"));
        }
        out.push(status::Status { ch, symbol: symbol.into(), label: row.label.trim().into() });
    }
    Ok(out)
}

/// Which part of a status row is being typed in.
#[derive(Debug, Clone, Copy)]
pub enum StatusField {
    Char,
    Symbol,
    Label,
}

#[derive(Debug, Clone)]
pub enum SettingsMessage {
    Open,
    Crew(String),
    /// Open the folder picker.
    Browse,
    /// The folder picker closed.
    Picked(Option<PathBuf>),
    Compact(bool),
    /// A status row's field typed in.
    Status(usize, StatusField, String),
    /// Move a status up (`true`) or down in the click order.
    StatusMove(usize, bool),
    StatusRemove(usize),
    StatusAdd,
    Save,
    Close,
}

/// A link wire about to be removed: the links in `source` that lead to
/// `target`.
struct Unlinking {
    source: Box<str>,
    target: Box<str>,
    count: usize,
}

struct Assigning {
    member: String,
    card: usize,
    /// (row, task text, already mentions them)
    tasks: Vec<(usize, String, bool)>,
    title: String,
}

/// What the function picker is choosing for.
#[derive(Debug, Clone)]
enum PickTarget {
    /// A wire: its line in `## Wires` (`None` for a link wire, which gets a
    /// line when it gets a function) and its ends.
    Wire { line: Option<usize>, from: End, to: End },
    /// A new `fn Name` node.
    Node,
}

/// An end as written in a wire line.
fn end_text(end: &End) -> String {
    match end {
        End::Note { target, sub: Some(sub) } => format!("[[{target}#{sub}]]"),
        End::Note { target, sub: None } => format!("[[{target}]]"),
        End::Pin { function, pin } => format!("{function}.{pin}"),
    }
}

fn end_kind(end: &End) -> func::PortKind {
    match end {
        End::Note { sub, .. } => func_editor::kind_of(sub.as_deref()),
        End::Pin { .. } => func::PortKind::File,
    }
}

/// How narrow and how wide the file tree may be dragged.
const SIDEBAR_MIN: f32 = 180.0;
const SIDEBAR_MAX: f32 = 600.0;

impl App {
    /// Writes the tree's width and visibility to this computer's prefs, if
    /// they changed.
    fn save_sidebar_prefs(&self) {
        let old = settings::prefs();
        let new = settings::Prefs {
            sidebar_width: self.sidebar_width.round() as u32,
            sidebar_hidden: !self.show_sidebar,
            ..old
        };
        if new != old {
            settings::save_prefs(new);
        }
    }

    fn boot() -> (Self, Task<Message>) {
        let (main_window, open) =
            window::open(panes::window_settings(Size::new(window_size().0, window_size().1), None));
        let open = panes::placed(open, false);
        let prefs = settings::prefs();
        theme::set_compact(prefs.compact);
        let app = Self {
            sidebar_width: prefs.sidebar_width as f32,
            show_sidebar: !prefs.sidebar_hidden,
            sidebar_edge: false,
            resizing_sidebar: false,
            tab_drag: None,
            tab_menu: None,
            main_window,
            geometry: HashMap::from([(main_window, (None, Size::new(window_size().0, window_size().1)))]),
            workspace: None,
            mode: Mode::default(),
            switcher: None,
            new_note: None,
            menu: None,
            window: Size::new(window_size().0, window_size().1),
            status: None,
            scanning: false,
            next_note_id: 0,
            show_backlinks: true,
            graph: None,
            show_graph: true,
            show_link_wires: true,
            adding_node: false,
            graph_fit: 0,
            functions: Library::default(),
            editor: None,
            editor_fit: 0,
            picker: None,
            completion: None,
            show_hand: true,
            assigning: None,
            unlinking: None,
            settings: None,
            find: None,
            vault_switcher: None,
            pictures: Pictures::new(),
            modifiers: keyboard::Modifiers::default(),
        };
        let scale = Task::batch([open, window::scale_factor(main_window).map(Message::ScaleFactor)]);
        let start = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(settings::last_vault);
        match start {
            Some(path) => {
                let mut app = app;
                let task = app.scan(path);
                (app, Task::batch([scale, task]))
            }
            None => (app, scale),
        }
    }

    fn title(&self, id: window::Id) -> String {
        // A window of its own: the note in its pane focused last.
        if let Some(ws) = &self.workspace
            && !ws.panes.is_main(id)
            && let Some(key) = ws.panes.last_in(id)
        {
            let front = if key == ws.panes.focus { ws.tabs.focused } else { ws.panes.leaf(key).and_then(|l| l.front) };
            let title = front.and_then(|t| ws.tabs.get(t)).map_or("New tab", Tab::title);
            return format!("{title} – {} – Obsession", ws.vault.name());
        }
        match &self.workspace {
            Some(ws) => match ws.tabs.note() {
                Some(note) => format!("{} – {} – Obsession", note.title(), ws.vault.name()),
                None => format!("{} – Obsession", ws.vault.name()),
            },
            None => "Obsession".into(),
        }
    }

    /// Looks up the pictures near the visible part of the note on screen
    /// and starts decoding the ones not held yet (each off the UI thread).
    fn want_pictures(&mut self) -> Task<Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        if !self.pictures.ready() {
            return Task::none();
        }
        let graph = self.show_graph && self.graph.is_some();
        let showing = self.mode != Mode::Source && !graph;
        let from = ws.tabs.note().map(|n| n.rel.to_string());
        // The focused page's, and every other pane's showing a note.
        let mut pages: Vec<&Note> = ws.tabs.note().filter(|_| showing).into_iter().collect();
        for (key, leaf) in ws.panes.leaves() {
            let Some(tab) = leaf.front.filter(|_| key != ws.panes.focus).and_then(|id| ws.tabs.get(id)) else {
                continue;
            };
            if leaf.mode != Mode::Source
                && !(tab.show_graph && tab.graph.is_some())
                && let Some(note) = &tab.note
            {
                pages.push(note);
            }
        }
        let mut targets = HashMap::new();
        let mut keys = Vec::new();
        for note in pages {
            for (target, width) in note.pictures_near() {
                let rel: Option<Box<str>> = ws.vault.attachment(&target, Some(&note.rel)).map(Box::from);
                if let Some(rel) = &rel {
                    keys.push(pictures::Key { rel: rel.clone(), width, square: false });
                }
                targets.insert(target, rel);
            }
        }
        self.pictures.set_targets(targets);
        // Portraits: the graph's crew, and the open crew card's own.
        let header = ws
            .crew
            .iter()
            .find(|m| showing && from.as_deref().is_some_and(|f| m.rel.eq_ignore_ascii_case(f)))
            .and_then(|m| portrait_of(&ws.vault, m));
        let faces = match &self.graph {
            Some(g) if graph => g.portraits(),
            _ => Vec::new(),
        };
        keys.extend(faces.iter().chain(&header).map(|rel| pictures::Key::portrait(rel.clone())));
        self.pictures.set_header(header);
        let start = self.pictures.want(keys);
        if let Some(g) = &mut self.graph {
            let decoded = faces.into_iter().filter_map(|rel| Some((rel.clone(), self.pictures.portrait(&rel)?))).collect();
            g.set_faces(decoded);
        }
        let (scale, generation) = (self.pictures.scale(), self.pictures.generation());
        let timing = std::env::var_os("OBSESSION_DEV_TIMING").is_some();
        Task::batch(start.into_iter().map(|key| {
            let path = ws.vault.path(&key.rel);
            let tag = key.clone();
            Task::perform(
                timer::on_thread(move || {
                    let started = std::time::Instant::now();
                    let result = pictures::decode(path, key.width, scale, key.square);
                    if timing && let Ok(d) = &result {
                        eprintln!(
                            "TIMING picture {}: {} ms, {}x{} kept as {:.1} MB",
                            key.rel,
                            started.elapsed().as_millis(),
                            d.natural.0,
                            d.natural.1,
                            d.bytes as f64 / 1048576.0
                        );
                    }
                    result
                }),
                move |result| Message::PictureLoaded(tag.clone(), generation, result),
            )
        }))
    }

    fn scan(&mut self, path: PathBuf) -> Task<Message> {
        self.scanning = true;
        Task::perform(
            timer::on_thread(move || {
                let started = std::time::Instant::now();
                let vault = Vault::scan(path).map_err(|e| e.to_string());
                if std::env::var_os("OBSESSION_DEV_TIMING").is_some()
                    && let Ok(v) = &vault
                {
                    eprintln!(
                        "TIMING scan: {} ms, {} notes, {} attachments",
                        started.elapsed().as_millis(),
                        v.notes().count(),
                        v.files.len()
                    );
                }
                vault
            }),
            Message::Scanned,
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // Dev: what each message from a pane did to the focus.
        #[cfg(debug_assertions)]
        let logged = std::env::var_os("OBSESSION_DEV_PANES").is_some()
            && matches!(message, Message::Pane(_) | Message::InTab(..) | Message::Window(..) | Message::LeftUp | Message::Sidebar(_))
            && !matches!(message, Message::Pane(panes::Message::DragMove(..)));
        #[cfg(debug_assertions)]
        let said = if logged { format!("{message:?}").chars().take(160).collect::<String>() } else { String::new() };
        let task = self.handle(message);
        #[cfg(debug_assertions)]
        if logged && let Some(ws) = &self.workspace {
            eprintln!("{said}\n   -> focus {:?} front {:?} drag {:?}", ws.panes.focus, ws.tabs.focused, self.tab_drag.map(|d| (d.moving, d.target)));
        }
        // A preview tab is kept once its note is edited.
        if let Some(tab) = self.workspace.as_mut().and_then(|ws| ws.tabs.focused_mut())
            && tab.preview
            && tab.note.as_ref().is_some_and(|n| n.unsynced)
        {
            tab.preview = false;
        }
        let task = Task::batch([task, self.want_pictures(), self.follow_open_note()]);
        // Split mode: scroll the read-only view to stay level with the editor.
        match self.note_mut().and_then(Note::take_mirror_scroll) {
            Some(y) => Task::batch([task, self.scroll_page(y)]),
            None => task,
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ScaleFactor(scale) => {
                self.pictures.set_scale(scale);
                smooth::set_scale(scale);
                Task::none()
            }
            Message::PictureLoaded(key, generation, result) => {
                self.pictures.loaded(key, generation, result);
                if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
                    let (bytes, count) = self.pictures.held();
                    eprintln!("TIMING pictures held: {:.1} MB in {count}", bytes as f64 / 1048576.0);
                }
                Task::none()
            }
            Message::PickFolder | Message::Shortcut(Shortcut::OpenFolder) => {
                let save = self.save_now();
                let pick = Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Open a vault folder")
                            .pick_folder()
                            .await
                            .map(|handle| handle.path().to_path_buf())
                    },
                    Message::FolderPicked,
                );
                Task::batch([save, pick])
            }
            Message::FolderPicked(Some(path)) => self.scan(path),
            Message::FolderPicked(None) => Task::none(),
            Message::Scanned(Ok(vault)) => {
                self.scanning = false;
                // Leaving the old vault, if any.
                self.save_views();
                if let (Some(layout), Some(old)) = (self.saved_layout(), &self.workspace) {
                    let _ = layout.save(&old.vault.root);
                }
                let close_old = self.close_other_windows();
                settings::remember_vault(&vault.root);
                let store = Store::new(&vault.root);
                let tree = Tree::new(&vault);
                let runs = runs::Runs::new(&vault.root);
                let root_for_views = vault.root.clone();
                self.status = Some(format!("{} notes", vault.notes().count()));
                // Read every note's links on a background thread.
                let root = vault.root.clone();
                let rels: Vec<Box<str>> = vault.notes().map(|e| e.rel.clone()).collect();
                // Notes unchanged since the last time come from the cache in
                // `.obsessed/cache/`; only changed ones are read.
                let index = Task::perform(
                    timer::on_thread(move || {
                        let started = std::time::Instant::now();
                        let cache = std::fs::read_to_string(root.join(links::CACHE)).ok();
                        let (index, stats) = LinkIndex::build_cached(&root, rels.iter().map(|r| &**r), cache.as_deref());
                        if stats.parsed > 0 {
                            let _ = links::save_cache(&root, &index);
                        }
                        if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
                            eprintln!(
                                "TIMING index: {} ms, {} read, {} from cache",
                                started.elapsed().as_millis(),
                                stats.parsed,
                                stats.cached
                            );
                        }
                        (root, Arc::new(index))
                    }),
                    |(root, index)| Message::Indexed(root, index),
                );
                self.pictures.clear();
                let mut ws = Workspace {
                    vault: Arc::new(vault),
                    store,
                    tree,
                    tabs: Tabs::default(),
                    panes: Panes::new(self.main_window, self.mode),
                    team: None,
                    links: LinkIndex::default(),
                    indexed: false,
                    backlinks: backlinks::Panel::default(),
                    runs,
                    links_dirty: false,
                    search: None,
                    search_building: false,
                    crew_folder: crew::FOLDER.to_owned(),
                    views: Views::load(&root_for_views),
                    elsewhere: Elsewhere::default(),
                    crew: Vec::new(),
                    mentions: HashMap::new(),
                    outside: OutsideQueue::default(),
                    rescans: Rescans::default(),
                };
                if let Some(warning) = ws.load_team().into_iter().next() {
                    self.status = Some(format!("_settings.md: {warning}"));
                }
                ws.load_crew();
                self.workspace = Some(ws);
                self.editor = None;
                self.picker = None;
                self.completion = None;
                let restore = self.restore_tabs();
                let functions = self.rebuild_index();
                let index = Task::batch([index, functions, restore, close_old]);
                self.menu = None;
                self.switcher = None;
                self.new_note = None;
                self.vault_switcher = None;
                #[cfg(debug_assertions)]
                return Task::batch([index, dev::after_scan(self)]);
                #[cfg(not(debug_assertions))]
                index
            }
            Message::Indexed(root, index) => {
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                if ws.vault.root != root {
                    return Task::none();
                }
                let mut index = Arc::try_unwrap(index).unwrap_or_else(|shared| (*shared).clone());
                // The open note may have changed while the vault was read.
                if let Some(note) = ws.tabs.note() {
                    index.update(&note.rel, &note.text());
                }
                ws.links = index;
                ws.indexed = true;
                self.refresh_links();
                self.rebuild_graph();
                Task::none()
            }
            Message::Backlinks(backlinks::Message::Open(rel, line)) => {
                self.open_at(rel, Some(Jump::Line(line)))
            }
            Message::Backlinks(backlinks::Message::FindUnlinked) => {
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                ws.backlinks.want_unlinked = true;
                let save = self.save_now();
                let build = self.build_search();
                self.refresh_unlinked();
                Task::batch([save, build])
            }
            Message::Settle => Task::none(),
            Message::Graph(message) => self.graph_message(message),
            Message::ToggleGraph => {
                self.show_graph = !self.show_graph;
                if !self.show_graph {
                    self.save_views();
                }
                if self.show_graph {
                    self.rebuild_graph();
                }
                Task::none()
            }
            Message::Settings(message) => self.settings_message(message),
            Message::Find(message) => self.find_message(message),
            Message::SearchBuilt(root, built) => {
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                if ws.vault.root != root {
                    return Task::none();
                }
                ws.search_building = false;
                ws.search = built.0.lock().ok().and_then(|mut b| b.take());
                // The open note may hold newer text than the disk.
                if let (Some(search), Some(note)) = (&mut ws.search, ws.tabs.note()) {
                    search.update(&note.rel, &note.text());
                }
                if let Some(find) = &mut self.find {
                    find.refresh(ws.search.as_ref());
                }
                self.refresh_unlinked();
                Task::none()
            }
            Message::ToggleHand => {
                self.show_hand = !self.show_hand;
                if let Some(graph) = &mut self.graph {
                    graph.show_hand = self.show_hand;
                    graph.touch();
                }
                Task::none()
            }
            Message::Unlink(remove) => match self.unlinking.take() {
                Some(u) if remove => self.unlink(&u),
                _ => Task::none(),
            },
            Message::AssignTo(None) => {
                self.assigning = None;
                Task::none()
            }
            Message::AssignTo(Some((card, row))) => {
                let Some(a) = self.assigning.take() else {
                    return Task::none();
                };
                self.assign(&a.member, card, row)
            }
            Message::ToggleLinkWires => {
                self.show_link_wires = !self.show_link_wires;
                if let Some(graph) = &mut self.graph {
                    graph.show_links = self.show_link_wires;
                    graph.touch();
                }
                Task::none()
            }
            Message::AddFunctionNode => {
                self.open_picker(PickTarget::Node, None);
                Task::none()
            }
            Message::Editor(message) => self.editor_message(message),
            Message::Picker(message) => self.picker_message(message),
            Message::AddNode => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                self.adding_node = true;
                self.switcher = Some(Switcher::new(&ws.vault));
                operation::focus(switcher::input_id())
            }
            Message::ToggleBacklinks => {
                if let Some(ws) = &mut self.workspace {
                    ws.runs.show = false;
                }
                self.show_backlinks = !self.show_backlinks;
                Task::none()
            }
            Message::Rescanned(result, rel) => {
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                match result {
                    Ok(vault) if vault.root == ws.vault.root => {
                        ws.vault = Arc::new(vault);
                        ws.tree.refresh(&ws.vault);
                        ws.load_crew();
                        // A new note: empty, so nothing to read for its links.
                        if ws.links.outline(&rel).is_none() {
                            ws.links.update(&rel, "");
                            if let Some(search) = &mut ws.search { search.update(&rel, ""); }
                        }
                        let open = self.open(rel);
                        // Links to it from the note we came from are fine now.
                        self.refresh_links();
                        open
                    }
                    Ok(_) => Task::none(),
                    Err(error) => {
                        self.status = Some(format!("Couldn't re-read the folder: {error}"));
                        Task::none()
                    }
                }
            }
            Message::StartNewNote => self.shortcut(Shortcut::NewNote),
            Message::NewNote(message) => self.new_note_message(message),
            Message::Scanned(Err(error)) => {
                self.scanning = false;
                self.status = Some(format!("Couldn't open the folder: {error}"));
                Task::none()
            }
            Message::Sidebar(message) => self.sidebar_message(message),
            Message::VaultSwitcher(message) => self.vault_switcher_message(message),
            Message::Edit(action) => {
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                let Some(note) = ws.tabs.note_mut() else {
                    return Task::none();
                };
                let performed = note.perform(action, ws.team.as_ref());
                let id = note.id;
                if performed.message.is_some() {
                    self.status = performed.message;
                }
                self.update_completion();
                start_timers(id, performed.timers)
            }
            Message::CompleteMention(key) => {
                let Some(done) = self.completion.take() else {
                    return Task::none();
                };
                let Some(key) = key.or_else(|| done.matches.first().map(|m| m.0.clone())) else {
                    return Task::none();
                };
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                let Some(note) = ws.tabs.note_mut() else {
                    return Task::none();
                };
                note.set_completing(false);
                let performed = note.complete_mention(done.typed.chars().count(), &key, ws.team.as_ref());
                let id = note.id;
                let focus = match self.mode {
                    Mode::Source | Mode::Split => Task::none(),
                    _ => note.editor_id().map_or_else(Task::none, operation::focus),
                };
                Task::batch([start_timers(id, performed.timers), focus])
            }
            Message::EditorRightClick(local, window) => {
                let Some(note) = self.note_mut() else {
                    return Task::none();
                };
                self.menu = note
                    .task_at_point(local)
                    .map(|task| StatusMenu { task, at: window });
                Task::none()
            }
            Message::StatusMenu(message) => {
                let Some(menu) = self.menu.take() else {
                    return Task::none();
                };
                match message {
                    status_menu::Message::Close => Task::none(),
                    status_menu::Message::Pick(ch) => {
                        let Some(note) = self.note_mut() else {
                            return Task::none();
                        };
                        // The line may have changed since the menu opened.
                        if note.task_at_line(menu.task.line) != Some(menu.task) {
                            return Task::none();
                        }
                        let id = note.id;
                        let timers = note.set_status(menu.task, ch);
                        start_timers(id, timers)
                    }
                }
            }
            Message::Resized(size) => {
                self.window = size;
                Task::none()
            }
            Message::ToggleSidebar => {
                self.show_sidebar = !self.show_sidebar;
                self.sidebar_edge = false;
                self.save_sidebar_prefs();
                Task::none()
            }
            Message::SidebarEdgeHover(on) => {
                self.sidebar_edge = on;
                Task::none()
            }
            Message::SidebarGrab => {
                self.resizing_sidebar = true;
                Task::none()
            }
            Message::SidebarDrag(x) => {
                if self.resizing_sidebar {
                    // The page keeps at least 400 px.
                    let most = (self.window.width - 400.0).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
                    self.sidebar_width = x.round().clamp(SIDEBAR_MIN, most);
                }
                Task::none()
            }
            Message::LeftUp => {
                let mut tasks = Vec::new();
                if let Some(drag) = self.tab_drag.take()
                    && drag.moving
                {
                    tasks.push(self.drop_tab(drag));
                }
                if self.resizing_sidebar {
                    tasks.push(self.handle(Message::SidebarRelease));
                }
                if self.workspace.as_ref().is_some_and(|ws| ws.tree.holding()) {
                    tasks.push(self.handle(Message::Sidebar(sidebar::Message::Released)));
                }
                tasks.push(self.handle(Message::Live(live::Message::MouseUp)));
                Task::batch(tasks)
            }
            Message::SidebarRelease => {
                if std::mem::take(&mut self.resizing_sidebar) {
                    self.save_sidebar_prefs();
                }
                Task::none()
            }
            Message::Timer(id, timer) => {
                let mode = self.mode;
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                let front = ws.tabs.note().is_some_and(|n| n.id == id);
                // A note in any tab: its timer must land, or the note never
                // arms another one.
                let Some(note) = ws.tabs.note_by_id(id) else {
                    return Task::none();
                };
                match note.timer_fired(timer) {
                    Err(left) => {
                        Task::perform(timer::after(left), move |()| Message::Timer(id, timer))
                    }
                    // Its tab went off screen meanwhile, which saved it.
                    Ok(()) if !front => Task::none(),
                    Ok(()) => match timer {
                        Timer::Preview => {
                            if mode.shows_preview() {
                                note.refresh_preview_if_stale();
                            }
                            // Links typed since: are they there?
                            self.refresh_links();
                            Task::none()
                        }
                        Timer::Save => self.save_now(),
                    },
                }
            }
            Message::Fs(events) => self.files_changed(events),
            Message::DrainOutside => self.drain_outside(),
            Message::OutsideRead(texts) => self.outside_read(texts),
            Message::Rescan => {
                if let Some(ws) = &mut self.workspace {
                    ws.rescans.scheduled = false;
                }
                self.rescan()
            }
            Message::VaultRefreshed(Ok(vault)) => {
                let again = self.rescan_landed();
                let Some(ws) = &mut self.workspace else {
                    return again;
                };
                if ws.vault.root != vault.root {
                    return again;
                }
                let started = std::time::Instant::now();
                ws.vault = Arc::new(vault);
                ws.tree.refresh(&ws.vault);
                ws.load_crew();
                let crew = started.elapsed();
                self.pictures.forget_failed();
                let functions = self.rebuild_index();
                let index = started.elapsed();
                self.refresh_links();
                let links = started.elapsed();
                self.rebuild_graph();
                if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
                    eprintln!(
                        "TIMING rescan landed: tree+crew {} ms, index {} ms, links {} ms, all {} ms",
                        crew.as_millis(),
                        (index - crew).as_millis(),
                        (links - index).as_millis(),
                        started.elapsed().as_millis()
                    );
                }
                Task::batch([again, functions])
            }
            Message::VaultRefreshed(Err(error)) => {
                self.status = Some(format!("Couldn't re-read the folder: {error}"));
                self.rescan_landed()
            }
            Message::RunNow => {
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                ws.runs.scheduled = false;
                if ws.runs.indexing.is_some() {
                    // `index_built` schedules it again.
                    return Task::none();
                }
                ws.runs.running = true;
                // Typing in the open note goes into this run.
                let save = self.save_now();
                let Some(ws) = &mut self.workspace else {
                    return save;
                };
                let changed = std::mem::take(&mut ws.runs.pending);
                let start = ws.runs.index.affected(changed.iter().map(String::as_str));
                if start.is_empty() {
                    ws.runs.running = false;
                    return save;
                }
                Task::batch([save, self.start_run(start)])
            }
            Message::RunDone(result) => self.run_done(&result),
            Message::IndexBuilt(built) => self.index_built(built),
            Message::Checked(checked) => self.checked(checked),
            Message::Runs(runs::Message::Undo(id)) => self.undo_run(id),
            Message::Runs(runs::Message::Close) | Message::ToggleRuns => {
                if let Some(ws) = &mut self.workspace {
                    ws.runs.show = !ws.runs.show;
                }
                Task::none()
            }
            Message::RunGraph => {
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                if ws.runs.running {
                    self.status = Some("A run is going; try again in a moment".into());
                    return Task::none();
                }
                let Some(graph) = ws.tabs.note().map(|n| n.rel.to_string()) else {
                    return Task::none();
                };
                let start: Vec<usize> = ws
                    .runs
                    .index
                    .jobs
                    .iter()
                    .enumerate()
                    .filter(|(_, j)| ws.runs.out_of_date.contains_key(&(graph.clone(), j.line)) && j.graph == graph)
                    .map(|(i, _)| i)
                    .collect();
                if start.is_empty() {
                    return Task::none();
                }
                ws.runs.running = true;
                let save = self.save_now();
                Task::batch([save, self.start_run(start)])
            }
            Message::Saved(result) => {
                if let Some(ws) = &mut self.workspace {
                    ws.store.finish_save(&result);
                    // The index holds what was just written: the cache can
                    // trust it next time.
                    if result.error().is_none() {
                        let root = ws.vault.root.clone();
                        ws.links.stamp(&root, result.rel());
                        ws.links_dirty = true;
                        ws.tree.touch(&ws.vault, result.rel());
                    }
                }
                if let Some(error) = result.error() {
                    self.status = Some(format!("Couldn't save {}: {error}", result.rel()));
                }
                Task::none()
            }
            Message::SetMode(mode) => {
                if self.show_graph {
                    self.save_views();
                }
                self.show_graph = false;
                self.set_mode(mode)
            }
            Message::Live(live::Message::Key(live::Intent::Complete)) => self.handle(Message::CompleteMention(None)),
            Message::Live(message) => {
                let typing = matches!(message, live::Message::Edit(_) | live::Message::Key(_) | live::Message::Press { .. });
                let task = self.live_message(message);
                if typing {
                    self.update_completion();
                }
                task
            }
            Message::Shortcut(shortcut) => self.shortcut(shortcut),
            Message::InTab(id, message) => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                if ws.tabs.focused == Some(id) {
                    return self.handle(*message);
                }
                // From another pane's page: a click there gives that pane
                // the focus first; scrolling it doesn't.
                if let Some(pane) = ws.panes.showing(id) {
                    return match *message {
                        Message::Live(live::Message::MouseUp) => self.handle(*message),
                        Message::Live(m @ (live::Message::Scrolled(_) | live::Message::PicturesShown)) => {
                            self.behind_live(id, m)
                        }
                        Message::Edit(action @ iced::widget::text_editor::Action::Scroll { .. }) => {
                            self.behind_scroll(id, action)
                        }
                        Message::Live(live::Message::Reveal(_) | live::Message::DragAt { .. })
                        | Message::Graph(graph::Message::Viewed(_))
                        | Message::Editor(func_editor::Message::Viewed(_)) => Task::none(),
                        message => {
                            let focus = self.focus_pane(pane);
                            Task::batch([focus, self.handle(message)])
                        }
                    };
                }
                // Late, from a tab that has gone behind or closed: only
                // what's still the same everywhere counts.
                match *message {
                    Message::Live(live::Message::MouseUp) => self.handle(*message),
                    _ => Task::none(),
                }
            }
            Message::Tab(message) => self.tab_message(message),
            Message::Pane(message) => self.pane_message(message),
            Message::Modifiers(modifiers) => {
                self.modifiers = modifiers;
                Task::none()
            }
            Message::Switcher(message) => self.switcher_message(message),
            // The main window's × ends the app (everything saved); another
            // window's closes it and its tabs.
            Message::CloseRequested(id) if id == self.main_window => {
                self.save_blocking();
                iced::exit()
            }
            Message::CloseRequested(id) => self.close_window(id),
            Message::Window(id, event) => match event {
                window::Event::Opened { position, size } => {
                    self.geometry.insert(id, (position, size));
                    Task::none()
                }
                window::Event::Moved(at) => {
                    self.geometry.entry(id).or_insert((None, Size::new(900.0, 700.0))).0 = Some(at);
                    Task::none()
                }
                window::Event::Resized(size) => {
                    self.geometry.entry(id).or_insert((None, size)).1 = size;
                    if id == self.main_window { self.handle(Message::Resized(size)) } else { Task::none() }
                }
                window::Event::Focused => self.window_focused(id),
                _ => Task::none(),
            },
            Message::Placed(id, at) => {
                if let Some(at) = at {
                    self.geometry.entry(id).or_insert((None, Size::new(900.0, 700.0))).0 = Some(at);
                }
                Task::none()
            }
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::Later(message)) => self.update(*message),
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::Follow(uri)) => self.follow_link(&uri),
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::Open(rel, new_tab)) => {
                self.open_in(rel.into_boxed_str(), if new_tab { Target::NewTab } else { Target::Auto }, None)
            }
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::SelectTab(index)) => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                // `usize::MAX`: keep the front tab (as a double-click does).
                let id = if index == usize::MAX { ws.tabs.focused } else { ws.tabs.list.get(index).map(|t| t.id) };
                match id {
                    Some(id) if index == usize::MAX => self.tab_message(tabs::Message::Keep(id)),
                    Some(id) => self.tab_message(tabs::Message::Select(id)),
                    None => Task::none(),
                }
            }
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::DropTab(index, place)) => match self.dev_drag(index, &place, Point::ORIGIN) {
                Some(drag) => self.drop_tab(drag),
                None => Task::none(),
            },
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::Held(index, place, x, y)) => {
                self.tab_drag = self.dev_drag(index, &place, Point::new(x, y));
                Task::none()
            }
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::Detach(x, y)) => match self.dev_drag(0, "center", Point::ORIGIN) {
                Some(mut drag) => {
                    drag.target = Some(panes::Target::NewWindow(Point::new(x, y)));
                    self.drop_tab(drag)
                }
                None => Task::none(),
            },
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::CloseWindow(index)) => {
                match self.workspace.as_ref().and_then(|ws| ws.panes.windows.get(index)).map(|w| w.id) {
                    Some(id) => self.handle(Message::CloseRequested(id)),
                    None => Task::none(),
                }
            }
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::FocusPane(index)) => {
                match self.workspace.as_ref().and_then(|ws| ws.panes.ordered().get(index).copied()) {
                    Some(pane) => self.focus_pane(pane),
                    None => Task::none(),
                }
            }
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::Resize(ratio)) => {
                if let Some(ws) = &mut self.workspace
                    && let iced::widget::pane_grid::Node::Split { id, .. } = ws.panes.windows[0].grid.layout()
                {
                    let split = *id;
                    ws.panes.windows[0].grid.resize(split, ratio);
                }
                Task::none()
            }
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::UndoRun) => match self.workspace.as_ref().and_then(|ws| ws.runs.undoable()) {
                Some(id) => self.undo_run(id),
                None => Task::none(),
            },
            #[cfg(debug_assertions)]
            Message::Dev(dev::Step::AddNode(name)) => {
                let index = self.workspace.as_ref().and_then(|ws| {
                    ws.vault.entries.iter().position(|e| e.kind == Kind::Note && e.title() == name)
                });
                match index {
                    Some(index) => {
                        self.adding_node = true;
                        self.picked(index as u32)
                    }
                    None => Task::none(),
                }
            }
            #[cfg(debug_assertions)]
            Message::Dev(step) => {
                // Quitting after a screenshot: keep the tabs, as closing does.
                if matches!(step, dev::Step::Shot(_))
                    && std::env::var_os("OBSESSION_DEV_EXIT").is_some()
                    && let (Some(layout), Some(ws)) = (self.saved_layout(), &self.workspace)
                {
                    let _ = layout.save(&ws.vault.root);
                }
                let scroll = self.workspace.as_ref().and_then(|ws| ws.tabs.note()).and_then(Note::scroll_id);
                dev::update(step, scroll)
            }
        }
    }

    fn note_mut(&mut self) -> Option<&mut Note> {
        self.workspace.as_mut()?.tabs.note_mut()
    }

    /// Dev: the front tab dragged over pane `index` (left to right, top to
    /// bottom) at `place` (a zone's word, a tab's place in the strip, or
    /// `end`), the pointer at `at`.
    #[cfg(debug_assertions)]
    fn dev_drag(&self, index: usize, place: &str, at: Point) -> Option<panes::TabDrag> {
        let ws = self.workspace.as_ref()?;
        let id = ws.tabs.focused?;
        let pane = *ws.panes.ordered().get(index)?;
        let target = match panes::Zone::from_word(place) {
            Some(zone) => panes::Target::Zone(pane, zone),
            None => panes::Target::Strip(
                pane,
                place
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| ws.tabs.in_pane(pane).nth(n))
                    .map_or(tabs::Mark::End, |t| tabs::Mark::Before(t.id)),
            ),
        };
        Some(panes::TabDrag { id, window: ws.panes.focus.window, start: None, at, moving: true, target: Some(target) })
    }

    /// A Live message from another pane's page that doesn't take the focus
    /// (it scrolled, pictures came into view): handled on that note.
    fn behind_live(&mut self, id: TabId, message: live::Message) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if let Some(note) = ws.tabs.get_mut(id).and_then(|t| t.note.as_mut()) {
            let _ = note.live_message(message, ws.team.as_ref());
        }
        self.mirror_behind(id)
    }

    /// The wheel over another pane's Source editor.
    fn behind_scroll(&mut self, id: TabId, action: iced::widget::text_editor::Action) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if let Some(note) = ws.tabs.get_mut(id).and_then(|t| t.note.as_mut()) {
            let _ = note.perform(action, ws.team.as_ref());
        }
        self.mirror_behind(id)
    }

    /// Split mode in another pane: its read-only view follows its editor.
    fn mirror_behind(&mut self, id: TabId) -> Task<Message> {
        let Some(note) = self.workspace.as_mut().and_then(|ws| ws.tabs.get_mut(id)).and_then(|t| t.note.as_mut()) else {
            return Task::none();
        };
        match (note.take_mirror_scroll(), note.scroll_id()) {
            (Some(y), Some(scroll)) => operation::scroll_to(scroll, iced::widget::scrollable::AbsoluteOffset { x: 0.0, y }),
            _ => Task::none(),
        }
    }

    /// Focuses the open note's Live editor (if it's in Live or Reading).
    fn focus_editor(&self) -> Task<Message> {
        match self.workspace.as_ref().and_then(|ws| ws.tabs.note()).and_then(Note::editor_id) {
            Some(id) => operation::focus(id),
            None => Task::none(),
        }
    }

    /// Scrolls the open note's Live view (or Split's mirror) to `y`.
    fn scroll_page(&self, y: f32) -> Task<Message> {
        match self.workspace.as_ref().and_then(|ws| ws.tabs.note()).and_then(Note::scroll_id) {
            Some(id) => operation::scroll_to(id, iced::widget::scrollable::AbsoluteOffset { x: 0.0, y }),
            None => Task::none(),
        }
    }

    /// Scrolls the Live view to its top (a note just opened in the page).
    fn scroll_top(&self) -> Task<Message> {
        self.scroll_page(0.0)
    }

    fn set_mode(&mut self, mode: Mode) -> Task<Message> {
        self.mode = mode;
        let Some(note) = self.note_mut() else {
            return Task::none();
        };
        note.set_mode(mode);
        if mode == Mode::Live && note.is_live_editing() {
            note.editor_id().map_or_else(Task::none, operation::focus)
        } else {
            Task::none()
        }
    }

    fn undo(&mut self, redo: bool) -> Task<Message> {
        // A change made from here to other notes goes first when it's the
        // newest (the open note is as it was then).
        if let Some(open) = self.open_fingerprint()
            && let Some(ws) = &mut self.workspace
        {
            let step = if redo { ws.elsewhere.redo(open) } else { ws.elsewhere.undo(open) };
            if let Some(step) = step {
                let (task, done) = self.undo_elsewhere(&step, redo);
                if redo && done && step.joined {
                    // Made with the open note's own edit: that comes next.
                    return Task::batch([task, self.undo_open(true)]);
                }
                return task;
            }
        }
        let task = self.undo_open(redo);
        if !redo
            && let Some(open) = self.open_fingerprint()
            && let Some(step) = self.workspace.as_mut().and_then(|ws| ws.elsewhere.undo_joined(open))
        {
            let (more, _) = self.undo_elsewhere(&step, false);
            return Task::batch([task, more]);
        }
        task
    }

    /// The open note's text, fingerprinted for `ws.elsewhere`.
    fn open_fingerprint(&self) -> Option<u64> {
        Some(history::fingerprint(&self.workspace.as_ref()?.tabs.note()?.text()))
    }

    /// Undoes (or redoes) the open note's own last edit.
    fn undo_open(&mut self, redo: bool) -> Task<Message> {
        let mode = self.mode;
        let Some(note) = self.note_mut() else {
            return Task::none();
        };
        let performed = note.undo(redo);
        let id = note.id;
        let graph = nodes::is_graph(&note.rel);
        let focus = mode == Mode::Live && note.is_live_editing();
        if mode.shows_preview() {
            note.refresh_preview_if_stale();
        }
        if performed.message.is_some() {
            self.status = performed.message;
        }
        if graph {
            self.rebuild_graph();
        }
        let timers = start_timers(id, performed.timers);
        if focus {
            Task::batch([timers, self.focus_editor()])
        } else {
            timers
        }
    }

    /// Undoes (or redoes) a change made to other notes, if they all still
    /// hold what the change left. Says whether it did.
    fn undo_elsewhere(&mut self, step: &history::Step, redo: bool) -> (Task<Message>, bool) {
        for f in &step.files {
            let expect = if redo { &f.before } else { &f.after };
            if self.current_text(&f.rel).as_ref() != Some(expect) {
                let name = f.rel.trim_end_matches(".md");
                self.status = Some(format!("{name} changed since, so that can't be undone from here"));
                return (Task::none(), false);
            }
        }
        self.status = Some(format!("{}: {}", if redo { "Redone" } else { "Undone" }, step.what));
        let puts: Vec<(String, String)> = step
            .files
            .iter()
            .map(|f| (f.rel.clone(), if redo { f.after.clone() } else { f.before.clone() }))
            .collect();
        (self.put_files(&puts), true)
    }

    fn shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        if self.menu.take().is_some() && matches!(shortcut, Shortcut::Escape) {
            return Task::none();
        }
        if self.picker.is_some() && matches!(shortcut, Shortcut::Escape) {
            self.picker = None;
            return Task::none();
        }
        if self.settings.is_some() && matches!(shortcut, Shortcut::Escape) {
            self.settings = None;
            return Task::none();
        }
        if self.unlinking.is_some() && matches!(shortcut, Shortcut::Escape) {
            self.unlinking = None;
            return Task::none();
        }
        if self.assigning.is_some() && matches!(shortcut, Shortcut::Escape) {
            self.assigning = None;
            return Task::none();
        }
        if self.completion.is_some() && matches!(shortcut, Shortcut::Escape) {
            self.completion = None;
            if let Some(note) = self.note_mut() {
                note.set_completing(false);
            }
        }
        // The editors' own Tab binding completes when it sees the key; this
        // catches a Tab they didn't take.
        if matches!(shortcut, Shortcut::Tab) {
            return match &self.completion {
                Some(c) if !c.matches.is_empty() && self.new_note.is_none() && self.find.is_none() && self.switcher.is_none() => {
                    self.handle(Message::CompleteMention(None))
                }
                _ => Task::none(),
            };
        }
        // The file tree's menu or delete question, and the vault switcher.
        if let Some(switcher) = &mut self.vault_switcher {
            if matches!(shortcut, Shortcut::Escape) {
                if switcher.renaming() {
                    let _ = switcher.update(vault_switcher::Message::Rename(false));
                } else {
                    self.vault_switcher = None;
                }
            }
            return Task::none();
        }
        if let Some(ws) = &mut self.workspace
            && ws.tree.has_popup()
        {
            if matches!(shortcut, Shortcut::Escape) {
                ws.tree.close_popup();
            }
            return Task::none();
        }
        if self.new_note.is_some() {
            if matches!(shortcut, Shortcut::Escape | Shortcut::NewNote) {
                self.new_note = None;
            }
            return Task::none();
        }
        if let Some(find) = &mut self.find {
            return match shortcut {
                Shortcut::Up => find.move_selection(false).map(Message::Find),
                Shortcut::Down => find.move_selection(true).map(Message::Find),
                Shortcut::Escape | Shortcut::FindInVault => {
                    self.find = None;
                    Task::none()
                }
                _ => Task::none(),
            };
        }
        if let Some(switcher) = &mut self.switcher {
            match shortcut {
                Shortcut::Up => switcher.move_selection(false),
                Shortcut::Down => switcher.move_selection(true),
                Shortcut::Escape | Shortcut::QuickSwitch => {
                    self.switcher = None;
                    // It may have been opened by + Node.
                    self.adding_node = false;
                }
                _ => {}
            }
            return Task::none();
        }
        match shortcut {
            Shortcut::FindInVault => self.open_find(),
            Shortcut::QuickSwitch => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                // Ctrl+P opens a note; only + Node adds one.
                self.adding_node = false;
                self.switcher = Some(Switcher::new(&ws.vault));
                operation::focus(switcher::input_id())
            }
            Shortcut::NewNote => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                // Start in the open note's folder.
                let folder = ws
                    .tabs
                    .note()
                    .and_then(|n| n.rel.rsplit_once('/').map(|(dir, _)| dir))
                    .unwrap_or("");
                self.new_note = Some(NewNote::new(folder));
                Task::batch([
                    operation::focus(new_note::input_id()),
                    operation::move_cursor_to_end(new_note::input_id()),
                ])
            }
            Shortcut::CycleMode => {
                self.show_graph = false;
                self.set_mode(self.mode.next())
            }
            Shortcut::Rename => {
                match self.workspace.as_ref().and_then(|ws| ws.tabs.note()).map(|n| n.rel.clone()) {
                    Some(rel) => self.start_rename(&rel),
                    None => Task::none(),
                }
            }
            Shortcut::Undo => self.undo(false),
            Shortcut::Redo => self.undo(true),
            Shortcut::Save => self.save_now(),
            Shortcut::OpenFolder => self.update(Message::PickFolder),
            Shortcut::Copy => match self.workspace.as_ref().and_then(|ws| ws.tabs.note()).and_then(Note::selection_text) {
                Some(text) => iced::clipboard::write(text),
                None => Task::none(),
            },
            Shortcut::Escape => {
                if let Some(note) = self.note_mut() {
                    note.clear_selection();
                }
                Task::none()
            }
            Shortcut::NewTab => self.new_tab(),
            Shortcut::CloseTab => match self.workspace.as_ref().and_then(|ws| ws.tabs.focused) {
                Some(id) => self.close_tab(id),
                None => Task::none(),
            },
            Shortcut::CycleTab(forward) => match self.workspace.as_ref().and_then(|ws| ws.tabs.cycle(if forward { 1 } else { -1 })) {
                Some(id) => self.focus_tab(id),
                None => Task::none(),
            },
            Shortcut::History(forward) => self.go_back(forward),
            Shortcut::Up | Shortcut::Down | Shortcut::Tab => Task::none(),
        }
    }

    /// Opens vault search, building its index the first time.
    fn open_find(&mut self) -> Task<Message> {
        if self.workspace.is_none() {
            return Task::none();
        }
        let save = self.save_now();
        let Some(ws) = &mut self.workspace else {
            return save;
        };
        let mut find = find::Find::default();
        find.refresh(ws.search.as_ref());
        self.find = Some(find);
        let focus = operation::focus(find::input_id());
        Task::batch([save, focus, self.build_search()])
    }

    /// Builds vault search off the UI thread, unless it's built or being
    /// built (`Message::SearchBuilt`).
    fn build_search(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if ws.search.is_some() || ws.search_building {
            return Task::none();
        }
        ws.search_building = true;
        let root = ws.vault.root.clone();
        let rels: Vec<Box<str>> = ws.vault.notes().map(|e| e.rel.clone()).collect();
        Task::perform(
            timer::on_thread(move || {
                let started = std::time::Instant::now();
                let index = obsession_core::search::SearchIndex::build(&root, rels.iter().map(|r| &**r));
                if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
                    eprintln!("TIMING search: {} notes in {} ms, {} KB", index.len(), started.elapsed().as_millis(), index.bytes() / 1024);
                }
                (root, Built(Arc::new(std::sync::Mutex::new(Some(index)))))
            }),
            |(root, built)| Message::SearchBuilt(root, built),
        )
    }

    fn find_message(&mut self, message: find::Message) -> Task<Message> {
        let Some(find) = &mut self.find else {
            return Task::none();
        };
        let pick = match message {
            find::Message::Query(query) => {
                let index = self.workspace.as_ref().and_then(|ws| ws.search.as_ref());
                return find.set_query(index, query).map(Message::Find);
            }
            find::Message::Scrolled(viewport) => {
                find.scrolled(viewport);
                return Task::none();
            }
            find::Message::Close => {
                self.find = None;
                return Task::none();
            }
            find::Message::Submit => find.selected().cloned(),
            find::Message::Pick(i) => find.hit(i).cloned(),
        };
        let Some(hit) = pick else {
            return Task::none();
        };
        self.find = None;
        self.open_at(hit.rel, Some(Jump::Line(hit.line)))
    }

    fn switcher_message(&mut self, message: switcher::Message) -> Task<Message> {
        let (Some(switcher), Some(ws)) = (&mut self.switcher, &self.workspace) else {
            return Task::none();
        };
        match message {
            switcher::Message::Query(query) => {
                switcher.set_query(&ws.vault, query);
                Task::none()
            }
            switcher::Message::Submit => match switcher.selected() {
                Some(index) => {
                    self.switcher = None;
                    self.picked(index)
                }
                None => Task::none(),
            },
            switcher::Message::Pick(index) => {
                self.switcher = None;
                self.picked(index)
            }
            switcher::Message::Close => {
                self.switcher = None;
                self.adding_node = false;
                Task::none()
            }
        }
    }

    fn start_rename(&mut self, rel: &str) -> Task<Message> {
        self.start_form(NewNote::rename(rel))
    }

    /// Shows the new-note box for renaming, its text ready to edit.
    fn start_form(&mut self, form: NewNote) -> Task<Message> {
        self.switcher = None;
        self.menu = None;
        self.new_note = Some(form);
        Task::batch([
            operation::focus(new_note::input_id()),
            operation::move_cursor_to_end(new_note::input_id()),
        ])
    }

    fn new_note_message(&mut self, message: new_note::Message) -> Task<Message> {
        if matches!(message, new_note::Message::Submit)
            && self.new_note.as_ref().is_some_and(|f| f.purpose == new_note::Purpose::NewFolder)
        {
            return self.create_folder();
        }
        if let (new_note::Message::Submit, Some(form)) = (&message, &self.new_note)
            && let new_note::Purpose::Rename(old) | new_note::Purpose::RenameFolder(old) = &form.purpose
        {
            let folder = matches!(form.purpose, new_note::Purpose::RenameFolder(_));
            let (old, input) = (old.clone(), form.input.clone());
            let renamed = if folder { self.rename_folder(&old, &input) } else { self.rename(&old, &input) };
            return match renamed {
                Ok(task) => {
                    self.new_note = None;
                    task
                }
                Err(error) => {
                    if let Some(form) = &mut self.new_note {
                        form.error = Some(error);
                    }
                    Task::none()
                }
            };
        }
        let (Some(form), Some(ws)) = (&mut self.new_note, &mut self.workspace) else {
            return Task::none();
        };
        match message {
            new_note::Message::Input(input) => {
                form.input = input;
                form.error = None;
                Task::none()
            }
            new_note::Message::Close => {
                self.new_note = None;
                Task::none()
            }
            new_note::Message::Submit => {
                let rel = match vault::note_rel_from_input(&form.input) {
                    Ok(rel) => rel,
                    Err(error) => {
                        form.error = Some(error.to_owned());
                        return Task::none();
                    }
                };
                match vault::create_note(&ws.vault.root, &rel) {
                    Ok(()) => {
                        // Known to the store at once, so the watcher's event
                        // for it isn't taken for another app's edit.
                        let _ = ws.store.get(&rel);
                        self.new_note = None;
                        self.status = Some(format!("Created {rel}"));
                        let root = ws.vault.root.clone();
                        let rel: Box<str> = rel.into();
                        Task::perform(
                            timer::on_thread(move || Vault::scan(root).map_err(|e| e.to_string())),
                            move |result| Message::Rescanned(result, rel.clone()),
                        )
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        if ws.vault.notes().any(|e| e.rel.eq_ignore_ascii_case(&rel)) {
                            self.new_note = None;
                            self.status = Some(format!("{rel} already exists, opened it"));
                            self.open(rel.into())
                        } else {
                            form.error = Some("Something with that name is already there".into());
                            Task::none()
                        }
                    }
                    Err(error) => {
                        form.error = Some(format!("Couldn't create it: {error}"));
                        Task::none()
                    }
                }
            }
        }
    }

    /// The quick switcher picked a note: open it, or add it to the graph.
    fn picked(&mut self, index: u32) -> Task<Message> {
        if !std::mem::take(&mut self.adding_node) {
            return self.open_index(index);
        }
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        let Some(entry) = ws.vault.entries.get(index as usize).filter(|e| e.kind == Kind::Note) else {
            return Task::none();
        };
        if self.graph.as_ref().is_some_and(|g| g.cards.iter().any(|c| c.rel.as_deref() == Some(&*entry.rel))) {
            self.status = Some(format!("{} is already in this graph", entry.title()));
            return Task::none();
        }
        // The shortest link that still finds it.
        let name = entry.title();
        let key = if ws.vault.count_named(name) == 1 {
            name.to_owned()
        } else {
            entry.rel.trim_end_matches(".md").to_owned()
        };
        self.show_graph = true;
        self.edit_graph(|text| nodes::add_item(text, Section::Nodes, &format!("[[{key}]]")), true)
    }

    /// (Re)reads the open `_nodes.md` into the graph view.
    fn rebuild_graph(&mut self) {
        let Some(ws) = &mut self.workspace else {
            self.graph = None;
            return;
        };
        let Some(note) = ws.tabs.note().filter(|n| nodes::is_graph(&n.rel)) else {
            self.graph = None;
            return;
        };
        let text = note.text();
        let rel = note.rel.clone();
        let library = load_library(ws, &text);
        let previous = self.graph.take();
        let mut graph = graph::Graph::build(
            &text,
            &rel,
            &ws.vault,
            &mut ws.store,
            ws.team.as_ref(),
            &ws.links,
            &library,
            previous.as_ref(),
            self.show_link_wires,
        );
        graph.fit = self.graph_fit;
        graph.saved_view = ws.views.get(&views::graph_key(&rel));
        for w in &mut graph.wires {
            w.stale = w.line.and_then(|l| ws.runs.out_of_date.get(&(rel.to_string(), l)).cloned());
        }
        for c in &mut graph.cards {
            c.stale = c.line.and_then(|l| ws.runs.out_of_date.get(&(rel.to_string(), l)).cloned());
        }
        let portraits: Vec<Option<Box<str>>> = ws.crew.iter().map(|m| portrait_of(&ws.vault, m)).collect();
        graph.set_crew(&ws.crew, &portraits);
        graph.show_hand = self.show_hand;
        graph.pulses = ws
            .runs
            .glow
            .iter()
            .filter(|((g, _), _)| **g == *rel)
            .map(|((_, line), at)| (*line, *at))
            .collect();
        self.functions = library;
        self.graph = Some(graph);
        self.refresh_editor();
    }

    /// Opens the editor on a function.
    fn open_editor(&mut self, name: &str, context: Context) {
        let Some((block, origin, shadowed)) = self.functions.find(name) else {
            self.status = Some(format!("⚠ There's no function called {name}"));
            return;
        };
        let mut editor = Editor::new(block.function.name.clone(), origin, context);
        self.editor_fit += 1;
        editor.fit = self.editor_fit;
        editor.saved_view = self.function_view_key(&editor).and_then(|key| self.workspace.as_ref()?.views.get(&key));
        if shadowed {
            self.status = Some(format!("⚠ {name} in this graph hides the saved one in _funct.md"));
        }
        self.editor = Some(editor);
        self.refresh_editor();
    }

    /// Re-reads the edited function, its wire's values and the files it's
    /// wired to, then checks and runs it for the live values.
    fn refresh_editor(&mut self) {
        let Some(editor) = &self.editor else { return };
        let (name, origin, context) = (editor.name.clone(), editor.origin, editor.context.clone());
        let was = editor.block.as_ref().map(|b| (b.open, b.close));
        let Some(ws) = &mut self.workspace else { return };
        let Some(note) = ws.tabs.note().filter(|n| nodes::is_graph(&n.rel)) else {
            self.editor = None;
            return;
        };
        let graph_text = note.text();
        let graph_rel = note.rel.clone();
        let pool = match origin {
            Origin::Local => &self.functions.local,
            Origin::Saved => &self.functions.saved,
        };
        let block = pool.iter().find(|b| b.function.name.eq_ignore_ascii_case(&name)).cloned().or_else(|| {
            // Renamed, or a rename undone: the block in the same place.
            let (open, close) = was?;
            pool.iter().find(|b| b.open == open && b.close == close).cloned()
        });
        if let Some(b) = &block
            && b.function.name != name
        {
            // Its view follows the new name.
            let file = match origin {
                Origin::Saved => func::SAVED.to_owned(),
                Origin::Local => graph_rel.to_string(),
            };
            ws.views.move_view(&views::function_key(&file, &name), &views::function_key(&file, &b.function.name));
        }
        let parsed = nodes::parse(&graph_text);
        let (ins, outs) = block
            .as_ref()
            .map_or((0, 0), |b| (b.function.inputs.len(), b.function.outputs.len()));
        let mut ends: Vec<Option<(String, Option<String>)>> = vec![None; ins + outs];
        let mut args = Vec::new();
        let mut label = None;
        let note_end = |e: &End| match e {
            End::Note { target, sub } => Some((target.clone(), sub.clone())),
            End::Pin { .. } => None,
        };
        match context {
            Context::Wire { line } => {
                if let Some(w) = parsed.wires.iter().find(|w| w.line == line) {
                    if let Some(Ok((_, a))) = w.function.as_deref().map(func::parse_call) {
                        args = a;
                    }
                    if ins == 1 {
                        ends[0] = note_end(&w.from);
                    }
                    if outs == 1 {
                        ends[ins] = note_end(&w.to);
                    }
                    label = Some(format!("{} → {}", end_text(&w.from), end_text(&w.to)));
                }
            }
            Context::Node => {
                if let Some(f) = block.as_ref().map(|b| &b.function) {
                    for w in &parsed.wires {
                        if let End::Pin { function, pin } = &w.to
                            && function.eq_ignore_ascii_case(&name)
                            && let Some(k) = f.inputs.iter().position(|p| p.name.eq_ignore_ascii_case(pin))
                        {
                            ends[k] = note_end(&w.from);
                        }
                        if let End::Pin { function, pin } = &w.from
                            && function.eq_ignore_ascii_case(&name)
                            && let Some(k) = f.outputs.iter().position(|p| p.name.eq_ignore_ascii_case(pin))
                        {
                            ends[ins + k] = note_end(&w.to);
                        }
                    }
                }
            }
        }
        let binds: Vec<Option<Bind>> = ends
            .into_iter()
            .map(|end| {
                let (target, sub) = end?;
                let entry = ws.vault.resolve_from(&target, Some(&graph_rel)).entry()?;
                let rel = entry.rel.clone();
                let text = ws.store.get(&rel).ok()?.to_owned();
                Some(Bind {
                    rel: rel.to_string(),
                    text,
                    sub,
                })
            })
            .collect();
        let team = ws.team.clone();
        if let Some(editor) = &mut self.editor {
            editor.wire_label = label;
            editor.refresh(block, &args, binds, team.as_ref());
        }
    }

    /// Changes the text holding the edited function: the graph, or
    /// `_funct.md` (an `Elsewhere` step). Either way Ctrl+Z undoes it.
    fn edit_function(&mut self, change: Box<dyn FnOnce(&str) -> String>) -> Task<Message> {
        let Some(editor) = &self.editor else {
            return Task::none();
        };
        match editor.origin {
            Origin::Local => self.edit_graph(change, true),
            Origin::Saved => {
                let what = format!("Edited {} in {}", editor.name, func::SAVED);
                let Some(text) = self.current_text(func::SAVED) else {
                    self.status = Some("⚠ Couldn't read _funct.md".into());
                    return Task::none();
                };
                let new = change(&text);
                if new == text {
                    return Task::none();
                }
                let file = history::Change {
                    rel: func::SAVED.to_owned(),
                    before: text,
                    after: new,
                };
                // Quiet like a graph edit; the step's words are for undo.
                let status = self.status.take();
                let task = self.edit_files(vec![file], what, false);
                self.status = status;
                task
            }
        }
    }

    /// Where a function's view is remembered: by the file that holds it.
    fn function_view_key(&self, editor: &Editor) -> Option<String> {
        let file = match editor.origin {
            Origin::Saved => func::SAVED.to_owned(),
            Origin::Local => self.workspace.as_ref()?.tabs.note()?.rel.to_string(),
        };
        Some(views::function_key(&file, &editor.name))
    }

    fn editor_message(&mut self, message: func_editor::Message) -> Task<Message> {
        use func_editor::Outcome;
        if let func_editor::Message::Viewed(view) = message {
            let key = self.editor.as_ref().and_then(|e| self.function_view_key(e));
            if let (Some(key), Some(ws)) = (key, &mut self.workspace) {
                ws.views.set(&key, view);
            }
            if let Some(editor) = &mut self.editor {
                editor.saved_view = Some(view);
            }
            return Task::none();
        }
        let Some(editor) = &mut self.editor else {
            return Task::none();
        };
        let context = editor.context.clone();
        let name = editor.name.clone();
        match editor.update(message) {
            Outcome::None => Task::none(),
            Outcome::Edit(change) => self.edit_function(change),
            Outcome::Status(s) => {
                self.status = Some(s);
                Task::none()
            }
            Outcome::Back => {
                self.editor = None;
                Task::none()
            }
            Outcome::Wire(call) => match context {
                Context::Wire { line } => self.edit_graph(|text| nodes::set_wire_function(text, line, Some(&call)), true),
                Context::Node => Task::none(),
            },
            Outcome::Change => {
                if let Context::Wire { line } = context
                    && let Some(w) = self.graph_wire(line)
                {
                    self.open_picker(
                        PickTarget::Wire {
                            line: Some(line),
                            from: w.from,
                            to: w.to,
                        },
                        Some(name),
                    );
                }
                Task::none()
            }
            Outcome::TakeOff => match context {
                Context::Wire { line } => {
                    self.editor = None;
                    self.edit_graph(|text| nodes::set_wire_function(text, line, None), true)
                }
                Context::Node => Task::none(),
            },
            Outcome::Duplicate => self.duplicate_function(&name, context),
            Outcome::Rename(new) => self.rename_function(&new),
        }
    }

    /// Why `new` can't be the name of the function `old` (from `origin`):
    /// another function already has it where this one is used.
    fn name_taken(&mut self, old: &str, new: &str, origin: Origin) -> Option<String> {
        if new.eq_ignore_ascii_case(old) {
            return None;
        }
        let has = |blocks: &[func::Block]| blocks.iter().any(|b| b.function.name.eq_ignore_ascii_case(new));
        match origin {
            Origin::Local => {
                if has(&self.functions.local) {
                    return Some(format!("This graph already has a function called {new}"));
                }
                if has(&self.functions.saved) {
                    return Some(format!("_funct.md already has a function called {new}"));
                }
                None
            }
            Origin::Saved => {
                if has(&self.functions.saved) {
                    return Some(format!("_funct.md already has a function called {new}"));
                }
                // A graph's own function by that name would take its wires.
                for rel in self.graph_rels() {
                    if let Some(text) = self.current_text(&rel)
                        && has(&func::local_blocks(&text))
                    {
                        return Some(format!("{} has its own function called {new}", rel.trim_end_matches(".md")));
                    }
                }
                None
            }
        }
    }

    /// Every graph file in the vault.
    fn graph_rels(&self) -> Vec<String> {
        self.workspace.as_ref().map_or_else(Vec::new, |ws| {
            ws.vault
                .entries
                .iter()
                .filter(|e| e.kind == Kind::Note && nodes::is_graph(&e.rel))
                .map(|e| e.rel.to_string())
                .collect()
        })
    }

    /// Renames the function open in the editor, and every wire, node and
    /// layout line that uses it: in this graph for a local function, in
    /// every graph (except those with their own function by that name) for
    /// a saved one. Undoable in one step.
    fn rename_function(&mut self, new: &str) -> Task<Message> {
        let Some(editor) = &self.editor else {
            return Task::none();
        };
        let Some(block) = editor.block.clone() else {
            return Task::none();
        };
        let origin = editor.origin;
        let old = block.function.name.clone();
        if let Some(why) = self.name_taken(&old, new, origin) {
            self.status = Some(format!("⚠ {why}"));
            return Task::none();
        }
        let Some(open) = self.workspace.as_ref().and_then(|ws| ws.tabs.note()).map(|n| (n.rel.to_string(), n.text())) else {
            return Task::none();
        };
        let (open_rel, open_text) = open;
        match origin {
            Origin::Local => {
                let task = self.edit_graph(
                    |text| nodes::rename_function(&func::edit::rename(text, &block, new, false), &old, new),
                    true,
                );
                self.status = Some(format!("Renamed {old} to {new} in this graph"));
                task
            }
            Origin::Saved => {
                let Some(saved) = self.current_text(func::SAVED) else {
                    self.status = Some("⚠ Couldn't read _funct.md".into());
                    return Task::none();
                };
                let mut files = vec![history::Change {
                    rel: func::SAVED.to_owned(),
                    after: func::edit::rename(&saved, &block, new, true),
                    before: saved,
                }];
                let own = |text: &str| func::local_blocks(text).iter().any(|b| b.function.name.eq_ignore_ascii_case(&old));
                for rel in self.graph_rels() {
                    if rel == open_rel {
                        continue;
                    }
                    let Some(text) = self.current_text(&rel) else { continue };
                    if own(&text) {
                        continue;
                    }
                    let after = nodes::rename_function(&text, &old, new);
                    if after != text {
                        files.push(history::Change { rel, before: text, after });
                    }
                }
                let open_after = if own(&open_text) { open_text.clone() } else { nodes::rename_function(&open_text, &old, new) };
                let joined = open_after != open_text;
                let graphs = files.len() - 1 + usize::from(joined);
                let what = format!(
                    "Renamed {old} to {new} in _funct.md{}",
                    match graphs {
                        0 => String::new(),
                        1 => " and 1 graph".to_owned(),
                        n => format!(" and {n} graphs"),
                    }
                );
                let task = self.edit_files(files, what, joined);
                if !joined {
                    return task;
                }
                let graph = self.edit_graph(|_| open_after, true);
                Task::batch([task, graph])
            }
        }
    }

    /// The wire at `line` of the open graph.
    fn graph_wire(&self, line: usize) -> Option<nodes::Wire> {
        let note = self.workspace.as_ref()?.tabs.note()?;
        nodes::parse(&note.text()).wires.into_iter().find(|w| w.line == line)
    }

    /// Copies a saved function into the graph as `Name copy`, and points
    /// the wire being edited at the copy.
    fn duplicate_function(&mut self, name: &str, context: Context) -> Task<Message> {
        let Some((block, _, _)) = self.functions.find(name) else {
            return Task::none();
        };
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let Ok(saved) = ws.store.get(func::SAVED).map(str::to_owned) else {
            return Task::none();
        };
        let taken = |n: &str| self.functions.find(n).is_some();
        let copy = (1..)
            .map(|n| if n == 1 { format!("{name} copy") } else { format!("{name} copy {n}") })
            .find(|n| !taken(n))
            .unwrap_or_default();
        let mut lines: Vec<String> = saved
            .lines()
            .skip(block.open)
            .take(block.close + 1 - block.open)
            .map(str::to_owned)
            .collect();
        if let Some(fn_line) = lines.iter_mut().find(|l| l.trim_start().starts_with("fn ")) {
            *fn_line = format!("fn {copy}");
        }
        let wire = match context {
            Context::Wire { line } => Some(line),
            Context::Node => None,
        };
        let call = wire.and_then(|line| self.graph_wire(line)).and_then(|w| w.function);
        let task = self.edit_graph(
            |text| {
                let text = match (wire, call) {
                    (Some(line), Some(call)) => {
                        let rest = call.find('(').map_or("", |i| &call[i..]).to_owned();
                        nodes::set_wire_function(text, line, Some(&format!("{copy}{rest}")))
                    }
                    _ => text.to_owned(),
                };
                nodes::add_block(&text, Section::Functions, &lines)
            },
            true,
        );
        self.status = Some(match wire {
            Some(_) => format!("Copied to {copy} in this graph; this wire uses the copy"),
            None => format!("Copied to {copy} in this graph"),
        });
        let context = match wire {
            Some(line) => Context::Wire { line },
            None => Context::Node,
        };
        self.open_editor(&copy.clone(), context);
        task
    }

    /// Creates `_funct.md` with the two starter functions, the first time
    /// the function library is opened.
    fn ensure_saved_functions(&mut self) {
        let Some(ws) = &mut self.workspace else { return };
        if ws.vault.note(func::SAVED).is_some() {
            return;
        }
        let path = ws.vault.path(func::SAVED);
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, func::SAVED_DEFAULT.as_bytes()));
        if let Err(error) = created {
            self.status = Some(format!("⚠ Couldn't create _funct.md: {error}"));
            return;
        }
        let _ = ws.store.get(func::SAVED);
        if let Ok(vault) = Vault::scan(&ws.vault.root) {
            ws.vault = Arc::new(vault);
            ws.tree.refresh(&ws.vault);
        }
        self.status = Some("Created _funct.md with Wait For Done and Copy Status".into());
        self.rebuild_graph();
    }

    fn open_picker(&mut self, target: PickTarget, current: Option<String>) {
        self.ensure_saved_functions();
        let wants = match &target {
            PickTarget::Wire { from, to, .. } => Some((end_kind(from), end_kind(to))),
            PickTarget::Node => None,
        };
        let choices = self
            .functions
            .all()
            .into_iter()
            .map(|(b, origin)| {
                let f = &b.function;
                let fits = match wants {
                    Some(w) => f.wire_shape() == Some(w),
                    None => true,
                };
                (f.name.clone(), origin, fits, func_editor::shape(f))
            })
            .collect();
        let missing = current.as_ref().filter(|c| self.functions.find(c).is_none()).cloned();
        let picker = Picker {
            choices,
            name: missing.unwrap_or_default(),
            for_wire: matches!(target, PickTarget::Wire { .. }),
            current,
        };
        self.picker = Some((picker, target));
    }

    fn picker_message(&mut self, message: func_editor::PickerMessage) -> Task<Message> {
        use func_editor::PickerMessage;
        let Some((picker, target)) = &mut self.picker else {
            return Task::none();
        };
        match message {
            PickerMessage::Name(name) => {
                picker.name = name;
                Task::none()
            }
            PickerMessage::Close => {
                self.picker = None;
                Task::none()
            }
            PickerMessage::Remove => {
                let target = target.clone();
                self.picker = None;
                self.editor = None;
                match target {
                    PickTarget::Wire { line: Some(line), .. } => {
                        self.edit_graph(|text| nodes::set_wire_function(text, line, None), true)
                    }
                    _ => Task::none(),
                }
            }
            PickerMessage::Pick(name) => {
                let target = target.clone();
                self.picker = None;
                self.attach(&name, target, None)
            }
            PickerMessage::Create => {
                let name = picker.name.trim().to_owned();
                if name.is_empty() {
                    self.status = Some("⚠ Give the new function a name".into());
                    return Task::none();
                }
                if name.contains(['(', ')', '.', ':', '[', ']']) {
                    self.status = Some("⚠ A function's name can't contain ( ) . : [ or ]".into());
                    return Task::none();
                }
                let target = target.clone();
                self.picker = None;
                if self.functions.find(&name).is_some() {
                    return self.attach(&name, target, None);
                }
                let (kin, kout) = match &target {
                    PickTarget::Wire { from, to, .. } => (end_kind(from), end_kind(to)),
                    PickTarget::Node => (func::PortKind::File, func::PortKind::File),
                };
                let block = vec![
                    "```obsession".to_owned(),
                    format!("fn {name}"),
                    func::edit::port_line(true, "src", kin),
                    func::edit::port_line(false, "dst", kout),
                    "```".to_owned(),
                ];
                self.attach(&name, target, Some(block))
            }
        }
    }

    /// Puts a function on a wire (or adds it as a node), creating its block
    /// in `## Functions` first when `block` is given, then opens it.
    fn attach(&mut self, name: &str, target: PickTarget, block: Option<Vec<String>>) -> Task<Message> {
        let add = |text: &str| match &block {
            Some(lines) => nodes::add_block(text, Section::Functions, lines),
            None => text.to_owned(),
        };
        match target {
            PickTarget::Node => {
                let item = format!("fn {name}");
                let task = self.edit_graph(|text| add(&nodes::add_item(text, Section::Nodes, &item)), true);
                self.editor = None;
                task
            }
            PickTarget::Wire { line, from, to } => {
                let task = self.edit_graph(
                    |text| match line {
                        Some(line) => add(&nodes::set_wire_function(text, line, Some(name))),
                        None => add(&nodes::add_item(
                            text,
                            Section::Wires,
                            &format!("{} → {} : {name}", end_text(&from), end_text(&to)),
                        )),
                    },
                    true,
                );
                // The wire's line now (a link wire just got one).
                let line = self.workspace.as_ref().and_then(|ws| ws.tabs.note()).and_then(|note| {
                    nodes::parse(&note.text())
                        .wires
                        .into_iter()
                        .find(|w| {
                            w.from == from
                                && w.to == to
                                && w.function.as_deref().is_some_and(|f| f.split('(').next().unwrap_or(f).trim().eq_ignore_ascii_case(name))
                        })
                        .map(|w| w.line)
                });
                if let Some(line) = line {
                    self.open_editor(name, Context::Wire { line });
                }
                task
            }
        }
    }

    /// Changes the open graph's text (undoable, autosaved), then redraws
    /// the graph if `rebuild`.
    fn edit_graph(&mut self, change: impl FnOnce(&str) -> String, rebuild: bool) -> Task<Message> {
        let Some(note) = self.note_mut() else {
            return Task::none();
        };
        let text = note.text();
        let new = change(&text);
        if new == text {
            return Task::none();
        }
        let id = note.id;
        let timers = note.apply_text(&new);
        if rebuild {
            self.rebuild_graph();
        }
        start_timers(id, timers)
    }

    fn graph_message(&mut self, message: graph::Message) -> Task<Message> {
        let Some(graph) = &mut self.graph else {
            return Task::none();
        };
        match message {
            graph::Message::Rows(card) => {
                graph.toggle_rows(card);
                Task::none()
            }
            graph::Message::Viewed(view) => {
                // Kept for coming back from the function editor, and written
                // to `.obsessed/views.txt` when you leave the graph.
                graph.saved_view = Some(view);
                if let Some(ws) = &mut self.workspace
                    && let Some(note) = ws.tabs.note()
                {
                    let key = views::graph_key(&note.rel);
                    ws.views.set(&key, view);
                }
                Task::none()
            }
            graph::Message::Moved(card, at) => {
                if let Some(c) = graph.cards.get_mut(card) {
                    c.pos = at;
                }
                graph.touch();
                let layout: Vec<(String, f32, f32)> =
                    graph.layout().into_iter().map(|(k, x, y)| (k.to_owned(), x, y)).collect();
                self.edit_graph(
                    |text| {
                        let refs: Vec<(&str, f32, f32)> = layout.iter().map(|(k, x, y)| (k.as_str(), *x, *y)).collect();
                        nodes::set_layout(text, &refs)
                    },
                    false,
                )
            }
            graph::Message::Open(card) => {
                let Some(c) = graph.cards.get(card) else {
                    return Task::none();
                };
                if c.kind == graph::CardKind::Function {
                    let name = c.title.clone();
                    self.open_editor(&name, Context::Node);
                    return Task::none();
                }
                let key = c.key.clone();
                self.follow_note(&key, None, true)
            }
            graph::Message::Connect(from, to) => {
                let (Some(a), Some(b)) = (graph.cards.get(from.card), graph.cards.get(to.card)) else {
                    return Task::none();
                };
                let fa = a.kind == graph::CardKind::Function;
                let fb = b.kind == graph::CardKind::Function;
                if fa && fb {
                    self.status = Some("⚠ Wire a function's pins to notes, not to another function".into());
                    return Task::none();
                }
                let start = if fa {
                    match from.pin.and_then(|k| a.pins_out.get(k)) {
                        Some((pin, _)) => format!("{}.{pin}", a.title),
                        None => {
                            self.status = Some(format!("⚠ {} has no outputs", a.title));
                            return Task::none();
                        }
                    }
                } else {
                    format!("[[{}]]", a.key)
                };
                let end = if fb {
                    match to.pin.and_then(|k| b.pins_in.get(k)) {
                        Some((pin, _)) => format!("{}.{pin}", b.title),
                        None => {
                            self.status = Some(format!("⚠ {} has no inputs", b.title));
                            return Task::none();
                        }
                    }
                } else {
                    format!("[[{}]]", b.key)
                };
                let known = graph.wires.iter().any(|w| {
                    !w.link
                        && w.from == from.card
                        && w.to == to.card
                        && (!fa || w.from_pin == from.pin)
                        && (!fb || w.to_pin == to.pin)
                });
                if known {
                    return Task::none();
                }
                let item = format!("{start} → {end}");
                self.edit_graph(|text| nodes::add_item(text, Section::Wires, &item), true)
            }
            graph::Message::OpenCrew(m) => {
                let Some(key) = graph.hand.get(m).map(|h| h.key.clone()) else {
                    return Task::none();
                };
                self.open_crew(&key)
            }
            graph::Message::Assign { member, card, task } => {
                let (Some(h), Some(c)) = (graph.hand.get(member), graph.cards.get(card)) else {
                    return Task::none();
                };
                let key = h.key.clone();
                if c.rel.is_none() {
                    self.status = Some(format!("⚠ {} isn't a note yet: double-click it to create it first", c.title));
                    return Task::none();
                }
                match task {
                    Some(row) => self.assign(&key, card, row),
                    None if c.tasks.is_empty() => {
                        self.status = Some(format!("{} has no tasks to give @{key}", c.title));
                        Task::none()
                    }
                    None => {
                        self.assigning = Some(Assigning {
                            member: key.clone(),
                            card,
                            tasks: c
                                .tasks
                                .iter()
                                .enumerate()
                                .map(|(i, t)| (i, t.text.clone(), t.people.contains(&key)))
                                .collect(),
                            title: c.title.clone(),
                        });
                        Task::none()
                    }
                }
            }
            graph::Message::Function(wire) => {
                let Some(w) = graph.wires.get(wire).cloned() else {
                    return Task::none();
                };
                let (a, b) = (&graph.cards[w.from], &graph.cards[w.to]);
                if a.kind == graph::CardKind::Function || b.kind == graph::CardKind::Function {
                    self.status = Some("A wire to a function's pin carries a file; the function itself is the node".into());
                    return Task::none();
                }
                let (a_key, b_key) = (a.key.clone(), b.key.clone());
                let name = w.label.as_ref().map(|l| l.split('(').next().unwrap_or(l).trim().to_owned());
                if let (Some(name), Some(line)) = (&name, w.line)
                    && self.functions.find(name).is_some()
                {
                    self.open_editor(name, Context::Wire { line });
                    return Task::none();
                }
                let (from, to) = match w.line.and_then(|line| self.graph_wire(line)) {
                    Some(parsed) => (parsed.from, parsed.to),
                    None => (
                        End::Note { target: a_key, sub: None },
                        End::Note { target: b_key, sub: None },
                    ),
                };
                self.open_picker(PickTarget::Wire { line: w.line, from, to }, name);
                Task::none()
            }
            graph::Message::Delete(graph::Selected::Card(card)) => {
                let Some(c) = graph.cards.get(card) else {
                    return Task::none();
                };
                let key = c.key.clone();
                let wires: Vec<usize> = graph
                    .wires
                    .iter()
                    .filter(|w| (w.from == card || w.to == card) && !w.link)
                    .filter_map(|w| w.line)
                    .collect();
                let layout: Vec<(String, f32, f32)> = graph
                    .layout()
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| *i != card)
                    .map(|(_, (k, x, y))| (k.to_owned(), x, y))
                    .collect();
                self.status = Some(format!("Removed {key} from the graph (the note itself is untouched)"));
                self.edit_graph(
                    |text| {
                        let parsed = nodes::parse(text);
                        let mut lines = wires;
                        if let Some(node) = parsed.nodes.iter().find(|n| n.key == key) {
                            lines.push(node.line);
                        }
                        let without = nodes::remove_lines(text, &lines);
                        let refs: Vec<(&str, f32, f32)> = layout.iter().map(|(k, x, y)| (k.as_str(), *x, *y)).collect();
                        nodes::set_layout(&without, &refs)
                    },
                    true,
                )
            }
            graph::Message::Delete(graph::Selected::Wire(wire)) => {
                let Some(w) = graph.wires.get(wire) else {
                    return Task::none();
                };
                match w.line {
                    Some(line) => self.edit_graph(|text| nodes::remove_lines(text, &[line]), true),
                    None => {
                        // A link wire: from the linked note to the note
                        // with the link.
                        let (Some(source), Some(target)) =
                            (graph.cards[w.to].rel.clone(), graph.cards[w.from].rel.clone())
                        else {
                            return Task::none();
                        };
                        let count = self.links_to(&source, &target);
                        if count > 0 {
                            self.unlinking = Some(Unlinking { source, target, count });
                        }
                        Task::none()
                    }
                }
            }
        }
    }

    fn open_index(&mut self, index: u32) -> Task<Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        match ws.vault.entries.get(index as usize) {
            Some(entry) if entry.kind == Kind::Note => {
                let rel = entry.rel.clone();
                self.open(rel)
            }
            _ => Task::none(),
        }
    }

    /// Opens a note the usual way (a click in the tree, the switcher, a
    /// link): Ctrl held opens it in a new tab.
    fn open(&mut self, rel: Box<str>) -> Task<Message> {
        self.open_at(rel, None)
    }

    /// Opens a note in a tab (see `Target`): saves the front note first,
    /// then reads the new one through the store (from RAM if it was read
    /// before).
    fn open_in(&mut self, rel: Box<str>, target: Target, jump: Option<Jump>) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let front = ws.tabs.focused();
        if target == Target::Auto && front.and_then(Tab::rel) == Some(&*rel) {
            return self.jump(&rel, jump);
        }
        let tab = match target {
            Target::NewTab => {
                let id = ws.tabs.add(ws.panes.focus);
                if let Some(tab) = ws.tabs.get_mut(id) {
                    tab.preview = false;
                }
                id
            }
            Target::Auto => match front {
                // A preview or empty tab in front takes it.
                Some(t) if t.preview || t.note.is_none() => t.id,
                // Else the pane's preview tab, wherever it is, or a new one.
                _ => {
                    let preview = ws.tabs.in_pane(ws.panes.focus).find(|t| t.preview).map(|t| t.id);
                    match preview {
                        Some(id) => id,
                        None => ws.tabs.add(ws.panes.focus),
                    }
                }
            },
        };
        if ws.tabs.get(tab).and_then(Tab::rel) == Some(&*rel) {
            // The preview tab already shows it.
            let focus = self.focus_tab(tab);
            return Task::batch([focus, self.jump(&rel, jump)]);
        }
        // Its old note isn't drawn again just to be replaced.
        let save = self.bring_forward(tab);
        let load = self.load_in_front(rel.clone(), Visit::New);
        let place = match jump {
            Some(_) => self.jump(&rel, jump),
            None => self.scroll_top(),
        };
        Task::batch([save, load, place])
    }

    /// Makes `id` the front tab for a note about to load into it: like
    /// `focus_tab`, but what it showed isn't drawn again (nor its graph,
    /// editor or undo for other notes brought back).
    fn bring_forward(&mut self, id: TabId) -> Task<Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        if ws.tabs.focused == Some(id) {
            return Task::none();
        }
        let save = self.save_now();
        self.save_views();
        self.leave_tab();
        if let Some(ws) = &mut self.workspace {
            ws.tabs.focused = Some(id);
            ws.elsewhere = Elsewhere::default();
            if let Some(tab) = ws.tabs.focused_mut() {
                tab.editor = None;
                tab.elsewhere = Elsewhere::default();
            }
        }
        save
    }

    /// Reads a note into the front tab, in place of what it showed (which
    /// goes onto its history as `visit` says).
    fn load_in_front(&mut self, rel: Box<str>, visit: Visit) -> Task<Message> {
        if self.workspace.as_ref().and_then(|ws| ws.tabs.note()).is_some_and(|n| n.rel == rel) {
            return Task::none();
        }
        let save = self.save_now();
        // Leaving a graph: remember where it was looked at.
        self.save_views();
        let mode = self.mode;
        self.next_note_id += 1;
        self.editor = None;
        self.picker = None;
        // Suggestions belong to the note they were typed in.
        self.completion = None;
        let id = self.next_note_id;

        let Some(ws) = &mut self.workspace else {
            return save;
        };
        if ws.tabs.focused().is_none() {
            return save;
        }
        match ws.store.pin(&rel).and_then(|()| ws.store.get(&rel).map(str::to_owned)) {
            Ok(text) => {
                ws.tree.reveal(&ws.vault, &rel);
                let note = Note::new(id, rel, &text, mode, ws.team.as_ref());
                self.status = note.warnings.first().cloned();
                let tab = ws.tabs.focused_mut().expect("checked above");
                match visit {
                    Visit::New => {
                        tab.leave(false);
                        tab.forward.clear();
                    }
                    Visit::Back => tab.leave(true),
                    Visit::Forward => tab.leave(false),
                }
                if let Some(old) = tab.note.replace(note) {
                    ws.store.unpin(&old.rel);
                }
                // Its undo steps belong to the note that was open.
                ws.elsewhere.clear();
                self.menu = None;
            }
            Err(error) => {
                self.status = Some(format!("Couldn't open {rel}: {error}"));
                // The tab keeps what it showed: draw it again.
                if let Some(ws) = &mut self.workspace
                    && let Some(tab) = ws.tabs.focused_mut()
                {
                    tab.show_graph = self.show_graph;
                }
                let show = self.show_tab();
                return Task::batch([save, show]);
            }
        }
        self.refresh_links();
        if self.note_mut().is_some_and(|n| nodes::is_graph(&n.rel)) {
            self.show_graph = true;
            self.graph_fit += 1;
        }
        self.rebuild_graph();
        save
    }

    /// Brings a tab to the front: the front one saves and goes behind
    /// (`leave_tab`), this one is drawn again (`show_tab`).
    fn focus_tab(&mut self, id: TabId) -> Task<Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        let Some(pane) = ws.tabs.get(id).map(|t| t.pane) else {
            return Task::none();
        };
        if ws.tabs.focused == Some(id) {
            return Task::none();
        }
        // In another pane: that pane takes the focus first.
        if pane != ws.panes.focus {
            let focus = self.focus_pane(pane);
            return Task::batch([focus, self.focus_tab(id)]);
        }
        let save = self.save_now();
        self.save_views();
        self.leave_tab();
        if let Some(ws) = &mut self.workspace {
            ws.tabs.focused = Some(id);
        }
        Task::batch([save, self.show_tab()])
    }

    /// The front tab goes behind: its graph's state, function editor and
    /// undo for other notes are kept on it, its note parked (nothing drawn
    /// kept). Popups that belong to it close. Call `save_now` first.
    fn leave_tab(&mut self) {
        self.picker = None;
        self.completion = None;
        self.menu = None;
        self.assigning = None;
        self.unlinking = None;
        self.graph = None;
        let editor = self.editor.take();
        let show_graph = self.show_graph;
        let Some(ws) = &mut self.workspace else { return };
        let elsewhere = std::mem::take(&mut ws.elsewhere);
        if let Some(tab) = ws.tabs.focused_mut() {
            tab.editor = editor;
            tab.show_graph = show_graph;
            tab.elsewhere = elsewhere;
            if let Some(note) = &mut tab.note {
                note.set_completing(false);
                note.park();
            }
        }
    }

    /// The focused tab comes to the front: its note drawn again (at the
    /// scroll it had), its graph rebuilt, its editor and undo put back.
    fn show_tab(&mut self) -> Task<Message> {
        let mode = self.mode;
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let mut scroll = None;
        let mut focus = false;
        if let Some(tab) = ws.tabs.focused_mut() {
            self.editor = tab.editor.take();
            self.show_graph = tab.show_graph;
            ws.elsewhere = std::mem::take(&mut tab.elsewhere);
            if let Some(note) = &mut tab.note {
                scroll = note.unpark(mode);
                focus = mode == Mode::Live && note.is_live_editing();
                let rel = note.rel.clone();
                ws.tree.reveal(&ws.vault, &rel);
            }
        }
        // A graph comes back at the view it was left at.
        self.graph_fit += 1;
        self.refresh_links();
        self.rebuild_graph();
        let scroll = match scroll {
            Some(y) => self.scroll_page(y),
            None => Task::none(),
        };
        let focus = if focus { self.focus_editor() } else { Task::none() };
        Task::batch([scroll, focus])
    }

    /// Closes a tab (saving its note first); the one after it (or before)
    /// comes to the front if it was in front.
    fn close_tab(&mut self, id: TabId) -> Task<Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        let Some(pane) = ws.tabs.get(id).map(|t| t.pane) else {
            return Task::none();
        };
        if pane != ws.panes.focus {
            return self.close_behind(id, pane);
        }
        let front = ws.tabs.focused == Some(id);
        let save = if front {
            let save = self.save_now();
            self.save_views();
            self.leave_tab();
            save
        } else {
            Task::none()
        };
        let Some(ws) = &mut self.workspace else {
            return save;
        };
        let next = if front { ws.tabs.neighbour(id) } else { ws.tabs.focused };
        if let Some(tab) = ws.tabs.remove(id)
            && let Some(note) = tab.note
        {
            ws.store.unpin(&note.rel);
        }
        if !front {
            return save;
        }
        ws.tabs.focused = next;
        // Its pane's last tab: the pane closes, unless it's the only one.
        if let Some(load) = self.close_empty_focus() {
            return Task::batch([save, load]);
        }
        Task::batch([save, self.show_tab()])
    }

    /// A new empty tab after the front one, in front.
    fn new_tab(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let id = ws.tabs.add(ws.panes.focus);
        self.focus_tab(id)
    }

    /// Back (or forward) in the front tab's history.
    fn go_back(&mut self, forward: bool) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let Some(tab) = ws.tabs.focused_mut() else {
            return Task::none();
        };
        // Notes gone since are skipped.
        loop {
            let rel = if forward {
                (!tab.forward.is_empty()).then(|| tab.forward.remove(0))
            } else {
                tab.back.pop()
            };
            let Some(rel) = rel else {
                return Task::none();
            };
            if ws.vault.note(&rel).is_some() {
                let load = self.load_in_front(rel, if forward { Visit::Forward } else { Visit::Back });
                return Task::batch([load, self.scroll_top()]);
            }
        }
    }

    /// A message from the tab strip.
    fn tab_message(&mut self, message: tabs::Message) -> Task<Message> {
        match message {
            tabs::Message::Select(id) => self.focus_tab(id),
            tabs::Message::Close(id) => self.close_tab(id),
            tabs::Message::Keep(id) => {
                if let Some(tab) = self.workspace.as_mut().and_then(|ws| ws.tabs.get_mut(id)) {
                    tab.preview = false;
                }
                self.focus_tab(id)
            }
            tabs::Message::Hover(id, on) => {
                if let Some(ws) = &mut self.workspace {
                    if on {
                        ws.tabs.hovered = Some(id);
                    } else if ws.tabs.hovered == Some(id) {
                        ws.tabs.hovered = None;
                    }
                }
                Task::none()
            }
            tabs::Message::New => self.new_tab(),
            tabs::Message::Back => self.go_back(false),
            tabs::Message::Forward => self.go_back(true),
            // Strips send it as `panes::Message::Tab`, which knows the pane.
            tabs::Message::Menu(..) => Task::none(),
        }
    }

    /// Opens a note and shows a line or a `#heading`/`^block` in it.
    /// Ctrl held opens it in a new tab.
    fn open_at(&mut self, rel: Box<str>, jump: Option<Jump>) -> Task<Message> {
        let target = if self.modifiers.command() { Target::NewTab } else { Target::Auto };
        self.open_in(rel, target, jump)
    }

    /// Shows a line or section of the open note, if it's `rel`.
    fn jump(&mut self, rel: &str, jump: Option<Jump>) -> Task<Message> {
        let task = Task::none();
        let Some(jump) = jump else {
            return task;
        };
        let Some(note) = self.note_mut().filter(|n| &*n.rel == rel) else {
            return task;
        };
        let line = match &jump {
            Jump::Line(line) => Some(*line),
            Jump::Section(sub) => links::outline(&note.text()).find(sub),
        };
        match line {
            Some(line) => note.jump_to(line),
            None => {
                if let Jump::Section(sub) = jump {
                    self.status = Some(format!("⚠ No “{sub}” in {}", rel.trim_end_matches(".md")));
                }
            }
        }
        task
    }

    /// Re-checks the open note's links and its backlinks (and the file
    /// tree's tag counts).
    fn refresh_links(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        ws.tree.set_tags(&ws.links);
        let Some(note) = ws.tabs.note_mut() else {
            ws.backlinks.clear();
            return;
        };
        let text = note.text();
        let mut states = links::link_states(&text, &note.rel, &ws.vault, &ws.links);
        states.extend(mention_states(&text, &ws.crew));
        note.set_link_states(LinkStates::new(states));
        if ws.indexed {
            ws.mentions = ws.links.mention_counts(ws.team.as_ref(), None);
        }
        let found = if ws.indexed { ws.links.backlinks(&note.rel, &ws.vault) } else { Vec::new() };
        let builtin;
        let format = match &ws.team {
            Some(format) => format,
            None => {
                builtin = Format::builtin();
                &builtin
            }
        };
        ws.backlinks.set_links(found, format);
        self.refresh_unlinked();
    }

    /// Looks for the open note's unlinked mentions, once they're wanted and
    /// search is built, if the ones shown are for another note.
    fn refresh_unlinked(&mut self) {
        let Some(ws) = &mut self.workspace else { return };
        let (Some(note), Some(search)) = (ws.tabs.note(), &ws.search) else { return };
        if !ws.backlinks.unlinked_stale(&note.rel) {
            return;
        }
        let started = std::time::Instant::now();
        let found = search.unlinked(&note.rel, backlinks::UNLINKED_LIMIT);
        if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
            eprintln!(
                "TIMING unlinked mentions: {} lines in {} notes, {} µs",
                found.total,
                found.notes,
                started.elapsed().as_micros()
            );
        }
        ws.backlinks.unlinked = Some((note.rel.clone(), found));
    }

    /// Renames (or moves) a note and rewrites every link to it, the way
    /// Obsidian does (see `move_path`).
    fn rename(&mut self, old: &str, input: &str) -> Result<Task<Message>, String> {
        let new_rel = vault::note_rel_from_input(input).map_err(str::to_owned)?;
        if new_rel == old {
            return Ok(Task::none());
        }
        let Some(ws) = &self.workspace else {
            return Ok(Task::none());
        };
        if ws.vault.note(&new_rel).is_some() && !new_rel.eq_ignore_ascii_case(old) {
            return Err("A note with that name is already there".into());
        }
        self.move_path(old, &new_rel, false)
    }

    /// Renames (or moves) a folder with everything in it, and rewrites
    /// every link into it that no longer leads there (see `move_path`).
    fn rename_folder(&mut self, old: &str, input: &str) -> Result<Task<Message>, String> {
        let new_rel = vault::folder_rel_from_input(input).map_err(str::to_owned)?;
        if new_rel == old {
            return Ok(Task::none());
        }
        let Some(ws) = &self.workspace else {
            return Ok(Task::none());
        };
        if new_rel.to_lowercase().starts_with(&format!("{}/", old.to_lowercase())) {
            return Err("A folder can't go inside itself".into());
        }
        if !new_rel.eq_ignore_ascii_case(old) && ws.vault.path(&new_rel).exists() {
            return Err("Something with that name is already there".into());
        }
        self.move_path(old, &new_rel, true)
    }

    /// Moves the note or folder `from` to `to` and fixes the links that no
    /// longer lead where they did: in notes linking to anything moved, and
    /// in the moved notes themselves (their relative links). Runs on this
    /// thread: the open note is saved first, then the file or folder is
    /// moved, then each note whose links changed is rewritten and saved
    /// (each write is atomic). Everything held under the old paths (the
    /// store, the indexes, views, open folders, the crew folder setting)
    /// follows.
    fn move_path(&mut self, from: &str, to: &str, folder: bool) -> Result<Task<Message>, String> {
        self.save_blocking();
        let Some(ws) = &mut self.workspace else {
            return Ok(Task::none());
        };
        if !ws.indexed {
            return Err("Still reading the vault's links; try again in a moment".into());
        }
        // What moves, and every note that may link to it.
        let notes: Vec<Box<str>> = if folder {
            ws.vault.notes_in(from).map(|e| e.rel.clone()).collect()
        } else {
            vec![from.into()]
        };
        let files: Vec<Box<str>> = if folder { ws.vault.files_in(from).map(Into::into).collect() } else { Vec::new() };
        let names: std::collections::HashSet<String> = notes.iter().chain(&files).map(|r| links::link_name(r)).collect();
        let mut sources = ws.links.linking_names(&names);
        sources.extend(notes.iter().filter(|r| ws.links.has_links(r)).cloned());
        sources.sort();
        sources.dedup();

        let source_path = ws.vault.path(from);
        let target = ws.vault.path(to);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Couldn't make the folder: {e}"))?;
        }
        std::fs::rename(&source_path, &target).map_err(|e| format!("Couldn't rename it: {e}"))?;
        let after = Vault::scan(&ws.vault.root).map_err(|e| format!("Renamed, but couldn't re-read the folder: {e}"))?;
        let before = std::mem::replace(&mut ws.vault, Arc::new(after));

        // Everything held under the old paths follows.
        for old in &notes {
            let Some(new) = vault::moved(old, from, to) else { continue };
            ws.store.rename(old, &new);
            ws.links.rename(old, &new);
            if let Some(search) = &mut ws.search {
                search.rename(old, &new);
            }
            ws.views.rename(old, &new);
        }
        for pinned in &mut ws.runs.pinned {
            if let Some(new) = vault::moved(pinned, from, to) {
                *pinned = new;
            }
        }
        for file in &files {
            self.pictures.forget(file);
        }
        // Every tab on what moved, and their histories.
        for tab in &mut ws.tabs.list {
            if let Some(note) = &mut tab.note
                && let Some(new) = vault::moved(&note.rel, from, to)
            {
                note.rel = new.into();
            }
            tab.moved(&|rel| vault::moved(rel, from, to));
        }
        ws.tree.rename(from, to);
        let crew_to = vault::moved(&ws.crew_folder, from, to).filter(|_| folder);

        let mut notes_changed = 0;
        let mut count = 0;
        let mut failed = Vec::new();
        for source in &sources {
            let now = vault::moved(source, from, to).unwrap_or_else(|| source.to_string());
            let Ok(text) = ws.store.get(&now).map(str::to_owned) else {
                failed.push(now);
                continue;
            };
            let Some((new_text, n)) = links::rewrite_moved(&text, source, &now, &before, &ws.vault, from, to) else {
                continue;
            };
            ws.store.set(&now, new_text.clone());
            if let Some(job) = ws.store.take_save(&now) {
                let result = job.run();
                ws.store.finish_save(&result);
                if result.error().is_some() {
                    failed.push(now);
                    continue;
                }
            }
            ws.links.update(&now, &new_text);
            if let Some(search) = &mut ws.search {
                search.update(&now, &new_text);
            }
            for note in ws.tabs.notes_on(&now) {
                note.replace_text(&new_text);
            }
            notes_changed += 1;
            count += n;
        }
        ws.tree.refresh(&ws.vault);
        ws.tree.reveal(&ws.vault, to);

        let name = if folder { to } else { to.trim_end_matches(".md") };
        let moved = if folder {
            let n = notes.len();
            format!(" ({n} note{})", if n == 1 { "" } else { "s" })
        } else {
            String::new()
        };
        self.status = Some(if !failed.is_empty() {
            format!("⚠ Renamed to {name}, but couldn't update links in: {}", failed.join(", "))
        } else if count == 0 {
            format!("Renamed to {name}{moved}")
        } else {
            format!(
                "Renamed to {name}{moved} · updated {count} link{} in {notes_changed} note{}",
                if count == 1 { "" } else { "s" },
                if notes_changed == 1 { "" } else { "s" }
            )
        });

        // The crew folder moved: so does the setting.
        let mut tasks = Vec::new();
        if let Some(crew_to) = crew_to {
            tasks.push(self.move_crew_folder(&crew_to));
        }
        let Some(ws) = &mut self.workspace else {
            return Ok(Task::batch(tasks));
        };
        ws.load_crew();
        tasks.push(self.rebuild_index());
        self.refresh_links();
        self.rebuild_graph();
        Ok(Task::batch(tasks))
    }

    /// Points `crew:` in `_settings.md` at `folder` (after the crew folder
    /// was renamed), creating `_settings.md` if there isn't one.
    fn move_crew_folder(&mut self, folder: &str) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        ws.crew_folder = folder.to_owned();
        if ws.vault.note(SETTINGS_NOTE).is_some() {
            let Some(text) = self.current_text(SETTINGS_NOTE) else {
                self.status = Some("⚠ Couldn't read _settings.md to point it at the renamed crew folder".into());
                return Task::none();
            };
            let new = crew::set_frontmatter(&text, crew::SETTING, folder);
            let save = self.put_text(SETTINGS_NOTE, &new);
            return Task::batch([save, self.note_changed(SETTINGS_NOTE)]);
        }
        let path = ws.vault.path(SETTINGS_NOTE);
        let text = crew::set_frontmatter("", crew::SETTING, folder);
        if let Err(error) = obsession_core::write::atomic_write(&path, text.as_bytes()) {
            self.status = Some(format!("⚠ Couldn't create _settings.md for the renamed crew folder: {error}"));
            return Task::none();
        }
        let _ = ws.store.get(SETTINGS_NOTE);
        let root = ws.vault.root.clone();
        Task::perform(timer::on_thread(move || Vault::scan(&root).map_err(|e| e.to_string())), Message::VaultRefreshed)
    }

    /// Hands unsaved edits to the store and starts a background write if the
    /// text differs from the disk.
    fn save_now(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let Some(note) = ws.tabs.note_mut() else {
            return Task::none();
        };
        let mut changed = None;
        if note.unsynced {
            let text = note.text();
            note.analyze(&text);
            ws.links.update(&note.rel, &text);
            // An `@name` typed since: amber at once if it has no crew card
            // (the line being edited too), not only after a full refresh.
            if let Some(states) = note.link_states().with(mention_states(&text, &ws.crew)) {
                note.set_link_states(states);
            }
            if let Some(search) = &mut ws.search { search.update(&note.rel, &text); }
            if ws.store.get(&note.rel).ok() != Some(text.as_str()) {
                changed = Some(note.rel.to_string());
            }
            let rel = note.rel.clone();
            ws.store.set(&rel, text.clone());
            note.unsynced = false;
            // The same note in other tabs takes the text too, so they
            // never disagree.
            let focused = ws.tabs.focused;
            for tab in ws.tabs.list.iter_mut().filter(|t| Some(t.id) != focused) {
                if let Some(other) = &mut tab.note
                    && other.rel == rel
                    && other.text() != text
                {
                    other.replace_text(&text);
                    other.analyze(&text);
                }
            }
            if &*rel == SETTINGS_NOTE {
                ws.load_team();
                for note in ws.tabs.notes_mut() {
                    note.refresh_format(ws.team.as_ref());
                }
            }
        }
        let Some(note) = ws.tabs.note() else {
            return Task::none();
        };
        let save = match ws.store.take_save(&note.rel) {
            Some(job) => Task::perform(timer::on_thread(move || job.run()), Message::Saved),
            None => Task::none(),
        };
        match changed {
            Some(rel) => Task::batch([save, self.note_changed(&rel)]),
            None => save,
        }
    }

    /// A note's text changed (here or in another app): functions that read
    /// it run, and a changed graph or `_funct.md` changes the functions.
    fn note_changed(&mut self, rel: &str) -> Task<Message> {
        let card = self.workspace.as_ref().is_some_and(|ws| crew::is_card(rel, &ws.crew_folder));
        let settings = rel.eq_ignore_ascii_case(SETTINGS_NOTE);
        if (card || settings)
            && let Some(ws) = &mut self.workspace
        {
            if settings {
                ws.load_team();
            }
            ws.load_crew();
            self.refresh_links();
            if !settings {
                self.rebuild_graph();
                return Task::none();
            }
        }
        if nodes::is_graph(rel) || rel.eq_ignore_ascii_case(func::SAVED) || rel.eq_ignore_ascii_case(SETTINGS_NOTE) {
            return self.rebuild_index();
        }
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        // While the index is built, the new one decides what runs (the
        // pending run waits for it).
        if ws.runs.indexing.is_none() && !ws.runs.index.reads(rel) {
            // Not an input, but maybe an output: what's out of date moves.
            if ws.runs.pinned.iter().any(|p| p == rel) && !ws.runs.running {
                let check = self.check_out_of_date();
                self.rebuild_graph();
                return check;
            }
            return Task::none();
        }
        ws.runs.pending.insert(rel.to_owned());
        self.schedule_run()
    }

    /// Builds the function index again from every graph and `_funct.md`,
    /// off the UI thread (`Message::IndexBuilt` → `index_built`). Texts the
    /// store holds are used (they may be ahead of the disk); the rest are
    /// read there, with every note a job touches that the store doesn't
    /// hold yet. One build at a time: asked for meanwhile, it runs again
    /// when this one lands.
    fn rebuild_index(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if ws.runs.indexing.is_some() {
            ws.runs.index_again = true;
            return Task::none();
        }
        let ticket = runs::ticket();
        ws.runs.indexing = Some(ticket);
        ws.runs.touched.clear();
        fn held(store: &mut Store, rel: &str) -> Option<String> {
            if store.is_loaded(rel) { store.get(rel).ok().map(str::to_owned) } else { None }
        }
        let graphs: Vec<(String, Option<String>)> = ws
            .vault
            .notes()
            .filter(|e| nodes::is_graph(&e.rel))
            .map(|e| (e.rel.to_string(), held(&mut ws.store, &e.rel)))
            .collect();
        let saved: Option<Option<String>> = ws.vault.note(func::SAVED).is_some().then(|| held(&mut ws.store, func::SAVED));
        let have: std::collections::HashSet<String> = ws.store.loaded().map(str::to_owned).collect();
        let vault = ws.vault.clone();
        Task::perform(
            timer::on_thread(move || {
                let started = std::time::Instant::now();
                let root = &vault.root;
                let read = |rel: &str| std::fs::read_to_string(root.join(rel)).ok();
                let graphs: Vec<(String, String)> = graphs
                    .into_iter()
                    .filter_map(|(rel, text)| {
                        let text = text.or_else(|| read(&rel))?;
                        Some((rel, text))
                    })
                    .collect();
                let saved = saved
                    .and_then(|text| text.or_else(|| read(func::SAVED)))
                    .map(|text| func::blocks(&text))
                    .unwrap_or_default();
                let index = Index::build(&vault, &graphs, &saved);
                let files = index.files();
                let loaded = files
                    .iter()
                    .filter(|rel| !have.contains(*rel))
                    .filter_map(|rel| obsession_core::store::load(root, rel).ok())
                    .collect();
                Arc::new(runs::IndexBuilt { ticket, index, files, loaded, took: started.elapsed() })
            }),
            Message::IndexBuilt,
        )
    }

    /// The function index arrived: the notes it read go into the store,
    /// every note a job touches is pinned (the old pins released), then
    /// what's out of date is checked and a run that waited for it starts.
    fn index_built(&mut self, built: Arc<runs::IndexBuilt>) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if ws.runs.indexing != Some(built.ticket) {
            return Task::none();
        }
        ws.runs.indexing = None;
        let started = std::time::Instant::now();
        let built = Arc::unwrap_or_clone(built);
        let touched = std::mem::take(&mut ws.runs.touched);
        let mut taken = 0;
        for loaded in built.loaded {
            if !touched.contains(loaded.rel()) && ws.store.insert(loaded) {
                taken += 1;
            }
        }
        for rel in &built.files {
            let _ = ws.store.pin(rel);
        }
        let old = std::mem::replace(&mut ws.runs.pinned, built.files);
        ws.store.unpin_all(old.iter().map(String::as_str));
        let jobs = built.index.jobs.len();
        ws.runs.index = Arc::new(built.index);
        if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
            eprintln!(
                "TIMING function index: {jobs} jobs, {} notes ({taken} read for the store) in {} ms off the UI thread, {} ms on it",
                ws.runs.pinned.len(),
                built.took.as_millis(),
                started.elapsed().as_millis()
            );
        }
        if std::mem::take(&mut ws.runs.index_again) {
            // Graphs changed meanwhile: this one is already old.
            return self.rebuild_index();
        }
        let check = self.check_out_of_date();
        Task::batch([check, self.schedule_run()])
    }

    /// Which functions would change something if they ran now, worked out
    /// off the UI thread (`Message::Checked` → `checked`). Opening a vault
    /// never changes files: those wires show "out of date" instead. One
    /// check at a time; asked for meanwhile, it runs again after.
    fn check_out_of_date(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if ws.runs.checking.is_some() {
            ws.runs.check_again = true;
            return Task::none();
        }
        let ticket = runs::ticket();
        ws.runs.checking = Some(ticket);
        let files = run_files(ws);
        let index = ws.runs.index.clone();
        let team = ws.team.clone();
        Task::perform(
            timer::on_thread(move || {
                let started = std::time::Instant::now();
                let out_of_date = runner::pending(&index, &files, team.as_ref())
                    .into_iter()
                    .map(|(j, summary)| ((index.jobs[j].graph.clone(), index.jobs[j].line), summary))
                    .collect();
                Arc::new(runs::Checked { ticket, out_of_date, took: started.elapsed() })
            }),
            Message::Checked,
        )
    }

    /// The out-of-date check arrived: the graph shows it.
    fn checked(&mut self, checked: Arc<runs::Checked>) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if ws.runs.checking != Some(checked.ticket) {
            return Task::none();
        }
        ws.runs.checking = None;
        let checked = Arc::unwrap_or_clone(checked);
        if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
            eprintln!(
                "TIMING out of date: {} of {} in {} ms off the UI thread",
                checked.out_of_date.len(),
                ws.runs.index.jobs.len(),
                checked.took.as_millis()
            );
        }
        let again = std::mem::take(&mut ws.runs.check_again);
        if ws.runs.out_of_date != checked.out_of_date {
            ws.runs.out_of_date = checked.out_of_date;
            self.rebuild_graph();
        }
        if again { self.check_out_of_date() } else { Task::none() }
    }

    /// Starts the pending run when its time comes (at most one a second).
    fn schedule_run(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let runs = &mut ws.runs;
        if runs.running || runs.scheduled || runs.pending.is_empty() {
            return Task::none();
        }
        runs.scheduled = true;
        Task::perform(timer::after(runs.wait()), |()| Message::RunNow)
    }

    /// Runs `start` (and their chains) off the UI thread. The open note's
    /// typing is saved into the run first.
    fn start_run(&mut self, start: Vec<usize>) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        ws.runs.running = true;
        let files = run_files(ws);
        let index = ws.runs.index.clone();
        let team = ws.team.clone();
        Task::perform(
            timer::on_thread(move || {
                let outcome = runner::run(&index, &files, &start, team.as_ref());
                let summary = outcome.summary(&index);
                let names = outcome.blocked.keys().map(|&j| (j, index.jobs[j].name().to_owned())).collect();
                let ran = outcome.ran.iter().map(|&j| (index.jobs[j].graph.clone(), index.jobs[j].line)).collect();
                Arc::new(RunResult { outcome, summary, names, ran })
            }),
            Message::RunDone,
        )
    }

    /// Puts new text in a note: the open note (undoable there) or the
    /// store, then saves it once.
    fn put_text(&mut self, rel: &str, text: &str) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let mut timers = Task::none();
        // Every tab on it: the front one as an edit (undoable, its timers
        // run), the others just take the text.
        let focused = ws.tabs.focused;
        for tab in &mut ws.tabs.list {
            let front = Some(tab.id) == focused;
            let Some(note) = tab.note.as_mut().filter(|n| &*n.rel == rel) else { continue };
            if front {
                let id = note.id;
                timers = start_timers(id, note.apply_text(text));
            } else {
                note.replace_text(text);
            }
            note.unsynced = false;
            note.analyze(text);
        }
        ws.links.update(rel, text);
        if let Some(search) = &mut ws.search { search.update(rel, text); }
        ws.store.set(rel, text.to_owned());
        let save = match ws.store.take_save(rel) {
            Some(job) => Task::perform(timer::on_thread(move || job.run()), Message::Saved),
            None => Task::none(),
        };
        Task::batch([timers, save])
    }

    /// The current text of a note (the open note's editor, or the store).
    fn current_text(&mut self, rel: &str) -> Option<String> {
        let ws = self.workspace.as_mut()?;
        match ws.tabs.note() {
            Some(note) if &*note.rel == rel => Some(note.text()),
            _ => ws.store.get(rel).ok().map(str::to_owned),
        }
    }

    /// A run finished: apply its changes to what the notes hold now, save
    /// each changed note once, and log it for undo.
    fn run_done(&mut self, result: &RunResult) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        ws.runs.running = false;
        let now = std::time::Instant::now();
        ws.runs.last = Some(now);
        // Only runs that changed something glow.
        if !result.outcome.changes.is_empty() {
            ws.runs.glow = result.ran.iter().map(|k| (k.clone(), now)).collect();
        }
        let outcome = &result.outcome;
        let mut rels: Vec<String> = Vec::new();
        for c in &outcome.changes {
            if !rels.contains(&c.rel) {
                rels.push(c.rel.clone());
            }
        }
        let mut tasks = Vec::new();
        let mut applied: Vec<Change> = Vec::new();
        let mut skipped = 0;
        for rel in &rels {
            let mine: Vec<&Change> = outcome.changes.iter().filter(|c| &c.rel == rel).collect();
            let Some(current) = self.current_text(rel) else {
                skipped += mine.len();
                continue;
            };
            let (new, done) = runner::apply(&current, &mine);
            skipped += mine.len() - done.len();
            applied.extend(done.into_iter().cloned());
            if new != current {
                tasks.push(self.put_text(rel, &new));
            }
        }
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let root = ws.vault.root.clone();
        let mut notes: Vec<String> = Vec::new();
        if !applied.is_empty() {
            match ws.runs.record(&root, obsession_core::log::Kind::Run, result.summary.clone(), applied) {
                Ok(_) => notes.push(format!("{} · Undo in Runs", result.summary)),
                Err(e) => notes.push(format!("{} · ⚠ {e}", result.summary)),
            }
        }
        if skipped > 0 {
            notes.push(format!("⚠ {skipped} change{} skipped: the note changed meanwhile", if skipped == 1 { "" } else { "s" }));
        }
        notes.extend(outcome.warnings.iter().map(|w| format!("⚠ {w}")));
        for (j, why) in &outcome.blocked {
            let name = result.names.get(j).map_or("A function", String::as_str);
            notes.push(format!("⚠ {name} didn't change anything: {why}"));
        }
        if !notes.is_empty() {
            self.status = Some(notes.join(" · "));
        }
        tasks.push(self.check_out_of_date());
        self.rebuild_graph();
        tasks.push(self.schedule_run());
        Task::batch(tasks)
    }

    /// Undoes a run: each change whose lines still hold what it wrote.
    fn undo_run(&mut self, id: u64) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let Some(rec) = ws.runs.log.iter().find(|r| r.id == id).cloned() else {
            return Task::none();
        };
        let mut rels: Vec<String> = Vec::new();
        for c in &rec.changes {
            if !rels.contains(&c.rel) {
                rels.push(c.rel.clone());
            }
        }
        let mut tasks = Vec::new();
        let mut skipped = 0;
        for rel in &rels {
            let mine: Vec<&Change> = rec.changes.iter().filter(|c| &c.rel == rel).collect();
            let Some(current) = self.current_text(rel) else {
                skipped += mine.len();
                continue;
            };
            let (old, missed) = runner::revert(&current, &mine);
            skipped += missed;
            if old != current {
                tasks.push(self.put_text(rel, &old));
            }
        }
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let _ = obsession_core::log::mark_undone(&ws.vault.root, id);
        if let Some(r) = ws.runs.log.iter_mut().find(|r| r.id == id) {
            r.undone = true;
        }
        self.status = Some(match skipped {
            0 => format!("Undid: {}", rec.summary),
            n => format!(
                "Undid: {} · ⚠ {n} line{} left alone: changed since the run",
                rec.summary,
                if n == 1 { "" } else { "s" }
            ),
        });
        tasks.push(self.check_out_of_date());
        self.rebuild_graph();
        Task::batch(tasks)
    }

    /// Files changed on disk: tell other apps' edits from our own writes.
    /// The watcher saw changes. Notes go in a queue that `drain_outside`
    /// reads a slice at a time, so a burst (a git pull, a sync) doesn't read
    /// every note at once on the UI thread. The file list and pictures are
    /// dealt with now.
    fn files_changed(&mut self, events: Vec<runs::FsEvent>) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let root = ws.vault.root.clone();
        let mut structural = false;
        for event in events {
            structural |= event.structural;
            if let Ok(rel) = event.path.strip_prefix(&root) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if obsession_core::live::is_picture(&rel) {
                    self.pictures.forget(&rel);
                }
            }
            if ws.runs.indexing.is_some()
                && let Some(rel) = runs::rel_of(&root, &event.path)
            {
                ws.runs.touched.insert(rel);
            }
            if runs::rel_of(&root, &event.path).is_some() && ws.outside.queued.insert(event.path.clone()) {
                ws.outside.queue.push_back(event.path);
                ws.outside.quiet_since = None;
            }
        }
        let drain = !ws.outside.queue.is_empty() && !ws.outside.draining;
        let mut tasks = Vec::new();
        if structural {
            tasks.push(self.rescan());
        }
        if drain {
            if let Some(ws) = &mut self.workspace {
                ws.outside.draining = true;
                ws.outside.started = Some(std::time::Instant::now());
            }
            tasks.push(self.drain_outside());
        }
        Task::batch(tasks)
    }

    /// Takes the next slice of queued outside changes. Notes the store holds
    /// (the open one, pinned ones) are checked here, for up to
    /// `OUTSIDE_SLICE`; up to `OUTSIDE_BATCH` others are read one after
    /// another off the UI thread (a read can wait on the disk or a virus
    /// scan) and come back as `Message::OutsideRead`. Then a pause of
    /// `OUTSIDE_PAUSE` before the next slice, so a big burst stays a
    /// fraction of one core and the window keeps drawing. When the queue has
    /// been empty for `OUTSIDE_QUIET`, logs the burst and refreshes what
    /// depends on the notes once.
    fn drain_outside(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let root = ws.vault.root.clone();
        let started = std::time::Instant::now();
        let mut rescan = false;
        let mut to_read: Vec<(String, PathBuf)> = Vec::new();
        ws.outside.slices += 1;
        while let Some(path) = ws.outside.queue.pop_front() {
            ws.outside.read += 1;
            ws.outside.queued.remove(&path);
            let Some(rel) = runs::rel_of(&root, &path) else { continue };
            if !ws.store.is_loaded(&rel) {
                to_read.push((rel, path));
                if to_read.len() >= OUTSIDE_BATCH {
                    break;
                }
                continue;
            }
            match ws.store.check_outside(&rel) {
                Outside::Same => {}
                Outside::Changed => {
                    let text = ws.store.get(&rel).map(str::to_owned).unwrap_or_default();
                    ws.links.update(&rel, &text);
                    if let Some(search) = &mut ws.search { search.update(&rel, &text); }
                    for note in ws.tabs.notes_on(&rel) {
                        if note.unsynced {
                            ws.outside.warnings.push(format!(
                                "⚠ {} changed in another app; your unsaved edits here will be saved over it",
                                rel.trim_end_matches(".md")
                            ));
                        } else {
                            note.replace_text(&text);
                            note.analyze(&text);
                        }
                    }
                    ws.outside.changed.push(rel);
                }
                Outside::Conflict => ws.outside.warnings.push(format!(
                    "⚠ {} changed in another app while it had unsaved changes here; keeping these",
                    rel.trim_end_matches(".md")
                )),
                Outside::Deleted => {
                    ws.links.remove(&rel);
                    if let Some(search) = &mut ws.search {
                        search.remove(&rel);
                    }
                    rescan = true;
                }
                Outside::NotLoaded => {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        ws.links.update(&rel, &text);
                        if let Some(search) = &mut ws.search { search.update(&rel, &text); }
                        ws.outside.changed.push(rel);
                    }
                }
            }
            if started.elapsed() >= OUTSIDE_SLICE {
                break;
            }
        }
        let mut tasks = Vec::new();
        if rescan {
            tasks.push(Task::done(Message::Rescan));
        }
        if !to_read.is_empty() {
            // One after another, off the UI thread.
            tasks.push(Task::perform(
                timer::on_thread(move || {
                    to_read
                        .into_iter()
                        .map(|(rel, path)| {
                            let text = std::fs::read_to_string(&path).map_err(|e| e.kind() == std::io::ErrorKind::NotFound);
                            (rel, text)
                        })
                        .collect()
                }),
                Message::OutsideRead,
            ));
            return Task::batch(tasks);
        }
        // The burst ends once nothing new has come for `OUTSIDE_QUIET`: the
        // watcher passes changes on as they happen, so a burst arrives as
        // many small batches.
        let quiet = match (ws.outside.queue.is_empty(), ws.outside.quiet_since) {
            (false, _) => None,
            (true, None) => {
                ws.outside.quiet_since = Some(std::time::Instant::now());
                Some(OUTSIDE_QUIET)
            }
            (true, Some(since)) => OUTSIDE_QUIET.checked_sub(since.elapsed()).filter(|d| !d.is_zero()),
        };
        let wait = if ws.outside.queue.is_empty() { quiet } else { Some(OUTSIDE_PAUSE) };
        if let Some(wait) = wait {
            tasks.push(Task::perform(timer::after(wait), |()| Message::DrainOutside));
            return Task::batch(tasks);
        }
        // The burst is read: once for all of it.
        ws.outside.quiet_since = None;
        ws.outside.draining = false;
        if std::env::var_os("OBSESSION_DEV_TIMING").is_some() {
            eprintln!(
                "TIMING outside burst: {} notes in {} slices, {} ms",
                ws.outside.read,
                ws.outside.slices,
                ws.outside.started.map_or(0, |t| t.elapsed().as_millis())
            );
        }
        ws.outside.read = 0;
        ws.outside.slices = 0;
        let changed = std::mem::take(&mut ws.outside.changed);
        let warnings = std::mem::take(&mut ws.outside.warnings);
        if !changed.is_empty() {
            let names: Vec<&str> = changed.iter().take(3).map(|r| r.trim_end_matches(".md")).collect();
            let more = if changed.len() > 3 { format!(" and {} more", changed.len() - 3) } else { String::new() };
            let summary = format!("Changed in another app: {}{more}", names.join(", "));
            let _ = ws.runs.record(&root, obsession_core::log::Kind::Outside, summary, Vec::new());
            for rel in changed {
                tasks.push(self.note_changed(&rel));
            }
            self.refresh_links();
            self.rebuild_graph();
        }
        if !warnings.is_empty() {
            self.status = Some(warnings.join(" · "));
        }
        Task::batch(tasks)
    }

    /// Notes read off the UI thread for a burst: index them, then on to the
    /// next slice after a pause. (`Err(true)`: the note is gone.)
    fn outside_read(&mut self, texts: Vec<(String, Result<String, bool>)>) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let mut rescan = false;
        for (rel, text) in texts {
            match text {
                Ok(text) => {
                    ws.links.update(&rel, &text);
                    if let Some(search) = &mut ws.search {
                        search.update(&rel, &text);
                    }
                    ws.outside.changed.push(rel);
                }
                Err(true) => {
                    ws.links.remove(&rel);
                    if let Some(search) = &mut ws.search {
                        search.remove(&rel);
                    }
                    rescan = true;
                }
                Err(false) => {}
            }
        }
        let next = Task::perform(timer::after(OUTSIDE_PAUSE), |()| Message::DrainOutside);
        if rescan { Task::batch([next, self.rescan()]) } else { next }
    }

    /// Reads the vault folder again, off the UI thread, at most once every
    /// `RESCAN_GAP`: a request within the gap (or while one runs) schedules
    /// one rescan for when it's over, and further requests join that one.
    /// So a burst of new or deleted files rescans (and refreshes everything
    /// after it) a few times a second, not once per batch the watcher sends.
    fn rescan(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let r = &mut ws.rescans;
        if r.running {
            r.again = true;
            return Task::none();
        }
        if r.scheduled {
            return Task::none();
        }
        if let Some(wait) = r.last.and_then(|last| RESCAN_GAP.checked_sub(last.elapsed())) {
            r.scheduled = true;
            return Task::perform(timer::after(wait), |()| Message::Rescan);
        }
        r.running = true;
        r.last = Some(std::time::Instant::now());
        let root = ws.vault.root.clone();
        Task::perform(timer::on_thread(move || Vault::scan(&root).map_err(|e| e.to_string())), Message::VaultRefreshed)
    }

    /// A rescan landed: one asked for meanwhile follows, after the gap.
    fn rescan_landed(&mut self) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        ws.rescans.running = false;
        if std::mem::take(&mut ws.rescans.again) { self.rescan() } else { Task::none() }
    }

    /// Used when closing: write on this thread so nothing is lost.
    fn save_blocking(&mut self) {
        let layout = self.saved_layout();
        let Some(ws) = &mut self.workspace else { return };
        if let Some(layout) = layout {
            let _ = layout.save(&ws.vault.root);
        }
        if let Some(note) = ws.tabs.note_mut() {
            if note.unsynced {
                ws.store.set(&note.rel, note.text());
                note.unsynced = false;
            }
            if let Some(job) = ws.store.take_save(&note.rel) {
                let result = job.run();
                ws.store.finish_save(&result);
            }
        }
        // The index cache, if notes changed since it was written.
        if ws.indexed && ws.links_dirty {
            let _ = links::save_cache(&ws.vault.root, &ws.links);
        }
        self.save_views();
    }

    /// Writes `.obsessed/views.txt` if a view changed (forgetting graphs and
    /// function files that are gone). Never runs while idle: only on leaving
    /// a graph, switching vaults and closing.
    fn save_views(&mut self) {
        let Some(ws) = &mut self.workspace else { return };
        if !ws.views.is_dirty() {
            return;
        }
        ws.views.prune(|file| ws.vault.note(file).is_some());
        let _ = ws.views.save(&ws.vault.root);
    }

    /// A message from Live Preview.
    fn live_message(&mut self, message: live::Message) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let Some(note) = ws.tabs.note_mut() else {
            return Task::none();
        };
        let outcome = note.live_message(message, ws.team.as_ref());
        if self.mode.shows_preview() {
            note.refresh_preview_if_stale();
        }
        let id = note.id;
        let (editor_id, scroll_id) = (note.editor_id(), note.scroll_id());
        if outcome.performed.message.is_some() {
            self.status = outcome.performed.message;
        }
        let mut tasks = vec![start_timers(id, outcome.performed.timers)];
        if outcome.focus
            && let Some(editor_id) = editor_id
        {
            tasks.push(operation::focus(editor_id));
        }
        if outcome.settle {
            tasks.push(Task::perform(
                timer::after(std::time::Duration::from_millis(20)),
                |()| Message::Settle,
            ));
        }
        if let Some(dy) = outcome.scroll
            && let Some(scroll_id) = scroll_id
        {
            tasks.push(operation::scroll_by(scroll_id, iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: dy }));
        }
        if outcome.edge_step {
            tasks.push(Task::perform(timer::after(live::EDGE_STEP), |()| {
                Message::Live(live::Message::EdgeScroll)
            }));
        }
        if let Some((task, at)) = outcome.menu {
            self.menu = Some(StatusMenu { task, at });
        }
        if let Some(uri) = outcome.open {
            tasks.push(self.follow_link(&uri));
        }
        Task::batch(tasks)
    }

    fn settings_message(&mut self, message: SettingsMessage) -> Task<Message> {
        match message {
            SettingsMessage::Open => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                self.settings = Some(SettingsForm {
                    crew: ws.crew_folder.clone(),
                    compact: theme::compact(),
                    error: None,
                    statuses: ws.team.as_ref().map(|f| f.statuses().iter().map(StatusRow::from).collect()).unwrap_or_default(),
                    statuses_error: None,
                });
                Task::none()
            }
            SettingsMessage::Close => {
                self.settings = None;
                theme::set_compact(settings::prefs().compact);
                Task::none()
            }
            SettingsMessage::Crew(value) => {
                if let Some(form) = &mut self.settings {
                    form.crew = value;
                    form.error = None;
                }
                Task::none()
            }
            SettingsMessage::Browse => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                // Start in the folder already set, if it's there.
                let current = self.settings.as_ref().map(|f| f.crew.trim().trim_matches('/').to_owned()).unwrap_or_default();
                let start = Some(ws.vault.path(&current)).filter(|p| !current.is_empty() && p.is_dir()).unwrap_or_else(|| ws.vault.root.clone());
                Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Choose the crew folder (inside the vault)")
                            .set_directory(start)
                            .pick_folder()
                            .await
                            .map(|handle| handle.path().to_path_buf())
                    },
                    |picked| Message::Settings(SettingsMessage::Picked(picked)),
                )
            }
            SettingsMessage::Compact(on) => {
                // Applies at once, so you can see it; Cancel puts it back.
                if let Some(form) = &mut self.settings {
                    form.compact = on;
                }
                theme::set_compact(on);
                Task::none()
            }
            SettingsMessage::Status(i, field, value) => {
                if let Some(form) = &mut self.settings
                    && let Some(row) = form.statuses.get_mut(i)
                {
                    match field {
                        StatusField::Char => row.ch = value,
                        StatusField::Symbol => row.symbol = value,
                        StatusField::Label => row.label = value,
                    }
                    form.statuses_error = None;
                }
                Task::none()
            }
            SettingsMessage::StatusMove(i, up) => {
                if let Some(form) = &mut self.settings {
                    let j = if up { i.checked_sub(1) } else { Some(i + 1) };
                    if let Some(j) = j.filter(|&j| j < form.statuses.len()) {
                        form.statuses.swap(i, j);
                    }
                    form.statuses_error = None;
                }
                Task::none()
            }
            SettingsMessage::StatusRemove(i) => {
                if let Some(form) = &mut self.settings
                    && i < form.statuses.len()
                {
                    form.statuses.remove(i);
                    form.statuses_error = None;
                }
                Task::none()
            }
            SettingsMessage::StatusAdd => {
                if let Some(form) = &mut self.settings {
                    // A new list starts from the built-in two.
                    if form.statuses.is_empty() {
                        form.statuses = status::Format::builtin().statuses().iter().map(StatusRow::from).collect();
                    } else {
                        form.statuses.insert(form.statuses.len().saturating_sub(1), StatusRow::default());
                    }
                    form.statuses_error = None;
                }
                Task::none()
            }
            SettingsMessage::Picked(None) => Task::none(),
            SettingsMessage::Picked(Some(path)) => {
                let Some(ws) = &self.workspace else {
                    return Task::none();
                };
                let Some(form) = &mut self.settings else {
                    return Task::none();
                };
                let root = std::fs::canonicalize(&ws.vault.root).unwrap_or_else(|_| ws.vault.root.clone());
                let picked = std::fs::canonicalize(&path).unwrap_or(path);
                match picked.strip_prefix(&root) {
                    Ok(rel) if rel.as_os_str().is_empty() => {
                        form.error = Some("That's the vault itself; pick a folder inside it".into());
                    }
                    Ok(rel) => {
                        form.crew = rel.to_string_lossy().replace('\\', "/");
                        form.error = None;
                    }
                    Err(_) => {
                        form.error = Some(format!("That folder isn't inside this vault ({})", ws.vault.root.display()));
                    }
                }
                Task::none()
            }
            SettingsMessage::Save => {
                let Some(mut form) = self.settings.take() else {
                    return Task::none();
                };
                let statuses = match statuses_from(&form.statuses) {
                    Ok(statuses) => statuses,
                    Err(why) => {
                        form.statuses_error = Some(why);
                        self.settings = Some(form);
                        return Task::none();
                    }
                };
                let folder = form.crew.replace('\\', "/").trim().trim_matches('/').to_owned();
                let folder = if folder.is_empty() { crew::FOLDER.to_owned() } else { folder };
                // This computer's preferences.
                let prefs = settings::Prefs { compact: form.compact, ..settings::prefs() };
                if prefs != settings::prefs() {
                    settings::save_prefs(prefs);
                }
                theme::set_compact(form.compact);
                let Some(ws) = &mut self.workspace else {
                    return Task::none();
                };
                let team_was: Vec<status::Status> = ws.team.as_ref().map(|f| f.statuses().to_vec()).unwrap_or_default();
                let crew_changed = folder != ws.crew_folder;
                let team_changed = statuses != team_was;
                if !crew_changed && !team_changed {
                    return Task::none();
                }
                // One write for both.
                let change = |text: &str| -> String {
                    let text = if crew_changed { crew::set_frontmatter(text, crew::SETTING, &folder) } else { text.to_owned() };
                    if team_changed { status::set_statuses(&text, &statuses) } else { text }
                };
                let exists = ws.vault.note(SETTINGS_NOTE).is_some();
                let task = if exists {
                    let Some(text) = self.current_text(SETTINGS_NOTE) else {
                        self.status = Some("⚠ Couldn't read _settings.md".into());
                        return Task::none();
                    };
                    let new = change(&text);
                    let save = self.put_text(SETTINGS_NOTE, &new);
                    Task::batch([save, self.note_changed(SETTINGS_NOTE)])
                } else {
                    let path = ws.vault.path(SETTINGS_NOTE);
                    let text = change("");
                    if let Err(error) = obsession_core::write::atomic_write(&path, text.as_bytes()) {
                        self.status = Some(format!("⚠ Couldn't create _settings.md: {error}"));
                        return Task::none();
                    }
                    let root = ws.vault.root.clone();
                    Task::perform(timer::on_thread(move || Vault::scan(&root).map_err(|e| e.to_string())), Message::VaultRefreshed)
                };
                let Some(ws) = &mut self.workspace else {
                    return task;
                };
                ws.crew_folder = folder.clone();
                ws.team = status::Format::from_statuses(statuses.clone());
                ws.load_crew();
                // The open notes' statuses follow, unless they have their own.
                for note in ws.tabs.notes_mut() {
                    note.refresh_format(ws.team.as_ref());
                }
                let n = ws.crew.len();
                let mut said = Vec::new();
                if crew_changed {
                    said.push(format!("Crew folder: {folder} · {n} {}", if n == 1 { "person" } else { "people" }));
                }
                if team_changed {
                    said.push(match statuses.len() {
                        0 => "Statuses: the default [ ] / [x]".to_owned(),
                        k => format!("Statuses: {k} for the team"),
                    });
                }
                self.status = Some(format!("{} · saved in _settings.md", said.join(" · ")));
                self.refresh_links();
                self.rebuild_graph();
                task
            }
        }
    }

    /// The team's statuses on the Settings page: a row each (character,
    /// symbol, label; up, down, remove), and "+ Add status".
    fn view_status_rows<'a>(&'a self, form: &'a SettingsForm) -> Element<'a, Message> {
        let field = |value: &'a str, placeholder: &'a str, width: f32, i: usize, which: StatusField| {
            iced::widget::text_input(placeholder, value)
                .on_input(move |v| Message::Settings(SettingsMessage::Status(i, which, v)))
                .on_submit(Message::Settings(SettingsMessage::Save))
                .padding([5, 6])
                .size(theme::SMALL)
                .width(iced::Length::Fixed(width))
                .style(theme::search)
        };
        let small = |label: &'static str, message: Option<SettingsMessage>| {
            button(text(label).size(theme::SMALL))
                .on_press_maybe(message.map(Message::Settings))
                .padding([3, 8])
                .style(theme::tool(false))
        };
        let last = form.statuses.len().saturating_sub(1);
        let mut rows = column![].spacing(4);
        if form.statuses.is_empty() {
            rows = rows.push(text("None: notes use the default [ ] to do / [x] done.").size(theme::SMALL).color(theme::FAINT));
        }
        for (i, row) in form.statuses.iter().enumerate() {
            let finished = i == last;
            rows = rows.push(
                row![
                    text("[").size(theme::SMALL).color(theme::MUTED),
                    field(&row.ch, " ", 28.0, i, StatusField::Char),
                    text("]").size(theme::SMALL).color(theme::MUTED),
                    field(&row.symbol, "✅", 52.0, i, StatusField::Symbol),
                    field(&row.label, if finished { "done" } else { "label" }, 190.0, i, StatusField::Label),
                    small("↑", (i > 0).then_some(SettingsMessage::StatusMove(i, true))),
                    small("↓", (i < last).then_some(SettingsMessage::StatusMove(i, false))),
                    small("×", Some(SettingsMessage::StatusRemove(i))),
                    text(if finished { "finished" } else { "" }).size(11).color(theme::FAINT),
                ]
                .spacing(6)
                .align_y(iced::Center),
            );
        }
        rows = rows.push(small("+ Add status", Some(SettingsMessage::StatusAdd)));
        if let Some(why) = &form.statuses_error {
            rows = rows.push(text(format!("⚠ {why}")).size(theme::SMALL).color(theme::WARNING));
        }
        rows.into()
    }

    fn view_settings<'a>(&'a self, form: &'a SettingsForm, ws: &'a Workspace) -> Element<'a, Message> {
        let wanted = form.crew.replace('\\', "/").trim().trim_matches('/').to_lowercase();
        // Folders to pick from: those whose path contains what's typed.
        let folders: Vec<&str> = ws
            .vault
            .entries
            .iter()
            .filter(|e| e.kind == Kind::Folder)
            .map(|e| &*e.rel)
            .filter(|rel| wanted.is_empty() || rel.to_lowercase().contains(&wanted))
            .take(8)
            .collect();
        let folder = if wanted.is_empty() { crew::FOLDER.to_owned() } else { form.crew.trim().trim_matches('/').to_owned() };
        let seats = crew::seats(&folder, ws.vault.entries.iter().map(|e| (&*e.rel, e.kind == Kind::Folder)));
        let found = ws.vault.entries.iter().any(|e| e.kind == Kind::Folder && e.rel.eq_ignore_ascii_case(&folder));
        let preview = match (found, seats.len()) {
            (false, _) => format!("No folder {folder} yet: crew cards will be created there"),
            (true, 0) => "No one in it yet".to_owned(),
            (true, n) => {
                let names: Vec<String> = seats.iter().take(6).map(|s| format!("@{}", s.key)).collect();
                let more = if n > 6 { format!(" and {} more", n - 6) } else { String::new() };
                format!("{n} {}: {}{more}", if n == 1 { "person" } else { "people" }, names.join(", "))
            }
        };
        let mut picks = column![].spacing(2);
        if !folders.is_empty() {
            picks = picks.push(text("Or pick one of these:").size(11).color(theme::FAINT));
        }
        for rel in folders {
            picks = picks.push(
                button(text(rel).size(theme::SMALL).color(theme::TEXT))
                    .on_press(Message::Settings(SettingsMessage::Crew(rel.to_owned())))
                    .padding([4, 10])
                    .width(Fill)
                    .style(theme::row(rel.eq_ignore_ascii_case(&folder))),
            );
        }
        let panel = column![
            text("Settings").size(18).color(theme::HEADING),
            text("Saved in _settings.md at the vault root, so everyone using this vault shares them.")
                .size(theme::SMALL)
                .color(theme::MUTED),
            rule::horizontal(1),
            text("Crew folder").size(theme::TEXT_SIZE).color(theme::HEADING),
            text("Each note in it is a person (Members/ika.md), and so is each folder in it (Members/Adam/, whose card is Members/Adam/Adam.md).")
                .size(theme::SMALL)
                .color(theme::MUTED),
            row![
                iced::widget::text_input("_crew", &form.crew)
                    .on_input(|v| Message::Settings(SettingsMessage::Crew(v)))
                    .on_submit(Message::Settings(SettingsMessage::Save))
                    .padding(8)
                    .size(theme::SMALL)
                    .style(theme::search),
                button(text("Browse…").size(theme::SMALL))
                    .on_press(Message::Settings(SettingsMessage::Browse))
                    .padding([7, 14])
                    .style(theme::tool(false)),
            ]
            .spacing(8)
            .align_y(iced::Center),
            match &form.error {
                Some(e) => text(format!("⚠ {e}")).size(theme::SMALL).color(theme::WARNING),
                None => text(preview).size(theme::SMALL).color(theme::MENTION),
            },
            picks,
            rule::horizontal(1),
            text("Status format").size(theme::TEXT_SIZE).color(theme::HEADING),
            text("Click order, top to bottom; the last one counts as finished. Notes with their own statuses: keep them.")
                .size(theme::SMALL)
                .color(theme::MUTED),
            self.view_status_rows(form),
            rule::horizontal(1),
            text("This computer").size(theme::TEXT_SIZE).color(theme::HEADING),
            iced::widget::checkbox(form.compact)
                .label("Compact layout: tighter toolbar, file tree and panels")
                .on_toggle(|on| Message::Settings(SettingsMessage::Compact(on)))
                .text_size(theme::SMALL)
                .size(16),
            row![
                Space::new().width(Fill),
                button(text("Cancel").size(theme::SMALL))
                    .on_press(Message::Settings(SettingsMessage::Close))
                    .padding([5, 14])
                    .style(theme::tool(false)),
                button(text("Save").size(theme::SMALL))
                    .on_press(Message::Settings(SettingsMessage::Save))
                    .padding([5, 14])
                    .style(theme::tool(true)),
            ]
            .spacing(8),
        ]
        .spacing(10);
        let popup = container(panel).padding(18).width(iced::Length::Fixed(560.0)).style(theme::popup);
        iced::widget::opaque(
            iced::widget::mouse_area(
                container(iced::widget::opaque(popup))
                    .padding(iced::Padding::new(0.0).top(80.0))
                    .center_x(Fill)
                    .height(Fill)
                    .style(theme::backdrop),
            )
            .on_press(Message::Settings(SettingsMessage::Close)),
        )
    }

    /// Adds `@member` to the end of task `row` on node card `card`.
    fn assign(&mut self, member: &str, card: usize, row: usize) -> Task<Message> {
        let Some(graph) = &self.graph else {
            return Task::none();
        };
        let Some(c) = graph.cards.get(card) else {
            return Task::none();
        };
        let (Some(rel), Some(t)) = (c.rel.clone(), c.tasks.get(row)) else {
            return Task::none();
        };
        let (line, title) = (t.line, t.text.clone());
        let Some(text) = self.current_text(&rel) else {
            return Task::none();
        };
        let mut lines: Vec<&str> = text.split('\n').collect();
        let Some(old) = lines.get(line).copied() else {
            return Task::none();
        };
        let Some(new) = crew::add_mention(old, member) else {
            self.status = Some(format!("@{member} is already on “{title}”"));
            return Task::none();
        };
        lines[line] = &new;
        let changed = lines.join("\n");
        let what = format!("Added @{member} to “{title}” in {}", rel.trim_end_matches(".md"));
        self.edit_elsewhere(&rel, &text, &changed, what)
    }

    /// Changes a note other than the open one from the open note's view
    /// (the graph): saved at once, and undoable from here with Ctrl+Z.
    fn edit_elsewhere(&mut self, rel: &str, before: &str, after: &str, what: String) -> Task<Message> {
        let change = history::Change {
            rel: rel.to_owned(),
            before: before.to_owned(),
            after: after.to_owned(),
        };
        self.edit_files(vec![change], what, false)
    }

    /// Changes notes other than the open one as one undo step. `joined`:
    /// an edit of the open note follows, and undoes with it.
    fn edit_files(&mut self, files: Vec<history::Change>, what: String, joined: bool) -> Task<Message> {
        let open = self.open_fingerprint();
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let open_rel = ws.tabs.note().map(|n| n.rel.to_string());
        let files: Vec<history::Change> = files.into_iter().filter(|f| Some(&f.rel) != open_rel.as_ref()).collect();
        let puts: Vec<(String, String)> = files.iter().map(|f| (f.rel.clone(), f.after.clone())).collect();
        if let Some(open) = open {
            ws.elsewhere.push(history::Step {
                files,
                open,
                what: what.clone(),
                joined,
            });
        }
        self.status = Some(what);
        self.put_files(&puts)
    }

    /// Puts text in other notes and brings what depends on them up to date.
    fn put_files(&mut self, files: &[(String, String)]) -> Task<Message> {
        let mut tasks = Vec::new();
        for (rel, text) in files {
            tasks.push(self.put_text(rel, text));
            tasks.push(self.note_changed(rel));
        }
        self.refresh_links();
        self.rebuild_graph();
        Task::batch(tasks)
    }

    /// How many links in `source` lead to the note `target`.
    fn links_to(&mut self, source: &str, target: &str) -> usize {
        let Some(text) = self.current_text(source) else {
            return 0;
        };
        let Some(ws) = &self.workspace else {
            return 0;
        };
        links::links(&text)
            .iter()
            .filter(|l| leads_to(&ws.vault, source, l, target))
            .count()
    }

    /// Removes the links in `u.source` that lead to `u.target`, keeping
    /// their words.
    fn unlink(&mut self, u: &Unlinking) -> Task<Message> {
        let Some(text) = self.current_text(&u.source) else {
            return Task::none();
        };
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        let Some((new, count)) = links::remove_links(&text, |l| leads_to(&ws.vault, &u.source, l, &u.target)) else {
            self.status = Some("That link is gone already".into());
            return Task::none();
        };
        let what = format!(
            "Removed {} to [[{}]] from {}",
            if count == 1 { "the link".to_owned() } else { format!("{count} links") },
            u.target.trim_end_matches(".md"),
            u.source.trim_end_matches(".md"),
        );
        self.edit_elsewhere(&u.source, &text, &new, what)
    }

    /// A click on `@name`: open their crew card, or create it.
    fn open_crew(&mut self, name: &str) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let key = crew::key_of(name);
        let known = ws.crew.iter().find(|m| m.key == key);
        if let Some(m) = known.filter(|m| m.exists) {
            let rel: Box<str> = m.rel.clone().into();
            return self.open(rel);
        }
        // A person's folder without its card yet gets one named like the
        // folder; someone new gets one in the crew folder's style.
        let (rel, name) = match known {
            Some(m) => (m.rel.clone(), m.name.clone()),
            None => (crew::new_card_rel(&ws.crew_folder, name, ws.crew_as_folders()), name.to_owned()),
        };
        let name = name.as_str();
        let path = ws.vault.path(&rel);
        let created = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::OpenOptions::new().write(true).create_new(true).open(&path))
            .and_then(|mut f| std::io::Write::write_all(&mut f, crew::template(name).as_bytes()));
        if let Err(error) = created {
            self.status = Some(format!("Couldn't create a card for @{name}: {error}"));
            return Task::none();
        }
        // Known to the store at once, so the watcher's event for it isn't
        // taken for another app's edit.
        let _ = ws.store.get(&rel);
        self.status = Some(format!("Created a crew card for @{name}"));
        let root = ws.vault.root.clone();
        let rel: Box<str> = rel.into();
        let save = self.save_now();
        Task::batch([
            save,
            Task::perform(
                timer::on_thread(move || Vault::scan(root).map_err(|e| e.to_string())),
                move |result| Message::Rescanned(result, rel.clone()),
            ),
        ])
    }

    /// Shows `@name` suggestions when the caret is right after `@` or a
    /// partly typed name.
    fn update_completion(&mut self) {
        let Some(ws) = &mut self.workspace else { return };
        let Some(note) = ws.tabs.note_mut() else { return };
        let matches: Vec<(String, String, String)> = match note.mention_prefix() {
            Some(typed) => {
                let t = typed.to_lowercase();
                let mut found: Vec<(String, String, String)> = ws
                    .crew
                    .iter()
                    .filter(|m| m.key.starts_with(&t) || m.name.to_lowercase().split_whitespace().any(|w| w.starts_with(&t)))
                    .map(|m| (m.key.clone(), m.name.clone(), m.role.clone()))
                    .collect();
                // An exact, finished name needs no suggestion.
                if found.len() == 1 && found[0].0 == t {
                    found.clear();
                }
                found.truncate(6);
                self.completion = Some(Completion { typed, matches: Vec::new() });
                found
            }
            None => Vec::new(),
        };
        let on = !matches.is_empty();
        note.set_completing(on);
        match (&mut self.completion, on) {
            (Some(c), true) => c.matches = matches,
            _ => self.completion = None,
        }
    }

    fn follow_link(&mut self, uri: &str) -> Task<Message> {
        if let Some(name) = uri.strip_prefix('@') {
            return self.open_crew(name);
        }
        if let Some(dest) = uri.strip_prefix(obsession_core::preview::WIKI_SCHEME) {
            let dest = dest.split('|').next().unwrap_or(dest);
            let (target, sub) = match dest.split_once('#') {
                Some((target, sub)) => (target.trim(), Some(sub.trim().to_owned())),
                None => (dest.trim(), None),
            };
            return self.follow_note(target, sub, true);
        }
        if uri.starts_with("https://") || uri.starts_with("http://") || uri.starts_with("mailto:") {
            let _ = std::process::Command::new("rundll32")
                .args(["url.dll,FileProtocolHandler", uri])
                .spawn();
            return Task::none();
        }
        match links::note_url(uri) {
            Some((target, sub)) => self.follow_note(&target, sub, false),
            None => {
                self.status = Some(format!("Can't open {uri}"));
                Task::none()
            }
        }
    }

    /// Opens what a link to `target` (`#sub`) leads to, from the open note.
    /// A `[[wiki link]]` to a note that doesn't exist creates it, as in
    /// Obsidian (at the path the link names, from the vault root).
    fn follow_note(&mut self, target: &str, sub: Option<String>, create: bool) -> Task<Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let from = ws.tabs.note().map(|n| n.rel.clone());
        let jump = sub.map(Jump::Section);
        if target.is_empty() {
            // `[[#heading]]`: this note.
            return match from {
                Some(rel) => self.open_at(rel, jump),
                None => Task::none(),
            };
        }
        match ws.vault.resolve_from(target, from.as_deref()) {
            Resolved::One(entry) => {
                let rel = entry.rel.clone();
                self.open_at(rel, jump)
            }
            Resolved::Ambiguous { picked, count } => {
                let rel = picked.rel.clone();
                let task = self.open_at(rel.clone(), jump);
                self.status = Some(format!(
                    "⚠ [[{target}]] matches {count} notes; opened {}. Add part of the folder path to pick one.",
                    rel.trim_end_matches(".md")
                ));
                task
            }
            Resolved::Attachment(found) => {
                // Opens in the app Windows uses for that kind of file.
                let path = found.map(|rel| ws.vault.path(rel));
                match path {
                    Some(path) if path.is_file() => {
                        let _ = std::process::Command::new("rundll32")
                            .arg("url.dll,FileProtocolHandler")
                            .arg(&path)
                            .spawn();
                    }
                    _ => self.status = Some(format!("Can't find {target} in the vault")),
                }
                Task::none()
            }
            Resolved::NotFound if create => {
                let rel = match vault::note_rel_from_input(target) {
                    Ok(rel) => rel,
                    Err(error) => {
                        self.status = Some(format!("Can't create [[{target}]]: {error}"));
                        return Task::none();
                    }
                };
                match vault::create_note(&ws.vault.root, &rel) {
                    Ok(()) => {
                        let _ = ws.store.get(&rel);
                        self.status = Some(format!("Created {rel}"));
                        let root = ws.vault.root.clone();
                        let rel: Box<str> = rel.into();
                        let save = self.save_now();
                        Task::batch([
                            save,
                            Task::perform(
                                timer::on_thread(move || Vault::scan(root).map_err(|e| e.to_string())),
                                move |result| Message::Rescanned(result, rel.clone()),
                            ),
                        ])
                    }
                    Err(error) => {
                        self.status = Some(format!("Couldn't create {rel}: {error}"));
                        Task::none()
                    }
                }
            }
            Resolved::NotFound => {
                self.status = Some(format!("Can't find {target}"));
                Task::none()
            }
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let watch = self
            .workspace
            .as_ref()
            .map_or_else(Subscription::none, |ws| watch::watch(ws.vault.root.clone()).map(Message::Fs));
        // Only while a selection is dragged: the pointer anywhere in the
        // window, for scrolling at the page's edges.
        let dragging = self.workspace.as_ref().and_then(|ws| ws.tabs.note()).is_some_and(Note::live_dragging);
        let pointer = if dragging {
            event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::Live(live::Message::Pointer(position)))
                }
                _ => None,
            })
        } else {
            Subscription::none()
        };
        // Only while the file tree's edge is dragged: the pointer anywhere.
        let resizing = if self.resizing_sidebar {
            event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Message::SidebarDrag(position.x)),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        // Only while a tab is held by its title: the pointer anywhere.
        let tab_held = if self.tab_drag.is_some() {
            event::listen_with(|event, _, window| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::Pane(panes::Message::DragMove(window, position)))
                }
                _ => None,
            })
        } else {
            Subscription::none()
        };
        // Dev: the raw pointer, per window.
        #[cfg(debug_assertions)]
        let raw = if std::env::var_os("OBSESSION_DEV_PANES").is_some() {
            event::listen_with(|event, status, window| {
                if let iced::Event::Mouse(
                    e @ (iced::mouse::Event::ButtonPressed(_)
                    | iced::mouse::Event::CursorEntered
                    | iced::mouse::Event::CursorLeft
                    | iced::mouse::Event::CursorMoved { .. }),
                ) = &event
                {
                    eprintln!("raw {window:?} {e:?} {status:?}");
                }
                None
            })
        } else {
            Subscription::none()
        };
        #[cfg(not(debug_assertions))]
        let raw = Subscription::none();
        Subscription::batch([
            raw,
            watch,
            pointer,
            resizing,
            tab_held,
            event::listen_with(shortcut_from_event).map(Message::Shortcut),
            window::close_requests().map(Message::CloseRequested),
            event::listen_with(|event, _, _| match event {
                iced::Event::Window(window::Event::Rescaled(scale)) => Some(Message::ScaleFactor(scale)),
                _ => None,
            }),
            // Where each window is and how big, and which has the focus (not
            // every window event: a redraw must not wake the app).
            event::listen_with(|event, _, id| match event {
                iced::Event::Window(
                    e @ (window::Event::Opened { .. }
                    | window::Event::Moved(_)
                    | window::Event::Resized(_)
                    | window::Event::Focused),
                ) => Some(Message::Window(id, e)),
                _ => None,
            }),
            event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::Modifiers(m)),
                // The mouse's own back and forward buttons.
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Back)) => {
                    Some(Message::Shortcut(Shortcut::History(false)))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Forward)) => {
                    Some(Message::Shortcut(Shortcut::History(true)))
                }
                _ => None,
            }),
            // The left button's release, always (see `Message::LeftUp`).
            event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Message::LeftUp),
                _ => None,
            }),
        ])
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        let main: Element<'_, Message> = match &self.workspace {
            // A window of its own: its header and panes.
            Some(ws) if id != self.main_window => self.view_window(ws, id),
            None if id != self.main_window => Space::new().into(),
            None => self.view_welcome(),
            Some(ws) => {
                let sidebar = container(
                    ws.tree
                        .view(&ws.vault, ws.tabs.note().map(|n| &*n.rel), if self.show_sidebar { self.sidebar_width } else { 0.0 })
                        .map(Message::Sidebar),
                )
                .style(theme::panel)
                .height(Fill);
                // Its right edge: a line that lights up under the pointer,
                // dragged to resize the tree.
                let lit = self.sidebar_edge || self.resizing_sidebar;
                let edge = iced::widget::mouse_area(
                    container(
                        container(Space::new().width(if !self.show_sidebar { 0 } else if lit { 2 } else { 1 }).height(Fill))
                            .style(move |_: &iced::Theme| container::Style {
                                background: Some(iced::Background::Color(if lit { theme::ACCENT } else { theme::LINE })),
                                ..container::Style::default()
                            }),
                    )
                    .center_x(iced::Length::Fixed(if self.show_sidebar { 7.0 } else { 0.0 }))
                    .height(Fill),
                )
                .on_press(Message::SidebarGrab)
                .on_enter(Message::SidebarEdgeHover(true))
                .on_exit(Message::SidebarEdgeHover(false))
                .interaction(iced::mouse::Interaction::ResizingHorizontally);
                let edge: Element<'_, Message> = if self.resizing_sidebar {
                    edge.into()
                } else {
                    iced::widget::tooltip(
                        edge,
                        container(text("Drag to resize").size(theme::SMALL).color(theme::TEXT))
                            .padding([4, 8])
                            .style(theme::popup),
                        iced::widget::tooltip::Position::FollowCursor,
                    )
                    .gap(4)
                    .into()
                };

                let page = self.view_panes(ws, self.main_window);
                // Hidden, the tree and its edge stay in the layout at no
                // width (their own widths are 0): the same widgets in the
                // same places, so the page keeps its scroll and focus. (A
                // zero-width container around them instead sent the page
                // back to the top.)
                let sidebar = container(sidebar).clip(true);
                let edge = container(edge).clip(true);
                let mut middle = row![self.view_rail(ws), sidebar, edge, page].height(Fill);
                if ws.runs.show {
                    middle = middle.push(rule::vertical(1)).push(ws.runs.view().map(Message::Runs));
                } else if self.show_backlinks && ws.tabs.note().is_some() && !(self.editor.is_some() && self.show_graph) {
                    middle = middle.push(rule::vertical(1)).push(
                        ws.backlinks
                            .view(ws.indexed, ws.search_building && ws.backlinks.want_unlinked)
                            .map(Message::Backlinks),
                    );
                }
                column![self.view_toolbar(ws), middle, self.view_status(ws)].into()
            }
        };

        if let Some(label) = self.view_drag_label(id) {
            return stack![main, label].into();
        }
        if let Some(menu) = self.view_tab_menu(id) {
            return stack![main, menu].into();
        }
        if id == self.main_window
            && let Some(ws) = &self.workspace
            && let Some(over) = ws.tree.overlay(&ws.vault, self.window)
        {
            return stack![main, over.map(Message::Sidebar)].into();
        }
        // Popups show in the window with the focused pane.
        let popups = self.workspace.as_ref().map_or(self.main_window, |ws| ws.panes.focus.window);
        if id != popups {
            return main;
        }
        let window_size = self.geometry.get(&id).map_or(self.window, |g| g.1);
        if let Some(switcher) = &self.vault_switcher {
            return stack![main, switcher.view().map(Message::VaultSwitcher)].into();
        }
        if let (Some(menu), Some(note)) = (
            &self.menu,
            self.workspace.as_ref().and_then(|ws| ws.tabs.note()),
        ) {
            return stack![main, menu.view(&note.format, window_size).map(Message::StatusMenu)]
                .into();
        }
        if let Some(form) = &self.new_note {
            return stack![main, form.view().map(Message::NewNote)].into();
        }
        if let Some((picker, _)) = &self.picker {
            return stack![main, picker.view().map(Message::Picker)].into();
        }
        if let (Some(form), Some(ws)) = (&self.settings, &self.workspace) {
            return stack![main, self.view_settings(form, ws)].into();
        }
        if let (Some(find), Some(ws)) = (&self.find, &self.workspace) {
            return stack![main, find.view(ws.search.is_some()).map(Message::Find)].into();
        }
        if let Some(u) = &self.unlinking {
            let links = if u.count == 1 { "the link".to_owned() } else { format!("the {} links", u.count) };
            let question = format!(
                "Remove {links} to [[{}]] from {}?",
                u.target.trim_end_matches(".md"),
                u.source.trim_end_matches(".md")
            );
            let buttons = row![
                Space::new().width(Fill),
                button(text("Cancel").size(theme::SMALL)).padding([5, 12]).style(theme::tool(false)).on_press(Message::Unlink(false)),
                button(text("Remove").size(theme::SMALL)).padding([5, 12]).style(theme::tool(true)).on_press(Message::Unlink(true)),
            ]
            .spacing(8);
            let body = column![
                text(question).size(theme::TEXT_SIZE).color(theme::HEADING),
                text("The words stay; only the link goes. Ctrl+Z puts it back.").size(theme::SMALL).color(theme::FAINT),
                buttons,
            ]
            .spacing(10);
            let popup = container(body).padding(16).width(iced::Length::Fixed(460.0)).style(theme::popup);
            let backdrop = iced::widget::mouse_area(
                container(iced::widget::opaque(popup))
                    .padding(iced::Padding::new(0.0).top(120.0))
                    .center_x(Fill)
                    .height(Fill)
                    .style(theme::backdrop),
            )
            .on_press(Message::Unlink(false));
            return stack![main, iced::widget::opaque(backdrop)].into();
        }
        if let Some(a) = &self.assigning {
            let mut list = column![
                text(format!("Give @{} which task in {}?", a.member, a.title)).size(theme::TEXT_SIZE).color(theme::HEADING)
            ]
            .spacing(4);
            for (row, task, has) in &a.tasks {
                let label = if *has { format!("{task}  · already theirs") } else { task.clone() };
                let b = button(text(label).size(theme::SMALL).color(if *has { theme::FAINT } else { theme::TEXT }))
                    .padding([5, 10])
                    .width(Fill)
                    .style(theme::row(false));
                list = list.push(if *has { b } else { b.on_press(Message::AssignTo(Some((a.card, *row)))) });
            }
            let popup = container(list).padding(14).width(iced::Length::Fixed(480.0)).style(theme::popup);
            let backdrop = iced::widget::mouse_area(
                container(iced::widget::opaque(popup))
                    .padding(iced::Padding::new(0.0).top(90.0))
                    .center_x(Fill)
                    .height(Fill)
                    .style(theme::backdrop),
            )
            .on_press(Message::AssignTo(None));
            return stack![main, iced::widget::opaque(backdrop)].into();
        }
        match (&self.switcher, &self.workspace) {
            (Some(switcher), Some(ws)) => {
                stack![main, switcher.view(&ws.vault).map(Message::Switcher)].into()
            }
            // Always a stack, so the window's widgets keep their state (focus,
            // scroll) when a popup opens or closes.
            _ => stack![main].into(),
        }
    }

    /// The graph's own tools, in a small bar in the graph's top-left corner
    /// (the top toolbar is the same for notes and graphs). In the function
    /// editor only the run button shows.
    /// What a pane's page shows for its front note: the graph (or the
    /// function editor over it) if `graph`, else the note in `mode`.
    fn view_body<'a>(
        &'a self,
        ws: &'a Workspace,
        note: &'a Note,
        mode: Mode,
        graph: Option<&'a graph::Graph>,
        editor: Option<&'a Editor>,
    ) -> Element<'a, Message> {
        let source = || {
            note.view_editor().map(|editor| -> Element<'_, Message> {
                right_click::right_click(
                    editor.map(|event| match event {
                        note::SourceEvent::Action(action) => Message::Edit(action),
                        note::SourceEvent::Complete => Message::CompleteMention(None),
                    }),
                    Message::EditorRightClick,
                )
                .into()
            })
        };
        let graph = graph.map(|g| {
            let canvas = match editor {
                Some(editor) => editor.view().map(Message::Editor),
                None => g.view().map(Message::Graph),
            };
            // Always two layers, so the canvas keeps its pan and zoom
            // whether or not the bar has buttons.
            stack![canvas, self.view_graph_bar(ws, note, editor.is_some())].into()
        });
        let body = match mode {
            _ if graph.is_some() => graph,
            Mode::Live | Mode::Reading => note.view_live(&self.pictures).map(|view| view.map(Message::Live)),
            Mode::Source => source(),
            Mode::Split => source().map(|editor| {
                let mirror: Element<'_, Message> = match note.view_mirror(&self.pictures) {
                    Some(view) => view.map(Message::Live),
                    None => Space::new().into(),
                };
                row![container(editor).width(Fill), rule::vertical(1), container(mirror).width(Fill)].into()
            }),
        };
        // set_mode keeps the note's body in step with the mode, so this is
        // only a fallback.
        body.unwrap_or_else(|| Space::new().into())
    }

    /// `@name` suggestions, for the bottom of the focused page.
    fn view_completion(&self) -> Option<Element<'_, Message>> {
        let c = self.completion.as_ref().filter(|c| !c.matches.is_empty())?;
        let mut list = column![text(format!("@{}…  Tab picks the first, or click", c.typed)).size(11).color(theme::FAINT)].spacing(2);
        for (k, (key, name, role)) in c.matches.iter().enumerate() {
            list = list.push(
                button(
                    row![
                        text(format!("@{key}")).size(theme::SMALL).color(theme::MENTION),
                        text(name.clone()).size(theme::SMALL).color(theme::TEXT),
                        text(role.clone()).size(theme::SMALL).color(theme::MUTED),
                    ]
                    .spacing(10),
                )
                .on_press(Message::CompleteMention(Some(key.clone())))
                .padding([3, 8])
                .width(Fill)
                .style(theme::row(k == 0)),
            );
        }
        let popup = container(list).padding(8).width(iced::Length::Fixed(380.0)).style(theme::popup);
        Some(container(popup).align_bottom(Fill).padding(iced::Padding::new(16.0).left(24.0)).into())
    }

    fn view_graph_bar<'a>(&'a self, ws: &'a Workspace, note: &'a Note, editor_open: bool) -> Element<'a, Message> {
        use icons::{Icon, tool_icon, tool_icon_with};
        let mut bar = row![].spacing(2).align_y(iced::Center);
        if !editor_open {
            bar = bar
                .push(tool_icon(Icon::FilePlus, "Add a node: a note on the graph", Message::AddNode))
                .push(tool_icon(Icon::Function, "Add a function node", Message::AddFunctionNode))
                .push((!ws.crew.is_empty()).then(|| {
                    let tip = if self.show_hand { "Hide the crew" } else { "Show the crew" };
                    tool_icon_with(Icon::Users, tip, Some(Message::ToggleHand), self.show_hand)
                }))
                .push({
                    let tip = if self.show_link_wires { "Hide the link wires" } else { "Show the link wires" };
                    tool_icon_with(Icon::Wire, tip, Some(Message::ToggleLinkWires), self.show_link_wires)
                });
        }
        let stale = ws.runs.stale_in(&note.rel);
        if stale > 0 {
            let functions = if stale == 1 { "function" } else { "functions" };
            bar = bar.push(icons::with_tooltip(
                button(
                    row![
                        icons::icon(Icon::Play, icons::TOOL_SIZE, theme::WARNING),
                        text(stale.to_string()).size(theme::SMALL).color(theme::WARNING),
                    ]
                    .spacing(4)
                    .align_y(iced::Center),
                )
                .on_press(Message::RunGraph)
                .padding(theme::icon_pad())
                .style(theme::icon_button(false)),
                &format!("Run {stale} out-of-date {functions}"),
            ));
        }
        let empty = editor_open && stale == 0;
        // Opaque: a click between the buttons doesn't reach the cards under
        // it. Only the bar itself; the rest of the canvas stays live.
        let bar: Element<'_, Message> = if empty {
            Space::new().into()
        } else {
            // A narrow graph wraps the buttons onto a second line.
            iced::widget::opaque(container(bar.wrap().vertical_spacing(2)).padding(3).style(theme::popup))
        };
        container(bar).padding(8).into()
    }

    fn view_toolbar<'a>(&'a self, ws: &'a Workspace) -> Element<'a, Message> {
        use icons::{Icon, Segment, tool_icon, tool_icon_with};
        let mode = |label: &'static str, tip: &'static str, mode: Mode| Segment {
            label,
            icon: None,
            tip,
            message: Message::SetMode(mode),
            selected: self.mode == mode,
        };
        let path = view_breadcrumb(ws.tabs.note());
        let sidebar_tip = if self.show_sidebar { "Hide the file tree" } else { "Show the file tree" };
        let runs_tip = if ws.runs.running { "Runs (running now)" } else { "Runs" };

        container(
            row![
                row![
                    tool_icon(Icon::PanelLeft, sidebar_tip, Message::ToggleSidebar),
                    tool_icon(Icon::FolderOpen, "Open folder (Ctrl+O)", Message::PickFolder),
                    tool_icon_with(
                        Icon::Search,
                        "Search (Ctrl+Shift+F)",
                        Some(Message::Shortcut(Shortcut::FindInVault)),
                        self.find.is_some(),
                    ),
                    tool_icon(Icon::FilePlus, "New note (Ctrl+N)", Message::StartNewNote),
                    tool_icon_with(
                        Icon::Settings,
                        "Settings",
                        Some(Message::Settings(SettingsMessage::Open)),
                        self.settings.is_some(),
                    ),
                ]
                .spacing(2)
                .align_y(iced::Center),
                // The path takes what's left and is cut off, never the buttons.
                container(path)
                    .padding([0, 6])
                    .width(Fill)
                    .clip(true),
                // As ZenNotes: the view words, then the icon tools beside them.
                icons::segments(vec![
                    mode("Live", "Live (Ctrl+E cycles the views)", Mode::Live),
                    mode("Source", "Source (Ctrl+E cycles the views)", Mode::Source),
                    mode("Split", "Split (Ctrl+E cycles the views)", Mode::Split),
                    mode("Reading", "Reading (Ctrl+E cycles the views)", Mode::Reading),
                ]),
                row![]
                    .push(self.graph.is_some().then(|| {
                        let tip = if self.show_graph { "Graph (click again for the text)" } else { "Graph" };
                        tool_icon_with(Icon::Graph, tip, Some(Message::ToggleGraph), self.show_graph)
                    }))
                    .push(icons::tool_icon_dot(
                        Icon::History,
                        runs_tip,
                        Message::ToggleRuns,
                        ws.runs.show,
                        ws.runs.running.then_some(theme::ACCENT),
                    ))
                    .push(tool_icon_with(
                        Icon::Link,
                        "Backlinks",
                        Some(Message::ToggleBacklinks),
                        self.show_backlinks && !ws.runs.show,
                    ))
                    .spacing(2)
                    .align_y(iced::Center),
            ]
            .spacing(theme::tool_gap())
            .align_y(iced::Center),
        )
        .padding(theme::bar_pad())
        .style(theme::status_bar)
        .into()
    }

    fn view_status<'a>(&'a self, ws: &'a Workspace) -> Element<'a, Message> {
        let saved = match ws.tabs.note() {
            Some(note) if note.unsynced || ws.store.is_dirty(&note.rel) => "Editing…",
            Some(_) => "Saved",
            None => "",
        };
        let statuses = match ws.tabs.note() {
            Some(note) => {
                let source = match note.source {
                    Source::Note => "this note",
                    Source::Settings => "_settings.md",
                    Source::Default => "default",
                };
                match note.unknown {
                    0 => format!("Statuses: {source}"),
                    n => format!("Statuses: {source} · ⚠ {n} unknown"),
                }
            }
            None => String::new(),
        };
        let stats = ws.store.stats();
        let info = format!(
            "{} KB in RAM · {} reads · {} writes · {} skipped",
            ws.store.bytes_in_ram().div_ceil(1024),
            stats.reads,
            stats.writes,
            stats.skipped_writes,
        );
        let message = self.status.as_deref().unwrap_or("Ctrl+N new · Ctrl+P find · Ctrl+Shift+F search · Ctrl+E view · Ctrl+O open");
        // On a crew card: their open mentions across the vault.
        let person = ws.tabs.note().filter(|n| crew::is_card(&n.rel, &ws.crew_folder)).and_then(|n| {
            let i = ws.crew.iter().position(|m| *m.rel == *n.rel)?;
            let m = &ws.crew[i];
            let count = ws.mentions.get(&m.key).copied().unwrap_or(0);
            let badge = ws.vault_badges()[i].map_or(String::new(), |b| format!(" · {}", b.label()));
            Some(format!("@{} · {count} open task{} in the vault{badge}", m.key, if count == 1 { "" } else { "s" }))
        });

        container(
            row![
                text(message).size(theme::SMALL),
                Space::new().width(Fill),
                text(person.unwrap_or_default()).size(theme::SMALL).color(theme::MENTION),
                text(statuses).size(theme::SMALL).color(theme::MUTED),
                text(info).size(theme::SMALL).color(theme::FAINT),
                text(saved).size(theme::SMALL),
            ]
            .spacing(16),
        )
        .padding(theme::tool_pad())
        .style(theme::status_bar)
        .into()
    }

    fn view_welcome(&self) -> Element<'_, Message> {
        let content = column![
            text("Obsession").size(32),
            text("Open a folder of markdown notes to start.").color(theme::MUTED),
            button(text("Open folder…"))
                .on_press(Message::PickFolder)
                .padding([8, 18])
                .style(theme::tool(true)),
            self.view_recent_vaults(),
            text(self.status.as_deref().unwrap_or(if self.scanning {
                "Reading the folder…"
            } else {
                ""
            }))
            .size(theme::SMALL)
            .color(theme::MUTED),
        ]
        .spacing(14)
        .align_x(iced::Center);

        container(content)
            .center(Fill)
            .style(theme::page)
            .into()
    }
}

/// Where to show a note once it's open.
#[derive(Debug, Clone)]
enum Jump {
    Line(usize),
    /// A `#heading` (or `#a#b`) or `^block`, as written after `#`.
    Section(String),
}

/// The open graph's own functions and the saved ones in `_funct.md`
/// (through the store, so it's read once).
fn load_library(ws: &mut Workspace, graph_text: &str) -> Library {
    let saved = if ws.vault.note(func::SAVED).is_some() {
        ws.store.get(func::SAVED).map(func::blocks).unwrap_or_default()
    } else {
        Vec::new()
    };
    Library {
        local: func::local_blocks(graph_text),
        saved,
    }
}


fn start_timers(id: u64, timers: Vec<(Timer, std::time::Duration)>) -> Task<Message> {
    Task::batch(timers.into_iter().map(|(timer, delay)| {
        Task::perform(timer::after(delay), move |()| Message::Timer(id, timer))
    }))
}

fn window_size() -> (f32, f32) {
    #[cfg(debug_assertions)]
    if let Some((w, h)) = std::env::var("OBSESSION_DEV_SIZE")
        .ok()
        .and_then(|s| s.split_once(',').map(|(w, h)| (w.parse().ok(), h.parse().ok())))
        .and_then(|(w, h)| w.zip(h))
    {
        return (w, h);
    }
    (1280.0, 800.0)
}

/// By default iced asks wgpu for every backend, and on Windows that loads both
/// the Vulkan and the DirectX 12 driver, which costs about 100 MB. Pick DX12
/// alone, on the low-power GPU. Setting `WGPU_BACKEND` or `WGPU_POWER_PREF`
/// yourself still overrides this.
/// Dev: `OBSESSION_DEV_MSAA=1` starts with 4× MSAA (to measure it).
fn dev_msaa() -> bool {
    cfg!(debug_assertions) && std::env::var_os("OBSESSION_DEV_MSAA").is_some()
}

fn graphics_defaults() {
    let defaults: &[(&str, &str)] = if cfg!(windows) {
        &[("WGPU_BACKEND", "dx12"), ("WGPU_POWER_PREF", "low")]
    } else {
        &[("WGPU_POWER_PREF", "low")]
    };
    for (key, value) in defaults {
        if std::env::var_os(key).is_none() {
            // SAFETY: called first thing in `main`, before any other thread
            // exists, so nothing can read the environment concurrently.
            unsafe { std::env::set_var(key, value) };
        }
    }
}

/// A note's path as a breadcrumb (as ZenNotes): folders muted, the note's
/// name bright.
fn view_breadcrumb(note: Option<&Note>) -> Element<'_, Message> {
    let mut path = row![].spacing(6).align_y(iced::Center);
    if let Some(note) = note {
        let rel = note.rel.trim_end_matches(".md");
        let mut parts = rel.split('/').peekable();
        while let Some(part) = parts.next() {
            let last = parts.peek().is_none();
            let word = text(part.to_owned()).size(theme::SMALL).wrapping(iced::widget::text::Wrapping::None);
            path = path.push(if last { word.color(theme::HEADING) } else { word.color(theme::MUTED) });
            if !last {
                path = path.push(icons::icon(icons::Icon::ChevronRight, 12.0, theme::FAINT));
            }
        }
    }
    path.into()
}

/// Maps key presses to shortcuts. Ctrl combinations count even when a text
/// field has the focus; plain keys only when nothing else used them.
fn shortcut_from_event(
    event: iced::Event,
    status: event::Status,
    _window: window::Id,
) -> Option<Shortcut> {
    let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
        return None;
    };
    #[cfg(debug_assertions)]
    if std::env::var_os("OBSESSION_DEV_KEYS").is_some() {
        eprintln!("key {key:?} {status:?}");
    }
    if key == Key::Named(Named::F2) {
        return Some(Shortcut::Rename);
    }
    if modifiers.alt() && !modifiers.command() {
        match key {
            Key::Named(Named::ArrowLeft) => return Some(Shortcut::History(false)),
            Key::Named(Named::ArrowRight) => return Some(Shortcut::History(true)),
            _ => {}
        }
    }
    if modifiers.command() {
        return match key.as_ref() {
            Key::Character("o") => Some(Shortcut::OpenFolder),
            Key::Character("n") => Some(Shortcut::NewNote),
            Key::Character("p") => Some(Shortcut::QuickSwitch),
            Key::Character("f" | "F") if modifiers.shift() => Some(Shortcut::FindInVault),
            Key::Character("e") => Some(Shortcut::CycleMode),
            Key::Character("s") => Some(Shortcut::Save),
            Key::Character("z") if modifiers.shift() => Some(Shortcut::Redo),
            Key::Character("z") => Some(Shortcut::Undo),
            Key::Character("y") => Some(Shortcut::Redo),
            Key::Character("t") => Some(Shortcut::NewTab),
            Key::Character("w") => Some(Shortcut::CloseTab),
            Key::Named(Named::Tab) => Some(Shortcut::CycleTab(!modifiers.shift())),
            // Only when no text box copied first (Reading has none).
            Key::Character("c") if status == event::Status::Ignored => Some(Shortcut::Copy),
            _ => None,
        };
    }
    // Escape always reaches the app: a focused text box (search, the quick
    // switcher, the new-note box) captures it just to drop its own focus,
    // which would otherwise take a second press to close the popup.
    if key == Key::Named(Named::Escape) {
        return Some(Shortcut::Escape);
    }
    if status == event::Status::Captured {
        return None;
    }
    match key {
        Key::Named(Named::ArrowUp) => Some(Shortcut::Up),
        Key::Named(Named::ArrowDown) => Some(Shortcut::Down),
        Key::Named(Named::Tab) if !modifiers.shift() && !modifiers.alt() => Some(Shortcut::Tab),
        _ => None,
    }
}

/// Whether `link`, written in `source`, leads to the note `target`.
fn leads_to(vault: &Vault, source: &str, link: &links::Link, target: &str) -> bool {
    !link.target.is_empty() && vault.resolve_from(&link.target, Some(source)).entry().is_some_and(|e| &*e.rel == target)
}

/// A crew member's portrait file in the vault: `portrait:` as the card
/// gives it (relative to the card), else found by its name anywhere, like
/// a link.
fn portrait_of(vault: &Vault, member: &Member) -> Option<Box<str>> {
    let written = member.portrait.as_deref()?;
    let name = written.rsplit('/').next().unwrap_or(written);
    vault
        .attachment(written, Some(&member.rel))
        .or_else(|| vault.attachment(name, Some(&member.rel)))
        .filter(|rel| obsession_core::live::is_picture(rel))
        .map(Box::from)
}
