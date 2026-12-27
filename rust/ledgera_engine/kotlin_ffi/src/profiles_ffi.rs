//! UniFFI surface of the list of profiles (`ledgera_engine_profiles`).
//!
//! Used before `LedgeraEngine` exists: the list says which ledger to open.
//! `folder` is the one the first ledger lies in.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use ledgera_engine_profiles::{Draft, Profile, ProfileError, ProfileStore};
use ledgera_engine_storage::{
    CarriedRate, CarriedWallet, CarryOver, LedgerCompatibility, LedgerFileState,
    begin_with_carry_over, complete_initial_setup, describe_new_ledger,
    device_identity, expect_group_ledger, import_backup_of, initial_setup_pending, initialize_database,
    ledger_compatibility, ledger_file_state, ledger_name, lock_ledger, missing_rates, preview_backup,
    set_ledger_name, wallet_offers,
};
use ledgera_engine_sync::p2p::{P2pConfig, P2pService};
use ledgera_engine_sync::{ErrorCode as SyncErrorCode, SyncError, relay};
use ledgera_engine_vault::seal::random_bytes;

use crate::backup_ffi::BackupFailure;
use crate::relay_ffi::SavedLedgerDto;
use crate::sync_ffi::{OtherLedgerDto, other_ledgers};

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
    /// The only profile outside the archive can neither go there nor be deleted.
    LastActive,
    /// The first profile cannot be deleted.
    First,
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
            Self::First => ProfileError::First,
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
            ProfileError::First => Self::First,
            ProfileError::Newer => Self::Newer,
            ProfileError::Failed(detail) => Self::Failed { detail },
        }
    }
}

fn failed(detail: String) -> ProfileListError {
    ProfileListError::Failed { detail }
}

fn profile_dto(profile: Profile) -> ProfileDto {
    ProfileDto {
        ledger: ledger_of(&profile),
        id: profile.id,
        name: profile.name,
        colour: profile.colour,
        archived_at_s: profile.archived_at,
    }
}

fn ledger_of(profile: &Profile) -> String {
    profile.ledger.to_string_lossy().into_owned()
}

/// The ledger can be read and written right now: it is there, this build knows
/// its version, and it is not locked.
fn usable(ledger: &str) -> bool {
    let there = ledger_file_state(ledger)
        .is_ok_and(|state| matches!(state, LedgerFileState::Plain | LedgerFileState::Encrypted));
    there && ledger_compatibility(ledger) == Ok(LedgerCompatibility::Supported)
}

/// Changes nothing on the disk, whatever state the list is in. A name that was
/// lost with the list is read from the ledger, when that can be done.
#[uniffi::export]
pub fn profile_list(folder: String) -> Result<ProfileListDto, ProfileListError> {
    let mut profiles = ProfileStore::new(folder).read()?;
    // A profile alone is shown without its name: do not open its ledger for that.
    if profiles.all.len() > 1 {
        for profile in &mut profiles.all {
            let ledger = ledger_of(profile);
            if profile.name.is_empty()
                && usable(&ledger)
                && let Ok(Some(name)) = ledger_name(&ledger)
            {
                profile.name = name;
            }
        }
    }
    Ok(ProfileListDto {
        profiles: profiles.all.into_iter().map(profile_dto).collect(),
        last_id: profiles.last,
    })
}

/// The name goes into the ledger too. A locked one gets it when it opens.
#[uniffi::export]
pub fn profile_rename(folder: String, id: String, name: String) -> Result<(), ProfileListError> {
    let store = ProfileStore::new(folder);
    store.rename(&id, &name)?;
    keep_name(&store, &id);
    Ok(())
}

