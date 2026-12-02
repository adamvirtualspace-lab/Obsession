//! Icons: the Lucide icon font (ISC licence, the set Obsidian uses), drawn
//! as text, so an icon takes the theme's colours and any size and costs no
//! renderer of its own.
//!
//! The font in `app/assets/lucide/` holds only the glyphs named here (a
//! subset made by `app/assets/lucide/subset.py`, which reads this file).
//! To add an icon: find its name and codepoint in lucide-static's
//! `font/info.json` (the version in that folder's README), add a variant and
//! its line in `Icon::glyph`, then run the script again.

use std::time::Duration;

use iced::widget::{Space, Text, button, container, stack, text, tooltip};
use iced::{Color, Element, Font};

use crate::theme;

/// The font's family name, as the file names it.
pub const FONT: Font = Font::with_name("lucide");

/// The font's bytes, loaded at start (`main`).
pub const FONT_BYTES: &[u8] = include_bytes!("../assets/lucide/lucide-subset.ttf");

/// A toolbar icon's size.
pub const TOOL_SIZE: f32 = 15.0;

/// How long the pointer rests on a button before its tooltip shows.
const TOOLTIP_DELAY: Duration = Duration::from_millis(400);

/// Some are for the sidebar and tabs (milestone 12, items 2 and 3) and not
/// drawn yet.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Folder,
    FolderOpen,
    File,
    FileText,
    Search,
    Settings,
    Plus,
    FilePlus,
    FolderPlus,
    Sort,
    SortAz,
    CollapseAll,
    Locate,
    PanelLeft,
    PanelLeftClose,
    Graph,
    Play,
    Link,
    Users,
    Bookmark,
    Tag,
    Hash,
    ChevronRight,
    ChevronDown,
    ChevronsUpDown,
    X,
    Check,
    Minus,
    More,
    MoreVertical,
    ExternalLink,
    Trash,
    Pencil,
    BookOpen,
    Code,
    Columns,
    Edit,
    History,
    Wire,
    Function,
    Warning,
    Alert,
    Clock,
    Pin,
    Vault,
    Refresh,
    Undo,
    FolderTree,
}

impl Icon {
    /// The glyph in the Lucide font, and Lucide's name for it.
    pub const fn glyph(self) -> (char, &'static str) {
        match self {
            Icon::Folder => ('\u{e0dc}', "folder"),
            Icon::FolderOpen => ('\u{e247}', "folder-open"),
            Icon::File => ('\u{e0c4}', "file"),
            Icon::FileText => ('\u{e0d0}', "file-text"),
            Icon::Search => ('\u{e155}', "search"),
            Icon::Settings => ('\u{e158}', "settings"),
            Icon::Plus => ('\u{e141}', "plus"),
            Icon::FilePlus => ('\u{e0cd}', "file-plus"),
            Icon::FolderPlus => ('\u{e0de}', "folder-plus"),
            Icon::Sort => ('\u{e381}', "arrow-up-down"),
            Icon::SortAz => ('\u{e41a}', "arrow-down-a-z"),
            Icon::CollapseAll => ('\u{e228}', "chevrons-down-up"),
            Icon::Locate => ('\u{e1db}', "locate-fixed"),
            Icon::PanelLeft => ('\u{e12e}', "panel-left"),
            Icon::PanelLeftClose => ('\u{e21c}', "panel-left-close"),
            Icon::Graph => ('\u{e28d}', "git-fork"),
            Icon::Play => ('\u{e140}', "play"),
            Icon::Link => ('\u{e108}', "link"),
            Icon::Users => ('\u{e1a4}', "users"),
            Icon::Bookmark => ('\u{e064}', "bookmark"),
            Icon::Tag => ('\u{e183}', "tag"),
            Icon::Hash => ('\u{e0f2}', "hash"),
            Icon::ChevronRight => ('\u{e073}', "chevron-right"),
            Icon::ChevronDown => ('\u{e071}', "chevron-down"),
            Icon::ChevronsUpDown => ('\u{e211}', "chevrons-up-down"),
            Icon::X => ('\u{e1b2}', "x"),
            Icon::Check => ('\u{e070}', "check"),
            Icon::Minus => ('\u{e120}', "minus"),
            Icon::More => ('\u{e0ba}', "ellipsis"),
            Icon::MoreVertical => ('\u{e0bb}', "ellipsis-vertical"),
            Icon::ExternalLink => ('\u{e0bd}', "external-link"),
            Icon::Trash => ('\u{e18e}', "trash-2"),
            Icon::Pencil => ('\u{e1f9}', "pencil"),
            Icon::BookOpen => ('\u{e063}', "book-open"),
            Icon::Code => ('\u{e097}', "code"),
            Icon::Columns => ('\u{e09c}', "columns-2"),
            Icon::Edit => ('\u{e176}', "square-pen"),
            Icon::History => ('\u{e1f5}', "history"),
            Icon::Wire => ('\u{e38f}', "spline"),
            Icon::Function => ('\u{e22d}', "square-function"),
            Icon::Warning => ('\u{e193}', "triangle-alert"),
            Icon::Alert => ('\u{e07b}', "circle-alert"),
            Icon::Clock => ('\u{e08b}', "clock"),
            Icon::Pin => ('\u{e259}', "pin"),
            Icon::Vault => ('\u{e594}', "vault"),
            Icon::Refresh => ('\u{e149}', "refresh-cw"),
            Icon::Undo => ('\u{e2a1}', "undo-2"),
            Icon::FolderTree => ('\u{e340}', "folder-tree"),
        }
    }

