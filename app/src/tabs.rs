//! Tabs: each one shows a note (or a graph, which is a note too), or
//! nothing yet, and keeps its own back / forward history. Every tab sits in
//! a pane (`Tab::pane`; the panes themselves are `App::panes`), and each
//! pane has one tab in front. The focused pane's front tab is "focused";
//! everything that means "the open note" asks for it (`Tabs::note`). A tab
//! that isn't on screen keeps its note's text and undo history but not its
//! drawn view (`Note::park`); the other panes' front tabs stay drawn.
//!
//! All tabs, whatever their pane, are in one list, in strip order within
//! each pane, so what walks every tab (a rename, a save) needn't know about
//! panes. Tab ids are never reused, so a pane or a window (item 5) can own
//! a tab by its id. Notes keep their own ids (`Note::id`, new for each note
//! opened) for their timers.

use crate::panes::PaneKey as Pane;
use iced::widget::{Space, button, container, mouse_area, row, text};
use iced::{Background, Border, Color, Element, Fill, Font, Length};

use obsession_core::history::Elsewhere;
use obsession_core::workspace::TabEntry;

use crate::func_editor::Editor;
use crate::graph::Graph;
use crate::note::Note;
use crate::theme;

pub type TabId = u64;

static NEXT_TAB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A new tab id, never used before.
pub fn next_id() -> TabId {
    NEXT_TAB.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// How many notes Back remembers per tab.
const HISTORY: usize = 50;

pub struct Tab {
    pub id: TabId,
    /// The pane it's in.
    pub pane: Pane,
    pub note: Option<Note>,
    /// Notes visited in this tab before, oldest first.
    pub back: Vec<Box<str>>,
    /// Notes Forward goes to, nearest first.
    pub forward: Vec<Box<str>>,
    /// A preview tab: the next note opened replaces it. Editing the note or
    /// double-clicking the tab keeps it.
    pub preview: bool,
    /// While another tab is in front: whether this one showed its graph
    /// (or its text), the function editor open over it, and its undo for
    /// changes made from it to other notes. The front tab's live in `App`
    /// and `Workspace`.
    pub show_graph: bool,
    pub editor: Option<Editor>,
    pub elsewhere: Elsewhere,
    /// Its graph, while it's in front of a pane without the focus (the
    /// focused pane's is `App::graph`; a tab behind has none).
    pub graph: Option<Box<Graph>>,
}

impl Tab {
    pub fn new(id: TabId, pane: Pane) -> Self {
        Self {
            id,
            pane,
            note: None,
            back: Vec::new(),
            forward: Vec::new(),
            preview: true,
            show_graph: true,
            editor: None,
            elsewhere: Elsewhere::default(),
            graph: None,
        }
    }

    pub fn rel(&self) -> Option<&str> {
        self.note.as_ref().map(|n| &*n.rel)
    }

    pub fn title(&self) -> &str {
        self.note.as_ref().map_or("New tab", Note::title)
    }

    /// The note it showed goes onto its Back history (a new note is
    /// opening in it).
    pub fn leave(&mut self, forward: bool) {
        if let Some(rel) = self.rel().map(Box::from) {
            if forward {
                self.forward.insert(0, rel);
            } else {
                self.back.push(rel);
                if self.back.len() > HISTORY {
                    self.back.remove(0);
                }
            }
        }
    }

    /// A note was renamed or moved: its new path everywhere this tab
    /// remembers it (`moved` gives the new path of anything that moved).
    pub fn moved(&mut self, moved: &impl Fn(&str) -> Option<String>) {
        for rel in self.back.iter_mut().chain(self.forward.iter_mut()) {
            if let Some(new) = moved(rel) {
                *rel = new.into();
            }
        }
    }

    pub fn entry(&self) -> TabEntry {
        TabEntry {
            rel: self.rel().map(str::to_owned),
            back: self.back.iter().map(|r| r.to_string()).collect(),
            forward: self.forward.iter().map(|r| r.to_string()).collect(),
            preview: self.preview,
        }
    }
}

#[derive(Default)]
pub struct Tabs {
    /// Every pane's tabs.
    pub list: Vec<Tab>,
    /// The focused pane's front tab.
    pub focused: Option<TabId>,
    /// The tab under the pointer, for its hover colour.
    pub hovered: Option<TabId>,
}

/// Where a dragged tab would go in a strip: before this tab, or at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Before(TabId),
    End,
}

