CREATE TABLE items (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    name_ru TEXT NOT NULL,
    category TEXT NOT NULL,
    description TEXT NOT NULL,
    description_ru TEXT NOT NULL,
    data TEXT NOT NULL CHECK(json_valid(data)),
    search_text TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX items_category ON items(category, active);
CREATE VIRTUAL TABLE item_search USING fts5(id UNINDEXED, search_text, tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER item_insert AFTER INSERT ON items BEGIN
  INSERT INTO item_search(rowid,id,search_text) VALUES(new.rowid,new.id,new.search_text);
END;
CREATE TRIGGER item_update AFTER UPDATE ON items BEGIN
  DELETE FROM item_search WHERE rowid=old.rowid;
  INSERT INTO item_search(rowid,id,search_text) VALUES(new.rowid,new.id,new.search_text);
END;
CREATE TRIGGER item_delete AFTER DELETE ON items BEGIN
  DELETE FROM item_search WHERE rowid=old.rowid;
END;
CREATE TABLE sync_history (
    id INTEGER PRIMARY KEY,
    fetched_at INTEGER NOT NULL,
    item_count INTEGER NOT NULL,
    source TEXT NOT NULL
);
