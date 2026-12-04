-- Migration 20261130000000: Create derivatives table (spec §5.2) and files mtime keyset index (TASK-2A)

CREATE TABLE derivatives (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  cache_relative_path TEXT NOT NULL,
  width INTEGER NOT NULL,
  height INTEGER NOT NULL,
  source_fingerprint TEXT NOT NULL,
  processor_version INTEGER NOT NULL,
  generated_at_ms INTEGER NOT NULL,
  UNIQUE (asset_id, kind)
);

CREATE INDEX idx_files_mtime ON files(modified_at_ms DESC, id DESC);
