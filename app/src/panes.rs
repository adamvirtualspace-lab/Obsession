//! Splits and windows (milestone 12, items 4 and 5). The main window's page
//! area is a `pane_grid`, and so is every window a tab was dragged out
//! into; each pane has its own tab strip, tab in front and view mode, and
//! every divider drags to resize. A pane is known by its window and its
//! place in that window's grid (`PaneKey`).
//!
//! One pane has the focus (the keyboard, the toolbar's mode, "the open
//! note"). Its front tab is `Tabs::focused`, its mode `App::mode`, and what
//! its tab shows beyond the note (the graph, the function editor, undo for
//! other notes) lives in `App` and `Workspace` as before. The other panes'
//! front tabs keep theirs on the tab (`Tab::graph`, `Tab::editor`, ...) and
//! stay drawn. Moving the focus (`focus_pane`) puts the focused pane's away
//! (`stow_focus`) and brings the other's in (`load_focus`). A window that
//! gains the system's focus gives it to its pane focused last.
//!
//! A tab is dragged by its title: past a few pixels a label follows the
//! pointer, each pane's page shows where it would land (its middle: join
//! that pane; near an edge: split it there), and a strip shows a bar where
//! it would go among the tabs. Outside its window the pointer still reports
//! to it (Windows keeps the mouse with the window it was pressed in), so
//! other windows' panes are found by where the windows are (`App::geometry`),
//! and outside every window the tab opens in a new one there. Letting go
//! moves it (`drop_tab`); a pane left without tabs closes, and so does a
//! window of its own left without any.

use iced::widget::pane_grid::{self, Axis, Configuration, Node, Pane};
use iced::widget::{Space, button, column, container, mouse_area, row, stack, text};
use iced::{Background, Border, Color, Element, Fill, Length, Point, Size, Task, window};

use obsession_core::nodes;
use obsession_core::workspace::{Layout, PaneEntry, Tree, WindowEntry};

use crate::note::{Mode, Note};
use crate::tabs::{self, Mark, Tab, TabId, Tabs};
use crate::{App, Workspace, icons, theme};

/// A pane: its window and its place in that window's grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PaneKey {
    pub window: window::Id,
    pub pane: Pane,
}

/// A pane as the grid keeps it. For the focused pane both are out of date:
/// the real ones are `Tabs::focused` and `App::mode`, written back here
/// when the focus moves (`App::stow_focus`).
pub struct Leaf {
    pub front: Option<TabId>,
    pub mode: Mode,
}

/// A window's panes.
pub struct Window {
    pub id: window::Id,
    pub grid: pane_grid::State<Leaf>,
    /// The pane focused last in it: it takes the focus when the window
    /// does.
    pub last: Pane,
}

pub struct Panes {
    /// The main window's first, then the others in the order they opened.
    pub windows: Vec<Window>,
    pub focus: PaneKey,
}

impl Panes {
    pub fn new(main: window::Id, mode: Mode) -> Self {
        let (grid, pane) = pane_grid::State::new(Leaf { front: None, mode });
        Self { windows: vec![Window { id: main, grid, last: pane }], focus: PaneKey { window: main, pane } }
    }

    pub fn main(&self) -> &Window {
        &self.windows[0]
    }

    pub fn is_main(&self, id: window::Id) -> bool {
        self.main().id == id
    }

    pub fn window(&self, id: window::Id) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }

    pub fn window_mut(&mut self, id: window::Id) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    pub fn leaf(&self, key: PaneKey) -> Option<&Leaf> {
        self.window(key.window)?.grid.get(key.pane)
    }

    pub fn leaf_mut(&mut self, key: PaneKey) -> Option<&mut Leaf> {
        self.window_mut(key.window)?.grid.get_mut(key.pane)
    }

    /// Every pane, in every window.
    pub fn leaves(&self) -> impl Iterator<Item = (PaneKey, &Leaf)> {
        self.windows.iter().flat_map(|w| w.grid.iter().map(move |(pane, leaf)| (PaneKey { window: w.id, pane: *pane }, leaf)))
    }

    /// The pane, other than the focused one, with `id` in front.
    pub fn showing(&self, id: TabId) -> Option<PaneKey> {
        self.leaves().find(|(key, leaf)| *key != self.focus && leaf.front == Some(id)).map(|(key, _)| key)
    }

    /// The panes left to right, top to bottom: the main window's, then each
    /// other window's.
    pub fn ordered(&self) -> Vec<PaneKey> {
        self.windows.iter().flat_map(ordered_in).collect()
    }

    /// The pane focused last in a window.
    pub fn last_in(&self, id: window::Id) -> Option<PaneKey> {
        self.window(id).map(|w| PaneKey { window: w.id, pane: w.last })
    }
}

/// A window's panes left to right, top to bottom.
fn ordered_in(window: &Window) -> Vec<PaneKey> {
    fn walk(node: &Node, id: window::Id, out: &mut Vec<PaneKey>) {
        match node {
            Node::Split { a, b, .. } => {
                walk(a, id, out);
                walk(b, id, out);
            }
            Node::Pane(pane) => out.push(PaneKey { window: id, pane: *pane }),
        }
    }
    let mut out = Vec::new();
    walk(window.grid.layout(), window.id, &mut out);
    out
}

/// Where a dragged tab would land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// A part of a pane's page: its middle joins the pane, an edge splits
    /// it.
    Zone(PaneKey, Zone),
    /// Among a pane's tabs.
    Strip(PaneKey, Mark),
    /// Outside every window: a window of its own, its top-left corner here
    /// (on screen).
    NewWindow(Point),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}

impl Zone {
    /// For the dev hooks.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "center" => Zone::Center,
            "left" => Zone::Left,
            "right" => Zone::Right,
            "top" => Zone::Top,
            "bottom" => Zone::Bottom,
            _ => return None,
        })
    }
}

/// A tab held down by its title (a click, or the start of a drag).
#[derive(Debug, Clone, Copy)]
pub struct TabDrag {
    pub id: TabId,
    /// The window the pointer reports to (where the press was).
    pub window: window::Id,
    /// Where the pointer first moved to after the press.
    pub start: Option<Point>,
    /// Where the pointer is now, in `window`'s coordinates (outside it
    /// when it has left it).
    pub at: Point,
    /// Moved far enough to be a drag.
    pub moving: bool,
    pub target: Option<Target>,
}

