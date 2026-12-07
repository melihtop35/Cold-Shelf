import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { SaveSelector, type SaveSelection } from "../components/archive-wizard/SaveSelector";
import { SaveRestore } from "../components/SaveRestore";
import { mockIpc } from "../test/ipcMocks";
import * as ipc from "../types/ipc";

vi.mock("../types/ipc", () => ({
  discoverSaveCandidates: vi.fn(),
  inspectArchiveExtraPaths: vi.fn(),
  pickArchiveExtraFiles: vi.fn(),
  pickArchiveExtraFolder: vi.fn(),
  listSaveSets: vi.fn(),
  pickArchiveOutputDir: vi.fn(),
  previewSaveRestore: vi.fn(),
  restoreSaveSet: vi.fn(),
}));

describe("save protection", () => {
  beforeEach(async () => { vi.resetAllMocks(); await i18n.changeLanguage("en"); });

  it("does not select discovered paths and requires an explicit selection confirmation", async () => {
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    const item = { path: "C:\\saves", fileName: "saves", sizeBytes: 12, isDir: true, fileCount: 1, category: "folder" };
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue([{ path: item.path, source: "steam_userdata_remote", confidence: "candidate" }]);
    vi.mocked(ipc.inspectArchiveExtraPaths).mockResolvedValue([item]);
    function Harness() {
      const [selection, setSelection] = useState<SaveSelection>({ items: [], confirmed: false });
      return <SaveSelector game={game} selection={selection} onChange={setSelection} disabled={false} />;
    }
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByText(`Save files: ${game.title}`));
    await user.click(screen.getByRole("button", { name: "Find local candidates" }));
    expect(await screen.findByText("C:\\saves")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add" }));
    const confirmation = await screen.findByRole("checkbox");
    expect(confirmation).not.toBeChecked();
    await user.click(confirmation);
    expect(confirmation).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("previews conflicts and restores only after explicit confirmation", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\old", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\new");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({ source: "C:\\old", target: "C:\\new", files: ["slot.sav"], conflicts: ["slot.sav"], token: "verified" });
    vi.mocked(ipc.restoreSaveSet).mockResolvedValue({ safetyDirectory: "C:\\new\\safety", restoredFiles: 1 });
    const user = userEvent.setup();
    render(<SaveRestore path={"C:\\archive"} disabled={false} />);
    await user.click(screen.getByRole("button", { name: "Inspect archived save sets" }));
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));
    await user.click(screen.getByRole("button", { name: "Verify and preview" }));
    expect(await screen.findByText("Existing files to replace: 1")).toBeInTheDocument();
    expect(ipc.restoreSaveSet).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Confirm save restore" }));
    expect(ipc.restoreSaveSet).toHaveBeenCalledWith("C:\\archive", 0, "C:\\new", "verified");
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("C:\\new\\safety"));
  });
});