#[derive(Debug, Clone)]
pub enum Message {
    Select(TabId),
    Close(TabId),
    /// Double-click: keep a preview tab.
    Keep(TabId),
    /// The pointer went onto (`true`) or off a tab.
    Hover(TabId, bool),
    New,
    Back,
    Forward,
    /// A right-click on a tab, at this point of its window.
    Menu(TabId, iced::Point),
}

impl Tabs {
    /// Adds an empty tab to a pane, after the focused one if it's there
    /// (else after the pane's last), and returns its id. It isn't focused
    /// yet.
    pub fn add(&mut self, pane: Pane) -> TabId {
        let id = next_id();
        let at = match self.focused_index().filter(|&i| self.list[i].pane == pane) {
            Some(i) => i + 1,
            None => self.end_of(pane),
        };
        self.list.insert(at, Tab::new(id, pane));
        id
    }

    /// Where a tab added at the end of a pane's strip goes in the list.
    fn end_of(&self, pane: Pane) -> usize {
        self.list.iter().rposition(|t| t.pane == pane).map_or(self.list.len(), |i| i + 1)
    }

    /// A pane's tabs, in strip order.
    pub fn in_pane(&self, pane: Pane) -> impl Iterator<Item = &Tab> {
        self.list.iter().filter(move |t| t.pane == pane)
    }

    /// Moves a tab into a pane's strip (its own or another's), before
    /// `before` or at the end.
    pub fn move_to(&mut self, id: TabId, pane: Pane, before: Option<TabId>) {
        let Some(i) = self.index(id) else { return };
        let mut tab = self.list.remove(i);
        tab.pane = pane;
        let at = match before.and_then(|b| self.index(b)) {
            Some(at) => at,
            None => self.end_of(pane),
        };
        self.list.insert(at, tab);
    }

    pub fn index(&self, id: TabId) -> Option<usize> {
        self.list.iter().position(|t| t.id == id)
    }

