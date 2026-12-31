#![allow(clippy::redundant_field_names)]

use super::*;
use crate::{EventEnvelope, EventType, EventValue, SchemaVersion, StoredEvent, encode_event};

use diesel::sql_types::{BigInt, Text};
use diesel::{QueryableByName, RunQueryDsl, sql_query};

#[derive(QueryableByName)]
struct NameRow {
    #[diesel(sql_type = Text)]
    name: String,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

fn table_names(storage: &mut SqliteEventStorage) -> Vec<String> {
    let mut names: Vec<String> = sql_query(
        "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name IN ('event_store_metadata', 'events')
             ORDER BY name",
    )
    .load::<NameRow>(&mut storage.connection)
    .unwrap()
    .into_iter()
    .map(|row| row.name)
    .collect();
    names.sort();
    names
}

fn applied_migration_count(storage: &mut SqliteEventStorage) -> i64 {
    sql_query("SELECT COUNT(*) AS count FROM __diesel_schema_migrations")
        .get_result::<CountRow>(&mut storage.connection)
        .unwrap()
        .count
}

#[test]
fn new_in_memory_database_applies_migrations() {
    let mut storage = SqliteEventStorage::open_in_memory().unwrap();
    assert_eq!(
        table_names(&mut storage),
        ["event_store_metadata", "events"]
    );
    assert_eq!(applied_migration_count(&mut storage), 1);
}

#[test]
fn file_database_reopens_without_reapplying_migrations() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.sqlite3");
    let mut storage = SqliteEventStorage::open(&path).unwrap();
    assert_eq!(applied_migration_count(&mut storage), 1);
    drop(storage);

    let mut reopened = SqliteEventStorage::open(&path).unwrap();
    assert_eq!(
        table_names(&mut reopened),
        ["event_store_metadata", "events"]
    );
    assert_eq!(applied_migration_count(&mut reopened), 1);
}

#[test]
fn invalid_database_path_is_reported_as_a_connection_error() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("missing").join("events.sqlite3");
    assert!(matches!(
        SqliteEventStorage::open(path),
        Err(SqliteStorageError::Connection(_))
    ));
}

fn actor_from_bytes(bytes: [u8; 16]) -> crate::ActorId {
    crate::ActorId::from_uuid(uuid::Uuid::from_bytes(bytes))
}