/// A tab's right-click menu: the tab, the window it shows in, where.
#[derive(Debug, Clone, Copy)]
pub struct TabMenu {
    pub id: TabId,
    pub window: window::Id,
    pub at: Point,
}

/// What the tab menu offers.
#[derive(Debug, Clone, Copy)]
pub enum MenuItem {
    NewWindow,
    SplitRight,
    SplitDown,
    Close,
}

/// How far the pointer moves before a held tab is being dragged.
const DRAG_START: f32 = 6.0;
/// The tab strip's height (`Tabs::view`).
const STRIP: f32 = 36.0;
/// The header of a window of its own.
pub const HEADER: f32 = 40.0;
/// A new window's size.
const NEW_WINDOW: Size = Size::new(720.0, 560.0);

#[derive(Debug, Clone)]
pub enum Message {
    /// A press anywhere in a pane (after what the press did inside it).
    Clicked(PaneKey),
    Resized(window::Id, pane_grid::ResizeEvent),
    /// From a pane's tab strip.
    Tab(PaneKey, tabs::Message),
    /// The pointer moved while a tab is held (in this window's
    /// coordinates).
    DragMove(window::Id, Point),
    /// While a tab is dragged: the pointer went onto (`true`) or off a part
    /// of a pane's page...
    Zone(PaneKey, Zone, bool),
    /// ...or onto or off a pane's tab strip.
    Strip(PaneKey, bool),
    /// A window of its own's header: this pane's view mode.
    Mode(PaneKey, Mode),
    /// A tab was right-clicked (at this point of its window).
    Menu(PaneKey, TabId, Point),
    /// A choice in the tab menu, or `None`: it closes.
    MenuPick(Option<MenuItem>),
}

/// The view mode as `workspace.txt` writes it.
fn mode_word(mode: Mode) -> &'static str {
    match mode {
        Mode::Live => "live",
        Mode::Source => "source",
        Mode::Split => "split",
        Mode::Reading => "reading",
    }
}

fn mode_from_word(word: &str) -> Option<Mode> {
    Some(match word {
        "live" => Mode::Live,
        "source" => Mode::Source,
        "split" => Mode::Split,
        "reading" => Mode::Reading,
        _ => return None,
    })
}

/// The grid for a saved tree; `ids` are the tab ids each pane's tabs will
/// get, in order (counted on from `next`, across windows).
fn configuration(tree: &Tree, ids: &[Vec<TabId>], next: &mut usize, mode: Mode) -> Configuration<Leaf> {
    match tree {
        Tree::Pane(entry) => {
            let i = *next;
            *next += 1;
            Configuration::Pane(Leaf {
                front: ids.get(i).and_then(|ids| ids.get(entry.front)).copied(),
                mode: entry.mode.as_deref().and_then(mode_from_word).unwrap_or(mode),
            })
        }
        Tree::Split { side_by_side, ratio, a, b } => Configuration::Split {
            axis: if *side_by_side { Axis::Vertical } else { Axis::Horizontal },
            ratio: *ratio,
            a: Box::new(configuration(a, ids, next, mode)),
            b: Box::new(configuration(b, ids, next, mode)),
        },
    }
}

/// Where a tab dragged onto `mark` in `pane`'s strip would go, or `None`
/// if that leaves it where it is. In its own strip, a tab dragged right
/// takes the place of the one it's over.
pub fn landing(tabs: &Tabs, dragged: TabId, pane: PaneKey, mark: Mark) -> Option<Mark> {
    let same = tabs.get(dragged).is_some_and(|t| t.pane == pane);
    let strip: Vec<TabId> = tabs.in_pane(pane).map(|t| t.id).collect();
    let from = strip.iter().position(|&t| t == dragged);
    let mark = match mark {
        Mark::Before(over) if same => {
            let to = strip.iter().position(|&t| t == over)?;
            if from.is_some_and(|from| from < to) {
                strip.get(to + 1).map_or(Mark::End, |&next| Mark::Before(next))
            } else {
                Mark::Before(over)
            }
        }
        mark => mark,
    };
    // Already there?
    if same {
        let to = match mark {
            Mark::Before(t) => strip.iter().position(|&s| s == t),
            Mark::End => Some(strip.len()),
        };
        if let (Some(from), Some(to)) = (from, to)
            && (to == from || to == from + 1)
        {
            return None;
        }
    }
    Some(mark)
}

/// Shows a tab's note again at the front of a pane: drawn in the pane's
/// mode, at the scroll it had.
fn draw_again(note: &mut Note, mode: Mode) -> Task<crate::Message> {
    match note.unpark(mode) {
        Some(y) => match note.scroll_id() {
            Some(id) => iced::widget::operation::scroll_to(id, iced::widget::scrollable::AbsoluteOffset { x: 0.0, y }),
            None => Task::none(),
        },
        None => Task::none(),
    }
}

/// The settings every window opens with.
pub fn window_settings(size: Size, position: Option<Point>) -> window::Settings {
    window::Settings {
        size,
        position: position.map_or(window::Position::Default, window::Position::Specific),
        min_size: Some(Size::new(320.0, 240.0)),
        exit_on_close_request: false,
        ..window::Settings::default()
    }
}

/// A window's opening, then where it landed (`Message::Placed`); `focus`:
/// it comes to the front with the keyboard (else Windows may leave it
/// behind the window it was dragged from).
pub fn placed(open: Task<window::Id>, focus: bool) -> Task<crate::Message> {
    open.then(move |id| {
        let place = window::position(id).map(move |at| crate::Message::Placed(id, at));
        if focus { Task::batch([window::gain_focus(id), place]) } else { place }
    })
}

/// Which part of a page a point is over (fractions of its width and
/// height), as the drop zones divide it: a quarter along each edge, the
/// rest the middle.
fn zone_at(fx: f32, fy: f32) -> Zone {
    if fy < 0.25 {
        Zone::Top
    } else if fy > 0.75 {
        Zone::Bottom
    } else if fx < 0.25 {
        Zone::Left
    } else if fx > 0.75 {
        Zone::Right
    } else {
        Zone::Center
    }
}

