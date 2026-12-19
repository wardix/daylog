use chrono::NaiveDate;
use daylog_server::semantic_search::{
    cosine_similarity, rank_hybrid_with_rbac, SemanticCandidate, SemanticSearchService,
};
use sqlx::PgPool;
use uuid::Uuid;

#[test]
fn hybrid_rank_finds_semantic_match_and_never_leaks_outside_rbac_scope() {
    let allowed_user = Uuid::new_v4();
    let forbidden_user = Uuid::new_v4();
    let date = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();

    // Query concept vector: [1.0, 0.0, 0.0] ("masalah pembayaran")
    let query_vec = vec![1.0_f32, 0.0, 0.0];

    let candidates = vec![
        SemanticCandidate {
            entry_id: Uuid::new_v4(),
            owner_id: forbidden_user,
            entry_date: date,
            // Exact semantic match, BUT outside RBAC scope -> MUST be excluded before scoring!
            chunk_text: "Investigasi gangguan gateway billing rahasia".to_string(),
            embedding: vec![1.0, 0.0, 0.0],
        },
        SemanticCandidate {
            entry_id: Uuid::new_v4(),
            owner_id: allowed_user,
            entry_date: date,
            // Different wording (cross-term), high vector similarity
            chunk_text: "Perbaikan settlement invoice yang tertunda".to_string(),
            embedding: vec![0.9, 0.1, 0.0],
        },
        SemanticCandidate {
            entry_id: Uuid::new_v4(),
            owner_id: allowed_user,
            entry_date: date,
            chunk_text: "Rapat desain ikon navigasi".to_string(),
            embedding: vec![0.0, 0.0, 1.0],
        },
    ];

    let results = rank_hybrid_with_rbac(&[allowed_user], &candidates, &query_vec, "pembayaran", 5);
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|r| r.owner_id == allowed_user));
    assert!(results[0].snippet.contains("settlement invoice"));
    assert!(cosine_similarity(&query_vec, &[0.9, 0.1, 0.0]) > 0.95);
}

#[sqlx::test(migrations = "../../crates/daylog-db/migrations")]
async fn semantic_search_sql_enforces_pre_retrieval_rbac(pool: PgPool) {
    let service = SemanticSearchService::new(pool.clone());
    let date = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();

    let alice: Uuid = sqlx::query_scalar(
        r#"INSERT INTO users (nik, email, full_name) VALUES ('S-01', 'alice@sem.test', 'Alice') RETURNING id"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let bob: Uuid = sqlx::query_scalar(
        r#"INSERT INTO users (nik, email, full_name) VALUES ('S-02', 'bob@sem.test', 'Bob') RETURNING id"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let alice_entry: Uuid = sqlx::query_scalar(
        r#"INSERT INTO diary_entries (user_id, entry_date, content_html, status) VALUES ($1, $2, '<p>Optimasi query laporan keuangan</p>', 'published') RETURNING id"#,
    )
    .bind(alice)
    .bind(date)
    .fetch_one(&pool)
    .await
    .unwrap();
    let bob_entry: Uuid = sqlx::query_scalar(
        r#"INSERT INTO diary_entries (user_id, entry_date, content_html, status) VALUES ($1, $2, '<p>Data rahasia billing Bob</p>', 'published') RETURNING id"#,
    )
    .bind(bob)
    .bind(date)
    .fetch_one(&pool)
    .await
    .unwrap();

    service
        .index_diary_embedding(
            alice_entry,
            alice,
            date,
            "Optimasi query laporan keuangan",
            "test-embed-v1",
            &[0.85, 0.15, 0.0],
        )
        .await
        .unwrap();
    service
        .index_diary_embedding(
            bob_entry,
            bob,
            date,
            "Data rahasia billing Bob",
            "test-embed-v1",
            &[1.0, 0.0, 0.0],
        )
        .await
        .unwrap();

    let hits = service
        .search_hybrid(&[alice], "pembayaran", &[1.0, 0.0, 0.0], 10)
        .await
        .unwrap();

    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].entry_id, alice_entry);
    assert_eq!(hits[0].owner_id, alice);
}
