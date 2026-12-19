use std::collections::HashSet;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum SemanticSearchError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl IntoResponse for SemanticSearchError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::InvalidInput(_) => StatusCode::BAD_REQUEST,
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            status,
            Json(serde_json::json!({ "error": self.to_string() })),
        )
            .into_response()
    }
}

/// Async embedding pipeline job payload suitable for `apalis` workers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbedDiaryJob {
    pub diary_entry_id: Uuid,
    pub owner_id: Uuid,
    pub entry_date: NaiveDate,
    pub chunk_text: String,
    pub model_name: String,
}

/// Candidate chunk loaded strictly AFTER pre-retrieval RBAC filtering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticCandidate {
    pub entry_id: Uuid,
    pub owner_id: Uuid,
    pub entry_date: NaiveDate,
    pub chunk_text: String,
    pub embedding: Vec<f32>,
}

/// Ranked hybrid search result combining full-text lexical match and vector similarity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HybridSearchHit {
    pub entry_id: Uuid,
    pub owner_id: Uuid,
    pub entry_date: NaiveDate,
    pub snippet: String,
    pub vector_score: f32,
    pub lexical_score: f32,
    pub hybrid_score: f32,
}

/// Computes cosine similarity in `[0.0, 1.0]` range (clamped for non-negative ranking).
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0_f32;
    let mut norm_a = 0.0_f32;
    let mut norm_b = 0.0_f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 {
        0.0
    } else {
        (dot / denom).clamp(-1.0, 1.0)
    }
}

fn lexical_overlap_score(text: &str, query_text: &str) -> f32 {
    let q_lower = query_text.trim().to_lowercase();
    if q_lower.is_empty() {
        return 0.0;
    }
    let terms: Vec<&str> = q_lower.split_whitespace().collect();
    if terms.is_empty() {
        return 0.0;
    }
    let t_lower = text.to_lowercase();
    let matched = terms.iter().filter(|term| t_lower.contains(**term)).count();
    matched as f32 / terms.len() as f32
}

/// Enforces **strict pre-retrieval RBAC filtering** before any vector distance calculation.
pub fn rank_hybrid_with_rbac(
    allowed_owner_ids: &[Uuid],
    candidates: &[SemanticCandidate],
    query_embedding: &[f32],
    query_text: &str,
    top_k: usize,
) -> Vec<HybridSearchHit> {
    let allowed: HashSet<Uuid> = allowed_owner_ids.iter().copied().collect();
    let alpha = 0.7_f32;

    // Pre-retrieval RBAC filter: unauthorized candidates never reach distance calculation
    let mut hits: Vec<HybridSearchHit> = candidates
        .iter()
        .filter(|c| allowed.contains(&c.owner_id))
        .map(|c| {
            let vector_score = cosine_similarity(query_embedding, &c.embedding).max(0.0);
            let lexical_score = lexical_overlap_score(&c.chunk_text, query_text);
            let hybrid_score = alpha * vector_score + (1.0 - alpha) * lexical_score;
            HybridSearchHit {
                entry_id: c.entry_id,
                owner_id: c.owner_id,
                entry_date: c.entry_date,
                snippet: c.chunk_text.clone(),
                vector_score,
                lexical_score,
                hybrid_score,
            }
        })
        .collect();

    hits.sort_by(|a, b| b.hybrid_score.total_cmp(&a.hybrid_score));
    hits.truncate(top_k);
    hits
}

#[derive(Clone)]
pub struct SemanticSearchService {
    pool: PgPool,
}

impl SemanticSearchService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn index_diary_embedding(
        &self,
        entry_id: Uuid,
        owner_id: Uuid,
        entry_date: NaiveDate,
        chunk_text: &str,
        model_name: &str,
        embedding: &[f32],
    ) -> Result<Uuid, SemanticSearchError> {
        let id = Uuid::new_v4();
        let vec_f64: Vec<f64> = embedding.iter().map(|v| *v as f64).collect();
        sqlx::query(
            r#"
            INSERT INTO diary_embedding_chunks (
                id, diary_entry_id, owner_id, entry_date, chunk_text, model_name, embedding_vector
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(id)
        .bind(entry_id)
        .bind(owner_id)
        .bind(entry_date)
        .bind(chunk_text)
        .bind(model_name)
        .bind(vec_f64)
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Executes SQL **pre-retrieval RBAC filtering** (`WHERE owner_id = ANY($1)`)
    /// before computing hybrid cosine + lexical ranking.
    pub async fn search_hybrid(
        &self,
        allowed_owner_ids: &[Uuid],
        query_text: &str,
        query_embedding: &[f32],
        limit: usize,
    ) -> Result<Vec<HybridSearchHit>, SemanticSearchError> {
        if allowed_owner_ids.is_empty() {
            return Ok(Vec::new());
        }

        let rows = sqlx::query(
            r#"
            SELECT diary_entry_id, owner_id, entry_date, chunk_text, embedding_vector
            FROM diary_embedding_chunks
            WHERE owner_id = ANY($1)
              AND embedding_vector IS NOT NULL
            ORDER BY entry_date DESC
            LIMIT 500
            "#,
        )
        .bind(allowed_owner_ids)
        .fetch_all(&self.pool)
        .await?;

        let candidates: Vec<SemanticCandidate> = rows
            .into_iter()
            .map(|r| {
                let raw_vec: Vec<f64> = r.get("embedding_vector");
                SemanticCandidate {
                    entry_id: r.get("diary_entry_id"),
                    owner_id: r.get("owner_id"),
                    entry_date: r.get("entry_date"),
                    chunk_text: r.get("chunk_text"),
                    embedding: raw_vec.into_iter().map(|v| v as f32).collect(),
                }
            })
            .collect();

        Ok(rank_hybrid_with_rbac(
            allowed_owner_ids,
            &candidates,
            query_embedding,
            query_text,
            limit,
        ))
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, SemanticSearchError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(SemanticSearchError::Unauthorized)
}

#[derive(Debug, Deserialize)]
struct SemanticQueryRequest {
    query: String,
    #[serde(default)]
    query_embedding: Vec<f32>,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    20
}

#[derive(Debug, Deserialize)]
struct IndexRequest {
    diary_entry_id: Uuid,
    entry_date: NaiveDate,
    chunk_text: String,
    model_name: String,
    embedding: Vec<f32>,
}

async fn semantic_query_handler(
    State(service): State<SemanticSearchService>,
    headers: HeaderMap,
    Json(req): Json<SemanticQueryRequest>,
) -> Result<Json<serde_json::Value>, SemanticSearchError> {
    let actor_id = extract_actor_id(&headers)?;
    let items = service
        .search_hybrid(
            &[actor_id],
            &req.query,
            &req.query_embedding,
            req.limit.min(50),
        )
        .await?;
    Ok(Json(serde_json::json!({ "items": items })))
}

async fn index_handler(
    State(service): State<SemanticSearchService>,
    headers: HeaderMap,
    Json(req): Json<IndexRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), SemanticSearchError> {
    let actor_id = extract_actor_id(&headers)?;
    let id = service
        .index_diary_embedding(
            req.diary_entry_id,
            actor_id,
            req.entry_date,
            &req.chunk_text,
            &req.model_name,
            &req.embedding,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": id }))))
}

pub fn semantic_search_router(service: SemanticSearchService) -> Router {
    Router::new()
        .route("/api/v1/search/semantic", post(semantic_query_handler))
        .route("/api/v1/search/semantic/index", post(index_handler))
        .with_state(service)
}