/// The list and the ledger remember the same name; the list decides, unless it
/// was lost. Not worth failing for: the next opening does it again.
fn keep_name(store: &ProfileStore, id: &str) {
    let Ok(profiles) = store.read() else { return };
    let Some(profile) = profiles.all.iter().find(|profile| profile.id == id) else {
        return;
    };
    let ledger = ledger_of(profile);
    // One in the archive does not change; it learns its name when it comes back.
    if profile.archived_at.is_some() || !usable(&ledger) {
        return;
    }
    let Ok(known) = ledger_name(&ledger) else {
        return;
    };
    let _ = match known {
        Some(known) if profile.name.is_empty() => store.rename(id, &known).is_ok(),
        known if !profile.name.is_empty() && known.as_ref() != Some(&profile.name) => {
            set_ledger_name(&ledger, &profile.name).is_ok()
        }
        _ => true,
    };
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

/// Delete the profile with everything in its folder. Its ledger must be closed.
#[uniffi::export]
pub fn profile_delete(folder: String, id: String) -> Result<(), ProfileListError> {
    let store = ProfileStore::new(folder);
    // Windows does not let a folder go while a file in it is open.
    if let Some(profile) = store.read()?.all.iter().find(|profile| profile.id == id) {
        lock_ledger(&ledger_of(profile));
    }
    Ok(store.delete(&id)?)
}

/// The ledger of the profile is open: remember it as the one to open at the
/// next start.
#[uniffi::export]
pub fn profile_opened(folder: String, id: String) -> Result<(), ProfileListError> {
    let store = ProfileStore::new(folder);
    store.opened(&id)?;
    keep_name(&store, &id);
    Ok(())
}

/// At the start of the app: take away profiles whose creation was cut short.
#[uniffi::export]
pub fn profile_clear_drafts(folder: String) -> Result<(), ProfileListError> {
    Ok(ProfileStore::new(folder).clear_drafts()?)
}

/// An active wallet of the open ledger, to begin a new one with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WalletOfferDto {
    pub id: i64,
    pub name: String,
    pub currency: String,
    /// In minor units of `currency`, below zero too; `None` when a rate to count
    /// it is missing.
    pub balance_minor: Option<i64>,
    /// Counted at the current rates: it has operations in other currencies.
    pub approximate: bool,
}

#[uniffi::export]
pub fn profile_wallet_offers(ledger: String) -> Result<Vec<WalletOfferDto>, ProfileListError> {
    let offers = wallet_offers(&ledger).map_err(failed)?;
    Ok(offers
        .into_iter()
        .map(|offer| WalletOfferDto {
            id: offer.wallet.id,
            name: offer.wallet.name,
            currency: offer.wallet.currency.trim().to_uppercase(),
            balance_minor: offer.balance,
            approximate: offer.approximate,
        })
        .collect())
}

/// `currency`, that of a wallet, has no rate; the one of `ask` gives it. One
/// answer can serve several currencies.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MissingRateDto {
    pub currency: String,
    pub ask: String,
}

/// What a person has to say to count the wallets of `ledger` in `base_currency`.
#[uniffi::export]
pub fn profile_missing_rates(
    ledger: String,
    base_currency: String,
) -> Result<Vec<MissingRateDto>, ProfileListError> {
    let rates = missing_rates(&ledger, &base_currency).map_err(failed)?;
    Ok(rates
        .into_iter()
        .map(|rate| MissingRateDto {
            currency: rate.currency,
            ask: rate.ask,
        })
        .collect())
}

/// The number of rows in a backup, read as `LedgeraEngine::preview_backup`
/// of the open ledger `beside` does.
#[uniffi::export]
pub fn profile_check_backup(
    beside: String,
    path: String,
    secret: Option<String>,
) -> Result<i64, BackupFailure> {
    Ok(preview_backup(&beside, &path, secret.as_deref())?.imported_rows)
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CarriedWalletDto {
    pub wallet_id: i64,
    /// In the currency of the wallet, zero or more.
    pub balance: String,
}

/// `base_units` of the new base currency are worth `currency_units` of `currency`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct CarriedRateDto {
    pub currency: String,
    pub base_units: String,
    pub currency_units: String,
}

