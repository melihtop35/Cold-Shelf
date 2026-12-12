import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { RememberedArchiveLocations } from "../components/RememberedArchiveLocations";
import {
  forgetArchiveLocation,
  listRememberedArchiveLocations,
  rememberArchiveLocation,
  type RememberedArchiveLocation,
} from "../types/ipc";

vi.mock("../types/ipc", () => ({
  forgetArchiveLocation: vi.fn(),
  listRememberedArchiveLocations: vi.fn(),
  rememberArchiveLocation: vi.fn(),
}));

function makeLocation(
  path: string,
  status: RememberedArchiveLocation["status"],
  overrides: Partial<RememberedArchiveLocation> = {},
): RememberedArchiveLocation {
  return {
    path,
    status,
    detail: null,
    lastVerifiedAt: null,
    verificationStatus: "never_verified",
    location: {
      storageKind: status === "unavailable" ? "unavailable" : "local_fixed_folder",
      volumeMount: status === "unavailable" ? null : "C:\\",
      volumeLabel: status === "unavailable" ? null : "Local",
      syncProvider: null,
      isNetworkPath: false,
      remoteVerified: false,
    },
    ...overrides,
  };
}

describe("remembered archive locations", () => {
  beforeEach(async () => { vi.resetAllMocks(); await i18n.changeLanguage("en"); });

  it("remembers a found copy, shows disconnected locations, and forgets only the catalog entry", async () => {
    vi.mocked(rememberArchiveLocation).mockResolvedValue();
    vi.mocked(forgetArchiveLocation).mockResolvedValue();
    vi.mocked(listRememberedArchiveLocations)
      .mockResolvedValueOnce([
        makeLocation("copy", "matching"),
        makeLocation("offline", "unavailable", { detail: "not mounted" }),
      ])
      .mockResolvedValueOnce([makeLocation("copy", "matching")]);
    const inspect = vi.fn();
    render(<RememberedArchiveLocations path="original" archiveId="one" discovered={["copy"]} disabled={false} onInspect={inspect} />);
    expect(listRememberedArchiveLocations).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Remember found location: copy" }));
    expect(await screen.findByText(/Location could not be checked: not mounted/)).toBeInTheDocument();
    expect(rememberArchiveLocation).toHaveBeenCalledWith("copy", "one");
    fireEvent.click(screen.getByRole("button", { name: "copy" }));
    expect(inspect).toHaveBeenCalledWith("copy");
    fireEvent.click(screen.getAllByRole("button", { name: "Forget location (keep files)" })[1]);
    await waitFor(() => expect(forgetArchiveLocation).toHaveBeenCalledWith("offline", "one"));
    await waitFor(() => expect(screen.queryByText("offline")).not.toBeInTheDocument());
  });

  it("shows a replaced archive as changed without offering to inspect it", async () => {
    vi.mocked(listRememberedArchiveLocations).mockResolvedValue([
      makeLocation("changed", "changed", { detail: "different archive" }),
    ]);
    render(<RememberedArchiveLocations path="original" archiveId="one" discovered={[]} disabled={false} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Check remembered locations" }));
    expect(await screen.findByText(/Location or archive identity changed: different archive/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "changed" })).not.toBeInTheDocument();
  });

  it("highlights stale disconnected locations and local sync-folder remote boundaries", async () => {
    vi.mocked(listRememberedArchiveLocations).mockResolvedValue([
      makeLocation("D:\\Nextcloud\\ColdShelf\\game", "matching", {
        verificationStatus: "stale_historical",
        lastVerifiedAt: "2025-01-01T00:00:00Z",
        location: {
          storageKind: "local_sync_folder",
          volumeMount: "D:\\",
          volumeLabel: "Data",
          syncProvider: "Nextcloud / ownCloud",
          isNetworkPath: false,
          remoteVerified: false,
        },
      }),
      makeLocation("E:\\ColdShelf\\game", "unavailable", {
        detail: "drive disconnected",
        verificationStatus: "stale_historical",
        lastVerifiedAt: "2025-01-01T00:00:00Z",
      }),
    ]);
    render(<RememberedArchiveLocations path="original" archiveId="one" discovered={[]} disabled={false} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Check remembered locations" }));
    expect(await screen.findByText(/Attention: 1 unavailable, 0 changed, 2 stale/)).toBeInTheDocument();
    expect(screen.getByText("Nextcloud / ownCloud")).toBeInTheDocument();
    expect(screen.getByText(/Local sync folder only — external sync client status and remote copies are not verified/)).toBeInTheDocument();
    expect(screen.getAllByText("Stale verification (>90d)")).toHaveLength(2);
  });
});
