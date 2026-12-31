CREATE TABLE event_store_metadata (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    local_actor BLOB NOT NULL CHECK (length(local_actor) = 16),
    last_local_seq BIGINT CHECK (last_local_seq IS NULL OR last_local_seq > 0),
    lamport BIGINT NOT NULL CHECK (lamport >= 0),
    log_head BIGINT NOT NULL CHECK (log_head >= 0)
);

CREATE TABLE events (
    actor_id BLOB NOT NULL CHECK (length(actor_id) = 16),
    seq BIGINT NOT NULL CHECK (seq > 0),
    hash BLOB NOT NULL UNIQUE CHECK (length(hash) = 32),
    body BLOB NOT NULL,
    log_position BIGINT NOT NULL UNIQUE CHECK (log_position > 0),
    PRIMARY KEY (actor_id, seq)
);