impl App {
    /// A window's outer top-left corner and inner size, as last reported.
    pub(crate) fn geometry_of(&self, id: window::Id) -> (Option<Point>, Size) {
        self.geometry.get(&id).copied().unwrap_or((None, NEW_WINDOW))
    }

    pub(crate) fn pane_message(&mut self, message: Message) -> Task<crate::Message> {
        match message {
            Message::Clicked(key) => self.focus_pane(key),
            Message::Resized(window, event) => {
                if let Some(w) = self.workspace.as_mut().and_then(|ws| ws.panes.window_mut(window)) {
                    w.grid.resize(event.split, event.ratio.clamp(0.1, 0.9));
                }
                Task::none()
            }
            Message::Tab(key, message) => self.strip_message(key, message),
            Message::DragMove(window, at) => {
                let Some(drag) = &mut self.tab_drag else {
                    return Task::none();
                };
                // Only the window it was pressed in reports.
                if drag.window != window {
                    return Task::none();
                }
                drag.at = at;
                match drag.start {
                    None => drag.start = Some(at),
                    Some(start) if !drag.moving && start.distance(at) > DRAG_START => drag.moving = true,
                    Some(_) => {}
                }
                if drag.moving {
                    let (_, size) = self.geometry_of(window);
                    let inside = at.x >= 0.0 && at.y >= 0.0 && at.x < size.width && at.y < size.height;
                    let outside = (!inside).then(|| self.target_outside(window, at)).flatten();
                    if let Some(drag) = &mut self.tab_drag {
                        match outside {
                            Some(target) => drag.target = Some(target),
                            // Back inside: its own panes say where.
                            None if !inside => drag.target = None,
                            None => {
                                if matches!(drag.target, Some(Target::NewWindow(_)))
                                    || matches!(drag.target, Some(Target::Zone(k, _) | Target::Strip(k, _)) if k.window != window)
                                {
                                    drag.target = None;
                                }
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::Zone(key, zone, on) => {
                if let Some(drag) = self.tab_drag.as_mut().filter(|d| d.moving) {
                    if on {
                        drag.target = Some(Target::Zone(key, zone));
                    } else if drag.target == Some(Target::Zone(key, zone)) {
                        drag.target = None;
                    }
                }
                Task::none()
            }
            Message::Strip(key, on) => {
                if let Some(drag) = self.tab_drag.as_mut().filter(|d| d.moving) {
                    let here = matches!(drag.target, Some(Target::Strip(k, _)) if k == key);
                    if on && !here {
                        drag.target = Some(Target::Strip(key, Mark::End));
                    } else if !on && here {
                        drag.target = None;
                    }
                }
                Task::none()
            }
            Message::Mode(key, mode) => {
                let focus = self.focus_pane(key);
                Task::batch([focus, self.handle(crate::Message::SetMode(mode))])
            }
            Message::Menu(key, id, at) => {
                self.tab_menu = Some(TabMenu { id, window: key.window, at });
                Task::none()
            }
            Message::MenuPick(item) => {
                let Some(menu) = self.tab_menu.take() else {
                    return Task::none();
                };
                let Some(key) = self.workspace.as_ref().and_then(|ws| ws.tabs.get(menu.id)).map(|t| t.pane) else {
                    return Task::none();
                };
                let target = match item {
                    None => return Task::none(),
                    Some(MenuItem::Close) => return self.close_tab(menu.id),
                    Some(MenuItem::SplitRight) => Target::Zone(key, Zone::Right),
                    Some(MenuItem::SplitDown) => Target::Zone(key, Zone::Bottom),
                    Some(MenuItem::NewWindow) => {
                        let (position, _) = self.geometry_of(menu.window);
                        let at = position.map_or(Point::new(120.0, 120.0), |p| Point::new(p.x + menu.at.x + 24.0, p.y + menu.at.y + 24.0));
                        Target::NewWindow(at)
                    }
                };
                let drag = TabDrag { id: menu.id, window: menu.window, start: None, at: Point::ORIGIN, moving: true, target: Some(target) };
                self.drop_tab(drag)
            }
        }
    }

    /// Where a tab dragged outside its window would land: in another window
    /// under the pointer (one of its own: the pane and part of it under the
    /// pointer; the main window: its pane focused last), else a new window
    /// there. `None` while the windows' places aren't known.
    fn target_outside(&self, window: window::Id, at: Point) -> Option<Target> {
        let ws = self.workspace.as_ref()?;
        let (origin, _) = self.geometry_of(window);
        let origin = origin?;
        // Windows have the same frame, so outer corners give the offset
        // between their insides too.
        let screen = Point::new(origin.x + at.x, origin.y + at.y);
        for w in ws.panes.windows.iter().filter(|w| w.id != window) {
            let (Some(corner), size) = self.geometry_of(w.id) else { continue };
            let local = Point::new(screen.x - corner.x, screen.y - corner.y);
            if local.x < 0.0 || local.y < 0.0 || local.x >= size.width || local.y >= size.height {
                continue;
            }
            if ws.panes.is_main(w.id) {
                return Some(Target::Zone(PaneKey { window: w.id, pane: w.last }, Zone::Center));
            }
            let grid = Size::new(size.width, (size.height - HEADER).max(1.0));
            let regions = w.grid.layout().pane_regions(1.0, 50.0, grid);
            let y = local.y - HEADER;
            for (pane, r) in regions {
                if local.x < r.x || local.x >= r.x + r.width || y < r.y || y >= r.y + r.height {
                    continue;
                }
                let key = PaneKey { window: w.id, pane };
                if y - r.y < STRIP {
                    return Some(Target::Strip(key, Mark::End));
                }
                let page = (r.height - STRIP).max(1.0);
                return Some(Target::Zone(key, zone_at((local.x - r.x) / r.width.max(1.0), (y - r.y - STRIP) / page)));
            }
            return Some(Target::Zone(PaneKey { window: w.id, pane: w.last }, Zone::Center));
        }
        // Nowhere: a window of its own, its tab strip under the pointer.
        Some(Target::NewWindow(Point::new(screen.x - 80.0, screen.y - 20.0)))
    }

    /// A message from a pane's tab strip.
    fn strip_message(&mut self, key: PaneKey, message: tabs::Message) -> Task<crate::Message> {
        match message {
            tabs::Message::Hover(id, on) => {
                if let Some(drag) = self.tab_drag.as_mut().filter(|d| d.moving) {
                    if on {
                        drag.target = Some(Target::Strip(key, Mark::Before(id)));
                    } else if drag.target == Some(Target::Strip(key, Mark::Before(id))) {
                        drag.target = Some(Target::Strip(key, Mark::End));
                    }
                }
                self.tab_message(message)
            }
            // A press on a tab: it comes to the front, and may be dragged.
            tabs::Message::Select(id) => {
                let task = self.tab_message(message);
                self.tab_drag = Some(TabDrag { id, window: key.window, start: None, at: Point::ORIGIN, moving: false, target: None });
                task
            }
            tabs::Message::Menu(id, at) => self.pane_message(Message::Menu(key, id, at)),
            tabs::Message::Close(_) | tabs::Message::Keep(_) => self.tab_message(message),
            tabs::Message::New | tabs::Message::Back | tabs::Message::Forward => {
                let focus = self.focus_pane(key);
                Task::batch([focus, self.tab_message(message)])
            }
        }
    }

    /// Gives another pane the focus: the focused one's note saves, and what
    /// it shows stays drawn.
    pub(crate) fn focus_pane(&mut self, key: PaneKey) -> Task<crate::Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        if ws.panes.focus == key || ws.panes.leaf(key).is_none() {
            return Task::none();
        }
        let save = self.save_now();
        self.save_views();
        self.stow_focus();
        Task::batch([save, self.load_focus(key)])
    }

    /// The focused pane's front tab takes back what `App` held for it (its
    /// graph, function editor, undo for other notes), and its leaf the
    /// front tab and mode; nothing is parked. Popups close. Call
    /// `save_now` first.
    pub(crate) fn stow_focus(&mut self) {
        self.picker = None;
        self.completion = None;
        self.menu = None;
        self.assigning = None;
        self.unlinking = None;
        let graph = self.graph.take();
        let editor = self.editor.take();
        let (show_graph, mode) = (self.show_graph, self.mode);
        let Some(ws) = &mut self.workspace else { return };
        let elsewhere = std::mem::take(&mut ws.elsewhere);
        let front = ws.tabs.focused;
        if let Some(tab) = ws.tabs.focused_mut() {
            tab.graph = graph.map(Box::new);
            tab.editor = editor;
            tab.show_graph = show_graph;
            tab.elsewhere = elsewhere;
            if let Some(note) = &mut tab.note {
                note.set_completing(false);
            }
        }
        let focus = ws.panes.focus;
        if let Some(leaf) = ws.panes.leaf_mut(focus) {
            leaf.front = front;
            leaf.mode = mode;
        }
    }

    /// Gives `key` the focus, after `stow_focus`: its mode and front tab
    /// come into `App`, with the tab's graph (rebuilt, keeping its view),
    /// editor and undo.
    pub(crate) fn load_focus(&mut self, key: PaneKey) -> Task<crate::Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let Some(leaf) = ws.panes.leaf(key) else {
            return Task::none();
        };
        let (front, mode) = (leaf.front, leaf.mode);
        ws.panes.focus = key;
        if let Some(w) = ws.panes.window_mut(key.window) {
            w.last = key.pane;
        }
        ws.tabs.focused = front;
        self.mode = mode;
        let mut drawn = Task::none();
        let mut graph = None;
        if let Some(tab) = ws.tabs.focused_mut() {
            self.editor = tab.editor.take();
            self.show_graph = tab.show_graph;
            ws.elsewhere = std::mem::take(&mut tab.elsewhere);
            graph = tab.graph.take();
            if let Some(note) = &mut tab.note {
                drawn = draw_again(note, mode);
                let rel = note.rel.clone();
                ws.tree.reveal(&ws.vault, &rel);
            }
        }
        // The graph keeps the view it had on screen.
        let fit = graph.as_ref().map(|g| g.fit);
        self.graph = graph.map(|g| *g);
        self.refresh_links();
        self.rebuild_graph();
        if let (Some(graph), Some(fit)) = (&mut self.graph, fit) {
            graph.fit = fit;
        }
        drawn
    }

    /// Panes without the focus that show a graph tab but have no graph
    /// built for it (just restored, or its tab just came to the front):
    /// each gets one, built as for the focused pane.
    pub(crate) fn draw_graphs(&mut self) {
        let Some(ws) = &self.workspace else { return };
        let focus = ws.panes.focus;
        let wanting: Vec<PaneKey> = ws
            .panes
            .leaves()
            .filter(|(key, leaf)| {
                *key != focus
                    && leaf.front.and_then(|id| ws.tabs.get(id)).is_some_and(|t| {
                        t.show_graph && t.graph.is_none() && t.note.as_ref().is_some_and(|n| nodes::is_graph(&n.rel))
                    })
            })
            .map(|(key, _)| key)
            .collect();
        if wanting.is_empty() {
            return;
        }
        self.stow_focus();
        for key in wanting {
            let _ = self.load_focus(key);
            self.stow_focus();
        }
        let _ = self.load_focus(focus);
    }

    /// A pane that may have lost its last tab: it closes if its window has
    /// others; a window of its own left with nothing closes. The pane must
    /// not have the focus. Returns the window's closing.
    fn tidy(&mut self, key: PaneKey) -> Task<crate::Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        if ws.tabs.in_pane(key).next().is_some() {
            return Task::none();
        }
        let main = ws.panes.is_main(key.window);
        let Some(w) = ws.panes.window_mut(key.window) else {
            return Task::none();
        };
        if w.grid.len() > 1 {
            if let Some((_, sibling)) = w.grid.close(key.pane)
                && w.last == key.pane
            {
                w.last = sibling;
            }
            return Task::none();
        }
        if main {
            return Task::none();
        }
        ws.panes.windows.retain(|w| w.id != key.window);
        self.geometry.remove(&key.window);
        window::close(key.window)
    }

    /// Lets go of a dragged tab where it's over: its own strip reorders it;
    /// another pane's strip or middle moves it there; a pane's edge splits
    /// that pane and moves it into the new half; outside every window it
    /// opens in a new one. It ends up in front, with the focus; a pane left
    /// without tabs closes.
    pub(crate) fn drop_tab(&mut self, drag: TabDrag) -> Task<crate::Message> {
        let (Some(ws), Some(target)) = (&mut self.workspace, drag.target) else {
            return Task::none();
        };
        let id = drag.id;
        let Some(from) = ws.tabs.get(id).map(|t| t.pane) else {
            return Task::none();
        };
        let alone = ws.tabs.in_pane(from).count() == 1;
        let from_main = ws.panes.is_main(from.window);
        let lone_window = !from_main && alone && ws.panes.window(from.window).is_some_and(|w| w.grid.len() == 1);
        enum Into {
            Pane(PaneKey),
            Split(PaneKey, Zone),
            Window(Point),
        }
        let (into, before) = match target {
            Target::Strip(key, mark) => {
                let Some(mark) = landing(&ws.tabs, id, key, mark) else {
                    return Task::none();
                };
                let before = match mark {
                    Mark::Before(t) => Some(t),
                    Mark::End => None,
                };
                if key == from {
                    ws.tabs.move_to(id, from, before);
                    return Task::none();
                }
                (Into::Pane(key), before)
            }
            Target::Zone(key, Zone::Center) if key == from => return Task::none(),
            Target::Zone(key, Zone::Center) => (Into::Pane(key), None),
            Target::Zone(key, _) if key == from && alone => return Task::none(),
            Target::Zone(key, zone) => (Into::Split(key, zone), None),
            // The only tab of a window of its own: the window just moves.
            Target::NewWindow(at) if lone_window => return window::move_to(from.window, at),
            Target::NewWindow(at) => (Into::Window(at), None),
        };
        let save = self.save_now();
        self.save_views();
        self.stow_focus();
        let from_mode = self.workspace.as_ref().and_then(|ws| ws.panes.leaf(from)).map_or(Mode::Live, |l| l.mode);
        let Some(ws) = &mut self.workspace else {
            return save;
        };
        let mut opened = Task::none();
        let dest = match into {
            Into::Pane(key) => key,
            Into::Split(key, zone) => {
                let mode = ws.panes.leaf(key).map_or(Mode::Live, |l| l.mode);
                let axis = match zone {
                    Zone::Left | Zone::Right => Axis::Vertical,
                    _ => Axis::Horizontal,
                };
                let Some(w) = ws.panes.window_mut(key.window) else {
                    return Task::batch([save, self.load_focus(from)]);
                };
                let Some((new, _)) = w.grid.split(axis, key.pane, Leaf { front: None, mode }) else {
                    return Task::batch([save, self.load_focus(from)]);
                };
                if matches!(zone, Zone::Left | Zone::Top) {
                    w.grid.swap(new, key.pane);
                }
                PaneKey { window: key.window, pane: new }
            }
            Into::Window(at) => {
                let (window, open) = window::open(window_settings(NEW_WINDOW, Some(at)));
                let (grid, pane) = pane_grid::State::new(Leaf { front: None, mode: from_mode });
                ws.panes.windows.push(Window { id: window, grid, last: pane });
                self.geometry.insert(window, (Some(at), NEW_WINDOW));
                opened = placed(open, true);
                PaneKey { window, pane }
            }
        };
        let Some(ws) = &mut self.workspace else {
            return save;
        };
        let dest_mode = ws.panes.leaf(dest).map_or(Mode::Live, |l| l.mode);
        // Out of its pane: the next tab there comes to the front.
        let mut drawn = Task::none();
        if ws.panes.leaf(from).is_some_and(|l| l.front == Some(id)) {
            let next = ws.tabs.neighbour(id);
            if let Some(leaf) = ws.panes.leaf_mut(from) {
                leaf.front = next;
            }
            if let Some(note) = next.and_then(|n| ws.tabs.get_mut(n)).and_then(|t| t.note.as_mut()) {
                drawn = draw_again(note, from_mode);
            }
        }
        ws.tabs.move_to(id, dest, before);
        // Into the other: what was in front there goes behind.
        let old = ws.panes.leaf(dest).and_then(|l| l.front).filter(|&old| old != id);
        if let Some(tab) = old.and_then(|old| ws.tabs.get_mut(old)) {
            tab.graph = None;
            if let Some(note) = &mut tab.note {
                note.park();
            }
        }
        if let Some(leaf) = ws.panes.leaf_mut(dest) {
            leaf.front = Some(id);
        }
        // Drawn in its new pane's mode.
        if let Some(note) = ws.tabs.get_mut(id).and_then(|t| t.note.as_mut())
            && !note.is_parked()
            && from_mode != dest_mode
        {
            note.set_mode(dest_mode);
        }
        // Its old pane, if empty, closes (and its window, if that's all).
        ws.panes.focus = dest;
        let closed = self.tidy(from);
        let load = self.load_focus(dest);
        self.draw_graphs();
        Task::batch([save, drawn, opened, closed, load])
    }

    /// Closes a tab in a pane without the focus (its note was saved when
    /// that pane lost the focus): the next tab there comes to the front, or
    /// the pane closes.
    pub(crate) fn close_behind(&mut self, id: TabId, key: PaneKey) -> Task<crate::Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let front = ws.panes.leaf(key).is_some_and(|l| l.front == Some(id));
        let next = if front { ws.tabs.neighbour(id) } else { None };
        if let Some(tab) = ws.tabs.remove(id)
            && let Some(note) = tab.note
        {
            ws.store.unpin(&note.rel);
        }
        if !front {
            return Task::none();
        }
        let mode = ws.panes.leaf(key).map_or(Mode::Live, |l| l.mode);
        let Some(next) = next else {
            return self.tidy(key);
        };
        if let Some(leaf) = ws.panes.leaf_mut(key) {
            leaf.front = Some(next);
        }
        let drawn = match ws.tabs.get_mut(next).and_then(|t| t.note.as_mut()) {
            Some(note) => draw_again(note, mode),
            None => Task::none(),
        };
        self.draw_graphs();
        drawn
    }

    /// The focused pane lost its last tab: it closes (unless it's the main
    /// window's only one; a window of its own with nothing left closes
    /// too), and the pane beside it, or the main window's, takes the focus.
    pub(crate) fn close_empty_focus(&mut self) -> Option<Task<crate::Message>> {
        let ws = self.workspace.as_mut()?;
        let key = ws.panes.focus;
        if ws.tabs.focused.is_some() || ws.tabs.in_pane(key).next().is_some() {
            return None;
        }
        let lone = ws.panes.window(key.window).is_some_and(|w| w.grid.len() == 1);
        if lone && ws.panes.is_main(key.window) {
            return None;
        }
        // Somewhere for the focus to go first, so `tidy` may close this.
        let main = ws.panes.main();
        ws.panes.focus = PaneKey { window: main.id, pane: main.last };
        let closed = self.tidy(key);
        let ws = self.workspace.as_mut()?;
        let next = ws.panes.last_in(key.window).unwrap_or(ws.panes.focus);
        Some(Task::batch([closed, self.load_focus(next)]))
    }

    /// A window of its own is closing (its ×): its tabs close (the focused
    /// one's note saved first; the others' were saved when they lost the
    /// focus), and the main window takes the focus if it was there.
    pub(crate) fn close_window(&mut self, id: window::Id) -> Task<crate::Message> {
        self.geometry.remove(&id);
        let Some(ws) = &self.workspace else {
            return window::close(id);
        };
        if ws.panes.window(id).is_none() || ws.panes.is_main(id) {
            return window::close(id);
        }
        let here = ws.panes.focus.window == id;
        let save = if here {
            let save = self.save_now();
            self.save_views();
            self.stow_focus();
            save
        } else {
            Task::none()
        };
        if self.tab_menu.is_some_and(|m| m.window == id) {
            self.tab_menu = None;
        }
        let Some(ws) = &mut self.workspace else {
            return save;
        };
        let gone: Vec<TabId> = ws.tabs.list.iter().filter(|t| t.pane.window == id).map(|t| t.id).collect();
        for tab in gone {
            if let Some(tab) = ws.tabs.remove(tab)
                && let Some(note) = tab.note
            {
                ws.store.unpin(&note.rel);
            }
        }
        ws.panes.windows.retain(|w| w.id != id);
        let load = if here {
            let main = ws.panes.main();
            let key = PaneKey { window: main.id, pane: main.last };
            self.load_focus(key)
        } else {
            Task::none()
        };
        Task::batch([save, load, window::close(id)])
    }

    /// Closes every window of its own (the vault is closing or changing).
    pub(crate) fn close_other_windows(&mut self) -> Task<crate::Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        let ids: Vec<window::Id> = ws.panes.windows.iter().skip(1).map(|w| w.id).collect();
        for id in &ids {
            self.geometry.remove(id);
        }
        self.tab_menu = None;
        Task::batch(ids.into_iter().map(window::close))
    }

