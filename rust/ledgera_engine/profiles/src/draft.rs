//! A profile being made, or deleted.
//!
//! Its ledger is built in `profiles/.new-<id>`, a name that is not a profile.
//! Renaming the folder is the one moment the profile begins to exist: whatever
//! stops the work before it leaves the list of profiles as it was.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::{
    FIRST_ID, LEDGER_FILE, PROFILES_FOLDER, Profile, ProfileError, ProfileResult, ProfileStore, failed, find,
    is_id, valid_colour, valid_name,
};

const DRAFT_PREFIX: &str = ".new-";
/// A profile that was deleted and whose files are not all gone yet.
const DELETED_PREFIX: &str = ".old-";

/// Dropped without [`Draft::finish`], it takes its folder away.
#[derive(Debug)]
pub struct Draft {
    store: ProfileStore,
    id: String,
    name: String,
    colour: String,
    folder: PathBuf,
}

impl ProfileStore {
    /// Begin a profile. `id` is 32 random lowercase hex digits.
    pub fn draft(&self, id: &str, name: &str, colour: &str) -> ProfileResult<Draft> {
        let name = valid_name(name)?.to_owned();
        valid_colour(colour)?;
        if !is_id(id) {
            return Err(ProfileError::Unknown);
        }
        // Also refuses early when the list cannot be written: a newer app owns it.
        self.write(|_, profiles| match find(profiles, id) {
            Ok(_) => Err(ProfileError::Failed(
                "the profile exists already".to_owned(),
            )),
            Err(_) => Ok(()),
        })?;
        let folder = self
            .folder
            .join(PROFILES_FOLDER)
            .join(format!("{DRAFT_PREFIX}{id}"));
        fs::create_dir_all(&folder).map_err(|error| failed("making the profile folder", &error))?;
        Ok(Draft {
            store: self.clone(),
            id: id.to_owned(),
            name,
            colour: colour.to_owned(),
            folder,
        })
    }

    /// Delete a profile with everything in its folder. Nothing may hold its ledger
    /// open. The first profile stays: its ledger lies in the common folder, and
    /// the app opens it when there is no list.
    pub fn delete(&self, id: &str) -> ProfileResult<()> {
        // Refuses before anything is touched, also when a newer app owns the list.
        self.write(|_, profiles| {
            find(profiles, id)?;
            if id == FIRST_ID {
                return Err(ProfileError::First);
            }
            profiles.another_active(id)
        })?;
        let folders = self.folder.join(PROFILES_FOLDER);
        let deleted = folders.join(format!("{DELETED_PREFIX}{id}"));
        // Renaming is the one moment it stops to exist, whole.
        fs::rename(folders.join(id), &deleted)
            .map_err(|error| failed("deleting the profile", &error))?;
        sync_folder(&folders);
        // What fails from here on is only litter: an entry without a ledger is not
        // shown, and the next start clears the folder.
        let _ = self.write(|list, _| {
            list.profiles.retain(|entry| entry.id != id);
            if list.last == id {
                list.last.clear();
            }
            Ok(())
        });
        let _ = fs::remove_dir_all(deleted);
        Ok(())
    }

    /// Take away what an interrupted creation or deletion left behind. Only at the start of
    /// the app: nothing is being made then.
    pub fn clear_drafts(&self) -> ProfileResult<()> {
        let folders = match fs::read_dir(self.folder.join(PROFILES_FOLDER)) {
            Ok(folders) => folders,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(failed("reading the profile folders", &error)),
        };
        let mut result = Ok(());
        for folder in folders.flatten() {
            let name = folder.file_name();
            let draft = name
                .to_str()
                .and_then(|name| {
                    name.strip_prefix(DRAFT_PREFIX)
                        .or_else(|| name.strip_prefix(DELETED_PREFIX))
                })
                .is_some_and(is_id);
            if draft && let Err(error) = fs::remove_dir_all(folder.path()) {
                result = Err(failed("removing an unfinished profile", &error));
            }
        }
        result
    }
}

impl Draft {
    /// Where the ledger is to be built.
    pub fn ledger(&self) -> PathBuf {
        self.folder.join(LEDGER_FILE)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The profile takes its place. Nothing may hold the ledger open.
    pub fn finish(self) -> ProfileResult<Profile> {
        if !self.ledger().is_file() {
            return Err(ProfileError::Failed("the profile has no ledger".to_owned()));
        }
        // The entry first: one without a ledger is not shown, while a ledger
        // without its entry would be a profile without a name.
        self.describe(true)?;
        let place = self.store.folder.join(PROFILES_FOLDER).join(&self.id);
        if let Err(error) = fs::rename(&self.folder, &place) {
            let _ = self.describe(false);
            return Err(failed("putting the profile in place", &error));
        }
        sync_folder(&self.store.folder.join(PROFILES_FOLDER));
        find(&self.store.read()?, &self.id).cloned()
    }

    pub(crate) fn describe(&self, known: bool) -> ProfileResult<()> {
        self.store.write(|list, _| {
            if known {
                let entry = list.entry(&self.id);
                entry.name.clone_from(&self.name);
                entry.colour.clone_from(&self.colour);
            } else {
                list.profiles.retain(|entry| entry.id != self.id);
            }
            Ok(())
        })
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        // After `finish` there is nothing under this name.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// So that a power cut does not undo the rename. Windows does it by itself.
fn sync_folder(folder: &Path) {
    #[cfg(unix)]
    let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
    #[cfg(not(unix))]
    let _ = folder;
}
