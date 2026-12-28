//! Taking a profile to a file, and adding one from a file.

use std::path::PathBuf;

use iced::Task;
use temoto_deck::Deck;

use super::app::{App, Message as AppMessage};
use super::devices::profile_name;
use super::draft::Edit;
use crate::desktop::portal;
use crate::profile_file::{self, ENDING};
use crate::storage::Storage;

#[derive(Debug, Clone)]
pub enum Message {
    Export,
    /// Where to and how many icons are missing there, unless the user canceled it.
    Exported(Result<Option<(PathBuf, usize)>, String>),
    Import,
    Read(Result<Option<Box<Deck>>, String>),
}

impl App {
    pub fn transfer(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Export => {
                let Some(draft) = &self.draft else {
                    return Task::none();
                };
                let name = file_name(&profile_name(draft.profile()));
                match draft.deck().only(draft.profile().id) {
                    Ok(deck) => Task::perform(export(deck, name), |done| {
                        AppMessage::Transfer(Message::Exported(done))
                    }),
                    Err(error) => self.warn(format!("Not exported: {error}.")),
                }
            }
            Message::Import => match self.storage.clone() {
                Some(storage) => Task::perform(import(storage), |read| {
                    AppMessage::Transfer(Message::Read(read))
                }),
                None => Task::none(),
            },
            Message::Exported(Ok(Some((path, 0)))) => {
                self.toast(format!("Exported to {}", path.display()), false, false)
            }
            Message::Exported(Ok(Some((path, left_out)))) => self.warn(format!(
                "Exported to {}, but icons that cannot be read are missing: {left_out}",
                path.display()
            )),
            Message::Read(Ok(Some(deck))) => {
                self.update(AppMessage::Edit(Box::new(Edit::Import(deck))))
            }
            Message::Exported(Ok(None)) | Message::Read(Ok(None)) => Task::none(),
            Message::Exported(Err(error)) | Message::Read(Err(error)) => self.warn(error),
        }
    }
}

async fn export(deck: Deck, name: String) -> Result<Option<(PathBuf, usize)>, String> {
    let Some(path) = portal::save_profile(&name).await? else {
        return Ok(None);
    };
    blocking(move || {
        profile_file::write(&path, &deck)
            .map(|left_out| Some((path, left_out)))
            .map_err(|error| format!("Not exported: {error}."))
    })
    .await
}

async fn import(storage: Storage) -> Result<Option<Box<Deck>>, String> {
    let Some(path) = portal::open_profile().await? else {
        return Ok(None);
    };
    blocking(move || {
        profile_file::read(&path, &storage)
            .map(|deck| Some(Box::new(deck)))
            .map_err(|error| format!("Not imported: {error}."))
    })
    .await
}

pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(error.to_string()))
}

/// A name for the file of a profile, which must not lead to another folder or be hidden.
fn file_name(profile: &str) -> String {
    let name: String = profile
        .chars()
        .map(|letter| if letter == '/' { '-' } else { letter })
        .collect();
    let name = name.trim().trim_start_matches('.');
    let name = if name.is_empty() { "Profile" } else { name };
    format!("{name}.{ENDING}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_profile_gets_a_sensible_file_name() {
        assert_eq!(file_name("Phone"), "Phone.temoto");
        assert_eq!(file_name("../Work/Home"), "-Work-Home.temoto");
        assert_eq!(file_name(" .. "), "Profile.temoto");
    }
}
