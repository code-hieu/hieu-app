//! SQLite-backed event storage.

#[cfg(test)]
mod tests;

mod schema;

use std::path::Path;

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use thiserror::Error;

use crate::{ActorId, ActorSeq, EventHash, EventKey};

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
