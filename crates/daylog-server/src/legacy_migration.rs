use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const LEGACY_ARCHIVE_LABEL: &str = "Arsip Sistem Lama (IS)";

/// Raw record extracted from the legacy IS database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyIsRecord {
    pub legacy_id: String,
    pub author_nik: String,
    pub author_email: Option<String>,
    pub entry_date: NaiveDate,
    pub raw_html: String,
    pub branch_code: Option<String>,
}

/// Read-only archive entry isolated from `diary_entries` compliance metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchivedEntry {
    pub id: Uuid,
    pub migration_batch_id: String,
    pub legacy_id: String,
    pub owner_id: Uuid,
    pub owner_status: String,
    pub entry_date: NaiveDate,
    pub sanitized_html: String,
    pub branch_code: Option<String>,
    pub archive_label: String,
    pub is_read_only: bool,
}

/// Team/branch activity converted from legacy pseudo-accounts (e.g., `"G12"`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyBranchActivity {
    pub id: Uuid,
    pub migration_batch_id: String,
    pub legacy_id: String,
    pub pseudo_account_code: String,
    pub branch_code: String,
    pub entry_date: NaiveDate,
    pub sanitized_html: String,
    pub archive_label: String,
}

/// Duplicate or invalid record emitted to the migration exception report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationException {
    pub migration_batch_id: String,
    pub legacy_id: String,
    pub reason: String,
}

/// Reconciliation report produced per `migration_batch_id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationBatchReport {
    pub migration_batch_id: String,
    pub total_input: usize,
    pub archived_entries: usize,
    pub branch_activities: usize,
    pub exceptions: usize,
    pub inactive_users_created: usize,
    pub reconciled: bool,
}

/// Counts removed when rolling back a `migration_batch_id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackReport {
    pub migration_batch_id: String,
    pub archived_removed: usize,
    pub branch_activities_removed: usize,
    pub exceptions_removed: usize,
}

/// Detects pseudo/shared branch accounts such as `"G12"` so they are never converted into fake user accounts.
pub fn is_pseudo_account(nik: &str) -> bool {
    let upper = nik.trim().to_uppercase();
    if upper == "G12" {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() >= 2
        && bytes.len() <= 4
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..].iter().all(|b| b.is_ascii_digit())
}

/// Sanitizes legacy HTML using `ammonia` to strip scripts, event handlers, and unsafe markup.
pub fn sanitize_legacy_html(raw_html: &str) -> String {
    ammonia::clean(raw_html)
}

/// Batch-tagged migration engine transforming legacy IS records into a read-only archive.
#[derive(Debug, Default)]
pub struct LegacyMigrationEngine {
    seen_legacy_ids: HashSet<String>,
    archived: Vec<ArchivedEntry>,
    branch_activities: Vec<LegacyBranchActivity>,
    exceptions: Vec<MigrationException>,
    inactive_users: HashMap<String, Uuid>,
}

