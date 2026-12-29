//! SQLite-backed event storage.

#[cfg(test)]
mod tests;

mod schema;

use std::path::Path;

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use thiserror::Error;

use crate::{ActorId, ActorSeq, EventHash, EventKey, LamportCounter, decode_event};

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
            local_actor: encode_actor_id(metadata.local_actor()).to_vec(),
            last_local_seq: metadata.last_local_seq().map(encode_actor_seq),
            lamport: encode_lamport(metadata.lamport()),
        }
    }

    fn into_metadata(self) -> Result<StoreMetadata, SqliteStorageError> {
        let local_actor = decode_actor_id(&self.local_actor, "local_actor")?;
        let last_local_seq = self
            .last_local_seq
            .map(|value| decode_actor_seq(value, "last_local_seq"))
            .transpose()?;
        let lamport = decode_lamport(self.lamport, "lamport")?;
        let metadata = StoreMetadata::new(local_actor);
        Ok(match last_local_seq {
            Some(seq) => metadata.after_local_event(seq, lamport),
            None => metadata.with_lamport(lamport),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SqliteEventRow {
    actor_id: Vec<u8>,
    seq: i64,
    hash: Vec<u8>,
    body: Vec<u8>,
}

impl SqliteEventRow {
    fn from_event(event: &StoredEvent) -> Self {
        Self {
            actor_id: encode_actor_id(event.key().actor()).to_vec(),
            seq: encode_actor_seq(event.key().seq()),
            hash: encode_event_hash(event.hash()).to_vec(),
            body: event.body().to_vec(),
        }
    }

    fn into_event(self) -> Result<StoredEvent, SqliteStorageError> {
        let actor = decode_actor_id(&self.actor_id, "actor_id")?;
        let seq = decode_actor_seq(self.seq, "seq")?;
        let hash = decode_event_hash(&self.hash, "hash")?;
        let decoded = decode_event(&self.body).map_err(|error| {
            SqliteStorageError::CorruptData(format!("event body could not be decoded: {error}"))
        })?;
        if decoded.hash() != hash {
            return Err(SqliteStorageError::CorruptData(
                "event body does not match stored hash".to_owned(),
            ));
        }
        let expected_key = EventKey::new(actor, seq);
        if decoded.envelope().event_key() != expected_key {
            return Err(SqliteStorageError::CorruptData(
                "event body does not match stored actor and sequence".to_owned(),
            ));
        }
        Ok(StoredEvent::new(decoded.into_envelope(), self.body, hash))
    }
}

fn encode_actor_id(actor: ActorId) -> [u8; 16] {
    actor.as_uuid().into_bytes()
}

fn decode_actor_id(bytes: &[u8], field: &str) -> Result<ActorId, SqliteStorageError> {
    Ok(ActorId::from_uuid(uuid::Uuid::from_bytes(decode_array::<
        16,
    >(
        bytes, field
    )?)))
}

fn encode_actor_seq(seq: ActorSeq) -> i64 {
    i64::try_from(seq.get()).expect("actor sequence is capped at i64::MAX")
}

fn decode_actor_seq(value: i64, field: &str) -> Result<ActorSeq, SqliteStorageError> {
    if value <= 0 {
        return Err(SqliteStorageError::CorruptData(format!(
            "{field} must be positive"
        )));
    }
    ActorSeq::new(value as u64)
        .ok_or_else(|| SqliteStorageError::CorruptData(format!("{field} is out of range")))
}

fn encode_lamport(lamport: LamportCounter) -> i64 {
    i64::try_from(lamport.get()).expect("Lamport counter is capped at i64::MAX")
}

fn decode_lamport(value: i64, field: &str) -> Result<LamportCounter, SqliteStorageError> {
    let value = u64::try_from(value)
        .map_err(|_| SqliteStorageError::CorruptData(format!("{field} must be nonnegative")))?;
    LamportCounter::new(value)
        .ok_or_else(|| SqliteStorageError::CorruptData(format!("{field} is out of range")))
}

fn encode_event_hash(hash: EventHash) -> [u8; 32] {
    *hash.as_bytes()
}

fn decode_event_hash(bytes: &[u8], field: &str) -> Result<EventHash, SqliteStorageError> {
    Ok(EventHash::from_bytes(decode_array::<32>(bytes, field)?))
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
