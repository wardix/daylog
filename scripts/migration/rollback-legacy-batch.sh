#!/usr/bin/env bash
set -euo pipefail

BATCH_ID="${1:-}"
DATABASE_URL="${DATABASE_URL:-}"

if [[ -z "$BATCH_ID" ]]; then
  echo "Usage: DATABASE_URL=... $0 <migration_batch_id>" >&2
  exit 1
fi

if [[ -z "$DATABASE_URL" ]]; then
  echo "ERROR: DATABASE_URL is required" >&2
  exit 1
fi

psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -v batch_id="$BATCH_ID" <<'SQL'
BEGIN;
DELETE FROM legacy_migration_exceptions WHERE migration_batch_id = :'batch_id';
DELETE FROM legacy_branch_activities WHERE migration_batch_id = :'batch_id';
DELETE FROM legacy_archive_entries WHERE migration_batch_id = :'batch_id';
COMMIT;
SQL

echo "Rolled back legacy IS migration batch: $BATCH_ID"