    pub fn focused_index(&self) -> Option<usize> {
        self.index(self.focused?)
    }

    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.list.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.list.iter_mut().find(|t| t.id == id)
    }

    pub fn focused(&self) -> Option<&Tab> {
        self.get(self.focused?)
    }

    pub fn focused_mut(&mut self) -> Option<&mut Tab> {
        self.get_mut(self.focused?)
    }

    /// The open note: the focused tab's.
    pub fn note(&self) -> Option<&Note> {
        self.focused()?.note.as_ref()
    }

    pub fn note_mut(&mut self) -> Option<&mut Note> {
        self.focused_mut()?.note.as_mut()
    }

    /// The note with this id (`Note::id`), in whichever tab.
    pub fn note_by_id(&mut self, id: u64) -> Option<&mut Note> {
        self.list.iter_mut().filter_map(|t| t.note.as_mut()).find(|n| n.id == id)
    }

    pub fn notes_mut(&mut self) -> impl Iterator<Item = &mut Note> {
        self.list.iter_mut().filter_map(|t| t.note.as_mut())
    }

    /// The open notes showing `rel`.
    pub fn notes_on<'a>(&'a mut self, rel: &'a str) -> impl Iterator<Item = &'a mut Note> + 'a {
        self.notes_mut().filter(move |n| &*n.rel == rel)
    }

    /// The tab to bring to the front of its pane when `id` leaves it: the
    /// one after it in the strip, else the one before.
    pub fn neighbour(&self, id: TabId) -> Option<TabId> {
        let pane = self.get(id)?.pane;
        let strip: Vec<TabId> = self.in_pane(pane).map(|t| t.id).collect();
        let i = strip.iter().position(|&t| t == id)?;
        strip.get(i + 1).or_else(|| i.checked_sub(1).and_then(|j| strip.get(j))).copied()
    }

    /// The tab `step` places from the focused one in its strip, going
    /// round.
    pub fn cycle(&self, step: isize) -> Option<TabId> {
        let pane = self.focused()?.pane;
        let strip: Vec<TabId> = self.in_pane(pane).map(|t| t.id).collect();
        let n = strip.len() as isize;
        if n < 2 {
            return None;
        }
        let i = strip.iter().position(|&t| Some(t) == self.focused)? as isize;
        Some(strip[(i + step).rem_euclid(n) as usize])
    }

    /// Takes a tab out (its note is the caller's to unpin).
    pub fn remove(&mut self, id: TabId) -> Option<Tab> {
        let i = self.index(id)?;
        if self.focused == Some(id) {
            self.focused = None;
        }
        if self.hovered == Some(id) {
            self.hovered = None;
        }
        Some(self.list.remove(i))
    }

    /// A pane's tab strip: back / forward for its front tab, a tab per tab
    /// in it (title, ×; italic while it's a preview), and + for a new one.
    /// `focused`: the pane has the keyboard (its front tab is brighter);
    /// `mark`: where a dragged tab would land.
    pub fn view(&self, pane: Pane, front: Option<TabId>, focused: bool, mark: Option<Mark>) -> Element<'_, Message> {
        let front_tab = front.and_then(|id| self.get(id));
        let can_back = front_tab.is_some_and(|t| !t.back.is_empty());
        let can_forward = front_tab.is_some_and(|t| !t.forward.is_empty());
        let arrow = |label: &'static str, enabled: bool, message: Message, tip: &'static str| {
            let b = button(text(label).size(theme::TEXT_SIZE).color(if enabled { theme::TEXT } else { theme::FAINT }))
                .padding([2, 7])
                .style(flat);
            tooltip(b.on_press_maybe(enabled.then_some(message)).into(), tip)
        };
        let mut strip = row![
            arrow("←", can_back, Message::Back, "Back (Alt+←)"),
            arrow("→", can_forward, Message::Forward, "Forward (Alt+→)"),
            Space::new().width(6),
        ]
        .align_y(iced::Center)
        .height(Fill);
        // A thin divider between two tabs, unless one of them is lit; an
        // accent bar where a dragged tab would land.
        let lit = |t: &Tab| front == Some(t.id) || self.hovered == Some(t.id);
        let tabs: Vec<&Tab> = self.in_pane(pane).collect();
        for (i, tab) in tabs.iter().enumerate() {
            let marked = mark == Some(Mark::Before(tab.id));
            if i > 0 || marked {
                let divide = i > 0 && !lit(tab) && !lit(tabs[i - 1]);
                strip = strip.push(divider(divide, marked));
            }
            strip = strip.push(self.view_tab(tab, front == Some(tab.id), focused));
        }
        if mark == Some(Mark::End) {
            strip = strip.push(divider(false, true));
        }
        strip = strip.push(Space::new().width(4)).push(tooltip(
            button(text("+").size(16).color(theme::MUTED))
                .padding([0, 8])
                .style(flat)
                .on_press(Message::New)
                .into(),
            "New tab (Ctrl+T)",
        ));
        container(strip)
            .padding(iced::Padding::new(0.0).left(6).right(6).top(5))
            .height(Length::Fixed(36.0))
            .width(Fill)
            .style(|_: &iced::Theme| container::Style {
                background: Some(Background::Color(theme::PANEL)),
                ..container::Style::default()
            })
            .into()
    }

    /// `active`: in front of its pane; `focused`: the pane has the
    /// keyboard.
    fn view_tab<'a>(&'a self, tab: &'a Tab, active: bool, focused: bool) -> Element<'a, Message> {
        let hovered = self.hovered == Some(tab.id);
        let font = Font {
            style: if tab.preview { iced::font::Style::Italic } else { iced::font::Style::Normal },
            weight: if active { iced::font::Weight::Semibold } else { iced::font::Weight::Normal },
            ..theme::UI_FONT
        };
        let color = if active && focused {
            theme::HEADING
        } else if active || hovered {
            theme::TEXT
        } else {
            theme::MUTED
        };
        let name = tab.title();
        // Cut to the room the tab has, with "…" (iced doesn't ellipsize).
        let title = iced::widget::responsive(move |size| {
            text(ellipsize(name, size.width, theme::SMALL))
                .size(theme::SMALL)
                .font(font)
                .color(color)
                .wrapping(iced::widget::text::Wrapping::None)
                .into()
        });
        // The × shows on the front tab and under the pointer; its room is
        // kept either way, so titles don't move.
        let shown = active || hovered;
        let close = button(text("×").size(15).color(if shown { theme::MUTED } else { Color::TRANSPARENT }))
            .padding([0, 5])
            .style(move |t: &iced::Theme, status| if shown { flat(t, status) } else { button::Style::default() })
            .on_press_maybe(shown.then_some(Message::Close(tab.id)));
        let body = container(
            row![container(title).width(Fill).height(Length::Fixed(18.0)).clip(true), close]
                .spacing(2)
                .align_y(iced::Center),
        )
        .padding(iced::Padding::new(0.0).left(12).right(4))
        .center_y(Fill)
        .width(Fill)
        .max_width(200)
        .style(move |_: &iced::Theme| container::Style {
            background: match (active, hovered) {
                // The front tab is the page's colour: it joins the page.
                (true, _) => Some(Background::Color(theme::BG)),
                (false, true) => Some(Background::Color(theme::HOVER)),
                _ => None,
            },
            border: Border { radius: iced::border::Radius::new(0.0).top(6.0), ..Border::default() },
            ..container::Style::default()
        });
        let area = mouse_area(body)
            .on_press(Message::Select(tab.id))
            .on_middle_press(Message::Close(tab.id))
            .on_double_click(Message::Keep(tab.id))
            .on_enter(Message::Hover(tab.id, true))
            .on_exit(Message::Hover(tab.id, false));
        let id = tab.id;
        let area = crate::right_click::right_click(area, move |_, at| Message::Menu(id, at));
        // The note's path on hover (the title is often cut).
        let tip = match tab.rel() {
            Some(rel) if tab.preview => format!("{}  · preview: double-click to keep", rel.trim_end_matches(".md")),
            Some(rel) => rel.trim_end_matches(".md").to_owned(),
            None => "New tab".to_owned(),
        };
        iced::widget::tooltip(
            area,
            container(text(tip).size(theme::SMALL).color(theme::TEXT)).padding([4, 8]).style(theme::popup),
            iced::widget::tooltip::Position::Bottom,
        )
        .gap(4)
        .delay(std::time::Duration::from_millis(600))
        .into()
    }
}

