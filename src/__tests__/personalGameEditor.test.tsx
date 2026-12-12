import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../i18n";
import { PersonalGameEditor } from "../components/PersonalGameEditor";

const mockInvoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args?: unknown) => mockInvoke(command, args),
}));

const first = { favorite: true, playStatus: "playing", tags: ["coop"], collections: [], notes: "first" };
const second = { favorite: false, playStatus: "completed", tags: [], collections: ["finished"], notes: "second" };

describe("personal game editor", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    void i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
  });

  it("loads on demand and saves personal data for all copies", async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === "reconcile_personal_game_group_cmd") {
        return [{ gameKey: "steam:42", data: null }];
      }
      if (command === "save_personal_game_group_cmd") return;
      throw new Error(`Unexpected command: ${command}`);
    });
    render(<PersonalGameEditor keys={["steam:42"]} />);
    expect(mockInvoke).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "My game" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: "Favorite" }));
    fireEvent.change(screen.getByLabelText("Notes"), { target: { value: "Hello" } });
    fireEvent.change(screen.getByLabelText("Custom title"), { target: { value: "My title" } });
    fireEvent.change(screen.getByLabelText("Custom description"), { target: { value: "My description" } });
    fireEvent.change(screen.getByLabelText("Platform label"), { target: { value: " PlayStation 2 " } });
    fireEvent.change(screen.getByLabelText("Edition"), { target: { value: " Deluxe " } });
    fireEvent.change(screen.getByLabelText("Personal rating"), { target: { value: "4" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith(
      "save_personal_game_group_cmd",
      expect.objectContaining({ data: expect.objectContaining({ favorite: true, notes: "Hello", titleOverride: "My title", descriptionOverride: "My description", platformLabel: "PlayStation 2", edition: "Deluxe", rating: 4 }) }),
    ));
    expect(await screen.findByText("Saved")).toBeInTheDocument();
  });

  it("requires a choice when copies conflict and shows save errors", async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === "reconcile_personal_game_group_cmd") {
        return [{ gameKey: "steam:42", data: first }, { gameKey: "gog:1", data: second }];
      }
      if (command === "save_personal_game_group_cmd") throw new Error("changed elsewhere");
      throw new Error(`Unexpected command: ${command}`);
    });
    render(<PersonalGameEditor keys={["steam:42", "gog:1"]} />);
    fireEvent.click(screen.getByRole("button", { name: "My game" }));
    expect(await screen.findByText("Notes: first")).toBeInTheDocument();
    expect(screen.getByText("Notes: second")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Save" })).not.toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: "Choose" })[0]);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("changed elsewhere");
  });

  it("previews a preserved version and applies it only after saving", async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === "reconcile_personal_game_group_cmd") return [{ gameKey: "steam:42", data: first }];
      if (command === "personal_game_history_cmd") return [{ id: 1, gameKey: "steam:42", savedAt: 100, data: second }];
      if (command === "save_personal_game_group_cmd") return;
      throw new Error(`Unexpected command: ${command}`);
    });
    render(<PersonalGameEditor keys={["steam:42"]} />);
    fireEvent.click(screen.getByRole("button", { name: "My game" }));
    fireEvent.click(await screen.findByRole("button", { name: "Previous versions" }));
    expect(await screen.findByText("Notes: second")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Choose" }));
    expect(screen.getByLabelText("Notes")).toHaveValue("second");
    expect(mockInvoke).not.toHaveBeenCalledWith("save_personal_game_group_cmd", expect.anything());
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("save_personal_game_group_cmd",
      expect.objectContaining({ data: second })));
  });

  it("uploads a custom image and saves the managed reference", async () => {
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === "reconcile_personal_game_group_cmd") return [{ gameKey: "steam:42", data: null }];
      if (command === "upload_personal_artwork_cmd") return "personal-artwork:managed.png";
      if (command === "read_local_image_data_url_cmd") return "data:image/png;base64,abc";
      if (command === "save_personal_game_group_cmd") return;
      throw new Error(`Unexpected command: ${command}`);
    });
    render(<PersonalGameEditor keys={["steam:42"]} />);
    fireEvent.click(screen.getByRole("button", { name: "My game" }));
    const picker = await screen.findByLabelText("Custom cover");
    fireEvent.change(picker, { target: { files: [new File(["image"], "cover.png", { type: "image/png" })] } });
    expect(await screen.findByRole("img", { name: "Custom cover" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("save_personal_game_group_cmd",
      expect.objectContaining({ data: expect.objectContaining({ coverOverride: "personal-artwork:managed.png" }) })));
  });
});
