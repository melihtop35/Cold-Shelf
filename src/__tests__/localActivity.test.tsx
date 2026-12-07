import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../i18n";
import { LocalActivity } from "../components/LocalActivity";
import { mockIpc } from "../test/ipcMocks";
import { compareLibraryItems, groupLocalActivity, nextLibrarySort } from "../utils/localActivity";

vi.mock("../hooks/useLocalActivity", () => ({
  useLocalActivity: () => ({
    snapshot: { games: { "steam:42": { elapsedMillis: 3660000, lastPlayed: 1700000000 } }, error: null },
    error: null,
  }),
}));

describe("local activity", () => {
  it("shows stored activity separately and leaves unknown games unknown", () => {
    const { rerender } = render(<LocalActivity gameKey="steam:42" installed={false} />);
    expect(screen.getByText("Local playtime")).toBeInTheDocument();
    expect(screen.getByText(/1h 1m/i)).toBeInTheDocument();
    rerender(<LocalActivity gameKey="gog:missing" installed={false} />);
    expect(screen.getByText("No local activity recorded")).toBeInTheDocument();
  });

  it("sorts known values before unknown and combines copies only for all stores", () => {
    const [first, second] = structuredClone(mockIpc.getGroupedLibrary());
    const copy = { ...first.primary, store: "gog" as const, storeAppId: "999" };
    first.copies = [first.primary, copy];
    const snapshot = { games: {
      [`${first.primary.store}:${first.primary.storeAppId}`]: { elapsedMillis: 2000, lastPlayed: 100 },
      "gog:999": { elapsedMillis: 3000, lastPlayed: 200 },
    }, error: null };
    expect(groupLocalActivity(first, first.primary, "all", snapshot)).toEqual({ elapsedMillis: 5000, lastPlayed: 200 });
    expect(groupLocalActivity(first, first.primary, first.primary.store, snapshot)?.elapsedMillis).toBe(2000);
    const a = { group: first, displayCopy: first.primary };
    const b = { group: second, displayCopy: second.primary };
    expect(compareLibraryItems(a, b, "playtime", "all", snapshot, "en")).toBeLessThan(0);
    expect(compareLibraryItems(b, a, "lastPlayed", "all", snapshot, "en")).toBeGreaterThan(0);
    expect(nextLibrarySort("size")).toBe("lastPlayed");
  });
});
