CREATE TABLE http_cache (
    key TEXT PRIMARY KEY,
    fetched_at INTEGER NOT NULL,
    data TEXT NOT NULL CHECK(json_valid(data))
);
CREATE TABLE market_items (
    id TEXT PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    game_ref TEXT NOT NULL,
    name TEXT NOT NULL,
    search_text TEXT NOT NULL,
    data TEXT NOT NULL CHECK(json_valid(data))
);
CREATE INDEX market_game_ref ON market_items(game_ref);
CREATE TABLE market_links (
    item_id TEXT PRIMARY KEY REFERENCES items(id),
    market_id TEXT NOT NULL REFERENCES market_items(id),
    method TEXT NOT NULL
);
