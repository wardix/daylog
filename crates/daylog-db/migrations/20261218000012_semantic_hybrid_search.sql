-- Phase 3: Semantic Hybrid Search vector column (FR-SRCH-002, PRD Section 9.4)
-- Stores embedding vectors portably on diary_embedding_chunks so core diary writes
-- and CI databases work even when the pgvector extension is not installed.
-- In production with pgvector enabled, an optional HNSW index can be attached on a vector(N) column.

ALTER TABLE diary_embedding_chunks
    ADD COLUMN IF NOT EXISTS embedding_vector DOUBLE PRECISION[];

CREATE INDEX IF NOT EXISTS idx_diary_embedding_chunks_owner_only
    ON diary_embedding_chunks (owner_id);
