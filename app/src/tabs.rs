//! Tabs: each one shows a note (or a graph, which is a note too), or
//! nothing yet, and keeps its own back / forward history. One tab is in
//! front ("focused"); everything that means "the open note" asks for it
//! (`Tabs::note`). A tab that isn't on screen keeps its note's text and
//! undo history but not its drawn view (`Note::park`).
//!
//! Tab ids are never reused, so a pane (milestone 12, item 4) or a window
//! (item 5) can own a tab by its id. Notes keep their own ids (`Note::id`,
//! new for each note opened) for their timers.

use iced::widget::{Space, button, container, mouse_area, row, text};
use iced::{Background, Border, Color, Element, Fill, Font, Length};

use obsession_core::history::Elsewhere;
use obsession_core::workspace::{Layout, TabEntry};

use crate::func_editor::Editor;
use crate::note::Note;
use crate::theme;

pub type TabId = u64;

/// How many notes Back remembers per tab.
const HISTORY: usize = 50;

pub struct Tab {
    pub id: TabId,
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
}

impl Tab {
    fn new(id: TabId) -> Self {
        Self {
            id,
            note: None,
            back: Vec::new(),
            forward: Vec::new(),
            preview: true,
            show_graph: true,
            editor: None,
            elsewhere: Elsewhere::default(),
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
    pub list: Vec<Tab>,
    pub focused: Option<TabId>,
    next_id: TabId,
    /// The tab under the pointer, for its hover colour.
    pub hovered: Option<TabId>,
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
}

impl Tabs {
    /// Adds an empty tab after the focused one (or at the end) and returns
    /// its id. It isn't focused yet.
    pub fn add(&mut self) -> TabId {
        self.next_id += 1;
        let id = self.next_id;
        let at = self.focused_index().map_or(self.list.len(), |i| i + 1);
        self.list.insert(at, Tab::new(id));
        id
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

    /// The tab to focus when `id` closes: the one after it, else the one
    /// before.
    pub fn neighbour(&self, id: TabId) -> Option<TabId> {
        let i = self.index(id)?;
        self.list.get(i + 1).or_else(|| i.checked_sub(1).and_then(|j| self.list.get(j))).map(|t| t.id)
    }

    /// The tab `step` places from the focused one, going round.
    pub fn cycle(&self, step: isize) -> Option<TabId> {
        let n = self.list.len() as isize;
        if n < 2 {
            return None;
        }
        let i = self.focused_index()? as isize;
        Some(self.list[(i + step).rem_euclid(n) as usize].id)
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

    /// What `.obsessed/workspace.txt` keeps.
    pub fn layout(&self) -> Layout {
        Layout {
            tabs: self.list.iter().map(Tab::entry).collect(),
            focus: self.focused_index().unwrap_or(0),
        }
    }

    /// Empty tabs for a saved layout's (notes are opened into them by the
    /// app); returns their ids, in order.
    pub fn restore(&mut self, layout: &Layout) -> Vec<TabId> {
        layout
            .tabs
            .iter()
            .map(|entry| {
                self.next_id += 1;
                let mut tab = Tab::new(self.next_id);
                tab.back = entry.back.iter().map(|r| r.as_str().into()).collect();
                tab.forward = entry.forward.iter().map(|r| r.as_str().into()).collect();
                tab.preview = entry.preview;
                self.list.push(tab);
                self.next_id
            })
            .collect()
    }

    /// The tab strip: back / forward for the focused tab, a tab per open
    /// tab (title, ×; italic while it's a preview), and + for a new one.
    pub fn view(&self) -> Element<'_, Message> {
        let focused = self.focused();
        let can_back = focused.is_some_and(|t| !t.back.is_empty());
        let can_forward = focused.is_some_and(|t| !t.forward.is_empty());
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
        // A thin divider between two tabs, unless one of them is lit.
        let lit = |t: &Tab| self.focused == Some(t.id) || self.hovered == Some(t.id);
        for (i, tab) in self.list.iter().enumerate() {
            if i > 0 {
                let divide = !lit(tab) && !lit(&self.list[i - 1]);
                strip = strip.push(
                    container(Space::new().width(1).height(16)).style(move |_: &iced::Theme| container::Style {
                        background: divide.then_some(Background::Color(theme::LINE)),
                        ..container::Style::default()
                    }),
                );
            }
            strip = strip.push(self.view_tab(tab));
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

    fn view_tab<'a>(&'a self, tab: &'a Tab) -> Element<'a, Message> {
        let active = self.focused == Some(tab.id);
        let hovered = self.hovered == Some(tab.id);
        let font = Font {
            style: if tab.preview { iced::font::Style::Italic } else { iced::font::Style::Normal },
            weight: if active { iced::font::Weight::Semibold } else { iced::font::Weight::Normal },
            ..theme::UI_FONT
        };
        let color = if active { theme::HEADING } else if hovered { theme::TEXT } else { theme::MUTED };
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