#[test]
fn metadata_rows_encode_and_decode_without_a_local_sequence() {
    let actor = actor_from_bytes([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
    let metadata = crate::StoreMetadata::new(actor).with_lamport(LamportCounter::new(42).unwrap());
    let row = SqliteMetadataRow::from_metadata(&metadata);

    assert_eq!(row.local_actor, (0u8..16).collect::<Vec<_>>());
    assert_eq!(row.last_local_seq, None);
    assert_eq!(row.lamport, 42);
    assert_eq!(row.log_head, 0);
    assert_eq!(row.into_metadata().unwrap(), metadata);
}

#[test]
fn metadata_rows_preserve_signed_integer_counter_values() {
    let actor = actor_from_bytes([9; 16]);
    let seq = ActorSeq::new(0x0102_0304_0506_0708).unwrap();
    let lamport = LamportCounter::new(0x1112_1314_1516_1718).unwrap();
    let metadata = crate::StoreMetadata::new(actor).after_local_event(seq, lamport);
    let row = SqliteMetadataRow::from_metadata(&metadata);

    assert_eq!(row.last_local_seq, Some(0x0102_0304_0506_0708));
    assert_eq!(row.lamport, 0x1112_1314_1516_1718);
    assert_eq!(row.log_head, 1);
    assert_eq!(row.into_metadata().unwrap(), metadata);
}

#[test]
fn corrupt_metadata_rows_are_rejected() {
    let valid_actor = vec![0; 16];

    for row in [
        SqliteMetadataRow {
            local_actor: vec![0; 15],
            last_local_seq: Some(1),
            lamport: 0,
            log_head: 0,
        },
        SqliteMetadataRow {
            local_actor: valid_actor.clone(),
            last_local_seq: Some(0),
            lamport: 0,
            log_head: 0,
        },
        SqliteMetadataRow {
            local_actor: valid_actor.clone(),
            last_local_seq: Some(-1),
            lamport: 0,
            log_head: 0,
        },
        SqliteMetadataRow {
            local_actor: valid_actor.clone(),
            last_local_seq: Some(1),
            lamport: -1,
            log_head: 0,
        },
        SqliteMetadataRow {
            local_actor: valid_actor,
            last_local_seq: Some(1),
            lamport: 0,
            log_head: -1,
        },
    ] {
        assert!(matches!(
            row.into_metadata(),
            Err(SqliteStorageError::CorruptData(_))
        ));
    }
}

#[test]
fn actor_and_hash_helpers_round_trip_and_reject_bad_widths() {
    let actor = actor_from_bytes([4; 16]);
    assert_eq!(encode_actor_id(actor).to_vec(), vec![4; 16]);
    assert_eq!(decode_actor_id(&[4; 16], "actor").unwrap(), actor);
    assert!(matches!(
        decode_actor_id(&[4; 15], "actor"),
        Err(SqliteStorageError::CorruptData(_))
    ));

    let hash = crate::EventHash::from_bytes([7; 32]);
    assert_eq!(encode_event_hash(hash).to_vec(), vec![7; 32]);
    assert_eq!(decode_event_hash(&[7; 32], "hash").unwrap(), hash);
    assert!(matches!(
        decode_event_hash(&[7; 31], "hash"),
        Err(SqliteStorageError::CorruptData(_))
    ));
}

#[test]
fn counter_helpers_accept_only_signed_64_bit_ranges() {
    let seq = ActorSeq::new(17).unwrap();
    assert_eq!(encode_actor_seq(seq), 17);
    assert_eq!(decode_actor_seq(17, "seq").unwrap(), seq);
    assert!(matches!(
        decode_actor_seq(0, "seq"),
        Err(SqliteStorageError::CorruptData(_))
    ));
    assert!(matches!(
        decode_actor_seq(-1, "seq"),
        Err(SqliteStorageError::CorruptData(_))
    ));

    let lamport = LamportCounter::new(23).unwrap();
    assert_eq!(encode_lamport(lamport), 23);
    assert_eq!(decode_lamport(23, "lamport").unwrap(), lamport);
    assert!(matches!(
        decode_lamport(-1, "lamport"),
        Err(SqliteStorageError::CorruptData(_))
    ));
}

#[test]
fn event_rows_round_trip_and_validate_their_body_hash_and_key() {
    let actor = actor_from_bytes([5; 16]);
    let envelope = crate::EventEnvelope::new(
        crate::SchemaVersion::new(1).unwrap(),
        crate::EventType::new("test.row").unwrap(),
        actor,
        ActorSeq::new(7).unwrap(),
        LamportCounter::new(9).unwrap(),
        crate::EventValue::Text("hello".to_owned()),
    )
    .unwrap();
    let encoded = crate::encode_event(&envelope).unwrap();
    let event = crate::StoredEvent::new(envelope, encoded.body().to_vec(), encoded.hash());
    let position = crate::LogPosition::new(4).unwrap();
    let row = SqliteEventRow::from_event(position, &event);

    assert_eq!(row.log_position, 4);
    assert_eq!(row.actor_id, vec![5; 16]);
    assert_eq!(row.seq, 7);
    assert_eq!(row.hash, encoded.hash().as_bytes().to_vec());
    assert_eq!(row.body, encoded.body());
    assert_eq!(
        row.clone().into_logged_event().unwrap().position(),
        position
    );
    assert_eq!(row.clone().into_logged_event().unwrap().into_event(), event);

    let mut bad_body = row.clone();
    bad_body.body[0] ^= 1;
    assert!(matches!(
        bad_body.into_logged_event(),
        Err(SqliteStorageError::CorruptData(_))
    ));

    let mut bad_hash = row.clone();
    bad_hash.hash[0] ^= 1;
    assert!(matches!(
        bad_hash.into_logged_event(),
        Err(SqliteStorageError::CorruptData(_))
    ));

    let mut bad_position = row.clone();
    bad_position.log_position = 0;
    assert!(matches!(
        bad_position.into_logged_event(),
        Err(SqliteStorageError::CorruptData(_))
    ));

    let mut bad_key = row;
    bad_key.seq += 1;
    assert!(matches!(
        bad_key.into_logged_event(),
        Err(SqliteStorageError::CorruptData(_))
    ));
}

fn stored_event(actor: crate::ActorId, seq: u64, lamport: u64, text: &str) -> StoredEvent {
    let envelope = EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("test.sqlite").unwrap(),
        actor,
        ActorSeq::new(seq).unwrap(),
        LamportCounter::new(lamport).unwrap(),
        EventValue::Text(text.to_owned()),
    )
    .unwrap();
    let encoded = encode_event(&envelope).unwrap();
    StoredEvent::new(envelope, encoded.body().to_vec(), encoded.hash())
}

#[test]
fn corrupt_event_rows_are_reported_on_read() {
    let mut storage = SqliteEventStorage::open_in_memory().unwrap();
    let actor = actor_from_bytes([1; 16]);
    let metadata = crate::StoreMetadata::new(actor);
    storage.initialize_metadata(metadata).unwrap();
    let event = stored_event(actor, 1, 1, "corrupt");
    let updated = metadata.after_local_event(ActorSeq::first(), LamportCounter::new(1).unwrap());
    storage
        .append_local(metadata, event.clone(), updated)
        .unwrap();

    sql_query("UPDATE events SET body = X'FF' WHERE seq = 1")
        .execute(&mut storage.connection)
        .unwrap();
    assert!(matches!(
        storage.event(event.key()),
        Err(StorageError::Backend(SqliteStorageError::CorruptData(_)))
    ));
}

#[test]
fn file_database_persists_metadata_events_and_fork_state() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.sqlite3");
    let local_actor = actor_from_bytes([1; 16]);
    let remote_actor = actor_from_bytes([2; 16]);
    let forked_actor = actor_from_bytes([3; 16]);

    let mut storage = SqliteEventStorage::open(&path).unwrap();
    let metadata = crate::StoreMetadata::new(local_actor);
    storage.initialize_metadata(metadata).unwrap();
    let local = stored_event(local_actor, 1, 1, "local");
    let after_local =
        metadata.after_local_event(ActorSeq::first(), LamportCounter::new(1).unwrap());
    storage
        .append_local(metadata, local.clone(), after_local)
        .unwrap();

    let remote = stored_event(remote_actor, 4, 7, "remote");
    let after_remote = after_local.after_remote_event(LamportCounter::new(7).unwrap());
    storage.insert_remote(remote.clone(), after_remote).unwrap();
    let forked = after_remote.forked(forked_actor);
    storage.replace_metadata(after_remote, forked).unwrap();
    drop(storage);

    let mut reopened = SqliteEventStorage::open(&path).unwrap();
    assert_eq!(reopened.metadata().unwrap(), Some(forked));
    assert_eq!(
        reopened.metadata().unwrap().unwrap().log_head(),
        crate::LogPosition::new(2).unwrap()
    );
    assert_eq!(
        reopened
            .events_after(crate::LogPosition::zero(), 10)
            .unwrap(),
        vec![
            crate::LoggedEvent::new(crate::LogPosition::first(), local.clone()),
            crate::LoggedEvent::new(crate::LogPosition::new(2).unwrap(), remote.clone()),
        ]
    );
    assert_eq!(reopened.event(local.key()).unwrap(), Some(local.clone()));
    assert_eq!(reopened.event(remote.key()).unwrap(), Some(remote.clone()));
    assert_eq!(
        reopened.event_by_hash(local.hash()).unwrap(),
        Some(local.clone())
    );
    assert_eq!(
        reopened
            .actor_events(local_actor, None, 10)
            .unwrap()
            .into_iter()
            .map(|event| event.key())
            .collect::<Vec<_>>(),
        [local.key()]
    );
    assert_eq!(
        reopened
            .actor_events(remote_actor, None, 10)
            .unwrap()
            .into_iter()
            .map(|event| event.key())
            .collect::<Vec<_>>(),
        [remote.key()]
    );
}

