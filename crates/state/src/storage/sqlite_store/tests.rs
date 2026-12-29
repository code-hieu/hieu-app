#![allow(clippy::redundant_field_names)]

use super::*;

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
        },
        SqliteMetadataRow {
            local_actor: valid_actor.clone(),
            last_local_seq: Some(0),
            lamport: 0,
        },
        SqliteMetadataRow {
            local_actor: valid_actor.clone(),
            last_local_seq: Some(-1),
            lamport: 0,
        },
        SqliteMetadataRow {
            local_actor: valid_actor,
            last_local_seq: Some(1),
            lamport: -1,
        },
    ] {
        assert!(matches!(
            row.into_metadata(),
            Err(SqliteStorageError::CorruptData(_))
        ));
    }
}
