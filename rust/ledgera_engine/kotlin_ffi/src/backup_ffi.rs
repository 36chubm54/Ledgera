//! UniFFI surface of full backups, plain (`.json`) and protected (`.ledgera`).

use std::fmt;

use ledgera_engine_storage::{
    BackupError, export_full_backup_json, export_protected_backup, import_backup, preview_backup,
};

use crate::{FullBackupResultDto, LedgeraEngine, full_backup_result_to_dto};

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum BackupFailure {
    /// Protected: ask for its password or its recovery key.
    Locked,
    /// Neither the password nor the recovery key of this copy.
    WrongKey,
    Failed {
        detail: String,
    },
}

impl fmt::Display for BackupFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locked => BackupError::Locked.fmt(formatter),
            Self::WrongKey => BackupError::WrongKey.fmt(formatter),
            Self::Failed { detail } => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for BackupFailure {}

impl From<BackupError> for BackupFailure {
    fn from(error: BackupError) -> Self {
        match error {
            BackupError::Locked => Self::Locked,
            BackupError::WrongKey => Self::WrongKey,
            BackupError::Failed(detail) => Self::Failed { detail },
        }
    }
}

fn failed(detail: String) -> BackupFailure {
    BackupFailure::Failed { detail }
}

#[uniffi::export]
impl LedgeraEngine {
    /// Any backup, whatever its name. `secret` is the password or the recovery
    /// key, once `Locked` told that it is needed.
    pub fn preview_backup(
        &self,
        path: String,
        secret: Option<String>,
    ) -> Result<FullBackupResultDto, BackupFailure> {
        let mut preview = preview_backup(&self.db_path, &path, secret.as_deref())
            .map(full_backup_result_to_dto)?;
        preview.synced_devices =
            ledgera_engine_storage::sync_metadata::paired_device_count(&self.db_path)
                .map_err(failed)?;
        Ok(preview)
    }

    pub fn import_backup(
        &self,
        path: String,
        secret: Option<String>,
    ) -> Result<FullBackupResultDto, BackupFailure> {
        Ok(
            import_backup(&self.db_path, &path, secret.as_deref())
                .map(full_backup_result_to_dto)?,
        )
    }

    /// `protect`: with `password`, and for an encrypted ledger with its recovery
    /// key as well; one of the two there has to be. Otherwise plain JSON.
    pub fn export_backup(
        &self,
        path: String,
        protect: bool,
        password: Option<String>,
    ) -> Result<FullBackupResultDto, BackupFailure> {
        if protect {
            export_protected_backup(&self.db_path, &path, password.as_deref())
        } else {
            export_full_backup_json(&self.db_path, &path)
        }
        .map(full_backup_result_to_dto)
        .map_err(failed)
    }
}
