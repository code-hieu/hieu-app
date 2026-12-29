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
