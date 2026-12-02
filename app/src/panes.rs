//! Splits (milestone 12, item 4): the page area is a `pane_grid`; each pane
//! has its own tab strip, tab in front and view mode, and every divider
//! drags to resize.
//!
//! One pane has the focus (the keyboard, the toolbar's mode, "the open
//! note"). Its front tab is `Tabs::focused`, its mode `App::mode`, and what
//! its tab shows beyond the note (the graph, the function editor, undo for
//! other notes) lives in `App` and `Workspace` as before. The other panes'
//! front tabs keep theirs on the tab (`Tab::graph`, `Tab::editor`, ...) and
//! stay drawn. Moving the focus (`focus_pane`) puts the focused pane's away
//! (`stow_focus`) and brings the other's in (`load_focus`).
//!
//! A tab is dragged by its title: past a few pixels a label follows the
//! pointer, each pane's page shows where it would land (its middle: join
//! that pane; near an edge: split it there), and a strip shows a bar where
//! it would go among the tabs. Letting go moves it (`drop_tab`); a pane left
//! without tabs closes.

use iced::widget::pane_grid::{self, Axis, Configuration, Node, Pane};
use iced::widget::{Space, column, container, mouse_area, row, stack, text};
use iced::{Background, Border, Color, Element, Fill, Length, Point, Task};

use obsession_core::nodes;
use obsession_core::workspace::{Layout, PaneEntry, Tree};

use crate::note::{Mode, Note};
use crate::tabs::{self, Mark, Tab, TabId, Tabs};
use crate::{App, Workspace, theme};

/// A pane as the grid keeps it. For the focused pane both are out of date:
/// the real ones are `Tabs::focused` and `App::mode`, written back here
/// when the focus moves (`App::stow_focus`).
pub struct Leaf {
    pub front: Option<TabId>,
    pub mode: Mode,
}

pub struct Panes {
    pub grid: pane_grid::State<Leaf>,
    pub focus: Pane,
}

impl Panes {
    pub fn new(mode: Mode) -> Self {
        let (grid, focus) = pane_grid::State::new(Leaf { front: None, mode });
        Self { grid, focus }
    }

    /// The pane, other than the focused one, with `id` in front.
    pub fn showing(&self, id: TabId) -> Option<Pane> {
        self.grid.iter().find(|(pane, leaf)| **pane != self.focus && leaf.front == Some(id)).map(|(pane, _)| *pane)
    }

    /// The panes left to right, top to bottom.
    pub fn ordered(&self) -> Vec<Pane> {
        fn walk(node: &Node, out: &mut Vec<Pane>) {
            match node {
                Node::Split { a, b, .. } => {
                    walk(a, out);
                    walk(b, out);
                }
                Node::Pane(pane) => out.push(*pane),
            }
        }
        let mut out = Vec::new();
        walk(self.grid.layout(), &mut out);
        out
    }
}

/// Where a dragged tab would land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A part of a pane's page: its middle joins the pane, an edge splits
    /// it.
    Zone(Pane, Zone),
    /// Among a pane's tabs.
    Strip(Pane, Mark),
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
    /// Where the pointer first moved to after the press.
    pub start: Option<Point>,
    /// Where the pointer is now (window coordinates).
    pub at: Point,
    /// Moved far enough to be a drag.
    pub moving: bool,
    pub target: Option<Target>,
}

/// How far the pointer moves before a held tab is being dragged.
const DRAG_START: f32 = 6.0;

