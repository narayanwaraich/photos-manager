-- Migration 20261212000000: Create FTS5 search index keyed by assets.rowid (TASK-3A B1).
-- Row identity uses assets.rowid directly (indexed integer PK, O(log N) join);
-- VACUUM is never called anywhere in the codebase (risk 104).

CREATE VIRTUAL TABLE assets_fts USING fts5(
  filename,
  caption,
  camera,
  tags,
  tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER trg_assets_fts_delete AFTER DELETE ON assets BEGIN
  DELETE FROM assets_fts WHERE rowid = old.rowid;
END;
