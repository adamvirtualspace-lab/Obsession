//! The vault switcher: opened from the vault's name above the file tree.
//! The vaults this computer opened (most recent first, each with a
//! coloured initial), laid out as ZenNotes' vault menu: the open vault
//! ("Current"), the others to switch to, Rename vault…, Close current
//! vault, Add local vault… and Manage vaults…, where a vault's shown name
//! changes (the folder keeps its own) or it comes off the list (the folder
//! stays where it is). The list is `settings::vaults()`.

use std::path::{Path, PathBuf};

use iced::widget::{Id, Space, button, column, container, mouse_area, opaque, row, scrollable, text, text_input, tooltip};
use iced::{Element, Fill, Length, Theme};

use obsession_core::vaults::VaultList;

use crate::icons::{Icon, icon};
use crate::sidebar::{initial_badge, tip};
use crate::{settings, theme};

/// The rename box in the menu (focused when it shows).
pub fn rename_id() -> Id {
    Id::new("vault-rename")
}

#[derive(Debug, Clone)]
pub enum Message {
    Open(usize),
    OpenFolder,
    Manage(bool),
    Draft(usize, String),
    /// Keep the typed name.
    SaveName(usize),
    Remove(usize),
    /// Rename the open vault in place (or stop).
    Rename(bool),
    CloseVault,
    Close,
}

/// What the app does after a switcher message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    None,
    Open(PathBuf),
    PickFolder,
    /// The open vault's shown name changed (and the menu closes).
    Renamed { close: bool },
    /// Close the open vault (back to the start page).
    CloseVault,
    Close,
}

#[derive(Debug)]
pub struct VaultSwitcher {
    list: VaultList,
    current: PathBuf,
    managing: bool,
    /// Renaming the open vault from the menu.
    renaming: bool,
    /// The names being typed in Manage vaults, one per vault.
    drafts: Vec<String>,
    /// Where the popup's top-left corner goes.
    left: f32,
    top: f32,
}

impl VaultSwitcher {
    pub fn new(current: &Path, left: f32, top: f32) -> Self {
        let mut list = settings::vaults();
        // The open vault is always there, even if the list was cleared.
        if list.find(current).is_none() {
            list.opened(current);
        }
        let drafts = list.vaults.iter().map(|v| v.shown_name()).collect();
        Self { list, current: current.to_path_buf(), managing: false, renaming: false, drafts, left, top }
    }

    /// Renaming the open vault in the menu (Escape stops that first).
    pub fn renaming(&self) -> bool {
        self.renaming
    }

    fn is_current(&self, i: usize) -> bool {
        self.list.find(&self.current) == Some(i)
    }

