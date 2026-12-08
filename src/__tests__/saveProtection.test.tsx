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
    expect(screen.getByText("No save locations selected")).toBeInTheDocument();
    await user.click(screen.getByText(`Save files: ${game.title}`));
    await user.click(screen.getByRole("button", { name: "Find local candidates" }));
    expect(await screen.findByText("C:\\saves")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add" }));
    expect(screen.getByText("1 selected location(s) not confirmed")).toBeInTheDocument();
    const confirmation = await screen.findByRole("checkbox");
    expect(confirmation).not.toBeChecked();
    await user.click(confirmation);
    expect(confirmation).toBeChecked();
    expect(screen.getByText("1 selected location(s) confirmed")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("previews conflicts and restores only after explicit confirmation", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\old", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\new");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({ source: "C:\\old", target: "C:\\new", files: ["slot.sav"], conflicts: ["slot.sav"], steamCloudPath: true, token: "verified" });
    vi.mocked(ipc.restoreSaveSet).mockResolvedValue({ safetyDirectory: "C:\\new\\safety", restoredFiles: 1 });
    const user = userEvent.setup();
    render(<SaveRestore path={"C:\\archive"} disabled={false} />);
    await user.click(screen.getByRole("button", { name: "Inspect archived save sets" }));
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));
    await user.click(screen.getByRole("button", { name: "Verify and preview" }));
    expect(await screen.findByText("Existing files to replace: 1")).toBeInTheDocument();
    expect(ipc.restoreSaveSet).not.toHaveBeenCalled();
    expect(screen.getByText(/Cloud synchronization status and cloud saves are not checked/)).toBeInTheDocument();
    expect(screen.getByText(/destination matches this game's Steam userdata remote folder layout/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: /I understand the cloud overwrite risk/ }));
    await user.click(screen.getByRole("button", { name: "Confirm save restore" }));
    expect(ipc.restoreSaveSet).toHaveBeenCalledWith("C:\\archive", 0, "C:\\new", "verified");
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("C:\\new\\safety"));
  });

  it("requires cloud-risk confirmation again for each preview", async () => {
    vi.mocked(ipc.listSaveSets).mockResolvedValue([{ source: "C:\\old", isDirectory: true, fileCount: 1 }]);
    vi.mocked(ipc.pickArchiveOutputDir).mockResolvedValue("C:\\new");
    vi.mocked(ipc.previewSaveRestore).mockResolvedValue({ source: "C:\\old", target: "C:\\new", files: ["slot.sav"], conflicts: [], steamCloudPath: false, token: "verified" });
    const user = userEvent.setup();
    render(<SaveRestore path="C:\\archive" disabled={false} />);
    await user.click(screen.getByRole("button", { name: "Inspect archived save sets" }));
    await user.click(await screen.findByRole("radio"));
    await user.click(screen.getByRole("button", { name: "Choose destination folder" }));
    await user.click(screen.getByRole("button", { name: "Verify and preview" }));
    expect(screen.queryByText(/destination matches this game's Steam userdata remote folder layout/)).not.toBeInTheDocument();
    await user.click(await screen.findByRole("checkbox"));
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await user.click(screen.getByRole("button", { name: "Verify and preview" }));
    expect(await screen.findByRole("checkbox")).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Confirm save restore" })).toBeDisabled();
  });

  it("labels installation-folder candidates as unverified without calling them Steam cache", async () => {
    const game = mockIpc.getUnifiedLibrary()[0].installedGame!;
    vi.mocked(ipc.discoverSaveCandidates).mockResolvedValue([{ path: "C:\\game\\Saves", source: "game_directory", confidence: "candidate" }]);
    const user = userEvent.setup();
    render(<SaveSelector game={game} selection={{ items: [], confirmed: false }} onChange={vi.fn()} disabled={false} />);
    await user.click(screen.getByText(`Save files: ${game.title}`));
    await user.click(screen.getByRole("button", { name: "Find local candidates" }));
    expect(await screen.findByText(/unverified candidates/)).toBeInTheDocument();
    expect(screen.queryByText(/Steam userdata remote cache/)).not.toBeInTheDocument();
  });
});
