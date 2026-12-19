-- Phase 3: Legacy IS Read-Only Archive Schema (PRD Section 24)
-- Completely isolated from diary_entries so historical archive records
-- never affect compliance metrics of the new Daylog system.

CREATE TABLE IF NOT EXISTS legacy_archive_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    migration_batch_id TEXT NOT NULL,
    legacy_id TEXT NOT NULL UNIQUE,
    owner_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    entry_date DATE NOT NULL,
    sanitized_html TEXT NOT NULL,
    branch_code TEXT,
    archive_label TEXT NOT NULL DEFAULT 'Arsip Sistem Lama (IS)',
    is_read_only BOOLEAN NOT NULL DEFAULT TRUE CHECK (is_read_only = TRUE),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_legacy_archive_entries_batch
    ON legacy_archive_entries (migration_batch_id);
CREATE INDEX IF NOT EXISTS idx_legacy_archive_entries_owner_date
    ON legacy_archive_entries (owner_id, entry_date DESC);

CREATE TABLE IF NOT EXISTS legacy_branch_activities (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    migration_batch_id TEXT NOT NULL,
    legacy_id TEXT NOT NULL UNIQUE,
    pseudo_account_code TEXT NOT NULL,
    branch_code TEXT NOT NULL,
    entry_date DATE NOT NULL,
    sanitized_html TEXT NOT NULL,
    archive_label TEXT NOT NULL DEFAULT 'Arsip Sistem Lama (IS)',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_legacy_branch_activities_batch
    ON legacy_branch_activities (migration_batch_id);

CREATE TABLE IF NOT EXISTS legacy_migration_exceptions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    migration_batch_id TEXT NOT NULL,
    legacy_id TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_legacy_migration_exceptions_batch
    ON legacy_migration_exceptions (migration_batch_id);
