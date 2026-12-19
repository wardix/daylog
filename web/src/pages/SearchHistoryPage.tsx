import { useState, type FormEvent } from "react";
import { EmptyState } from "../components/StateViews";

interface SearchHit {
  entry_id: string;
  entry_date: string;
  snippet: string;
}

interface AiFact {
  source_id: string;
  entry_date: string;
  owner_name: string;
  excerpt: string;
}

interface AiCitation {
  source_id: string;
  entry_date: string;
  owner_name: string;
}

interface AiQaResult {
  label: string;
  facts: AiFact[];
  interpretation: string;
  citations: AiCitation[];
}

export function SearchHistoryPage({ mode }: { mode: "search" | "history" }) {
  const [activeTab, setActiveTab] = useState<"keyword" | "ai_qa">("keyword");
  const [query, setQuery] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [results, setResults] = useState<SearchHit[]>([]);
  const [useSemantic, setUseSemantic] = useState(false);

  const [question, setQuestion] = useState("");
  const [qaResult, setQaResult] = useState<AiQaResult | null>(null);
  const [qaError, setQaError] = useState<string | null>(null);

  async function handleSearch(e: FormEvent) {
    e.preventDefault();
    if (useSemantic) {
      const res = await fetch("/api/v1/search/semantic", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify({ query, limit: 20 }),
      });
      if (res.ok) {
        const data = (await res.json()) as { items?: SearchHit[] };
        setResults(data.items ?? []);
      }
      return;
    }
    const params = new URLSearchParams();
    if (query) params.set("q", query);
    if (from) params.set("from", from);
    if (to) params.set("to", to);
    const res = await fetch(`/api/v1/search?${params.toString()}`, { credentials: "include" });
    if (res.ok) {
      const data = (await res.json()) as { items?: SearchHit[] };
      setResults(data.items ?? []);
    }
  }

  async function handleAskAi(e: FormEvent) {
    e.preventDefault();
    setQaError(null);
    const today = new Date().toISOString().slice(0, 10);
    const res = await fetch("/api/v1/ai/qa", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        question,
        from: from || today,
        to: to || today,
      }),
    });
    if (!res.ok) {
      setQaError("Layanan AI Q&A sedang tidak tersedia.");
      return;
    }
    setQaResult((await res.json()) as AiQaResult);
  }

  const title = mode === "history" ? "Riwayat Saya" : "Pencarian";

  return (
    <section className="page-container">
      <h1>{title}</h1>

      {mode === "search" && (
        <div role="tablist" aria-label="Mode Pencarian" className="action-row">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "keyword"}
            className={activeTab === "keyword" ? "btn-primary" : "btn-secondary"}
            onClick={() => setActiveTab("keyword")}
          >
            Kata Kunci
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "ai_qa"}
            className={activeTab === "ai_qa" ? "btn-primary" : "btn-secondary"}
            onClick={() => setActiveTab("ai_qa")}
          >
            AI Q&amp;A
          </button>
        </div>
      )}

      {mode === "history" || activeTab === "keyword" ? (
        <>
          <form onSubmit={handleSearch} className="action-row">
            <input
              aria-label="Kata kunci"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Cari catatan..."
            />
            <input
              aria-label="Dari tanggal"
              type="date"
              value={from}
              onChange={(e) => setFrom(e.target.value)}
            />
            <input
              aria-label="Sampai tanggal"
              type="date"
              value={to}
              onChange={(e) => setTo(e.target.value)}
            />
            <label>
              <input
                type="checkbox"
                checked={useSemantic}
                onChange={(e) => setUseSemantic(e.target.checked)}
              />{" "}
              Pencarian Semantik (Hybrid)
            </label>
            <button type="submit" className="btn-primary">
              Cari
            </button>
          </form>

          {results.length === 0 ? (
            <EmptyState
              title="Belum ada hasil"
              description={
                mode === "history"
                  ? "Riwayat harian dan mingguan pribadi Anda akan tampil di sini."
                  : "Gunakan filter kata kunci atau tanggal untuk menelusuri Daylog sesuai hak akses Anda."
              }
            />
          ) : (
            <ul>
              {results.map((hit) => (
                <li key={hit.entry_id}>
                  <strong>{hit.entry_date}</strong>: {hit.snippet}
                </li>
              ))}
            </ul>
          )}
        </>
      ) : (
        <div>
          <form onSubmit={handleAskAi} className="action-row">
            <input
              aria-label="Pertanyaan bahasa alami"
              value={question}
              onChange={(e) => setQuestion(e.target.value)}
              placeholder="Misal: Apa blocker utama minggu ini?"
            />
            <button type="submit" className="btn-primary">
              Tanya AI
            </button>
          </form>

          {qaError && (
            <div role="alert" className="state-box state-error">
              {qaError}
            </div>
          )}

          {qaResult && (
            <div className="ai-qa-result">
              <div className="state-box state-success">
                <h2>Fakta dari Entri Sumber</h2>
                <ul>
                  {qaResult.facts.map((fact) => (
                    <li key={fact.source_id}>
                      <strong>
                        {fact.entry_date} — {fact.owner_name}
                      </strong>
                      : {fact.excerpt}
                    </li>
                  ))}
                </ul>
              </div>

              <div className="ai-preview-box">
                <span className="ai-badge">{qaResult.label}</span>
                <h2>Interpretasi AI</h2>
                <p>{qaResult.interpretation}</p>
                <h3>Sitasi Sumber</h3>
                <ul>
                  {qaResult.citations.map((cit) => (
                    <li key={cit.source_id}>
                      {cit.entry_date} — {cit.owner_name} ({cit.source_id})
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