/// What the ledger of a new profile begins with.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum NewProfileContent {
    Empty {
        base_currency: String,
        wallet_name: String,
        /// In the base currency.
        initial_balance: String,
    },
    /// Wallets of the open ledger, which itself is only read.
    CarryOver {
        base_currency: String,
        /// The first one becomes the system wallet.
        wallets: Vec<CarriedWalletDto>,
        /// What `profile_missing_rates` asks for.
        rates: Vec<CarriedRateDto>,
        tags: bool,
    },
    /// `secret` as for `LedgeraEngine::import_backup`.
    Backup {
        path: String,
        secret: Option<String>,
    },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct NewProfileDto {
    pub name: String,
    pub colour: String,
    pub content: NewProfileContent,
    /// The open ledger, whose device the new one belongs to as well.
    pub beside: String,
    pub install_id: String,
}

/// How a new profile gets into the group whose ledger it takes.
#[derive(uniffi::Enum)]
pub enum JoinSource {
    /// A device on the local network that shows `code`.
    Network { address: String, code: String },
    /// One of the cloud account that does. `relay_stop` first, and start the
    /// cloud again afterwards.
    Cloud {
        server: String,
        device_token: String,
        code: String,
    },
    /// One of `relay_saved_ledgers`.
    Recovery { saved: SavedLedgerDto },
}

#[derive(uniffi::Record)]
pub struct JoinedProfileDto {
    pub name: String,
    pub colour: String,
    /// The open ledger, whose device the new one belongs to as well.
    pub beside: String,
    pub install_id: String,
    pub device_name: String,
    pub source: JoinSource,
    /// Every profile there is, the open one too.
    pub others: Vec<OtherLedgerDto>,
}

#[derive(Debug, uniffi::Error)]
pub enum ProfileJoinError {
    Sync { code: SyncErrorCode },
    /// The ledger of the group is this profile already.
    AlreadyHere { profile_id: String },
    Profile { error: ProfileListError },
}

impl fmt::Display for ProfileJoinError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sync { code } => write!(formatter, "joining failed: {code:?}"),
            Self::AlreadyHere { .. } => formatter.write_str("the ledger is here already"),
            Self::Profile { error } => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ProfileJoinError {}

impl From<ProfileListError> for ProfileJoinError {
    fn from(error: ProfileListError) -> Self {
        Self::Profile { error }
    }
}

/// The ledger of a group is on its way into this new profile.
#[derive(uniffi::Record)]
pub struct JoinedDraft {
    pub draft: Arc<ProfileDraft>,
    /// For secure storage, under the id of the profile.
    pub group_key: String,
    pub ledger: String,
}

/// Build a new profile out of the ledger of a sync group.
#[uniffi::export]
pub fn profile_draft_join(
    folder: String,
    request: JoinedProfileDto,
) -> Result<JoinedDraft, ProfileJoinError> {
    let made = new_draft(folder, &request.name, &request.colour)?;
    let name = made.name();
    initialize_database(&made.ledger)
        .and_then(|()| expect_group_ledger(&made.ledger))
        .and_then(|()| device_identity(&request.beside, &request.install_id))
        .and_then(|identity| describe_new_ledger(&made.ledger, &name, &identity))
        .map_err(failed)?;
    // Only for this one exchange, next to the sync of the open ledger.
    let service = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        auto_sync: false,
        install_id: Some(request.install_id),
        ..P2pConfig::new(&made.ledger, &request.device_name)
    })
    .map_err(|error| ProfileJoinError::Sync { code: error.code })?;
    service.know_others(other_ledgers(request.others));
    let joined = enter(&service, request.source);
    let elsewhere = service.elsewhere();
    let group_key = service.host_link().group_key();
    let number = service.host_link().ledger_number();
    service.stop();
    drop(service);
    joined.map_err(|error| match (error.code, elsewhere) {
        (SyncErrorCode::LedgerElsewhere, Some(profile_id)) => {
            ProfileJoinError::AlreadyHere { profile_id }
        }
        (code, _) => ProfileJoinError::Sync { code },
    })?;
    let group_key = group_key.ok_or(ProfileJoinError::Sync {
        code: SyncErrorCode::Other,
    })?;
    Ok(JoinedDraft {
        draft: made,
        group_key: ledgera_engine_sync::p2p::crypto::b64e(&group_key),
        ledger: number,
    })
}

