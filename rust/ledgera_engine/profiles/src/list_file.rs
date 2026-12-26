//! `profiles.json`: what the folders cannot say about the profiles.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{FIRST_ID, ProfileResult, failed, list_path};

const VERSION: u64 = 1;

/// Fields this build does not know are kept: a newer build of the same version
/// may have written them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListFile {
    v: u64,
    #[serde(default)]
    pub last: String,
    #[serde(default)]
    pub profiles: Vec<Entry>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub colour: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<i64>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

pub enum Stored {
    Missing,
    Damaged,
    Good(ListFile),
    /// As much of it as this build understands.
    Newer(ListFile),
}

impl Default for ListFile {
    fn default() -> Self {
        Self {
            v: VERSION,
            last: String::new(),
            profiles: Vec::new(),
            other: Map::new(),
        }
    }
}

impl ListFile {
    /// The entry of a profile, added when only its folder was known.
    pub fn entry(&mut self, id: &str) -> &mut Entry {
        let place = self
            .profiles
            .iter()
            .position(|entry| entry.id == id)
            .unwrap_or_else(|| {
                // Without an entry the first profile is shown before the others.
                let place = if id == FIRST_ID {
                    0
                } else {
                    self.profiles.len()
                };
                self.profiles.insert(place, Entry::new(id));
                place
            });
        &mut self.profiles[place]
    }
}

impl Entry {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: String::new(),
            colour: String::new(),
            archived_at: None,
            other: Map::new(),
        }
    }
}

/// An error only when the file is there and cannot be read right now: taking
/// that for a lost list would end in writing over it.
pub fn read(folder: &Path) -> ProfileResult<Stored> {
    let bytes = match fs::read(list_path(folder)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Stored::Missing),
        Err(error) => return Err(failed("reading the list of profiles", &error)),
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(Stored::Damaged);
    };
    let newer = value["v"].as_u64().is_some_and(|version| version > VERSION);
    Ok(match (serde_json::from_value(value), newer) {
        (Ok(list), false) => Stored::Good(list),
        (Err(_), false) => Stored::Damaged,
        (list, true) => Stored::Newer(list.unwrap_or_default()),
    })
}

/// Written whole or not at all, and on the disk when this returns.
pub fn write(folder: &Path, list: &ListFile) -> ProfileResult<()> {
    let target = list_path(folder);
    let partial = target.with_extension("json.new");
    let written = (|| {
        let mut text = serde_json::to_string_pretty(list)?;
        text.push('\n');
        fs::create_dir_all(folder)?;
        let mut file = fs::File::create(&partial)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&partial, &target)
    })();
    written.map_err(|error: io::Error| {
        let _ = fs::remove_file(&partial);
        failed("writing the list of profiles", &error)
    })
}

/// A damaged list may still tell a person the names, so it is kept once more.
pub fn set_aside(folder: &Path) -> ProfileResult<()> {
    let path = list_path(folder);
    fs::copy(&path, path.with_extension("json.damaged"))
        .map(drop)
        .map_err(|error| failed("keeping the damaged list of profiles", &error))
}