#[derive(Debug, Clone)]
pub enum Message {
    /// A press anywhere in a pane (after what the press did inside it).
    Clicked(Pane),
    Resized(pane_grid::ResizeEvent),
    /// From a pane's tab strip.
    Tab(Pane, tabs::Message),
    /// The pointer moved while a tab is held.
    DragMove(Point),
    /// While a tab is dragged: the pointer went onto (`true`) or off a part
    /// of a pane's page...
    Zone(Pane, Zone, bool),
    /// ...or onto or off a pane's tab strip.
    Strip(Pane, bool),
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

/// What `.obsessed/workspace.txt` keeps: the panes, their tabs, and the
/// focused pane (`mode` is the focused pane's, `App::mode`).
pub fn saved_layout(ws: &Workspace, mode: Mode) -> Layout {
    fn walk(node: &Node, ws: &Workspace, mode: Mode) -> Tree {
        match node {
            Node::Split { axis, ratio, a, b, .. } => Tree::Split {
                side_by_side: *axis == Axis::Vertical,
                ratio: *ratio,
                a: Box::new(walk(a, ws, mode)),
                b: Box::new(walk(b, ws, mode)),
            },
            Node::Pane(pane) => {
                let focused = *pane == ws.panes.focus;
                let leaf = ws.panes.grid.get(*pane);
                let front = if focused { ws.tabs.focused } else { leaf.and_then(|l| l.front) };
                let mode = if focused { mode } else { leaf.map_or(mode, |l| l.mode) };
                let tabs: Vec<&Tab> = ws.tabs.in_pane(*pane).collect();
                Tree::Pane(PaneEntry {
                    tabs: tabs.iter().map(|t| t.entry()).collect(),
                    front: tabs.iter().position(|t| Some(t.id) == front).unwrap_or(0),
                    mode: Some(mode_word(mode).to_owned()),
                })
            }
        }
    }
    let focus = ws.panes.ordered().iter().position(|p| *p == ws.panes.focus).unwrap_or(0);
    Layout { root: walk(ws.panes.grid.layout(), ws, mode), focus }
}

/// The grid for a saved tree; `ids` are the tab ids each pane's tabs will
/// get, in order.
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
pub fn landing(tabs: &Tabs, dragged: TabId, pane: Pane, mark: Mark) -> Option<Mark> {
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

impl App {
    pub(crate) fn pane_message(&mut self, message: Message) -> Task<crate::Message> {
        match message {
            Message::Clicked(pane) => self.focus_pane(pane),
            Message::Resized(event) => {
                if let Some(ws) = &mut self.workspace {
                    ws.panes.grid.resize(event.split, event.ratio.clamp(0.1, 0.9));
                }
                Task::none()
            }
            Message::Tab(pane, message) => self.strip_message(pane, message),
            Message::DragMove(at) => {
                if let Some(drag) = &mut self.tab_drag {
                    drag.at = at;
                    match drag.start {
                        None => drag.start = Some(at),
                        Some(start) if !drag.moving && start.distance(at) > DRAG_START => drag.moving = true,
                        Some(_) => {}
                    }
                }
                Task::none()
            }
            Message::Zone(pane, zone, on) => {
                if let Some(drag) = self.tab_drag.as_mut().filter(|d| d.moving) {
                    if on {
                        drag.target = Some(Target::Zone(pane, zone));
                    } else if drag.target == Some(Target::Zone(pane, zone)) {
                        drag.target = None;
                    }
                }
                Task::none()
            }
            Message::Strip(pane, on) => {
                if let Some(drag) = self.tab_drag.as_mut().filter(|d| d.moving) {
                    let here = matches!(drag.target, Some(Target::Strip(p, _)) if p == pane);
                    if on && !here {
                        drag.target = Some(Target::Strip(pane, Mark::End));
                    } else if !on && here {
                        drag.target = None;
                    }
                }
                Task::none()
            }
        }
    }

    /// A message from a pane's tab strip.
    fn strip_message(&mut self, pane: Pane, message: tabs::Message) -> Task<crate::Message> {
        match message {
            tabs::Message::Hover(id, on) => {
                if let Some(drag) = self.tab_drag.as_mut().filter(|d| d.moving) {
                    if on {
                        drag.target = Some(Target::Strip(pane, Mark::Before(id)));
                    } else if drag.target == Some(Target::Strip(pane, Mark::Before(id))) {
                        drag.target = Some(Target::Strip(pane, Mark::End));
                    }
                }
                self.tab_message(message)
            }
            // A press on a tab: it comes to the front, and may be dragged.
            tabs::Message::Select(id) => {
                let task = self.tab_message(message);
                self.tab_drag = Some(TabDrag { id, start: None, at: Point::ORIGIN, moving: false, target: None });
                task
            }
            tabs::Message::Close(_) | tabs::Message::Keep(_) => self.tab_message(message),
            tabs::Message::New | tabs::Message::Back | tabs::Message::Forward => {
                let focus = self.focus_pane(pane);
                Task::batch([focus, self.tab_message(message)])
            }
        }
    }

    /// Gives another pane the focus: the focused one's note saves, and what
    /// it shows stays drawn.
    pub(crate) fn focus_pane(&mut self, pane: Pane) -> Task<crate::Message> {
        let Some(ws) = &self.workspace else {
            return Task::none();
        };
        if ws.panes.focus == pane || ws.panes.grid.get(pane).is_none() {
            return Task::none();
        }
        let save = self.save_now();
        self.save_views();
        self.stow_focus();
        Task::batch([save, self.load_focus(pane)])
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
        if let Some(leaf) = ws.panes.grid.get_mut(ws.panes.focus) {
            leaf.front = front;
            leaf.mode = mode;
        }
    }

    /// Gives `pane` the focus, after `stow_focus`: its mode and front tab
    /// come into `App`, with the tab's graph (rebuilt, keeping its view),
    /// editor and undo.
    pub(crate) fn load_focus(&mut self, pane: Pane) -> Task<crate::Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let Some(leaf) = ws.panes.grid.get(pane) else {
            return Task::none();
        };
        let (front, mode) = (leaf.front, leaf.mode);
        ws.panes.focus = pane;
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
        let wanting: Vec<Pane> = ws
            .panes
            .grid
            .iter()
            .filter(|(pane, leaf)| {
                **pane != focus
                    && leaf.front.and_then(|id| ws.tabs.get(id)).is_some_and(|t| {
                        t.show_graph && t.graph.is_none() && t.note.as_ref().is_some_and(|n| nodes::is_graph(&n.rel))
                    })
            })
            .map(|(pane, _)| *pane)
            .collect();
        if wanting.is_empty() {
            return;
        }
        self.stow_focus();
        for pane in wanting {
            let _ = self.load_focus(pane);
            self.stow_focus();
        }
        let _ = self.load_focus(focus);
    }

    /// Lets go of a dragged tab where it's over: its own strip reorders it;
    /// another pane's strip or middle moves it there; a pane's edge splits
    /// that pane and moves it into the new half. It ends up in front, with
    /// the focus; a pane left without tabs closes.
    pub(crate) fn drop_tab(&mut self, drag: TabDrag) -> Task<crate::Message> {
        let (Some(ws), Some(target)) = (&mut self.workspace, drag.target) else {
            return Task::none();
        };
        let id = drag.id;
        let Some(from) = ws.tabs.get(id).map(|t| t.pane) else {
            return Task::none();
        };
        let alone = ws.tabs.in_pane(from).count() == 1;
        let (dest, before, split) = match target {
            Target::Strip(pane, mark) => {
                let Some(mark) = landing(&ws.tabs, id, pane, mark) else {
                    return Task::none();
                };
                let before = match mark {
                    Mark::Before(t) => Some(t),
                    Mark::End => None,
                };
                if pane == from {
                    ws.tabs.move_to(id, from, before);
                    return Task::none();
                }
                (pane, before, None)
            }
            Target::Zone(pane, Zone::Center) if pane == from => return Task::none(),
            Target::Zone(pane, Zone::Center) => (pane, None, None),
            Target::Zone(pane, _) if pane == from && alone => return Task::none(),
            Target::Zone(pane, zone) => (pane, None, Some(zone)),
        };
        let save = self.save_now();
        self.save_views();
        self.stow_focus();
        let Some(ws) = &mut self.workspace else {
            return save;
        };
        let dest = match split {
            Some(zone) => {
                let mode = ws.panes.grid.get(dest).map_or(Mode::Live, |l| l.mode);
                let axis = match zone {
                    Zone::Left | Zone::Right => Axis::Vertical,
                    _ => Axis::Horizontal,
                };
                let Some((new, _)) = ws.panes.grid.split(axis, dest, Leaf { front: None, mode }) else {
                    return Task::batch([save, self.load_focus(from)]);
                };
                if matches!(zone, Zone::Left | Zone::Top) {
                    ws.panes.grid.swap(new, dest);
                }
                new
            }
            None => dest,
        };
        let from_mode = ws.panes.grid.get(from).map_or(Mode::Live, |l| l.mode);
        let dest_mode = ws.panes.grid.get(dest).map_or(Mode::Live, |l| l.mode);
        // Out of its pane: the next tab there comes to the front, or the
        // pane closes.
        let mut drawn = Task::none();
        if ws.panes.grid.get(from).is_some_and(|l| l.front == Some(id)) {
            let next = ws.tabs.neighbour(id);
            if let Some(leaf) = ws.panes.grid.get_mut(from) {
                leaf.front = next;
            }
            if let Some(note) = next.and_then(|n| ws.tabs.get_mut(n)).and_then(|t| t.note.as_mut()) {
                drawn = draw_again(note, from_mode);
            }
        }
        ws.tabs.move_to(id, dest, before);
        if ws.tabs.in_pane(from).next().is_none() {
            ws.panes.grid.close(from);
        }
        // Into the other: what was in front there goes behind.
        let old = ws.panes.grid.get(dest).and_then(|l| l.front).filter(|&old| old != id);
        if let Some(tab) = old.and_then(|old| ws.tabs.get_mut(old)) {
            tab.graph = None;
            if let Some(note) = &mut tab.note {
                note.park();
            }
        }
        if let Some(leaf) = ws.panes.grid.get_mut(dest) {
            leaf.front = Some(id);
        }
        // Drawn in its new pane's mode.
        if let Some(note) = ws.tabs.get_mut(id).and_then(|t| t.note.as_mut())
            && !note.is_parked()
            && from_mode != dest_mode
        {
            note.set_mode(dest_mode);
        }
        let load = self.load_focus(dest);
        self.draw_graphs();
        Task::batch([save, drawn, load])
    }

    /// Closes a tab in a pane without the focus (its note was saved when
    /// that pane lost the focus): the next tab there comes to the front, or
    /// the pane closes.
    pub(crate) fn close_behind(&mut self, id: TabId, pane: Pane) -> Task<crate::Message> {
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let front = ws.panes.grid.get(pane).is_some_and(|l| l.front == Some(id));
        let next = if front { ws.tabs.neighbour(id) } else { None };
        if let Some(tab) = ws.tabs.remove(id)
            && let Some(note) = tab.note
        {
            ws.store.unpin(&note.rel);
        }
        if !front {
            return Task::none();
        }
        let mode = ws.panes.grid.get(pane).map_or(Mode::Live, |l| l.mode);
        let Some(next) = next else {
            ws.panes.grid.close(pane);
            return Task::none();
        };
        if let Some(leaf) = ws.panes.grid.get_mut(pane) {
            leaf.front = Some(next);
        }
        let drawn = match ws.tabs.get_mut(next).and_then(|t| t.note.as_mut()) {
            Some(note) => draw_again(note, mode),
            None => Task::none(),
        };
        self.draw_graphs();
        drawn
    }

    /// The focused pane lost its last tab: it closes (unless it's the only
    /// one) and the pane beside it takes the focus. Says whether it did.
    pub(crate) fn close_empty_focus(&mut self) -> Option<Task<crate::Message>> {
        let ws = self.workspace.as_mut()?;
        if ws.tabs.focused.is_some() || ws.panes.grid.len() < 2 || ws.tabs.in_pane(ws.panes.focus).next().is_some() {
            return None;
        }
        let (_, sibling) = ws.panes.grid.close(ws.panes.focus)?;
        // What was focused is gone; nothing to stow.
        let sibling = ws.panes.grid.get(sibling).map(|_| sibling).or_else(|| ws.panes.ordered().first().copied())?;
        Some(self.load_focus(sibling))
    }

    /// Opens the panes and tabs saved in `.obsessed/workspace.txt` (notes
    /// gone since leave their tabs empty): each pane's front tab drawn, the
    /// others parked, the saved pane focused.
    pub(crate) fn restore_tabs(&mut self) -> Task<crate::Message> {
        let mode = self.mode;
        let Some(ws) = &mut self.workspace else {
            return Task::none();
        };
        let mut layout = Layout::load(&ws.vault.root);
        layout.retain_existing(|rel| ws.vault.note(rel).is_some());
        let entries = layout.root.panes();
        let ids: Vec<Vec<TabId>> = entries.iter().map(|p| p.tabs.iter().map(|_| tabs::next_id()).collect()).collect();
        ws.panes.grid = pane_grid::State::with_configuration(configuration(&layout.root, &ids, &mut 0, mode));
        let order = ws.panes.ordered();
        ws.panes.focus = order.get(layout.focus).or(order.first()).copied().unwrap_or(ws.panes.focus);
        ws.tabs = Tabs::default();
        let mut drawn = Vec::new();
        for ((pane, entry), ids) in order.iter().zip(&entries).zip(&ids) {
            let (front, pane_mode) = ws.panes.grid.get(*pane).map_or((None, mode), |l| (l.front, l.mode));
            for (saved, &id) in entry.tabs.iter().zip(ids) {
                let mut tab = Tab::new(id, *pane);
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
                    if Some(id) == front && *pane != ws.panes.focus {
                        drawn.push(draw_again(&mut note, pane_mode));
                    }
                    tab.note = Some(note);
                }
                ws.tabs.list.push(tab);
            }
        }
        let focus = ws.panes.focus;
        let load = self.load_focus(focus);
        self.draw_graphs();
        Task::batch(drawn.into_iter().chain([load]))
    }