fn enter(service: &P2pService, source: JoinSource) -> Result<(), SyncError> {
    match source {
        JoinSource::Network { address, code } => {
            if code.trim().is_empty() {
                return Err(SyncErrorCode::NeedsCode.because("enter the pairing code"));
            }
            service.join(address.trim(), &code).map(drop)
        }
        JoinSource::Cloud {
            server,
            device_token,
            code,
        } => {
            let cloud =
                relay::RelayService::start(service.host_link(), &server, &device_token)?;
            let joined = cloud.join(code.trim(), false);
            cloud.stop();
            joined.map(drop)
        }
        JoinSource::Recovery { saved } => service.enter_saved(&saved.try_into()?),
    }
}

/// A profile that is not there yet. Its ledger can be encrypted before
/// `finish`; let go of without that, it leaves nothing behind.
#[derive(uniffi::Object)]
pub struct ProfileDraft {
    draft: Mutex<Option<Draft>>,
    ledger: String,
}

/// Build the ledger of a new profile.
#[uniffi::export]
pub fn profile_draft(
    folder: String,
    request: NewProfileDto,
) -> Result<Arc<ProfileDraft>, ProfileListError> {
    let made = new_draft(folder, &request.name, &request.colour)?;
    made.build(&request).map_err(failed)?;
    Ok(made)
}

fn new_draft(
    folder: String,
    name: &str,
    colour: &str,
) -> Result<Arc<ProfileDraft>, ProfileListError> {
    let id: String = random_bytes::<16>()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let draft = ProfileStore::new(folder).draft(&id, name, colour)?;
    let ledger = draft.ledger().to_string_lossy().into_owned();
    Ok(Arc::new(ProfileDraft {
        draft: Mutex::new(Some(draft)),
        ledger,
    }))
}

impl ProfileDraft {
    fn name(&self) -> String {
        self.draft()
            .as_ref()
            .map(|draft| draft.name().to_owned())
            .unwrap_or_default()
    }

    fn build(&self, request: &NewProfileDto) -> Result<(), String> {
        initialize_database(&self.ledger)?;
        self.fill(&request.beside, &request.content)?;
        let identity = device_identity(&request.beside, &request.install_id)?;
        describe_new_ledger(&self.ledger, &self.name(), &identity)
    }

    fn fill(&self, beside: &str, content: &NewProfileContent) -> Result<(), String> {
        match content {
            NewProfileContent::Empty {
                base_currency,
                wallet_name,
                initial_balance,
            } => complete_initial_setup(&self.ledger, base_currency, wallet_name, initial_balance)
                .map(drop),
            NewProfileContent::CarryOver {
                base_currency,
                wallets,
                rates,
                tags,
            } => {
                let request = CarryOver {
                    base_currency: base_currency.clone(),
                    wallets: wallets
                        .iter()
                        .map(|wallet| CarriedWallet {
                            wallet_id: wallet.wallet_id,
                            balance: wallet.balance.clone(),
                        })
                        .collect(),
                    rates: rates
                        .iter()
                        .map(|rate| CarriedRate {
                            currency: rate.currency.clone(),
                            base_units: rate.base_units.clone(),
                            currency_units: rate.currency_units.clone(),
                        })
                        .collect(),
                    tags: *tags,
                };
                begin_with_carry_over(beside, &self.ledger, &request)
            }
            NewProfileContent::Backup { path, secret } => {
                import_backup_of(beside, &self.ledger, path, secret.as_deref())
                    .map(drop)
                    .map_err(|error| error.to_string())
            }
        }
    }

