-- Migration 20261206000001: Composite folder+mtime index for folder-filtered grid pages (TASK-2B C t)

CREATE INDEX idx_files_folder_mtime ON files(folder_id, modified_at_ms DESC, id DESC);
