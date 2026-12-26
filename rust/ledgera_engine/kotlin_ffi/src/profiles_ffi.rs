//! UniFFI surface of the list of profiles (`ledgera_engine_profiles`).
//!
//! Used before `LedgeraEngine` exists: the list says which ledger to open.
//! `folder` is the one the first ledger lies in.

use std::fmt;

use ledgera_engine_profiles::{ProfileError, ProfileStore};

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProfileDto {
    /// `main` for the ledger that was there before profiles.
    pub id: String,
    /// Empty when the user gave none: the app shows its own.
    pub name: String,
    pub colour: String,
    /// Unix time (s); `None` outside the archive.
    pub archived_at_s: Option<i64>,
    pub ledger: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProfileListDto {
    pub profiles: Vec<ProfileDto>,
    /// The one to open at the start.
    pub last_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum ProfileListError {
    Unknown,
    NameInvalid,
    ColourInvalid,
    /// The only profile outside the archive cannot go there.
    LastActive,
    /// A newer version of the app wrote the list.
    Newer,
    Failed {
        detail: String,
    },
}

impl fmt::Display for ProfileListError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let error = match self {
            Self::Unknown => ProfileError::Unknown,
            Self::NameInvalid => ProfileError::NameInvalid,
            Self::ColourInvalid => ProfileError::ColourInvalid,
            Self::LastActive => ProfileError::LastActive,
            Self::Newer => ProfileError::Newer,
            Self::Failed { detail } => return formatter.write_str(detail),
        };
        error.fmt(formatter)
    }
}

impl std::error::Error for ProfileListError {}

impl From<ProfileError> for ProfileListError {
    fn from(error: ProfileError) -> Self {
        match error {
            ProfileError::Unknown => Self::Unknown,
            ProfileError::NameInvalid => Self::NameInvalid,
            ProfileError::ColourInvalid => Self::ColourInvalid,
            ProfileError::LastActive => Self::LastActive,
            ProfileError::Newer => Self::Newer,
            ProfileError::Failed(detail) => Self::Failed { detail },
        }
    }
}

/// Changes nothing on the disk, whatever state the list is in.
#[uniffi::export]
pub fn profile_list(folder: String) -> Result<ProfileListDto, ProfileListError> {
    let profiles = ProfileStore::new(folder).read()?;
    Ok(ProfileListDto {
        profiles: profiles
            .all
            .into_iter()
            .map(|profile| ProfileDto {
                id: profile.id,
                name: profile.name,
                colour: profile.colour,
                archived_at_s: profile.archived_at,
                ledger: profile.ledger.to_string_lossy().into_owned(),
            })
            .collect(),
        last_id: profiles.last,
    })
}

#[uniffi::export]
pub fn profile_rename(folder: String, id: String, name: String) -> Result<(), ProfileListError> {
    Ok(ProfileStore::new(folder).rename(&id, &name)?)
}

#[uniffi::export]
pub fn profile_set_colour(
    folder: String,
    id: String,
    colour: String,
) -> Result<(), ProfileListError> {
    Ok(ProfileStore::new(folder).set_colour(&id, &colour)?)
}

#[uniffi::export]
pub fn profile_archive(folder: String, id: String, at_s: i64) -> Result<(), ProfileListError> {
    Ok(ProfileStore::new(folder).archive(&id, at_s)?)
}

#[uniffi::export]
pub fn profile_restore(folder: String, id: String) -> Result<(), ProfileListError> {
    Ok(ProfileStore::new(folder).restore(&id)?)
}

/// Remember it as the one to open at the next start.
#[uniffi::export]
pub fn profile_opened(folder: String, id: String) -> Result<(), ProfileListError> {
    Ok(ProfileStore::new(folder).opened(&id)?)
}