#[test]
fn failed_operations_leave_durable_state_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.sqlite3");
    let local_actor = actor_from_bytes([1; 16]);
    let remote_actor = actor_from_bytes([2; 16]);

    let mut storage = SqliteEventStorage::open(&path).unwrap();
    let metadata = crate::StoreMetadata::new(local_actor);
    storage.initialize_metadata(metadata).unwrap();
    let local = stored_event(local_actor, 1, 1, "local");
    let after_local =
        metadata.after_local_event(ActorSeq::first(), LamportCounter::new(1).unwrap());
    storage
        .append_local(metadata, local.clone(), after_local)
        .unwrap();

    let stale_event = stored_event(local_actor, 2, 2, "stale");
    assert!(matches!(
        storage.append_local(metadata, stale_event, after_local),
        Err(StorageError::MetadataMismatch)
    ));

    let remote = stored_event(remote_actor, 1, 2, "remote");
    let after_remote = after_local.after_remote_event(LamportCounter::new(2).unwrap());
    storage.insert_remote(remote.clone(), after_remote).unwrap();
    let conflict = stored_event(remote_actor, 1, 3, "conflict");
    assert_eq!(
        storage
            .insert_remote(
                conflict,
                after_remote.with_lamport(LamportCounter::new(9).unwrap())
            )
            .unwrap(),
        RemoteInsert::Conflict
    );
    drop(storage);

    let mut reopened = SqliteEventStorage::open(&path).unwrap();
    assert_eq!(reopened.metadata().unwrap(), Some(after_remote));
    assert_eq!(reopened.event(local.key()).unwrap(), Some(local.clone()));
    assert_eq!(reopened.event(remote.key()).unwrap(), Some(remote));
    assert!(
        reopened
            .event(crate::EventKey::new(local_actor, ActorSeq::new(2).unwrap()))
            .unwrap()
            .is_none()
    );
}

