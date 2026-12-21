CREATE TABLE local_builds (
    id TEXT PRIMARY KEY NOT NULL,
    revision INTEGER NOT NULL CHECK(revision > 0),
    updated_at INTEGER NOT NULL,
    payload TEXT NOT NULL CHECK(json_valid(payload))
);