/// `name`, cut with "…" to about `width` pixels of text at `size` (an
/// estimate from Segoe UI's average letter width).
fn ellipsize(name: &str, width: f32, size: f32) -> String {
    let per = size * 0.5;
    let fits = (width / per).floor().max(1.0) as usize;
    if name.chars().count() <= fits {
        return name.to_owned();
    }
    let keep: String = name.chars().take(fits.saturating_sub(1)).collect();
    format!("{}…", keep.trim_end())
}

/// Between two tabs: a thin line (`divide`), or an accent bar where a
/// dragged tab would land (`marked`), or just room.
fn divider<'a>(divide: bool, marked: bool) -> Element<'a, Message> {
    container(Space::new().width(if marked { 3 } else { 1 }).height(if marked { 22 } else { 16 }))
        .style(move |_: &iced::Theme| container::Style {
            background: if marked {
                Some(Background::Color(theme::ACCENT))
            } else {
                divide.then_some(Background::Color(theme::LINE))
            },
            border: Border { radius: 1.5.into(), ..Border::default() },
            ..container::Style::default()
        })
        .into()
}

/// A borderless little button: lit on hover.
fn flat(_: &iced::Theme, status: button::Status) -> button::Style {
    button::Style {
        background: match status {
            button::Status::Hovered | button::Status::Pressed => Some(Background::Color(theme::HOVER)),
            _ => None,
        },
        text_color: theme::TEXT,
        border: Border { radius: 5.0.into(), ..Border::default() },
        ..button::Style::default()
    }
}

fn tooltip<'a>(content: Element<'a, Message>, tip: &'static str) -> Element<'a, Message> {
    iced::widget::tooltip(
        content,
        container(text(tip).size(theme::SMALL).color(theme::TEXT)).padding([4, 8]).style(theme::popup),
        iced::widget::tooltip::Position::Bottom,
    )
    .gap(4)
    .into()
}
