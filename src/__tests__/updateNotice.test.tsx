import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { UpdateNotice } from "../components/UpdateNotice";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), check: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/plugin-updater", () => ({ check: mocks.check }));

describe("update notification", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
    mocks.invoke.mockResolvedValue("windows");
    mocks.check.mockReset();
  });
  afterEach(() => {
    cleanup();
    delete window.__TAURI_INTERNALS__;
  });

  it("only installs a stable update after the user approves", async () => {
    const update = { version: "1.2.3", downloadAndInstall: vi.fn().mockResolvedValue(undefined), close: vi.fn().mockResolvedValue(undefined) };
    mocks.check.mockResolvedValue(update);
    render(<UpdateNotice />);
    const button = await screen.findByRole("button", { name: "Download and install update" });
    expect(update.downloadAndInstall).not.toHaveBeenCalled();
    fireEvent.click(button);
    await waitFor(() => expect(update.downloadAndInstall).toHaveBeenCalledOnce());
    expect(await screen.findByText(/Update installed/)).toBeInTheDocument();
  });

  it("rejects prereleases and releases their resources", async () => {
    const update = { version: "1.2.3-beta.1", close: vi.fn().mockResolvedValue(undefined) };
    mocks.check.mockResolvedValue(update);
    render(<UpdateNotice />);
    await waitFor(() => expect(update.close).toHaveBeenCalledOnce());
    expect(screen.queryByRole("button", { name: "Download and install update" })).not.toBeInTheDocument();
  });

  it("shows check failures and skips unsupported installations", async () => {
    mocks.check.mockRejectedValue(new Error("network unavailable"));
    const { unmount } = render(<UpdateNotice />);
    expect(await screen.findByRole("alert")).toHaveTextContent("network unavailable");
    unmount();
    mocks.check.mockClear();
    mocks.invoke.mockClear();
    mocks.invoke.mockResolvedValue("unsupported");
    render(<UpdateNotice />);
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("update_installation_kind"));
    expect(mocks.check).not.toHaveBeenCalled();
  });
});
