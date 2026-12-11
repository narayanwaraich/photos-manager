-- Migration 20261211000000: Create lean asset_metadata and asset_metadata_dump tables (TASK-3A A1)

CREATE TABLE asset_metadata (
  asset_id TEXT PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
  extraction_status TEXT NOT NULL CHECK (extraction_status IN ('success','partial','failed','unsupported')),
  error_code TEXT,
  metadata_version INTEGER NOT NULL,
  extracted_at_ms INTEGER NOT NULL,
  source_size_bytes INTEGER NOT NULL,
  source_modified_at_ms INTEGER NOT NULL,
  source_name TEXT NOT NULL,
  caption TEXT,
  truncated INTEGER NOT NULL DEFAULT 0 CHECK (truncated IN (0,1))
) WITHOUT ROWID;

CREATE TABLE asset_metadata_dump (
  asset_id TEXT NOT NULL UNIQUE REFERENCES assets(id) ON DELETE CASCADE,
  exif_json TEXT,
  iptc_json TEXT,
  xmp_json TEXT
);