    pub const fn char(self) -> char {
        self.glyph().0
    }
}

/// An icon as a text widget: chain `.style`, `.align_x` and the rest as on
/// any `Text`. Its box is `size` square, centred.
pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> Text<'a> {
    bare(icon, size).color(color)
}

/// An icon without a colour of its own: it takes the colour of what holds
/// it (a button's text colour, so hover and pressed states show).
fn bare<'a>(icon: Icon, size: f32) -> Text<'a> {
    text(icon.char())
        .font(FONT)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(size.into()))
        .width(size)
        .center()
}

/// A toolbar button showing an icon, with a tooltip under it.
pub fn tool_icon<'a, M: Clone + 'a>(glyph: Icon, tooltip: &str, message: M) -> Element<'a, M> {
    tool_icon_with(glyph, tooltip, Some(message), false)
}

/// A toolbar button: `active` draws it pressed in (a panel that shows, a
/// popup that's open); no message draws it greyed and inert.
pub fn tool_icon_with<'a, M: Clone + 'a>(
    glyph: Icon,
    tip: &str,
    message: Option<M>,
    active: bool,
) -> Element<'a, M> {
    let b = button(bare(glyph, TOOL_SIZE))
        .on_press_maybe(message)
        .padding(theme::icon_pad())
        .style(theme::icon_button(active));
    with_tooltip(b, tip)
}

/// A toolbar button with a small dot in its corner while `dot` has a
/// colour (something under way, as the Runs button while functions run).
pub fn tool_icon_dot<'a, M: Clone + 'a>(
    glyph: Icon,
    tip: &str,
    message: M,
    active: bool,
    dot: Option<Color>,
) -> Element<'a, M> {
    let Some(dot) = dot else {
        return tool_icon_with(glyph, tip, Some(message), active);
    };
    let badge = container(Space::new().width(6).height(6)).style(move |_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(dot)),
        border: iced::Border { radius: 3.0.into(), ..iced::Border::default() },
        ..container::Style::default()
    });
    let face = stack![
        bare(glyph, TOOL_SIZE),
        container(badge).align_right(iced::Fill).align_top(iced::Fill),
    ];
    let b = button(face)
        .on_press(message)
        .padding(theme::icon_pad())
        .style(theme::icon_button(active));
    with_tooltip(b, tip)
}

/// A tooltip under `content`, as the toolbar's buttons have.
pub fn with_tooltip<'a, M: 'a>(content: impl Into<Element<'a, M>>, tip: &str) -> Element<'a, M> {
    tooltip(
        content,
        container(text(tip.to_owned()).size(theme::SMALL).color(theme::TEXT))
            .padding([4, 8])
            .style(theme::popup),
        tooltip::Position::Bottom,
    )
    .gap(4)
    .delay(TOOLTIP_DELAY)
    .into()
}

/// One choice of a segmented control (`segments`): a word, or an icon
/// when `icon` is given; a tooltip; whether it's the current one.
pub struct Segment<'s, M> {
    pub label: &'s str,
    pub icon: Option<Icon>,
    pub tip: &'s str,
    pub message: M,
    pub selected: bool,
}

/// Choices side by side in one dark pill, the chosen one on a lighter fill
/// (as ZenNotes' Edit / Split / Preview).
pub fn segments<'a, M: Clone + 'a>(items: Vec<Segment<'_, M>>) -> Element<'a, M> {
    let mut strip = iced::widget::row![].spacing(2);
    for item in items {
        let face: Element<'a, M> = match item.icon {
            Some(glyph) => bare(glyph, TOOL_SIZE).into(),
            None => text(item.label.to_owned())
                .size(theme::SMALL)
                .wrapping(text::Wrapping::None)
                .into(),
        };
        let b = button(face)
            .on_press(item.message)
            .padding(theme::segment_pad())
            .style(theme::segment(item.selected));
        strip = strip.push(with_tooltip(b, item.tip));
    }
    container(strip).padding(2).style(theme::segments).into()
}
