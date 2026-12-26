//! The profiles of one installation: which ledgers the app can open.
//!
//! A profile is a ledger file with its own base currency. The first one is the
//! ledger that was there before profiles and stays where it is; every other has
//! a folder of its own:
//!
//! ```text
//! v3/ledgera.db                 the first profile, id "main"
//! v3/profiles/<id>/ledgera.db   the others
//! v3/profiles.json              names, colours, the archive, the last one opened
//! ```
//!
//! The folders say which profiles there are, the list only describes them: a
//! ledger is never lost with the list, and an entry without a ledger is not
//! shown. Nothing here opens a ledger or logs, and no error holds a path or a
//! name.

mod draft;
mod list_file;

pub use draft::Draft;

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use list_file::{Entry, ListFile, Stored};

/// The ledger that was there before profiles.
pub const FIRST_ID: &str = "main";
pub const LEDGER_FILE: &str = "ledgera.db";
const PROFILES_FOLDER: &str = "profiles";
const ID_LENGTH: usize = 32;
const NAME_LIMIT: usize = 40;
const COLOUR_LIMIT: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    /// Empty until the user names it, or when the list was lost: the app then
    /// shows a name of its own in the language of the user.
    pub name: String,
    /// A colour of the app's palette by name; empty for its default.
    pub colour: String,
    /// Unix time (s) of the moment it was put into the archive.
    pub archived_at: Option<i64>,
    pub ledger: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profiles {
    /// Never empty: the first profile is always there.
    pub all: Vec<Profile>,
    /// The id of the one to open at the start.
    pub last: String,
}

impl Profiles {
    /// Without the profile `id` there has to be one left to work in.
    fn another_active(&self, id: &str) -> ProfileResult<()> {
        let another = |other: &Profile| other.id != id && other.archived_at.is_none();
        if self.all.iter().any(another) {
            Ok(())
        } else {
            Err(ProfileError::LastActive)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    Unknown,
    NameInvalid,
    ColourInvalid,
    /// The only profile outside the archive has to stay there.
    LastActive,
    /// The first profile cannot be deleted.
    First,
    /// The list was written by a newer version of the app; it can be read only.
    Newer,
    Failed(String),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unknown => "there is no such profile",
            Self::NameInvalid => "the name of a profile has 1 to 40 characters",
            Self::ColourInvalid => "this is not a colour name",
            Self::LastActive => "the last active profile cannot be archived or deleted",
            Self::First => "the first profile cannot be deleted",
            Self::Newer => "the list of profiles was written by a newer version",
            Self::Failed(detail) => detail,
        })
    }
}

impl std::error::Error for ProfileError {}

pub type ProfileResult<T> = Result<T, ProfileError>;

/// The profiles whose data lies in one folder (`v3`). One process at a time:
/// the app runs in a single instance.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    folder: PathBuf,
}

impl ProfileStore {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// Reads only: a lost or damaged list is put together from the folders.
    pub fn read(&self) -> ProfileResult<Profiles> {
        let list = match list_file::read(&self.folder)? {
            Stored::Good(list) | Stored::Newer(list) => list,
            Stored::Missing | Stored::Damaged => ListFile::default(),
        };
        self.with_folders(&list)
    }

    pub fn rename(&self, id: &str, name: &str) -> ProfileResult<()> {
        let name = valid_name(name)?;
        self.change(id, |_, entry| {
            entry.name = name.to_owned();
            Ok(())
        })
    }

    pub fn set_colour(&self, id: &str, colour: &str) -> ProfileResult<()> {
        valid_colour(colour)?;
        self.change(id, |_, entry| {
            entry.colour = colour.to_owned();
            Ok(())
        })
    }

    /// `at` is Unix time in seconds. A profile already in the archive keeps its date.
    pub fn archive(&self, id: &str, at: i64) -> ProfileResult<()> {
        self.change(id, |profiles, entry| {
            if entry.archived_at.is_some() {
                return Ok(());
            }
            profiles.another_active(&entry.id)?;
            entry.archived_at = Some(at);
            Ok(())
        })
    }

    pub fn restore(&self, id: &str) -> ProfileResult<()> {
        self.change(id, |_, entry| {
            entry.archived_at = None;
            Ok(())
        })
    }

    /// Remember it as the one to open at the next start.
    pub fn opened(&self, id: &str) -> ProfileResult<()> {
        self.write(|list, profiles| {
            find(profiles, id)?;
            list.last = id.to_owned();
            Ok(())
        })
    }

