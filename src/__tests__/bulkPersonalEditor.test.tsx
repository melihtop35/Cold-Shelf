import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { BulkPersonalEditor } from "../components/library/BulkPersonalEditor";
import { mockIpc } from "../test/ipcMocks";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (command: string, args: unknown) => invoke(command, args) }));

describe("bulk personal editor", () => {
  beforeEach(async () => {
    invoke.mockReset();
    window.__TAURI_INTERNALS__ = {};
    await i18n.changeLanguage("en");
  });
  afterEach(() => { delete window.__TAURI_INTERNALS__; });

  it("previews only the selected fields before applying and reports changed copies", async () => {
    const groups = mockIpc.getGroupedLibrary().slice(0, 2);
    const onSaved = vi.fn();
    const onClose = vi.fn();
    const changed = [{ gameKey: `${groups[0].copies[0].store}:${groups[0].copies[0].storeAppId}`, data: {
      favorite: true, playStatus: "playing", tags: ["coop"], collections: [], notes: "kept",
    } }];
    invoke.mockResolvedValue(changed);
    render(<BulkPersonalEditor groups={groups} onSaved={onSaved} onClose={onClose} />);
    fireEvent.click(screen.getByRole("checkbox", { name: groups[0].primary.title }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Favorite" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Tags (comma separated)" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Tags (comma separated)" }), { target: { value: "coop, coop" } });
    fireEvent.click(screen.getByRole("checkbox", { name: "Edition" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Edition" }), { target: { value: " Deluxe " } });
    fireEvent.click(screen.getByRole("checkbox", { name: "Personal rating" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    expect(screen.getByText(/changes will replace/)).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Confirm changes" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith(
      "patch_personal_game_groups_cmd",
      expect.objectContaining({ patch: { favorite: true, tags: ["coop"], edition: "Deluxe", rating: 0 } }),
    ));
    expect(onSaved).toHaveBeenCalledWith(changed);
    expect(onClose).toHaveBeenCalled();
  });

  it("keeps the preview open and shows an error when the data changed", async () => {
    const groups = mockIpc.getGroupedLibrary().slice(0, 1);
    invoke.mockRejectedValue(new Error("changed elsewhere"));
    render(<BulkPersonalEditor groups={groups} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("checkbox", { name: groups[0].primary.title }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Favorite" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm changes" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("changed elsewhere");
    expect(screen.getByRole("button", { name: "Back" })).toBeInTheDocument();
  });

  it("edits tag values through the console keyboard without closing the editor", async () => {
    const groups = mockIpc.getGroupedLibrary().slice(0, 1);
    const onClose = vi.fn();
    render(<BulkPersonalEditor groups={groups} onClose={onClose}
      consoleKeyboard={{ glyphStyle: "auto", controllerFamily: "xbox" }} />);
    fireEvent.click(screen.getByRole("checkbox", { name: groups[0].primary.title }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Tags (comma separated)" }));
    fireEvent.click(screen.getByRole("button", { name: "Tags (comma separated)" }));
    expect(await screen.findByRole("dialog", { name: "Tags (comma separated)" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "C" });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Preview changes" }));
    expect(screen.getByText("C")).toBeInTheDocument();
  });
});
