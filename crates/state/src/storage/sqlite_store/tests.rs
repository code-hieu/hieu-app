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
    let row = SqliteEventRow::from_event(&event);

    assert_eq!(row.actor_id, vec![5; 16]);
    assert_eq!(row.seq, 7);
    assert_eq!(row.hash, encoded.hash().as_bytes().to_vec());
    assert_eq!(row.body, encoded.body());
    assert_eq!(row.clone().into_event().unwrap(), event);

    let mut bad_body = row.clone();
    bad_body.body[0] ^= 1;
    assert!(matches!(
        bad_body.into_event(),
        Err(SqliteStorageError::CorruptData(_))
    ));

    let mut bad_hash = row.clone();
    bad_hash.hash[0] ^= 1;
    assert!(matches!(
        bad_hash.into_event(),
        Err(SqliteStorageError::CorruptData(_))
    ));

    let mut bad_key = row;
    bad_key.seq += 1;
    assert!(matches!(
        bad_key.into_event(),
        Err(SqliteStorageError::CorruptData(_))
    ));
}

#[test]
fn metadata_is_none_until_initialized_and_initialization_is_idempotent() {
    let mut storage = SqliteEventStorage::open_in_memory().unwrap();
    assert_eq!(storage.metadata().unwrap(), None);

    let actor = actor_from_bytes([1; 16]);
    let initial = crate::StoreMetadata::new(actor).with_lamport(LamportCounter::new(5).unwrap());
    assert_eq!(storage.initialize_metadata(initial).unwrap(), initial);

    let other = crate::StoreMetadata::new(actor_from_bytes([2; 16]));
    assert_eq!(storage.initialize_metadata(other).unwrap(), initial);
    assert_eq!(storage.metadata().unwrap(), Some(initial));
}

#[test]
fn metadata_replacement_requires_the_expected_value() {
    let mut storage = SqliteEventStorage::open_in_memory().unwrap();
    let actor = actor_from_bytes([1; 16]);
    let initial = crate::StoreMetadata::new(actor);
    storage.initialize_metadata(initial).unwrap();

    let updated = initial
        .after_local_event(ActorSeq::new(3).unwrap(), LamportCounter::new(7).unwrap())
        .with_lamport(LamportCounter::new(9).unwrap());
    let wrong = crate::StoreMetadata::new(actor_from_bytes([2; 16]));

    assert!(matches!(
        storage.replace_metadata(wrong, updated),
        Err(StorageError::MetadataMismatch)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(initial));

    storage.replace_metadata(initial, updated).unwrap();
    assert_eq!(storage.metadata().unwrap(), Some(updated));
}