    fn change(
        &self,
        id: &str,
        apply: impl FnOnce(&Profiles, &mut Entry) -> ProfileResult<()>,
    ) -> ProfileResult<()> {
        self.write(|list, profiles| {
            find(profiles, id)?;
            apply(profiles, list.entry(id))
        })
    }

    fn write(
        &self,
        apply: impl FnOnce(&mut ListFile, &Profiles) -> ProfileResult<()>,
    ) -> ProfileResult<()> {
        let (before, damaged) = match list_file::read(&self.folder)? {
            Stored::Good(list) => (list, false),
            Stored::Missing => (ListFile::default(), false),
            Stored::Damaged => (ListFile::default(), true),
            Stored::Newer(_) => return Err(ProfileError::Newer),
        };
        let mut list = before.clone();
        let profiles = self.with_folders(&list)?;
        apply(&mut list, &profiles)?;
        if list == before {
            return Ok(());
        }
        if damaged {
            list_file::set_aside(&self.folder)?;
        }
        list_file::write(&self.folder, &list)
    }

    fn with_folders(&self, list: &ListFile) -> ProfileResult<Profiles> {
        let mut found = self.found_ids()?;
        let mut all = Vec::new();
        if !list.profiles.iter().any(|entry| entry.id == FIRST_ID) {
            found.retain(|id| id != FIRST_ID);
            all.push(self.profile(&Entry::new(FIRST_ID)));
        }
        for entry in &list.profiles {
            // Taken out of `found`, so an entry written twice counts once.
            let place = found.iter().position(|id| *id == entry.id);
            if let Some(place) = place {
                found.remove(place);
                all.push(self.profile(entry));
            }
        }
        all.extend(found.iter().map(|id| self.profile(&Entry::new(id))));
        let last = all
            .iter()
            .find(|profile| profile.id == list.last)
            .map_or(FIRST_ID, |profile| &profile.id)
            .to_owned();
        Ok(Profiles { all, last })
    }

    /// The first profile and every folder that holds a ledger, in a steady order.
    fn found_ids(&self) -> ProfileResult<Vec<String>> {
        let mut ids = Vec::new();
        let folders = match fs::read_dir(self.folder.join(PROFILES_FOLDER)) {
            Ok(folders) => Some(folders),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(failed("reading the profile folders", &error)),
        };
        for folder in folders.into_iter().flatten() {
            let folder = folder.map_err(|error| failed("reading the profile folders", &error))?;
            let Ok(id) = folder.file_name().into_string() else {
                continue;
            };
            // A profile still being made has another name, so it is not one yet.
            if is_id(&id) && self.ledger(&id).is_file() {
                ids.push(id);
            }
        }
        ids.sort();
        ids.insert(0, FIRST_ID.to_owned());
        Ok(ids)
    }

    fn profile(&self, entry: &Entry) -> Profile {
        Profile {
            id: entry.id.clone(),
            name: entry.name.clone(),
            colour: entry.colour.clone(),
            archived_at: entry.archived_at,
            ledger: self.ledger(&entry.id),
        }
    }

    fn ledger(&self, id: &str) -> PathBuf {
        if id == FIRST_ID {
            self.folder.join(LEDGER_FILE)
        } else {
            self.folder.join(PROFILES_FOLDER).join(id).join(LEDGER_FILE)
        }
    }
}

fn valid_name(name: &str) -> ProfileResult<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_LIMIT || name.chars().any(char::is_control) {
        return Err(ProfileError::NameInvalid);
    }
    Ok(name)
}

fn valid_colour(colour: &str) -> ProfileResult<()> {
    let known = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    if colour.len() > COLOUR_LIMIT || !colour.bytes().all(known) {
        return Err(ProfileError::ColourInvalid);
    }
    Ok(())
}

fn find<'a>(profiles: &'a Profiles, id: &str) -> ProfileResult<&'a Profile> {
    profiles
        .all
        .iter()
        .find(|profile| profile.id == id)
        .ok_or(ProfileError::Unknown)
}

/// The id is a folder name and a part of the names of settings and secrets, so
/// nothing but lowercase hex gets in there.
fn is_id(text: &str) -> bool {
    text.len() == ID_LENGTH
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Without the path: these texts may reach a log.
fn failed(what: &str, error: &io::Error) -> ProfileError {
    ProfileError::Failed(format!("{what}: {}", error.kind()))
}

fn list_path(folder: &Path) -> PathBuf {
    folder.join("profiles.json")
}

#[cfg(test)]
mod tests;