    /// A window gained the system's focus: its pane focused last takes it.
    pub(crate) fn window_focused(&mut self, id: window::Id) -> Task<crate::Message> {
        match self.workspace.as_ref().and_then(|ws| ws.panes.last_in(id)) {
            Some(key) if self.workspace.as_ref().is_some_and(|ws| ws.panes.focus.window != id) => self.focus_pane(key),
            _ => Task::none(),
        }
    }

    /// What `.obsessed/workspace.txt` keeps: every window's panes and tabs,
    /// where the windows are, and the focused pane.
    pub(crate) fn saved_layout(&self) -> Option<Layout> {
        let ws = self.workspace.as_ref()?;
        let tree = |w: &Window| {
            fn walk(node: &Node, id: window::Id, ws: &Workspace, mode: Mode) -> Tree {
                match node {
                    Node::Split { axis, ratio, a, b, .. } => Tree::Split {
                        side_by_side: *axis == Axis::Vertical,
                        ratio: *ratio,
                        a: Box::new(walk(a, id, ws, mode)),
                        b: Box::new(walk(b, id, ws, mode)),
                    },
                    Node::Pane(pane) => {
                        let key = PaneKey { window: id, pane: *pane };
                        let focused = key == ws.panes.focus;
                        let leaf = ws.panes.leaf(key);
                        let front = if focused { ws.tabs.focused } else { leaf.and_then(|l| l.front) };
                        let mode = if focused { mode } else { leaf.map_or(mode, |l| l.mode) };
                        let tabs: Vec<&Tab> = ws.tabs.in_pane(key).collect();
                        Tree::Pane(PaneEntry {
                            tabs: tabs.iter().map(|t| t.entry()).collect(),
                            front: tabs.iter().position(|t| Some(t.id) == front).unwrap_or(0),
                            mode: Some(mode_word(mode).to_owned()),
                        })
                    }
                }
            }
            walk(w.grid.layout(), w.id, ws, self.mode)
        };
        let windows = ws
            .panes
            .windows
            .iter()
            .skip(1)
            .map(|w| {
                let (position, size) = self.geometry_of(w.id);
                WindowEntry { position: position.map(|p| (p.x, p.y)), size: (size.width, size.height), root: tree(w) }
            })
            .collect();
        let focus = ws.panes.ordered().iter().position(|k| *k == ws.panes.focus).unwrap_or(0);
        Some(Layout { root: tree(ws.panes.main()), windows, focus })
    }

