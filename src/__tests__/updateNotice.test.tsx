import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { UpdateNotice } from "../components/UpdateNotice";
import { UPDATE_CHECK_REQUEST_EVENT } from "../utils/updates";
import type { BetaUpdateCandidate } from "../types/ipc";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), check: vi.fn(), getVersion: vi.fn(), relaunch: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: mocks.getVersion }));
vi.mock("@tauri-apps/plugin-updater", () => ({ check: mocks.check }));
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: mocks.relaunch }));

describe("update notification", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
    mocks.invoke.mockReset();
    mocks.invoke.mockResolvedValue("windows");
    mocks.check.mockReset();
    mocks.check.mockResolvedValue(null);
    mocks.getVersion.mockReset();
    mocks.getVersion.mockResolvedValue("1.2.2");
    mocks.relaunch.mockReset();
    mocks.relaunch.mockResolvedValue(undefined);
  });
  afterEach(() => {
    cleanup();
    delete window.__TAURI_INTERNALS__;
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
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

  it("keeps background failures quiet and shows errors for manual checks", async () => {
    mocks.check.mockRejectedValue(new Error("network unavailable"));
    const warning = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const { unmount } = render(<UpdateNotice />);
    await waitFor(() => expect(warning).toHaveBeenCalledWith(
      "Background update check failed",
      expect.any(Error),
    ));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    window.dispatchEvent(new Event(UPDATE_CHECK_REQUEST_EVENT));
    expect(await screen.findByRole("alert")).toHaveTextContent("network unavailable");
    unmount();
    mocks.check.mockClear();
    mocks.invoke.mockClear();
    mocks.invoke.mockResolvedValue("unsupported");
    render(<UpdateNotice />);
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("update_installation_kind"));
    expect(mocks.check).not.toHaveBeenCalled();
  });

  it("reports when a manual update check finds no update", async () => {
    mocks.check.mockResolvedValue(null);
    render(<UpdateNotice />);
    await waitFor(() => expect(mocks.check).toHaveBeenCalledOnce());
    window.dispatchEvent(new Event(UPDATE_CHECK_REQUEST_EVENT));
    expect(await screen.findByText("ColdShelf is up to date.")).toBeInTheDocument();
  });

  it("installs a newer signed beta release when includeBetaUpdates is enabled", async () => {
    const manifestUrl =
      "https://github.com/melihtop35/Cold-Shelf/releases/download/v1.3.0-beta.2/latest.json";
    const candidate: BetaUpdateCandidate = {
      version: "1.3.0-beta.2",
      tag: "v1.3.0-beta.2",
      isPrerelease: true,
      signedInAppAvailable: true,
      manifestUrl,
      releaseUrl: "https://github.com/melihtop35/Cold-Shelf/releases/tag/v1.3.0-beta.2",
      assetDownloadUrl: null,
      publishedAt: "2026-12-30T00:00:00Z",
      releaseName: "ColdShelf v1.3.0-beta.2 (Beta)",
    };

    mocks.invoke.mockImplementation((command: string) => {
      if (command === "update_installation_kind") return Promise.resolve("windows");
      if (command === "check_beta_update_cmd") return Promise.resolve(candidate);
      if (command === "install_signed_beta_update_cmd") return Promise.resolve(undefined);
      return Promise.resolve(null);
    });

    render(<UpdateNotice includeBetaUpdates />);
    expect(await screen.findByText("ColdShelf 1.3.0-beta.2 (Beta) is available.")).toBeInTheDocument();
    expect(screen.getByText("Beta")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Download and install update" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("install_signed_beta_update_cmd", {
        manifestUrl,
      }),
    );
    await waitFor(() => expect(mocks.relaunch).toHaveBeenCalledOnce());
    expect(await screen.findByText(/Update installed/)).toBeInTheDocument();
  });

  it("opens GitHub Releases for unsigned beta releases without executing installers", async () => {
    const candidate: BetaUpdateCandidate = {
      version: "1.3.0-beta.4",
      tag: "v1.3.0-beta.4",
      isPrerelease: true,
      signedInAppAvailable: false,
      manifestUrl: null,
      releaseUrl: "https://github.com/melihtop35/Cold-Shelf/releases/tag/v1.3.0-beta.4",
      assetDownloadUrl:
        "https://github.com/melihtop35/Cold-Shelf/releases/download/v1.3.0-beta.4/ColdShelf_1.3.0_x64-setup.exe",
      publishedAt: "2026-12-30T00:00:00Z",
      releaseName: "ColdShelf v1.3.0-beta.4 (Beta)",
    };

    mocks.invoke.mockImplementation((command: string) => {
      if (command === "update_installation_kind") return Promise.resolve("windows");
      if (command === "check_beta_update_cmd") return Promise.resolve(candidate);
      if (command === "open_external_url_cmd") return Promise.resolve(undefined);
      return Promise.resolve(null);
    });

    render(<UpdateNotice includeBetaUpdates />);
    const button = await screen.findByRole("button", { name: "Open beta on GitHub" });
    expect(screen.getByText("Beta")).toBeInTheDocument();
    fireEvent.click(button);

    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("open_external_url_cmd", {
        url: candidate.releaseUrl,
      }),
    );
    expect(mocks.invoke).not.toHaveBeenCalledWith(
      "install_signed_beta_update_cmd",
      expect.anything(),
    );
    expect(mocks.relaunch).not.toHaveBeenCalled();
  });

  it("prefers stable over an older same-version beta and prefers a newer beta over older stable", async () => {
    const stableUpdate = {
      version: "1.3.0",
      downloadAndInstall: vi.fn().mockResolvedValue(undefined),
      close: vi.fn().mockResolvedValue(undefined),
    };
    const olderBeta: BetaUpdateCandidate = {
      version: "1.3.0-beta.5",
      tag: "v1.3.0-beta.5",
      isPrerelease: true,
      signedInAppAvailable: false,
      manifestUrl: null,
      releaseUrl: "https://github.com/melihtop35/Cold-Shelf/releases/tag/v1.3.0-beta.5",
      assetDownloadUrl: null,
      publishedAt: null,
      releaseName: null,
    };

    mocks.check.mockResolvedValue(stableUpdate);
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "update_installation_kind") return Promise.resolve("windows");
      if (command === "check_beta_update_cmd") return Promise.resolve(olderBeta);
      return Promise.resolve(null);
    });

    const { unmount } = render(<UpdateNotice includeBetaUpdates />);
    expect(await screen.findByText("ColdShelf 1.3.0 is available.")).toBeInTheDocument();
    expect(screen.queryByText("Beta")).not.toBeInTheDocument();
    unmount();

    const newerBeta: BetaUpdateCandidate = {
      ...olderBeta,
      version: "1.4.0-beta.1",
      tag: "v1.4.0-beta.1",
      releaseUrl: "https://github.com/melihtop35/Cold-Shelf/releases/tag/v1.4.0-beta.1",
    };
    stableUpdate.close.mockClear();
    mocks.invoke.mockImplementation((command: string) => {
      if (command === "update_installation_kind") return Promise.resolve("windows");
      if (command === "check_beta_update_cmd") return Promise.resolve(newerBeta);
      return Promise.resolve(null);
    });

    render(<UpdateNotice includeBetaUpdates />);
    expect(await screen.findByText("ColdShelf 1.4.0-beta.1 (Beta) is available.")).toBeInTheDocument();
    await waitFor(() => expect(stableUpdate.close).toHaveBeenCalled());
  });

  it("dismisses a beta banner when includeBetaUpdates is turned off", async () => {
    const candidate: BetaUpdateCandidate = {
      version: "1.3.0-beta.1",
      tag: "v1.3.0-beta.1",
      isPrerelease: true,
      signedInAppAvailable: false,
      manifestUrl: null,
      releaseUrl: "https://github.com/melihtop35/Cold-Shelf/releases/tag/v1.3.0-beta.1",
      assetDownloadUrl: null,
      publishedAt: null,
      releaseName: null,
    };

    mocks.invoke.mockImplementation((command: string) => {
      if (command === "update_installation_kind") return Promise.resolve("windows");
      if (command === "check_beta_update_cmd") return Promise.resolve(candidate);
      return Promise.resolve(null);
    });

    const { rerender } = render(<UpdateNotice includeBetaUpdates />);
    expect(await screen.findByText("ColdShelf 1.3.0-beta.1 (Beta) is available.")).toBeInTheDocument();

    rerender(<UpdateNotice includeBetaUpdates={false} />);
    await waitFor(() =>
      expect(screen.queryByText("ColdShelf 1.3.0-beta.1 (Beta) is available.")).not.toBeInTheDocument(),
    );
  });
});
