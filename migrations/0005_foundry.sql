CREATE TABLE foundry_jobs (
    id TEXT PRIMARY KEY NOT NULL,
    item_id TEXT NOT NULL REFERENCES user_items(id),
    payload TEXT NOT NULL CHECK(json_valid(payload))
);