    /// Opens the windows, panes and tabs saved in `.obsessed/workspace.txt`
    /// (notes gone since leave their tabs empty): each pane's front tab
    /// drawn, the others parked, the saved pane focused.
    pub(crate) fn restore_tabs(&mut self) -> Task<crate::Message> {
        let mode = self.mode;
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let mut layout = Layout::load(&ws.vault.root);
        layout.retain_existing(|rel| ws.vault.note(rel).is_some());
        let entries: Vec<PaneEntry> = layout.panes().into_iter().cloned().collect();
        let ids: Vec<Vec<TabId>> = entries.iter().map(|p| p.tabs.iter().map(|_| tabs::next_id()).collect()).collect();
        let mut next = 0;
        let main = ws.panes.main().id;
        let grid = pane_grid::State::with_configuration(configuration(&layout.root, &ids, &mut next, mode));
        let first = first_pane(&grid);
        ws.panes.windows = vec![Window { id: main, grid, last: first }];
        let mut opened = Vec::new();
        for entry in &layout.windows {
            let size = Size::new(entry.size.0, entry.size.1);
            let position = entry.position.map(|(x, y)| Point::new(x, y));
            let (id, open) = window::open(window_settings(size, position));
            opened.push(placed(open, false));
            self.geometry.insert(id, (position, size));
            let grid = pane_grid::State::with_configuration(configuration(&entry.root, &ids, &mut next, mode));
            let first = first_pane(&grid);
            ws.panes.windows.push(Window { id, grid, last: first });
        }
        let order = ws.panes.ordered();
        let focus = order.get(layout.focus).or(order.first()).copied().unwrap_or(ws.panes.focus);
        ws.panes.focus = focus;
        if let Some(w) = ws.panes.window_mut(focus.window) {
            w.last = focus.pane;
        }
        ws.tabs = Tabs::default();
        let mut drawn = Vec::new();
        for ((key, entry), ids) in order.iter().zip(&entries).zip(&ids) {
            let (front, pane_mode) = ws.panes.leaf(*key).map_or((None, mode), |l| (l.front, l.mode));
            for (saved, &id) in entry.tabs.iter().zip(ids) {
                let mut tab = Tab::new(id, *key);
                tab.back = saved.back.iter().map(|r| r.as_str().into()).collect();
                tab.forward = saved.forward.iter().map(|r| r.as_str().into()).collect();
                tab.preview = saved.preview;
                if let Some(rel) = &saved.rel
                    && let Ok(text) = ws.store.pin(rel).and_then(|()| ws.store.get(rel).map(str::to_owned))
                {
                    self.next_note_id += 1;
                    let mut note = Note::new(self.next_note_id, rel.as_str().into(), &text, pane_mode, ws.team.as_ref());
                    note.park();
                    // The other panes' front tabs show from the start.
                    if Some(id) == front && *key != focus {
                        drawn.push(draw_again(&mut note, pane_mode));
                    }
                    tab.note = Some(note);
                }
                ws.tabs.list.push(tab);
            }
        }
        let load = self.load_focus(focus);
        self.draw_graphs();
        Task::batch(opened.into_iter().chain(drawn).chain([load]))
    }

