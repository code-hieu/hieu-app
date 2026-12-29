//! SQLite-backed event storage.

#[cfg(test)]
mod tests;

mod schema;

use std::path::Path;

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use thiserror::Error;

use crate::{ActorId, ActorSeq, EventHash, EventKey, LamportCounter};

use crate::storage::{EventStorage, RemoteInsert, StorageError, StoreMetadata, StoredEvent};

pub(super) const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");

/// Why the SQLite backend failed outside the shared storage operations.
#[derive(Debug, Error)]
pub enum SqliteStorageError {
    #[error("SQLite connection failed: {0}")]
    Connection(#[from] diesel::ConnectionError),
    #[error("SQLite error: {0}")]
    Diesel(#[from] diesel::result::Error),
    #[error("SQLite migration failed: {0}")]
    Migration(String),
    #[error("SQLite path is not valid UTF-8: {0}")]
    InvalidPath(String),
    #[error("corrupt event store data: {0}")]
    CorruptData(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SqliteMetadataRow {
    local_actor: Vec<u8>,
    last_local_seq: Option<i64>,
    lamport: i64,
}

impl SqliteMetadataRow {
    fn from_metadata(metadata: &StoreMetadata) -> Self {
        Self {
            local_actor: metadata.local_actor().as_uuid().into_bytes().to_vec(),
            last_local_seq: metadata
                .last_local_seq()
                .map(|seq| i64::try_from(seq.get()).expect("actor sequence is capped at i64::MAX")),
            lamport: i64::try_from(metadata.lamport().get())
                .expect("Lamport counter is capped at i64::MAX"),
        }
    }

    fn into_metadata(self) -> Result<StoreMetadata, SqliteStorageError> {
        let local_actor = ActorId::from_uuid(uuid::Uuid::from_bytes(decode_array::<16>(
            &self.local_actor,
            "local_actor",
        )?));
        let last_local_seq = match self.last_local_seq {
            Some(value) if value <= 0 => {
                return Err(SqliteStorageError::CorruptData(
                    "last_local_seq must be positive".to_owned(),
                ));
            }
            Some(value) => Some(ActorSeq::new(value as u64).ok_or_else(|| {
                SqliteStorageError::CorruptData("invalid last_local_seq".to_owned())
            })?),
            None => None,
        };
        let lamport = u64::try_from(self.lamport).map_err(|_| {
            SqliteStorageError::CorruptData("lamport must be nonnegative".to_owned())
        })?;
        let lamport = LamportCounter::new(lamport)
            .ok_or_else(|| SqliteStorageError::CorruptData("lamport is out of range".to_owned()))?;
        let metadata = StoreMetadata::new(local_actor);
        Ok(match last_local_seq {
            Some(seq) => metadata.after_local_event(seq, lamport),
            None => metadata.with_lamport(lamport),
        })
    }
}

fn decode_array<const N: usize>(bytes: &[u8], field: &str) -> Result<[u8; N], SqliteStorageError> {
    bytes.try_into().map_err(|_| {
        SqliteStorageError::CorruptData(format!("{field} expected {N} bytes, got {}", bytes.len()))
    })
}

/// SQLite-backed event storage.
pub struct SqliteEventStorage {
    connection: SqliteConnection,
}

impl SqliteEventStorage {
    /// Opens or creates a database at `path` and applies pending migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SqliteStorageError> {
        let path = path.as_ref();
        let url = path
            .to_str()
            .ok_or_else(|| SqliteStorageError::InvalidPath(path.display().to_string()))?;
        Self::from_connection(SqliteConnection::establish(url)?)
    }

    /// Creates an empty in-memory database with all migrations applied.
    pub fn open_in_memory() -> Result<Self, SqliteStorageError> {
        Self::from_connection(SqliteConnection::establish(":memory:")?)
    }

    fn from_connection(mut connection: SqliteConnection) -> Result<Self, SqliteStorageError> {
        connection
            .run_pending_migrations(MIGRATIONS)
            .map_err(|error| SqliteStorageError::Migration(error.to_string()))?;
        Ok(Self { connection })
    }
}

impl EventStorage for SqliteEventStorage {
    type BackendError = SqliteStorageError;

    fn metadata(&self) -> Result<Option<StoreMetadata>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn initialize_metadata(
        &mut self,
        _metadata: StoreMetadata,
    ) -> Result<StoreMetadata, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn replace_metadata(
        &mut self,
        _expected: StoreMetadata,
        _updated: StoreMetadata,
    ) -> Result<(), StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn append_local(
        &mut self,
        _expected: StoreMetadata,
        _event: StoredEvent,
        _updated: StoreMetadata,
    ) -> Result<(), StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn insert_remote(
        &mut self,
        _event: StoredEvent,
        _updated: StoreMetadata,
    ) -> Result<RemoteInsert, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn event(
        &self,
        _key: EventKey,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn event_by_hash(
        &self,
        _hash: EventHash,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn actor_events(
        &self,
        _actor: ActorId,
        _after: Option<ActorSeq>,
        _limit: usize,
    ) -> Result<Vec<StoredEvent>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }
}
