//! STAND-IN, replaced by item 1's `icons.rs` (the Lucide icon font) when
//! the branches merge. Same API as item 1's: `Icon`, `icon(icon, size,
//! color)`, `tool_icon(icon, tooltip, message)`. Until then the glyphs come
//! from Windows' own icon font, Segoe MDL2 Assets (on every Windows 10 and
//! 11), with no font of our own to ship.

#![allow(dead_code)] // Item 1 uses the icons this stand-in leaves unused.

use iced::widget::{Text, button, container, text, tooltip};
use iced::{Color, Element, Font};

use crate::theme;

const FONT: Font = Font::with_name("Segoe MDL2 Assets");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    CollapseAll,
    Locate,
    PanelLeft,
    Graph,
    Play,
    Link,
    Users,
    Bookmark,
    Tag,
    ChevronRight,
    ChevronDown,
    X,
    More,
    ExternalLink,
    Trash,
    Pencil,
    BookOpen,
    Code,
    Columns,
    Edit,
}

impl Icon {
    fn glyph(self) -> char {
        match self {
            Icon::Folder => '\u{F12B}',
            Icon::FolderOpen => '\u{ED25}',
            Icon::File => '\u{E7C3}',
            Icon::FileText => '\u{E8A5}',
            Icon::Search => '\u{E721}',
            Icon::Settings => '\u{E713}',
            Icon::Plus => '\u{E710}',
            Icon::FilePlus => '\u{ED0E}',
            Icon::FolderPlus => '\u{E8F4}',
            Icon::Sort => '\u{E8CB}',
            Icon::CollapseAll => '\u{E73F}',
            Icon::Locate => '\u{E81D}',
            Icon::PanelLeft => '\u{E90C}',
            Icon::Graph => '\u{F22C}',
            Icon::Play => '\u{E768}',
            Icon::Link => '\u{E71B}',
            Icon::Users => '\u{E716}',
            Icon::Bookmark => '\u{E718}',
            Icon::Tag => '\u{E8EC}',
            Icon::ChevronRight => '\u{E76C}',
            Icon::ChevronDown => '\u{E70D}',
            Icon::X => '\u{E711}',
            Icon::More => '\u{E712}',
            Icon::ExternalLink => '\u{E8A7}',
            Icon::Trash => '\u{E74D}',
            Icon::Pencil => '\u{E70F}',
            Icon::BookOpen => '\u{E736}',
            Icon::Code => '\u{E943}',
            Icon::Columns => '\u{E89A}',
            Icon::Edit => '\u{E70F}',
        }
    }
}

/// The icon as text, so it takes any size and colour.
pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> Text<'a> {
    text(icon.glyph().to_string())
        .font(FONT)
        .size(size)
        .color(color)
        .line_height(1.0)
        .shaping(text::Shaping::Advanced)
}

/// A small icon button with its words in a tooltip.
pub fn tool_icon<'a, Message: Clone + 'a>(icon_: Icon, tip: &'a str, message: Message) -> Element<'a, Message> {
    tooltip(
        button(container(icon(icon_, 14.0, theme::TEXT)).center(18))
            .on_press(message)
            .padding(4)
            .style(theme::tool(false)),
        container(text(tip).size(theme::SMALL).color(theme::TEXT)).padding([4, 8]).style(theme::popup),
        tooltip::Position::Bottom,
    )
    .gap(4)
    .into()
}
