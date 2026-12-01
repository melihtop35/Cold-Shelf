import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { UpdateNotice } from "../components/UpdateNotice";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), check: vi.fn(), getVersion: vi.fn(), relaunch: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: mocks.getVersion }));
vi.mock("@tauri-apps/plugin-updater", () => ({ check: mocks.check }));
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: mocks.relaunch }));

describe("update notification", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
    mocks.invoke.mockResolvedValue("windows");
    mocks.check.mockReset();
    mocks.getVersion.mockResolvedValue("1.2.2");
    mocks.relaunch.mockResolvedValue(undefined);
  });
  afterEach(() => {
    cleanup();
    delete window.__TAURI_INTERNALS__;
    vi.unstubAllGlobals();
  });

  it("only installs a stable update after the user approves", async () => {
    const update = { version: "1.2.3", downloadAndInstall: vi.fn().mockResolvedValue(undefined), close: vi.fn().mockResolvedValue(undefined) };
    mocks.check.mockResolvedValue(update);
    render(<UpdateNotice />);
    const button = await screen.findByRole("button", { name: "Download and install update" });
    expect(update.downloadAndInstall).not.toHaveBeenCalled();
    fireEvent.click(button);
    await waitFor(() => expect(update.downloadAndInstall).toHaveBeenCalledOnce());
    await waitFor(() => expect(mocks.relaunch).toHaveBeenCalledOnce());
    expect(await screen.findByText(/Update installed/)).toBeInTheDocument();
  });

  it("rejects prereleases and releases their resources", async () => {
    const update = { version: "1.2.3-beta.1", close: vi.fn().mockResolvedValue(undefined) };
    mocks.check.mockResolvedValue(update);
    render(<UpdateNotice />);
    await waitFor(() => expect(update.close).toHaveBeenCalledOnce());
    expect(screen.queryByRole("button", { name: "Download and install update" })).not.toBeInTheDocument();
  });

  it("checks the stable feed and runs the approved APT update for Debian installs", async () => {
    mocks.invoke.mockImplementation((command: string) => Promise.resolve(
      command === "update_installation_kind" ? "deb" : "1.2.3",
    ));
    render(<UpdateNotice />);

    const button = await screen.findByRole("button", { name: "Download and install update" });
    expect(mocks.check).not.toHaveBeenCalled();
    expect(mocks.invoke).toHaveBeenCalledWith("latest_deb_update_version");
    fireEvent.click(button);
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("install_deb_apt_update"));
    await waitFor(() => expect(mocks.relaunch).toHaveBeenCalledOnce());
    expect(await screen.findByText(/Update installed/)).toBeInTheDocument();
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
