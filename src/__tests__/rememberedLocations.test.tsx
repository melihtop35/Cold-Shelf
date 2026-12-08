import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { RememberedArchiveLocations } from "../components/RememberedArchiveLocations";
import { forgetArchiveLocation, listRememberedArchiveLocations, rememberArchiveLocation } from "../types/ipc";

vi.mock("../types/ipc", () => ({
  forgetArchiveLocation: vi.fn(),
  listRememberedArchiveLocations: vi.fn(),
  rememberArchiveLocation: vi.fn(),
}));

describe("remembered archive locations", () => {
  beforeEach(async () => { vi.resetAllMocks(); await i18n.changeLanguage("en"); });

  it("remembers a found copy, shows disconnected locations, and forgets only the catalog entry", async () => {
    vi.mocked(rememberArchiveLocation).mockResolvedValue();
    vi.mocked(forgetArchiveLocation).mockResolvedValue();
    vi.mocked(listRememberedArchiveLocations)
      .mockResolvedValueOnce([
        { path: "copy", status: "matching", detail: null, lastVerifiedAt: null },
        { path: "offline", status: "unavailable", detail: "not mounted", lastVerifiedAt: null },
      ]).mockResolvedValueOnce([{ path: "copy", status: "matching", detail: null, lastVerifiedAt: null }]);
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
      { path: "changed", status: "changed", detail: "different archive", lastVerifiedAt: null },
    ]);
    render(<RememberedArchiveLocations path="original" archiveId="one" discovered={[]} disabled={false} onInspect={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Check remembered locations" }));
    expect(await screen.findByText(/Location or archive identity changed: different archive/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "changed" })).not.toBeInTheDocument();
  });
});
