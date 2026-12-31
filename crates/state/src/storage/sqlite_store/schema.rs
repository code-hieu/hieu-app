// @generated automatically by Diesel CLI.

diesel::table! {
    event_store_metadata (singleton) {
        singleton -> Nullable<Integer>,
        local_actor -> Binary,
        last_local_seq -> Nullable<BigInt>,
        lamport -> BigInt,
        log_head -> BigInt,
    }
}

diesel::table! {
    events (actor_id, seq) {
        actor_id -> Binary,
        seq -> BigInt,
        hash -> Binary,
        body -> Binary,
        log_position -> BigInt,
    }
}

diesel::allow_tables_to_appear_in_same_query!(event_store_metadata, events,);
