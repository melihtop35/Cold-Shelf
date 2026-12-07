import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { LocalActivity } from "../components/LocalActivity";
import { AutostartSettings } from "../components/settings/AutostartSettings";

const ipc = vi.hoisted(() => ({
  getActivityExecutable: vi.fn(),
  pickActivityExecutable: vi.fn(),
  clearActivityExecutable: vi.fn(),
  getAutostart: vi.fn(),
  setAutostart: vi.fn(),
}));
vi.mock("../types/ipc", () => ipc);
vi.mock("../hooks/useLocalActivity", () => ({
  useLocalActivity: () => ({ snapshot: { games: {}, error: null }, error: null }),
}));

describe("local activity setup", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    vi.resetAllMocks();
    ipc.getActivityExecutable.mockResolvedValue([null, null]);
    ipc.getAutostart.mockResolvedValue(false);
  });
  afterEach(cleanup);

  it("selects and clears an executable for the selected copy and reports failures", async () => {
    const user = userEvent.setup();
    ipc.pickActivityExecutable.mockResolvedValueOnce("bin/game.exe").mockRejectedValueOnce("Client is not allowed");
    ipc.clearActivityExecutable.mockResolvedValue(undefined);
    const { rerender } = render(<LocalActivity key="steam:1" gameKey="steam:1" installed />);
    const choose = await screen.findByRole("button", { name: "Choose game executable" });
    await waitFor(() => expect(choose).toBeEnabled());
    await user.click(choose);
    expect(await screen.findByText("Selected executable: bin/game.exe")).toBeInTheDocument();
    expect(ipc.pickActivityExecutable).toHaveBeenCalledWith("steam:1");
    await user.click(choose);
    expect(await screen.findByRole("alert")).toHaveTextContent("Client is not allowed");
    await user.click(screen.getByRole("button", { name: "Use automatic detection" }));
    expect(ipc.clearActivityExecutable).toHaveBeenCalledWith("steam:1");
    expect(screen.queryByText("Selected executable: bin/game.exe")).not.toBeInTheDocument();
    rerender(<LocalActivity key="epic:2" gameKey="epic:2" installed />);
    await waitFor(() => expect(ipc.getActivityExecutable).toHaveBeenLastCalledWith("epic:2"));
  });

  it("shows a missing selected executable until it is replaced or reset", async () => {
    const user = userEvent.setup();
    ipc.getActivityExecutable.mockResolvedValue(["old/game.exe", "Cannot access the selected executable"]);
    ipc.pickActivityExecutable.mockResolvedValueOnce(null).mockResolvedValueOnce("new/game.exe");
    render(<LocalActivity gameKey="steam:1" installed />);
    expect(await screen.findByText("Selected executable: old/game.exe")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Cannot access the selected executable");
    const choose = screen.getByRole("button", { name: "Choose game executable" });
    await user.click(choose);
    expect(screen.getByRole("alert")).toHaveTextContent("Cannot access the selected executable");
    await user.click(choose);
    expect(await screen.findByText("Selected executable: new/game.exe")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("keeps the previous autostart state on error and enables only after success", async () => {
    const user = userEvent.setup();
    ipc.setAutostart.mockRejectedValueOnce("Registry denied").mockResolvedValueOnce(true);
    render(<AutostartSettings />);
    const toggle = screen.getByRole("switch", { name: "Start with the computer" });
    await waitFor(() => expect(toggle).toBeEnabled());
    await user.click(toggle);
    expect(await screen.findByRole("alert")).toHaveTextContent("Registry denied");
    expect(toggle).not.toBeChecked();
    await user.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    expect(ipc.setAutostart).toHaveBeenCalledWith(true);
  });
});