    /// The pages: one per pane, with its strip, split by dividers that drag.
    pub(crate) fn view_panes<'a>(&'a self, ws: &'a Workspace) -> Element<'a, crate::Message> {
        let grid = pane_grid::PaneGrid::new(&ws.panes.grid, |pane, leaf, _| pane_grid::Content::new(self.view_pane(ws, pane, leaf)))
            .on_click(|pane| crate::Message::Pane(Message::Clicked(pane)))
            .on_resize(6, |event| crate::Message::Pane(Message::Resized(event)))
            .spacing(1)
            .style(|_: &iced::Theme| pane_grid::Style {
                hovered_region: pane_grid::Highlight {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                },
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

    fn view_pane<'a>(&'a self, ws: &'a Workspace, pane: Pane, leaf: &'a Leaf) -> Element<'a, crate::Message> {
        let focused = pane == ws.panes.focus;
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
                Some(Target::Zone(p, zone)) if p == pane => Some(zone),
                _ => None,
            };
            layers.push(zones(pane, lit).map(crate::Message::Pane));
        }
        let page = iced::widget::Stack::with_children(layers).width(Fill).height(Fill);
        let mark = match drag.and_then(|d| Some((d.id, d.target?))) {
            Some((id, Target::Strip(p, mark))) if p == pane => landing(&ws.tabs, id, pane, mark),
            _ => None,
        };
        let strip = mouse_area(ws.tabs.view(pane, front, focused, mark).map(move |m| crate::Message::Pane(Message::Tab(pane, m))))
            .on_enter(crate::Message::Pane(Message::Strip(pane, true)))
            .on_exit(crate::Message::Pane(Message::Strip(pane, false)));
        column![strip, page].into()
    }

    /// The label that follows the pointer while a tab is dragged.
    pub(crate) fn view_drag_label(&self) -> Option<Element<'_, crate::Message>> {
        let drag = self.tab_drag.as_ref().filter(|d| d.moving)?;
        let title = self.workspace.as_ref()?.tabs.get(drag.id)?.title();
        let label = container(text(title).size(theme::SMALL).color(theme::HEADING)).padding([5, 12]).style(theme::popup);
        Some(iced::widget::pin(label).x(drag.at.x + 14.0).y(drag.at.y + 10.0).into())
    }
}

/// Over a pane's page while a tab is dragged: invisible parts that say
/// where the pointer is (a band along each edge, the middle), under a
/// shade of where the tab would go.
fn zones<'a>(pane: Pane, lit: Option<Zone>) -> Element<'a, Message> {
    let part = |zone: Zone, width: Length, height: Length| -> Element<'a, Message> {
        mouse_area(Space::new().width(width).height(height))
            .on_enter(Message::Zone(pane, zone, true))
            .on_exit(Message::Zone(pane, zone, false))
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
