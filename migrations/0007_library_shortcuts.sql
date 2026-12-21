CREATE TABLE library_favorites (
    item_id TEXT PRIMARY KEY REFERENCES items(id)
);
CREATE TABLE library_recent (
    item_id TEXT PRIMARY KEY REFERENCES items(id),
    position INTEGER NOT NULL
);
CREATE INDEX library_recent_position ON library_recent(position DESC);