    fn draft(&self) -> std::sync::MutexGuard<'_, Option<Draft>> {
        self.draft.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl ProfileDraft {
    pub fn ledger(&self) -> String {
        self.ledger.clone()
    }

    /// The profile takes its place in the list. It is not open, and an
    /// encrypted one is locked.
    pub fn finish(&self) -> Result<ProfileDto, ProfileListError> {
        let draft = self.draft().take().ok_or(ProfileListError::Unknown)?;
        let ready = initial_setup_pending(&self.ledger).map(|pending| !pending);
        // The folder moves: Windows does not allow that while a file in it is open.
        lock_ledger(&self.ledger);
        if !ready.map_err(failed)? {
            return Err(failed("the new ledger is not complete".to_owned()));
        }
        Ok(profile_dto(draft.finish()?))
    }

    /// Give the profile up.
    pub fn discard(&self) {
        lock_ledger(&self.ledger);
        self.draft().take();
    }
}

impl Drop for ProfileDraft {
    fn drop(&mut self) {
        self.discard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger_lock_ffi::{
        LedgerNewKeys, ledger_follow, ledger_followers, ledger_lock_state, ledger_recover,
        ledger_unlock,
    };
    use ledgera_engine_storage::{
        export_full_backup_json, ledger_number, open_ledger, storage_release_ledger,
    };
    use ledgera_engine_vault::recovery;
    use std::fs;
    use std::path::PathBuf;

    struct Installation(PathBuf);

    impl Installation {
        /// With the ledger it had before profiles.
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!(
                "ledgera-profiles-ffi-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            let installation = Self(folder);
            initialize_database(&installation.first()).unwrap();
            complete_initial_setup(&installation.first(), "KZT", "Cash", "100").unwrap();
            installation
        }

        fn folder(&self) -> String {
            self.0.to_str().unwrap().to_owned()
        }

        fn first(&self) -> String {
            self.0.join("ledgera.db").to_str().unwrap().to_owned()
        }

        fn draft(&self, name: &str, currency: &str) -> Result<Arc<ProfileDraft>, ProfileListError> {
            self.draft_with(name, currency, "50")
        }

        fn draft_with(
            &self,
            name: &str,
            currency: &str,
            balance: &str,
        ) -> Result<Arc<ProfileDraft>, ProfileListError> {
            let content = NewProfileContent::Empty {
                base_currency: currency.to_owned(),
                wallet_name: "Efectivo".to_owned(),
                initial_balance: balance.to_owned(),
            };
            self.draft_of(name, content)
        }

        fn draft_of(
            &self,
            name: &str,
            content: NewProfileContent,
        ) -> Result<Arc<ProfileDraft>, ProfileListError> {
            profile_draft(
                self.folder(),
                NewProfileDto {
                    name: name.to_owned(),
                    colour: String::new(),
                    content,
                    beside: self.first(),
                    install_id: "install".to_owned(),
                },
            )
        }

        fn names(&self) -> Vec<String> {
            let list = profile_list(self.folder()).unwrap();
            list.profiles
                .into_iter()
                .map(|profile| profile.name)
                .collect()
        }
    }

    impl Drop for Installation {
        fn drop(&mut self) {
            for profile in profile_list(self.folder()).unwrap().profiles {
                lock_ledger(&profile.ledger);
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn base_currency(ledger: &str) -> String {
        open_ledger(ledger)
            .unwrap()
            .query_row(
                "SELECT value FROM schema_meta WHERE key = 'base_currency'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn a_new_profile_has_its_own_currency_and_leaves_the_first_as_it_was() {
        let installation = Installation::new("create");
        let entries = |ledger: &str| {
            let copy = installation.0.join("copy.json");
            export_full_backup_json(ledger, copy.to_str().unwrap()).unwrap();
            let mut copy: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(copy).unwrap()).unwrap();
            copy.as_object_mut().unwrap().remove("meta");
            copy
        };
        let before = entries(&installation.first());
        let made = installation
            .draft("Spain", "EUR")
            .unwrap()
            .finish()
            .unwrap();
        assert_eq!(installation.names(), ["", "Spain"]);
        assert_eq!(base_currency(&made.ledger), "EUR");
        assert_eq!(base_currency(&installation.first()), "KZT");
        assert_eq!(entries(&installation.first()), before);
        assert!(!initial_setup_pending(&made.ledger).unwrap());
        let number = |ledger: &str| ledger_number(&open_ledger(ledger).unwrap()).unwrap();
        assert_eq!(number(&installation.first()), "");
        assert!(!number(&made.ledger).is_empty());
        profile_opened(installation.folder(), made.id.clone()).unwrap();
        assert_eq!(
            profile_list(installation.folder()).unwrap().last_id,
            made.id
        );
    }

    #[test]
    fn a_profile_that_cannot_be_built_leaves_nothing() {
        let installation = Installation::new("failure");
        assert!(installation.draft("Spain", "EURO").is_err());
        installation.draft("Spain", "EUR").unwrap().discard();
        drop(installation.draft("Spain", "EUR").unwrap());
        assert_eq!(installation.names(), [""]);
        let left = fs::read_dir(installation.0.join("profiles"))
            .unwrap()
            .count();
        assert_eq!(left, 0);
    }

    /// Encrypts the first ledger, for tests of what an encrypted one passes on.
    fn encrypted(installation: &Installation) -> String {
        let key = recovery::generate();
        storage_release_ledger(&installation.first());
        let new = LedgerNewKeys::new(key.clone()).unwrap();
        new.encrypt(installation.first()).unwrap();
        key
    }

    #[test]
    fn wallets_are_carried_out_of_an_encrypted_ledger() {
        let installation = Installation::new("carry");
        encrypted(&installation);
        let offers = profile_wallet_offers(installation.first()).unwrap();
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].balance_minor, Some(10_000));
        let unknown = |currency: &str| {
            profile_missing_rates(installation.first(), currency.to_owned()).unwrap()
        };
        assert_eq!(unknown("EUR")[0].ask, "KZT");
        assert!(unknown("KZT").is_empty());

        let content = |rates| NewProfileContent::CarryOver {
            base_currency: "EUR".to_owned(),
            wallets: vec![CarriedWalletDto {
                wallet_id: offers[0].id,
                balance: "100".to_owned(),
            }],
            rates,
            tags: true,
        };
        assert!(installation.draft_of("Spain", content(vec![])).is_err());
        assert_eq!(installation.names(), [""]);
        let rate = CarriedRateDto {
            currency: "KZT".to_owned(),
            base_units: "1".to_owned(),
            currency_units: "500".to_owned(),
        };
        let made = installation.draft_of("Spain", content(vec![rate])).unwrap();
        let ledger = made.finish().unwrap().ledger;
        assert_eq!(profile_wallet_offers(ledger).unwrap()[0].balance_minor, Some(10_000));
    }

    #[test]
    fn a_backup_becomes_a_profile_of_its_own() {
        let installation = Installation::new("backup");
        let key = encrypted(&installation);
        let first = installation.first();
        let copy = installation.0.join("copy.ledgera").to_str().unwrap().to_owned();
        ledgera_engine_storage::export_protected_backup(&first, &copy, None).unwrap();
        // Its own copy opens by itself.
        assert_eq!(profile_check_backup(first.clone(), copy.clone(), None), Ok(1));
        let backup = |secret| NewProfileContent::Backup {
            path: copy.clone(),
            secret,
        };
        let made = installation.draft_of("Copy", backup(None)).unwrap();
        let ledger = made.finish().unwrap().ledger;
        assert_eq!(base_currency(&ledger), "KZT");
        assert_eq!(profile_wallet_offers(ledger.clone()).unwrap()[0].name, "Cash");
        let number = |ledger: &str| ledger_number(&open_ledger(ledger).unwrap()).unwrap();
        assert_eq!(number(&first), "");
        assert!(!number(&ledger).is_empty());

        // Elsewhere it needs the recovery key.
        let other = Installation::new("backup-elsewhere");
        let check = |secret: &str| {
            profile_check_backup(other.first(), copy.clone(), Some(secret.to_owned()))
        };
        assert_eq!(check("something"), Err(BackupFailure::WrongKey));
        assert_eq!(check(&key), Ok(1));
        assert!(other.draft_of("Copy", backup(None)).is_err());
        assert_eq!(other.names(), [""]);
        other.draft_of("Copy", backup(Some(key))).unwrap().finish().unwrap();
        assert_eq!(other.names(), ["", "Copy"]);
    }

    #[test]
    fn a_group_becomes_a_profile_only_once() {
        let home = Installation::new("join-home");
        let host = P2pService::start(P2pConfig {
            port: 0,
            discovery: false,
            ..P2pConfig::new(&home.draft("Spain", "EUR").unwrap().finish().unwrap().ledger, "Home")
        })
        .unwrap();
        let away = Installation::new("join-away");
        let join = |others| {
            let code = host.open_pairing().unwrap().code;
            let request = JoinedProfileDto {
                name: "Spain here".to_owned(),
                colour: String::new(),
                beside: away.first(),
                install_id: "install".to_owned(),
                device_name: "Away".to_owned(),
                source: JoinSource::Network {
                    address: format!("127.0.0.1:{}", host.port()),
                    code,
                },
                others,
            };
            profile_draft_join(away.folder(), request)
        };
        let joined = join(vec![]).unwrap();
        let made = joined.draft.finish().unwrap();
        assert_eq!(away.names(), ["", "Spain here"]);
        assert_eq!(base_currency(&made.ledger), "EUR");
        // The wallet of the group, not that of an empty ledger.
        let wallets = profile_wallet_offers(made.ledger.clone()).unwrap();
        assert_eq!(wallets.len(), 1);
        assert_eq!((wallets[0].name.as_str(), wallets[0].balance_minor), ("Efectivo", Some(5_000)));
        let number = ledger_number(&open_ledger(&made.ledger).unwrap()).unwrap();
        assert_eq!(number, joined.ledger);
        assert_eq!(number, host.status().ledger);

        let here = OtherLedgerDto {
            profile_id: made.id.clone(),
            ledger: joined.ledger,
            group_key: Some(joined.group_key),
        };
        match join(vec![here]).err().unwrap() {
            ProfileJoinError::AlreadyHere { profile_id } => assert_eq!(profile_id, made.id),
            other => panic!("{other}"),
        }
        assert_eq!(away.names(), ["", "Spain here"]);
        host.stop();
    }

    #[test]
    fn a_name_lost_with_the_list_comes_from_the_ledger() {
        let installation = Installation::new("names");
        let made = installation
            .draft("Spain", "EUR")
            .unwrap()
            .finish()
            .unwrap();
        profile_rename(installation.folder(), "main".to_owned(), "Home".to_owned()).unwrap();
        profile_rename(
            installation.folder(),
            made.id.clone(),
            "Valencia".to_owned(),
        )
        .unwrap();
        let list = installation.0.join("profiles.json");
        fs::remove_file(&list).unwrap();
        assert_eq!(installation.names(), ["Home", "Valencia"]);
        assert!(!list.exists());
        profile_opened(installation.folder(), made.id).unwrap();
        assert!(fs::read_to_string(&list).unwrap().contains("Valencia"));
    }

    #[test]
    fn an_encrypted_profile_without_an_opening_balance_takes_entries() {
        let installation = Installation::new("no-balance");
        let first = installation.first();
        storage_release_ledger(&first);
        let new = LedgerNewKeys::new(recovery::generate()).unwrap();
        new.encrypt(first.clone()).unwrap();
        let draft = installation.draft_with("States", "USD", "0").unwrap();
        let keys = LedgerNewKeys::of_person(first, new.keys().person_key).unwrap();
        keys.encrypt(draft.ledger()).unwrap();
        let ledger = draft.finish().unwrap().ledger;
        assert_eq!(ledger_unlock(ledger.clone(), keys.keys().ledger_key), Ok(true));

        let engine = crate::LedgeraEngine::open(ledger).unwrap();
        // The dollar is dear enough for one rial to round to zero in it.
        engine
            .refresh_currency_rates(crate::CurrencyRefreshRequest {
                refresh_id: "rates".to_owned(),
                backend: "rust".to_owned(),
                base_currency: "USD".to_owned(),
                primary_provider: "nbk".to_owned(),
                fallback_provider: "exchange_rate".to_owned(),
                effective_date: "2026-10-12".to_owned(),
                fetched_at: "2026-10-12T10:00:00Z".to_owned(),
                provider_payload:
                    r#"{"result":"success","conversion_rates":{"USD":1,"KZT":500,"IRR":2500000}}"#
                        .to_owned(),
                payload_format: "json".to_owned(),
                api_key: String::new(),
                fallback_api_key: String::new(),
                credential_ref: String::new(),
                timeout_seconds: 10,
                dry_run: false,
            })
            .unwrap();
        let wallet = engine.list_wallets().unwrap()[0].id;
        engine
            .create_record(crate::CreateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-10-12".to_owned(),
                wallet_id: wallet,
                amount_original: "100".to_owned(),
                currency: "USD".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "100".to_owned(),
                category: "Salary".to_owned(),
                note: String::new(),
                tags: Vec::new(),
            })
            .unwrap();
        let shown = engine
            .operations_snapshot(crate::RecordFilterDto::default(), 7)
            .unwrap();
        assert_eq!(shown.records.len(), 1);
        assert_eq!(shown.wallet_balances.len(), 1);
    }

    #[test]
    fn a_new_recovery_key_opens_every_profile_and_the_old_one_none() {
        let installation = Installation::new("renew");
        let first = installation.first();
        storage_release_ledger(&first);
        let old_key = recovery::generate();
        let old = LedgerNewKeys::new(old_key.clone()).unwrap();
        old.encrypt(first.clone()).unwrap();
        let old_person = old.keys().person_key;

        // Encrypted like the first one, without its recovery key.
        let draft = installation.draft("Spain", "EUR").unwrap();
        let keys = LedgerNewKeys::of_person(first.clone(), old_person.clone()).unwrap();
        keys.encrypt(draft.ledger()).unwrap();
        let closed = draft.finish().unwrap().ledger;
        let state = || ledger_lock_state(closed.clone()).unwrap();
        assert_eq!(state().names[0].person_id, old.keys().names.person_id);
        assert!(!usable(&closed));

        // The first is open and gets new keys; the other is closed.
        let new_key = recovery::generate();
        let new = LedgerNewKeys::new(new_key.clone()).unwrap();
        new.change(first.clone()).unwrap();
        let ledgers = vec![first.clone(), closed.clone()];
        let followers = ledger_followers(ledgers.clone());
        assert_eq!(followers.len(), 1);
        assert_eq!(followers[0].ledger, closed);
        ledger_follow(followers[0].clone(), old_person, new.keys().person_key).unwrap();
        assert_eq!(ledger_followers(ledgers), []);
        assert!(state().ledger_key_due);
        assert!(ledger_recover(closed.clone(), old_key).is_err());
        let opened = ledger_recover(closed.clone(), new_key.clone()).unwrap();
        assert_eq!(base_currency(&closed), "EUR");

        // Open now: its own key changes too.
        let own = LedgerNewKeys::of_person(closed.clone(), new.keys().person_key).unwrap();
        own.change(closed.clone()).unwrap();
        assert!(!state().ledger_key_due);
        lock_ledger(&closed);
        assert_eq!(ledger_unlock(closed.clone(), opened.ledger_key), Ok(false));
        ledger_recover(closed.clone(), new_key).unwrap();
        assert_eq!(base_currency(&closed), "EUR");
    }
}
