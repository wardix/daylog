import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SearchHistoryPage } from "../pages/SearchHistoryPage";

describe("Semantic Hybrid Search UI (Issue #25)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("switches to semantic hybrid endpoint when toggle is enabled", async () => {
    const fetchMock = vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(
        JSON.stringify({
          items: [
            {
              entry_id: "e-1",
              entry_date: "2026-12-19",
              snippet: "Perbaikan settlement invoice tertunda",
            },
          ],
        }),
        { status: 200 },
      ),
    );

    render(<SearchHistoryPage mode="search" />);

    fireEvent.click(screen.getByLabelText(/pencarian semantik/i));
    fireEvent.change(screen.getByLabelText(/kata kunci/i), {
      target: { value: "masalah pembayaran" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^cari$/i }));

    await waitFor(() => {
      expect(screen.getByText(/settlement invoice/i)).toBeInTheDocument();
    });

    const semCall = fetchMock.mock.calls.find(([url]) =>
      String(url).endsWith("/api/v1/search/semantic"),
    );
    expect(semCall).toBeTruthy();
  });
});
