//! SQLite-backed event storage.

#[cfg(test)]
mod tests;

mod schema;

use std::path::Path;

use diesel::OptionalExtension;
use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use thiserror::Error;

use crate::{
    ActorId, ActorSeq, EventHash, EventKey, LamportCounter, LogPosition, LoggedEvent, decode_event,
};

use self::schema::{event_store_metadata, events};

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
    log_head: i64,
}

impl SqliteMetadataRow {
    fn from_metadata(metadata: &StoreMetadata) -> Self {
        Self {
            local_actor: encode_actor_id(metadata.local_actor()).to_vec(),
            last_local_seq: metadata.last_local_seq().map(encode_actor_seq),
            lamport: encode_lamport(metadata.lamport()),
            log_head: encode_log_position(metadata.log_head()),
        }
    }

    fn into_metadata(self) -> Result<StoreMetadata, SqliteStorageError> {
        let local_actor = decode_actor_id(&self.local_actor, "local_actor")?;
        let last_local_seq = self
            .last_local_seq
            .map(|value| decode_actor_seq(value, "last_local_seq"))
            .transpose()?;
        let lamport = decode_lamport(self.lamport, "lamport")?;
        let log_head = decode_log_position(self.log_head, "log_head")?;
        let metadata = StoreMetadata::new(local_actor);
        let metadata = match last_local_seq {
            Some(seq) => StoreMetadata {
                local_actor: metadata.local_actor,
                last_local_seq: Some(seq),
                lamport,
                log_head,
            },
            None => metadata.with_lamport(lamport).with_log_head(log_head),
        };
        Ok(metadata)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SqliteEventRow {
    log_position: i64,
    actor_id: Vec<u8>,
    seq: i64,
    hash: Vec<u8>,
    body: Vec<u8>,
}

impl SqliteEventRow {
    fn from_event(position: LogPosition, event: &StoredEvent) -> Self {
        Self {
            log_position: encode_log_position(position),
            actor_id: encode_actor_id(event.key().actor()).to_vec(),
            seq: encode_actor_seq(event.key().seq()),
            hash: encode_event_hash(event.hash()).to_vec(),
            body: event.body().to_vec(),
        }
    }

    fn into_logged_event(self) -> Result<LoggedEvent, SqliteStorageError> {
        let position = decode_log_position(self.log_position, "log_position")?;
        if position.get() == 0 {
            return Err(SqliteStorageError::CorruptData(
                "log_position must be positive".to_owned(),
            ));
        }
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
        Ok(LoggedEvent::new(
            position,
            StoredEvent::new(decoded.into_envelope(), self.body, hash),
        ))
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

fn encode_i64(value: u64) -> i64 {
    i64::try_from(value).expect("persisted counter is capped at i64::MAX")
}

fn decode_u64(value: i64, field: &str) -> Result<u64, SqliteStorageError> {
    u64::try_from(value)
        .map_err(|_| SqliteStorageError::CorruptData(format!("{field} must be nonnegative")))
}

fn decode_counter<T>(
    value: i64,
    field: &str,
    constructor: impl FnOnce(u64) -> Option<T>,
) -> Result<T, SqliteStorageError> {
    constructor(decode_u64(value, field)?)
        .ok_or_else(|| SqliteStorageError::CorruptData(format!("{field} is out of range")))
}

fn encode_limit(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

fn encode_actor_seq(seq: ActorSeq) -> i64 {
    encode_i64(seq.get())
}

fn decode_actor_seq(value: i64, field: &str) -> Result<ActorSeq, SqliteStorageError> {
    if value <= 0 {
        return Err(SqliteStorageError::CorruptData(format!(
            "{field} must be positive"
        )));
    }
    decode_counter(value, field, ActorSeq::new)
}

fn encode_lamport(lamport: LamportCounter) -> i64 {
    encode_i64(lamport.get())
}

fn decode_lamport(value: i64, field: &str) -> Result<LamportCounter, SqliteStorageError> {
    decode_counter(value, field, LamportCounter::new)
}

fn encode_log_position(position: LogPosition) -> i64 {
    encode_i64(position.get())
}

fn decode_log_position(value: i64, field: &str) -> Result<LogPosition, SqliteStorageError> {
    decode_counter(value, field, LogPosition::new)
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

impl From<SqliteStorageError> for StorageError<SqliteStorageError> {
    fn from(error: SqliteStorageError) -> Self {
        Self::Backend(error)
    }
}

impl From<diesel::result::Error> for StorageError<SqliteStorageError> {
    fn from(error: diesel::result::Error) -> Self {
        Self::Backend(SqliteStorageError::Diesel(error))
    }
}

fn read_metadata(
    connection: &mut SqliteConnection,
) -> Result<Option<StoreMetadata>, SqliteStorageError> {
    let row = event_store_metadata::table
        .select((
            event_store_metadata::local_actor,
            event_store_metadata::last_local_seq,
            event_store_metadata::lamport,
            event_store_metadata::log_head,
        ))
        .filter(event_store_metadata::singleton.eq(1))
        .first::<(Vec<u8>, Option<i64>, i64, i64)>(connection)
        .optional()?;
    row.map(|(local_actor, last_local_seq, lamport, log_head)| {
        SqliteMetadataRow {
            local_actor,
            last_local_seq,
            lamport,
            log_head,
        }
        .into_metadata()
    })
    .transpose()
}

fn write_metadata(
    connection: &mut SqliteConnection,
    metadata: &StoreMetadata,
) -> Result<(), diesel::result::Error> {
    let row = SqliteMetadataRow::from_metadata(metadata);
    diesel::update(event_store_metadata::table.filter(event_store_metadata::singleton.eq(1)))
        .set((
            event_store_metadata::local_actor.eq(row.local_actor),
            event_store_metadata::last_local_seq.eq(row.last_local_seq),
            event_store_metadata::lamport.eq(row.lamport),
            event_store_metadata::log_head.eq(row.log_head),
        ))
        .execute(connection)?;
    Ok(())
}

fn existing_event_hash(
    connection: &mut SqliteConnection,
    actor_id: &[u8],
    seq: i64,
) -> Result<Option<Vec<u8>>, diesel::result::Error> {
    events::table
        .select(events::hash)
        .filter(events::actor_id.eq(actor_id))
        .filter(events::seq.eq(seq))
        .first::<Vec<u8>>(connection)
        .optional()
}

fn existing_hash_key(
    connection: &mut SqliteConnection,
    hash: &[u8],
) -> Result<Option<(Vec<u8>, i64)>, diesel::result::Error> {
    events::table
        .select((events::actor_id, events::seq))
        .filter(events::hash.eq(hash))
        .first::<(Vec<u8>, i64)>(connection)
        .optional()
}

fn stored_event_from_columns(
    log_position: i64,
    actor_id: Vec<u8>,
    seq: i64,
    hash: Vec<u8>,
    body: Vec<u8>,
) -> Result<StoredEvent, SqliteStorageError> {
    Ok(SqliteEventRow {
        log_position,
        actor_id,
        seq,
        hash,
        body,
    }
    .into_logged_event()?
    .into_event())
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

    fn metadata(&mut self) -> Result<Option<StoreMetadata>, StorageError<Self::BackendError>> {
        Ok(read_metadata(&mut self.connection)?)
    }

    fn initialize_metadata(
        &mut self,
        metadata: StoreMetadata,
    ) -> Result<StoreMetadata, StorageError<Self::BackendError>> {
        self.connection.transaction(
            |connection| -> Result<StoreMetadata, StorageError<SqliteStorageError>> {
                if let Some(existing) = read_metadata(connection)? {
                    return Ok(existing);
                }
                let row = SqliteMetadataRow::from_metadata(&metadata);
                diesel::insert_into(event_store_metadata::table)
                    .values((
                        event_store_metadata::singleton.eq(1),
                        event_store_metadata::local_actor.eq(row.local_actor),
                        event_store_metadata::last_local_seq.eq(row.last_local_seq),
                        event_store_metadata::lamport.eq(row.lamport),
                        event_store_metadata::log_head.eq(row.log_head),
                    ))
                    .execute(connection)?;
                Ok(metadata)
            },
        )
    }

    fn replace_metadata(
        &mut self,
        expected: StoreMetadata,
        updated: StoreMetadata,
    ) -> Result<(), StorageError<Self::BackendError>> {
        self.connection.transaction(
            |connection| -> Result<(), StorageError<SqliteStorageError>> {
                if read_metadata(connection)? != Some(expected) {
                    return Err(StorageError::MetadataMismatch);
                }
                write_metadata(connection, &updated)?;
                Ok(())
            },
        )
    }

    fn append_local(
        &mut self,
        expected: StoreMetadata,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<LogPosition, StorageError<Self::BackendError>> {
        self.connection.transaction(
            |connection| -> Result<LogPosition, StorageError<SqliteStorageError>> {
                let current = read_metadata(connection)?;
                if current.is_none() {
                    return Err(StorageError::MetadataMissing);
                }
                if current != Some(expected) {
                    return Err(StorageError::MetadataMismatch);
                }

                let key = event.key();
                let actor_id = encode_actor_id(key.actor()).to_vec();
                let seq = encode_actor_seq(key.seq());
                if existing_event_hash(connection, &actor_id, seq)?.is_some() {
                    return Err(StorageError::DuplicateKey);
                }
                let hash = encode_event_hash(event.hash()).to_vec();
                if existing_hash_key(connection, &hash)?.is_some() {
                    return Err(StorageError::DuplicateHash);
                }

                let position = updated.log_head();
                let row = SqliteEventRow::from_event(position, &event);
                diesel::insert_into(events::table)
                    .values((
                        events::actor_id.eq(row.actor_id),
                        events::seq.eq(row.seq),
                        events::hash.eq(row.hash),
                        events::body.eq(row.body),
                        events::log_position.eq(row.log_position),
                    ))
                    .execute(connection)?;
                write_metadata(connection, &updated)?;
                Ok(position)
            },
        )
    }

    fn insert_remote(
        &mut self,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<RemoteInsert, StorageError<Self::BackendError>> {
        self.connection.transaction(
            |connection| -> Result<RemoteInsert, StorageError<SqliteStorageError>> {
                if read_metadata(connection)?.is_none() {
                    return Err(StorageError::MetadataMissing);
                }

                let key = event.key();
                let actor_id = encode_actor_id(key.actor()).to_vec();
                let seq = encode_actor_seq(key.seq());
                let hash = encode_event_hash(event.hash()).to_vec();
                if let Some(existing_hash) = existing_event_hash(connection, &actor_id, seq)? {
                    return Ok(if existing_hash == hash {
                        RemoteInsert::AlreadyPresent
                    } else {
                        RemoteInsert::Conflict
                    });
                }
                if existing_hash_key(connection, &hash)?.is_some() {
                    return Err(StorageError::DuplicateHash);
                }

                let position = updated.log_head();
                let row = SqliteEventRow::from_event(position, &event);
                diesel::insert_into(events::table)
                    .values((
                        events::actor_id.eq(row.actor_id),
                        events::seq.eq(row.seq),
                        events::hash.eq(row.hash),
                        events::body.eq(row.body),
                        events::log_position.eq(row.log_position),
                    ))
                    .execute(connection)?;
                write_metadata(connection, &updated)?;
                Ok(RemoteInsert::Inserted(position))
            },
        )
    }

    fn events_after(
        &mut self,
        after: LogPosition,
        limit: usize,
    ) -> Result<Vec<LoggedEvent>, StorageError<Self::BackendError>> {
        let after = encode_log_position(after);
        let limit = encode_limit(limit);
        let rows = events::table
            .select((
                events::log_position,
                events::actor_id,
                events::seq,
                events::hash,
                events::body,
            ))
            .filter(events::log_position.gt(after))
            .order(events::log_position.asc())
            .limit(limit)
            .load::<(i64, Vec<u8>, i64, Vec<u8>, Vec<u8>)>(&mut self.connection)?;
        rows.into_iter()
            .map(|(log_position, actor_id, seq, hash, body)| {
                SqliteEventRow {
                    log_position,
                    actor_id,
                    seq,
                    hash,
                    body,
                }
                .into_logged_event()
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(StorageError::Backend)
    }

    fn event(
        &mut self,
        key: EventKey,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        let actor_id = encode_actor_id(key.actor()).to_vec();
        let seq = encode_actor_seq(key.seq());
        let row = events::table
            .select((
                events::log_position,
                events::actor_id,
                events::seq,
                events::hash,
                events::body,
            ))
            .filter(events::actor_id.eq(actor_id))
            .filter(events::seq.eq(seq))
            .first::<(i64, Vec<u8>, i64, Vec<u8>, Vec<u8>)>(&mut self.connection)
            .optional()?;
        row.map(|(log_position, actor_id, seq, hash, body)| {
            stored_event_from_columns(log_position, actor_id, seq, hash, body)
        })
        .transpose()
        .map_err(StorageError::Backend)
    }

    fn event_by_hash(
        &mut self,
        hash: EventHash,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        let hash = encode_event_hash(hash).to_vec();
        let row = events::table
            .select((
                events::log_position,
                events::actor_id,
                events::seq,
                events::hash,
                events::body,
            ))
            .filter(events::hash.eq(hash))
            .first::<(i64, Vec<u8>, i64, Vec<u8>, Vec<u8>)>(&mut self.connection)
            .optional()?;
        row.map(|(log_position, actor_id, seq, hash, body)| {
            stored_event_from_columns(log_position, actor_id, seq, hash, body)
        })
        .transpose()
        .map_err(StorageError::Backend)
    }

    fn actor_events(
        &mut self,
        actor: ActorId,
        after: Option<ActorSeq>,
        limit: usize,
    ) -> Result<Vec<StoredEvent>, StorageError<Self::BackendError>> {
        let actor_id = encode_actor_id(actor).to_vec();
        let limit = encode_limit(limit);
        let rows = match after {
            Some(after) => events::table
                .select((
                    events::log_position,
                    events::actor_id,
                    events::seq,
                    events::hash,
                    events::body,
                ))
                .filter(events::actor_id.eq(actor_id))
                .filter(events::seq.gt(encode_actor_seq(after)))
                .order(events::seq.asc())
                .limit(limit)
                .load::<(i64, Vec<u8>, i64, Vec<u8>, Vec<u8>)>(&mut self.connection)?,
            None => events::table
                .select((
                    events::log_position,
                    events::actor_id,
                    events::seq,
                    events::hash,
                    events::body,
                ))
                .filter(events::actor_id.eq(actor_id))
                .order(events::seq.asc())
                .limit(limit)
                .load::<(i64, Vec<u8>, i64, Vec<u8>, Vec<u8>)>(&mut self.connection)?,
        };
        rows.into_iter()
            .map(|(log_position, actor_id, seq, hash, body)| {
                stored_event_from_columns(log_position, actor_id, seq, hash, body)
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(StorageError::Backend)
    }
}
