//! Going back to an earlier version of the deck.

use std::time::{Duration, SystemTime};

use iced::widget::{column, row, text};
use iced::{Alignment, Element, Length, Task};
use temoto_deck::Deck;
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::secondary_button;

use super::app::{App, Message as AppMessage};
use super::draft::Edit;
use super::style;
use super::transfer::blocking;
use crate::storage::{Backup, Backups};

#[derive(Debug, Clone)]
pub enum Message {
    Found(Vec<Backup>),
    Restore(Backup),
    Read(Result<Box<Deck>, String>),
}

fn message(message: Message) -> AppMessage {
    AppMessage::Backups(message)
}

impl App {
    pub fn find_backups(&self) -> Task<AppMessage> {
        let Some(backups) = self.storage.as_ref().map(crate::storage::Storage::backups) else {
            return Task::none();
        };
        Task::perform(blocking(move || Ok(backups.all())), |found| {
            message(Message::Found(found.unwrap_or_default()))
        })
    }

    pub fn go_back(&mut self, asked: Message) -> Task<AppMessage> {
        match asked {
            Message::Found(backups) => {
                self.backups = backups;
                Task::none()
            }
            Message::Restore(backup) => {
                let read = move || {
                    Backups::read(&backup)
                        .map(Box::new)
                        .map_err(|error| format!("That version cannot be read: {error}."))
                };
                Task::perform(blocking(read), |read| message(Message::Read(read)))
            }
            Message::Read(Ok(deck)) => self.update(AppMessage::Edit(Box::new(Edit::Restore(deck)))),
            Message::Read(Err(error)) => self.warn(error),
        }
    }

    pub(super) fn backups_view(&self) -> Option<Element<'_, AppMessage>> {
        if self.backups.is_empty() {
            return None;
        }
        let palette = self.palette;
        let now = SystemTime::now();
        let versions = self.backups.iter().map(|backup| {
            let restore = message(Message::Restore(backup.clone()));
            let age = now.duration_since(backup.made).unwrap_or_default();
            style::action(Icon::Reset, ago(age), palette.text, palette, Some(restore))
        });
        let about = "The deck with all its profiles, from before the first change of a day.";
        Some(
            column![
                style::heading("Earlier versions"),
                style::note(about, palette),
                column(versions)
            ]
            .spacing(space::M)
            .into(),
        )
    }

    pub(super) fn lost_deck_view(&self) -> Option<Element<'_, AppMessage>> {
        let kept = self.status.deck_lost.as_ref()?;
        let palette = self.palette;
        let latest = self.backups.first().map(|backup| {
            let restore = message(Message::Restore(backup.clone()));
            secondary_button("Restore", palette, restore)
        });
        let next = if latest.is_some() {
            "Restore the latest earlier version, or go on with this new one."
        } else {
            "This is a new one."
        };
        let note = format!("{next} The unreadable file is {kept}");
        let told = column![
            text("Your deck could not be read")
                .size(style::TEXT)
                .font(style::BOLD),
            style::note(note, palette)
        ];
        let content = row![
            style::icon(Icon::Warning, 18.0, palette.warning),
            told.width(Length::Fill)
        ]
        .push(latest)
        .spacing(space::M)
        .align_y(Alignment::Center);
        Some(style::banner(content, palette.warning, palette))
    }
}

fn ago(age: Duration) -> String {
    let hours = age.as_secs() / 3600;
    match (hours, hours / 24) {
        (0, _) => "Less than an hour ago".to_owned(),
        (1, _) => "An hour ago".to_owned(),
        (_, 0) => format!("{hours} hours ago"),
        (_, 1) => "A day ago".to_owned(),
        (_, days) => format!("{days} days ago"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_are_told_roughly() {
        for (hours, told) in [
            (0, "Less than an hour ago"),
            (1, "An hour ago"),
            (23, "23 hours ago"),
            (47, "A day ago"),
            (48, "2 days ago"),
        ] {
            assert_eq!(ago(Duration::from_secs(hours * 3600)), told);
        }
    }
}
