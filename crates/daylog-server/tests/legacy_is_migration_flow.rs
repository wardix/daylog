use std::collections::HashMap;

use chrono::NaiveDate;
use daylog_server::legacy_migration::{
    LegacyIsRecord, LegacyMigrationEngine, LEGACY_ARCHIVE_LABEL,
};
use uuid::Uuid;

#[test]
fn migrates_sanitizes_xss_converts_g12_isolates_compliance_and_rolls_back_cleanly() {
    let mut engine = LegacyMigrationEngine::default();
    let alice_id = Uuid::new_v4();
    let mut known_users = HashMap::new();
    known_users.insert("EMP-001".to_string(), alice_id);

    let date = NaiveDate::from_ymd_opt(2024, 5, 10).unwrap();
    let sample_rows = vec![
        // Valid employee entry with XSS payload
        LegacyIsRecord {
            legacy_id: "IS-1".to_string(),
            author_nik: "EMP-001".to_string(),
            author_email: Some("alice@corp.test".to_string()),
            entry_date: date,
            raw_html:
                r#"<script>alert('xss')</script><p onclick="evil()">Selesai deploy modul IS</p>"#
                    .to_string(),
            branch_code: Some("JKT".to_string()),
        },
        // Duplicate legacy_id -> must go to exception_report
        LegacyIsRecord {
            legacy_id: "IS-1".to_string(),
            author_nik: "EMP-001".to_string(),
            author_email: Some("alice@corp.test".to_string()),
            entry_date: date,
            raw_html: "<p>Duplikat</p>".to_string(),
            branch_code: Some("JKT".to_string()),
        },
        // Pseudo-account "G12" -> must become Team/Branch Activity, NOT a user account
        LegacyIsRecord {
            legacy_id: "IS-2".to_string(),
            author_nik: "G12".to_string(),
            author_email: None,
            entry_date: date,
            raw_html: "<p>Briefing cabang G12</p>".to_string(),
            branch_code: Some("G12".to_string()),
        },
        // Ex-employee -> mapped as inactive archive user
        LegacyIsRecord {
            legacy_id: "IS-3".to_string(),
            author_nik: "EX-999".to_string(),
            author_email: Some("ex@corp.test".to_string()),
            entry_date: date,
            raw_html: "<p>Arsip eks-pegawai</p>".to_string(),
            branch_code: Some("MDN".to_string()),
        },
    ];

    let batch_id = "batch-is-2024-01";
    let report = engine.migrate_batch(batch_id, &sample_rows, &known_users);

    // Reconciliation
    assert!(report.reconciled);
    assert_eq!(report.total_input, 4);
    assert_eq!(report.archived_entries, 2); // IS-1 & IS-3
    assert_eq!(report.branch_activities, 1); // IS-2 (G12)
    assert_eq!(report.exceptions, 1); // duplicate IS-1
    assert_eq!(report.inactive_users_created, 1); // EX-999

    // Zero fake accounts for pseudo-account "G12"
    assert!(!engine.inactive_archive_users().contains_key("G12"));
    assert!(engine.inactive_archive_users().contains_key("EX-999"));

    // HTML sanitized (XSS stripped) and labeled "Arsip Sistem Lama (IS)"
    let is1 = engine
        .archived_entries()
        .iter()
        .find(|e| e.legacy_id == "IS-1")
        .unwrap();
    assert_eq!(is1.archive_label, LEGACY_ARCHIVE_LABEL);
    assert!(!is1.sanitized_html.contains("<script"));
    assert!(!is1.sanitized_html.contains("onclick"));
    assert!(is1.sanitized_html.contains("Selesai deploy modul IS"));

    // Isolated from new compliance metrics
    assert_eq!(engine.compliance_entries_affected(), 0);

    // Rollback cleanly removes batch
    let removed = engine.rollback_batch(batch_id);
    assert_eq!(removed.archived_removed, 2);
    assert_eq!(removed.branch_activities_removed, 1);
    assert_eq!(removed.exceptions_removed, 1);
    assert!(engine.archived_entries().is_empty());
    assert!(engine.branch_activities().is_empty());
    assert!(engine.exceptions().is_empty());
}
