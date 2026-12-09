-- Migration 20261206000000: Track derivative size and last-use timestamp for LRU cache cap eviction (TASK-2B B)

ALTER TABLE derivatives ADD COLUMN size_bytes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE derivatives ADD COLUMN last_used_at_ms INTEGER NOT NULL DEFAULT 0;

CREATE INDEX idx_derivatives_last_used ON derivatives(last_used_at_ms, id);