    pub fn update(&mut self, message: Message) -> Outcome {
        match message {
            Message::Open(i) => match self.list.vaults.get(i) {
                Some(v) => Outcome::Open(v.path.clone()),
                None => Outcome::None,
            },
            Message::OpenFolder => Outcome::PickFolder,
            Message::Manage(on) => {
                // Done keeps every typed name, as Enter would.
                let mut outcome = Outcome::None;
                if !on {
                    let mut changed = false;
                    for (i, name) in self.drafts.iter().enumerate() {
                        let Some(path) = self.list.vaults.get(i).map(|v| v.path.clone()) else { continue };
                        if self.list.rename(&path, name) {
                            changed = true;
                            if self.list.find(&self.current) == Some(i) {
                                outcome = Outcome::Renamed { close: false };
                            }
                        }
                    }
                    if changed {
                        settings::save_vaults(&self.list);
                    }
                }
                self.managing = on;
                self.drafts = self.list.vaults.iter().map(|v| v.shown_name()).collect();
                outcome
            }
            Message::Draft(i, name) => {
                if let Some(d) = self.drafts.get_mut(i) {
                    *d = name;
                }
                Outcome::None
            }
            Message::SaveName(i) => {
                let (Some(v), Some(name)) = (self.list.vaults.get(i), self.drafts.get(i)) else {
                    return Outcome::None;
                };
                let path = v.path.clone();
                let close = std::mem::take(&mut self.renaming);
                if !self.list.rename(&path, name) {
                    return if close { Outcome::Close } else { Outcome::None };
                }
                settings::save_vaults(&self.list);
                self.drafts[i] = self.list.vaults[i].shown_name();
                if self.is_current(i) { Outcome::Renamed { close } } else { Outcome::None }
            }
            Message::Remove(i) => {
                if self.is_current(i) {
                    return Outcome::None;
                }
                if let Some(v) = self.list.vaults.get(i) {
                    let path = v.path.clone();
                    self.list.remove(&path);
                    settings::save_vaults(&self.list);
                    self.drafts.remove(i);
                }
                Outcome::None
            }
            Message::Rename(on) => {
                self.renaming = on;
                self.drafts = self.list.vaults.iter().map(|v| v.shown_name()).collect();
                Outcome::None
            }
            Message::CloseVault => Outcome::CloseVault,
            Message::Close => Outcome::Close,
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let body = if self.managing { self.view_manage() } else { self.view_list() };
        let popup = container(body).padding(6).width(Length::Fixed(if self.managing { 340.0 } else { 300.0 })).style(theme::popup);
        let backdrop = mouse_area(
            container(opaque(popup))
                .padding(iced::Padding::new(0.0).left(self.left).top(self.top))
                .width(Fill)
                .height(Fill),
        )
        .on_press(Message::Close)
        .on_right_press(Message::Close);
        opaque(backdrop)
    }

    /// ZenNotes' vault menu: the open vault ("Current"), the other vaults
    /// to switch to (Obsidian's list), then Rename vault…, Close current
    /// vault, Add local vault… and Manage vaults….
    fn view_list(&self) -> Element<'_, Message> {
        let current = self.list.find(&self.current);
        let mut menu = column![].spacing(2);
        if let Some(i) = current {
            let v = &self.list.vaults[i];
            let head: Element<'_, Message> = if self.renaming {
                row![
                    initial_badge(&v.shown_name(), v.color(), 20.0),
                    text_input("Vault name", self.drafts.get(i).map_or("", String::as_str))
                        .id(rename_id())
                        .on_input(move |s| Message::Draft(i, s))
                        .on_submit(Message::SaveName(i))
                        .padding([4, 6])
                        .size(theme::TEXT_SIZE)
                        .style(theme::search),
                ]
                .spacing(10)
                .align_y(iced::Center)
                .into()
            } else {
                row![
                    initial_badge(&v.shown_name(), v.color(), 20.0),
                    container(text(v.shown_name()).size(theme::TEXT_SIZE).color(theme::MUTED).wrapping(text::Wrapping::None))
                        .width(Fill)
                        .clip(true),
                    text("Current").size(theme::SMALL).color(theme::FAINT),
                ]
                .spacing(10)
                .align_y(iced::Center)
                .into()
            };
            menu = menu.push(container(head).padding([6, 10]));
            if self.renaming {
                menu = menu.push(
                    container(text("Enter keeps it, Esc cancels. Only the shown name changes; the folder keeps its own.").size(11).color(theme::FAINT))
                        .padding(iced::Padding::new(0.0).left(10.0).right(10.0).bottom(4.0)),
                );
            }
        }
        let others: Vec<(usize, &obsession_core::vaults::Known)> =
            self.list.vaults.iter().enumerate().filter(|(i, _)| Some(*i) != current).collect();
        if !others.is_empty() {
            menu = menu.push(divider());
            for (i, v) in others {
                let missing = !v.path.is_dir();
                let line = row![
                    initial_badge(&v.shown_name(), v.color(), 20.0),
                    container(
                        text(v.shown_name())
                            .size(theme::TEXT_SIZE)
                            .color(if missing { theme::FAINT } else { theme::TEXT })
                            .wrapping(text::Wrapping::None),
                    )
                    .width(Fill)
                    .clip(true),
                    text(if missing { "not found" } else { "" }).size(11).color(theme::FAINT),
                ]
                .spacing(10)
                .align_y(iced::Center);
                let path = v.path.to_string_lossy().into_owned();
                menu = menu.push(tooltip(
                    button(line)
                        .on_press_maybe((!missing).then_some(Message::Open(i)))
                        .padding([6, 10])
                        .width(Fill)
                        .style(theme::row(false)),
                    container(text(path).size(theme::SMALL).color(theme::TEXT)).padding([4, 8]).style(theme::popup),
                    tooltip::Position::Right,
                ));
            }
        }
        let action = |glyph: Icon, label: &'static str, message: Message| {
            button(row![icon(glyph, 13.0, theme::MUTED), text(label).size(theme::TEXT_SIZE)].spacing(12).align_y(iced::Center))
                .on_press(message)
                .padding([6, 10])
                .width(Fill)
                .style(theme::row(false))
        };
        menu = menu
            .push(divider())
            .push(action(Icon::Pencil, "Rename vault…", Message::Rename(true)))
            .push(action(Icon::X, "Close current vault", Message::CloseVault))
            .push(action(Icon::Plus, "Add local vault…", Message::OpenFolder))
            .push(action(Icon::Settings, "Manage vaults…", Message::Manage(true)));
        scrollable(menu).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4))).into()
    }

    fn view_manage(&self) -> Element<'_, Message> {
        let rows = self.list.vaults.iter().enumerate().map(|(i, v)| {
            let current = self.is_current(i);
            let name = text_input("Name", self.drafts.get(i).map_or("", String::as_str))
                .on_input(move |s| Message::Draft(i, s))
                .on_submit(Message::SaveName(i))
                .padding([4, 6])
                .size(theme::SMALL)
                .style(theme::search);
            let remove: Element<'_, Message> = if current {
                tip(
                    container(icon(Icon::Trash, 12.0, theme::LINE)).padding([5, 7]),
                    "The open vault stays on the list",
                )
            } else {
                tip(
                    button(icon(Icon::Trash, 12.0, theme::MUTED)).on_press(Message::Remove(i)).padding([5, 7]).style(theme::tool(false)),
                    "Take it off the list (the folder stays)",
                )
            };
            column![
                row![initial_badge(&v.shown_name(), v.color(), 22.0), name, remove].spacing(8).align_y(iced::Center),
                text(v.path.to_string_lossy().into_owned()).size(11).color(theme::FAINT).wrapping(text::Wrapping::None),
            ]
            .spacing(3)
            .into()
        });
        column![
            row![
                text("Manage vaults").size(theme::SMALL).color(theme::MUTED),
                Space::new().width(Fill),
                button(text("Done").size(theme::SMALL)).on_press(Message::Manage(false)).padding([3, 10]).style(theme::tool(false)),
            ]
            .align_y(iced::Center),
            text("Enter keeps a name. Only the name shown here changes; the folder keeps its own.").size(11).color(theme::FAINT),
            scrollable(column(rows).spacing(10).padding([4, 2])).height(Length::Shrink),
        ]
        .spacing(8)
        .padding(4)
        .into()
    }
}

fn divider<'a>() -> Element<'a, Message> {
    container(Space::new().height(1).width(Fill))
        .style(|_: &Theme| container::Style {
            background: Some(iced::Background::Color(theme::LINE)),
            ..container::Style::default()
        })
        .into()
}