#[test]
fn schema_constraints_reject_invalid_raw_rows() {
    let mut storage = SqliteEventStorage::open_in_memory().unwrap();

    for sql in [
        "INSERT INTO events (actor_id, seq, hash, body, log_position)
         VALUES (zeroblob(15), 1, zeroblob(32), zeroblob(1), 1)",
        "INSERT INTO events (actor_id, seq, hash, body, log_position)
         VALUES (zeroblob(16), 0, zeroblob(32), zeroblob(1), 1)",
        "INSERT INTO events (actor_id, seq, hash, body, log_position)
         VALUES (zeroblob(16), 1, zeroblob(31), zeroblob(1), 1)",
        "INSERT INTO events (actor_id, seq, hash, body, log_position)
         VALUES (zeroblob(16), 1, zeroblob(32), zeroblob(1), 0)",
        "INSERT INTO event_store_metadata
             (singleton, local_actor, last_local_seq, lamport, log_head)
         VALUES (1, zeroblob(15), NULL, 0, 0)",
        "INSERT INTO event_store_metadata
             (singleton, local_actor, last_local_seq, lamport, log_head)
         VALUES (1, zeroblob(16), 0, 0, 0)",
        "INSERT INTO event_store_metadata
             (singleton, local_actor, last_local_seq, lamport, log_head)
         VALUES (1, zeroblob(16), NULL, -1, 0)",
        "INSERT INTO event_store_metadata
             (singleton, local_actor, last_local_seq, lamport, log_head)
         VALUES (1, zeroblob(16), NULL, 0, -1)",
    ] {
        assert!(
            sql_query(sql).execute(&mut storage.connection).is_err(),
            "raw invalid row was accepted: {sql}"
        );
    }
}

#[test]
fn concurrent_writer_reports_busy_and_can_retry() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("events.sqlite3");
    let actor = actor_from_bytes([1; 16]);
    let metadata = crate::StoreMetadata::new(actor);
    let mut first = SqliteEventStorage::open(&path).unwrap();
    first.initialize_metadata(metadata).unwrap();
    let mut second = SqliteEventStorage::open(&path).unwrap();

    sql_query("BEGIN IMMEDIATE")
        .execute(&mut first.connection)
        .unwrap();
    let event = stored_event(actor, 1, 1, "contended");
    let updated = metadata.after_local_event(ActorSeq::first(), LamportCounter::new(1).unwrap());
    let error = second.append_local(metadata, event.clone(), updated);
    assert!(matches!(
        error,
        Err(StorageError::Backend(SqliteStorageError::Diesel(_)))
    ));

    sql_query("ROLLBACK")
        .execute(&mut first.connection)
        .unwrap();
    second.append_local(metadata, event, updated).unwrap();
    assert_eq!(first.metadata().unwrap(), Some(updated));
}