    /// A window's pages: one per pane, with its strip, split by dividers
    /// that drag.
    pub(crate) fn view_panes<'a>(&'a self, ws: &'a Workspace, id: window::Id) -> Element<'a, crate::Message> {
        let Some(w) = ws.panes.window(id) else {
            return Space::new().into();
        };
        let grid = pane_grid::PaneGrid::new(&w.grid, move |pane, leaf, _| {
            pane_grid::Content::new(self.view_pane(ws, PaneKey { window: id, pane }, leaf))
        })
        .on_click(move |pane| crate::Message::Pane(Message::Clicked(PaneKey { window: id, pane })))
        .on_resize(6, move |event| crate::Message::Pane(Message::Resized(id, event)))
        .spacing(1)
        .style(|_: &iced::Theme| pane_grid::Style {
            hovered_region: pane_grid::Highlight { background: Background::Color(Color::TRANSPARENT), border: Border::default() },
            picked_split: pane_grid::Line { color: theme::ACCENT, width: 2.0 },
            hovered_split: pane_grid::Line { color: theme::ACCENT, width: 2.0 },
        });
        // The 1 px between panes shows this: the dividers.
        container(grid)
            .width(Fill)
            .height(Fill)
            .style(|_: &iced::Theme| container::Style {
                background: Some(Background::Color(theme::LINE)),
                ..container::Style::default()
            })
            .into()
    }