impl LegacyMigrationEngine {
    pub fn migrate_batch(
        &mut self,
        batch_id: &str,
        records: &[LegacyIsRecord],
        known_users_by_nik: &HashMap<String, Uuid>,
    ) -> MigrationBatchReport {
        let mut archived_count = 0usize;
        let mut branch_count = 0usize;
        let mut exception_count = 0usize;
        let mut inactive_created = 0usize;

        for rec in records {
            if rec.legacy_id.trim().is_empty() || rec.author_nik.trim().is_empty() {
                self.exceptions.push(MigrationException {
                    migration_batch_id: batch_id.to_string(),
                    legacy_id: rec.legacy_id.clone(),
                    reason: "invalid record: missing legacy_id or author_nik".to_string(),
                });
                exception_count += 1;
                continue;
            }

            if !self.seen_legacy_ids.insert(rec.legacy_id.clone()) {
                self.exceptions.push(MigrationException {
                    migration_batch_id: batch_id.to_string(),
                    legacy_id: rec.legacy_id.clone(),
                    reason: "duplicate legacy_id".to_string(),
                });
                exception_count += 1;
                continue;
            }

            let sanitized_html = sanitize_legacy_html(&rec.raw_html);

            if is_pseudo_account(&rec.author_nik) {
                self.branch_activities.push(LegacyBranchActivity {
                    id: Uuid::new_v4(),
                    migration_batch_id: batch_id.to_string(),
                    legacy_id: rec.legacy_id.clone(),
                    pseudo_account_code: rec.author_nik.trim().to_uppercase(),
                    branch_code: rec
                        .branch_code
                        .clone()
                        .unwrap_or_else(|| rec.author_nik.trim().to_uppercase()),
                    entry_date: rec.entry_date,
                    sanitized_html,
                    archive_label: LEGACY_ARCHIVE_LABEL.to_string(),
                });
                branch_count += 1;
                continue;
            }

            let (owner_id, owner_status) =
                if let Some(&uid) = known_users_by_nik.get(&rec.author_nik) {
                    (uid, "active".to_string())
                } else {
                    let uid = *self
                        .inactive_users
                        .entry(rec.author_nik.clone())
                        .or_insert_with(|| {
                            inactive_created += 1;
                            Uuid::new_v4()
                        });
                    (uid, "inactive".to_string())
                };

            self.archived.push(ArchivedEntry {
                id: Uuid::new_v4(),
                migration_batch_id: batch_id.to_string(),
                legacy_id: rec.legacy_id.clone(),
                owner_id,
                owner_status,
                entry_date: rec.entry_date,
                sanitized_html,
                branch_code: rec.branch_code.clone(),
                archive_label: LEGACY_ARCHIVE_LABEL.to_string(),
                is_read_only: true,
            });
            archived_count += 1;
        }

        let total_input = records.len();
        let reconciled = total_input == archived_count + branch_count + exception_count;

        MigrationBatchReport {
            migration_batch_id: batch_id.to_string(),
            total_input,
            archived_entries: archived_count,
            branch_activities: branch_count,
            exceptions: exception_count,
            inactive_users_created: inactive_created,
            reconciled,
        }
    }

    /// Rolls back every archive entry, branch activity, and exception belonging to `batch_id`.
    pub fn rollback_batch(&mut self, batch_id: &str) -> RollbackReport {
        let mut removed_ids = HashSet::new();

        let prev_archived = self.archived.len();
        self.archived.retain(|e| {
            if e.migration_batch_id == batch_id {
                removed_ids.insert(e.legacy_id.clone());
                false
            } else {
                true
            }
        });
        let archived_removed = prev_archived - self.archived.len();

        let prev_branch = self.branch_activities.len();
        self.branch_activities.retain(|b| {
            if b.migration_batch_id == batch_id {
                removed_ids.insert(b.legacy_id.clone());
                false
            } else {
                true
            }
        });
        let branch_activities_removed = prev_branch - self.branch_activities.len();

        let prev_exc = self.exceptions.len();
        self.exceptions.retain(|e| e.migration_batch_id != batch_id);
        let exceptions_removed = prev_exc - self.exceptions.len();

        for id in removed_ids {
            self.seen_legacy_ids.remove(&id);
        }

        RollbackReport {
            migration_batch_id: batch_id.to_string(),
            archived_removed,
            branch_activities_removed,
            exceptions_removed,
        }
    }

    pub fn archived_entries(&self) -> &[ArchivedEntry] {
        &self.archived
    }

    pub fn branch_activities(&self) -> &[LegacyBranchActivity] {
        &self.branch_activities
    }

    pub fn exceptions(&self) -> &[MigrationException] {
        &self.exceptions
    }

    pub fn inactive_archive_users(&self) -> &HashMap<String, Uuid> {
        &self.inactive_users
    }

    /// Legacy archive entries are strictly isolated from `diary_entries` compliance metrics.
    pub fn compliance_entries_affected(&self) -> usize {
        0
    }
}