    fn view_pane<'a>(&'a self, ws: &'a Workspace, key: PaneKey, leaf: &'a Leaf) -> Element<'a, crate::Message> {
        let focused = key == ws.panes.focus;
        let (front, mode) = if focused { (ws.tabs.focused, self.mode) } else { (leaf.front, leaf.mode) };
        let tab = front.and_then(|id| ws.tabs.get(id));
        let (graph, editor, show_graph) = match tab {
            _ if focused => (self.graph.as_ref(), self.editor.as_ref(), self.show_graph),
            Some(tab) => (tab.graph.as_deref(), tab.editor.as_ref(), tab.show_graph),
            None => (None, None, false),
        };
        let body = match tab.and_then(|t| t.note.as_ref()) {
            None => container(text("Pick a note on the left, or press Ctrl+P.").color(theme::MUTED)).center(Fill).into(),
            Some(note) => self.view_body(ws, note, mode, graph.filter(|_| show_graph), editor),
        };
        // What the page sends is tagged with its tab.
        let body = match front {
            Some(id) => body.map(move |m| crate::Message::InTab(id, Box::new(m))),
            None => body,
        };
        let page = container(body).style(theme::page).width(Fill).height(Fill);
        // Always a stack, so the page keeps its place in the widget tree
        // (and its focus) when suggestions or drop zones show over it.
        let mut layers: Vec<Element<'a, crate::Message>> = vec![page.into()];
        if focused && let Some(popup) = self.view_completion() {
            layers.push(popup);
        }
        let drag = self.tab_drag.as_ref().filter(|d| d.moving);
        if drag.is_some() {
            let lit = match drag.and_then(|d| d.target) {
                Some(Target::Zone(k, zone)) if k == key => Some(zone),
                _ => None,
            };
            layers.push(zones(key, lit).map(crate::Message::Pane));
        }
        let page = iced::widget::Stack::with_children(layers).width(Fill).height(Fill);
        let mark = match drag.and_then(|d| Some((d.id, d.target?))) {
            Some((id, Target::Strip(k, mark))) if k == key => landing(&ws.tabs, id, key, mark),
            _ => None,
        };
        let strip = mouse_area(ws.tabs.view(key, front, focused, mark).map(move |m| crate::Message::Pane(Message::Tab(key, m))))
            .on_enter(crate::Message::Pane(Message::Strip(key, true)))
            .on_exit(crate::Message::Pane(Message::Strip(key, false)));
        column![strip, page].into()
    }

    /// A window of its own: a header (the note's path, its pane's view
    /// mode) over its panes. No file tree, toolbar or status bar.
    pub(crate) fn view_window<'a>(&'a self, ws: &'a Workspace, id: window::Id) -> Element<'a, crate::Message> {
        let Some(key) = ws.panes.last_in(id) else {
            return Space::new().into();
        };
        let leaf = ws.panes.leaf(key);
        let (front, mode) = if key == ws.panes.focus {
            (ws.tabs.focused, self.mode)
        } else {
            (leaf.and_then(|l| l.front), leaf.map_or(self.mode, |l| l.mode))
        };
        let note = front.and_then(|t| ws.tabs.get(t)).and_then(|t| t.note.as_ref());
        let segment = |label: &'static str, m: Mode| icons::Segment {
            label,
            icon: None,
            tip: "The view of this window's pane (Ctrl+E cycles)",
            message: crate::Message::Pane(Message::Mode(key, m)),
            selected: mode == m,
        };
        let header = container(
            row![
                container(crate::view_breadcrumb(note)).padding([0, 6]).width(Fill).clip(true),
                icons::segments(vec![
                    segment("Live", Mode::Live),
                    segment("Source", Mode::Source),
                    segment("Split", Mode::Split),
                    segment("Reading", Mode::Reading),
                ]),
            ]
            .spacing(8)
            .align_y(iced::Center),
        )
        .padding([0, 10])
        .center_y(Length::Fixed(HEADER))
        .width(Fill)
        .style(|_: &iced::Theme| container::Style {
            background: Some(Background::Color(theme::PANEL)),
            border: Border { color: theme::LINE, width: 0.0, ..Border::default() },
            ..container::Style::default()
        });
        column![header, self.view_panes(ws, id)].into()
    }

    /// The label that follows the pointer while a tab is dragged, in the
    /// window the pointer is over.
    pub(crate) fn view_drag_label(&self, id: window::Id) -> Option<Element<'_, crate::Message>> {
        let drag = self.tab_drag.as_ref().filter(|d| d.moving)?;
        let title = self.workspace.as_ref()?.tabs.get(drag.id)?.title();
        let at = if drag.window == id {
            drag.at
        } else {
            let (Some(from), _) = self.geometry_of(drag.window) else { return None };
            let (Some(here), _) = self.geometry_of(id) else { return None };
            Point::new(from.x + drag.at.x - here.x, from.y + drag.at.y - here.y)
        };
        let (_, size) = self.geometry_of(id);
        if at.x < 0.0 || at.y < 0.0 || at.x >= size.width || at.y >= size.height {
            return None;
        }
        let label = container(text(title).size(theme::SMALL).color(theme::HEADING)).padding([5, 12]).style(theme::popup);
        Some(iced::widget::pin(label).x(at.x + 14.0).y(at.y + 10.0).into())
    }

    /// The tab menu, in the window it was asked from.
    pub(crate) fn view_tab_menu(&self, id: window::Id) -> Option<Element<'_, crate::Message>> {
        let menu = self.tab_menu.filter(|m| m.window == id)?;
        let item = |label: &'static str, pick: MenuItem| {
            button(text(label).size(theme::SMALL).color(theme::TEXT))
                .on_press(crate::Message::Pane(Message::MenuPick(Some(pick))))
                .padding([5, 10])
                .width(Fill)
                .style(theme::row(false))
        };
        let list = column![
            item("Open in new window", MenuItem::NewWindow),
            item("Split right", MenuItem::SplitRight),
            item("Split down", MenuItem::SplitDown),
            item("Close", MenuItem::Close),
        ]
        .spacing(1);
        let popup = container(list).padding(4).width(Length::Fixed(200.0)).style(theme::popup);
        let placed = iced::widget::pin(iced::widget::opaque(popup)).x(menu.at.x).y(menu.at.y);
        // A press anywhere else closes it.
        Some(
            mouse_area(placed)
                .on_press(crate::Message::Pane(Message::MenuPick(None)))
                .on_right_press(crate::Message::Pane(Message::MenuPick(None)))
                .into(),
        )
    }
}

/// The first pane of a grid (left, top).
fn first_pane(grid: &pane_grid::State<Leaf>) -> Pane {
    fn walk(node: &Node) -> Pane {
        match node {
            Node::Split { a, .. } => walk(a),
            Node::Pane(pane) => *pane,
        }
    }
    walk(grid.layout())
}

/// Over a pane's page while a tab is dragged: invisible parts that say
/// where the pointer is (a band along each edge, the middle), under a
/// shade of where the tab would go.
fn zones<'a>(key: PaneKey, lit: Option<Zone>) -> Element<'a, Message> {
    let part = |zone: Zone, width: Length, height: Length| -> Element<'a, Message> {
        mouse_area(Space::new().width(width).height(height))
            .on_enter(Message::Zone(key, zone, true))
            .on_exit(Message::Zone(key, zone, false))
            .interaction(iced::mouse::Interaction::Grabbing)
            .into()
    };
    let parts = column![
        part(Zone::Top, Fill, Length::FillPortion(1)),
        row![
            part(Zone::Left, Length::FillPortion(1), Fill),
            part(Zone::Center, Length::FillPortion(2), Fill),
            part(Zone::Right, Length::FillPortion(1), Fill),
        ]
        .height(Length::FillPortion(2)),
        part(Zone::Bottom, Fill, Length::FillPortion(1)),
    ];
    let shade = || -> Element<'a, Message> {
        container(Space::new().width(Fill).height(Fill))
            .style(|_: &iced::Theme| container::Style {
                background: Some(Background::Color(Color { a: 0.16, ..theme::ACCENT })),
                border: Border { color: Color { a: 0.7, ..theme::ACCENT }, width: 2.0, radius: 6.0.into() },
                ..container::Style::default()
            })
            .into()
    };
    let room = || -> Element<'a, Message> { Space::new().width(Fill).height(Fill).into() };
    let shown: Element<'a, Message> = match lit {
        None => room(),
        Some(Zone::Center) => shade(),
        Some(Zone::Left) => row![shade(), room()].into(),
        Some(Zone::Right) => row![room(), shade()].into(),
        Some(Zone::Top) => column![shade(), room()].into(),
        Some(Zone::Bottom) => column![room(), shade()].into(),
    };
    stack![container(shown).padding(6).width(Fill).height(Fill), parts].into()
}
