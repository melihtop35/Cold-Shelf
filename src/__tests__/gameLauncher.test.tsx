import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { GameDetailModal } from "../components/GameDetailModal";
import type { GroupedGameEntry, UnifiedGameEntry } from "../types/ipc";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
}));

function entry(store: UnifiedGameEntry["store"], installed: boolean, id: string): UnifiedGameEntry {
  return {
    title: "Test game",
    store,
    storeAppId: id,
    buildVersion: "1",
    installPath: null,
    installDirName: null,
    executableRelPath: null,
    sizeBytes: 0,
    platform: "windows",
    status: { installed, archivedOnShelf: false, ownedCloudOnly: !installed },
    shelfArchives: [],
    installedGame: null,
    metadata: null,
  };
}

function group(...copies: UnifiedGameEntry[]): GroupedGameEntry {
  return {
    groupId: "test",
    primary: copies[0],
    copies,
    storeBadges: [],
    hasInstalledCopy: copies.some((copy) => copy.status.installed),
    hasArchivedCopy: false,
  };
}

function show(copies: UnifiedGameEntry[], platform: "windows" | "linux" = "windows") {
  return render(
    <GameDetailModal
      group={group(...copies)}
      platform={platform}
      onClose={() => {}}
      onArchiveGame={() => {}}
      onRestoreArchivePath={() => {}}
      onPrintBoxArt={() => {}}
      onFixMatch={() => {}}
    />,
  );
}

describe("Windows store handoff", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
    invoke.mockReset().mockResolvedValue("requested");
  });

  afterEach(() => {
    cleanup();
    delete window.__TAURI_INTERNALS__;
  });

  it("shows archived extras from another copy, including notes and preview errors", async () => {
    const installed = entry("manual", true, "installed");
    const archived = entry("manual", false, "archived");
    archived.status.archivedOnShelf = true;
    archived.shelfArchives = [{
      archiveId: "archive", store: "manual", storeAppId: "archived", title: "Test game",
      buildVersion: "1", mediaLabel: "USB", shelfId: null, volumeCount: 1,
      originalSizeBytes: 1, compressedSizeBytes: 1, archivePath: "F:\\archive",
      archivedAt: "2026-01-01",
    }];
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "list_archive_extras_cmd") return [{
        relativePath: ".coldshelf/extras/config.ini", fileName: "config.ini",
        sizeBytes: 3, mimeType: "text/plain", blake3: "", note: "Game settings",
      }];
      if (cmd === "read_archive_extra_preview_cmd") throw new Error("Media unavailable");
      return "requested";
    });
    const user = userEvent.setup();
    show([installed, archived]);
    await user.click(screen.getByRole("button", { name: "Browse archived extras" }));
    expect(await screen.findByText("config.ini")).toBeInTheDocument();
    expect(screen.getByText(/Game settings/)).toBeInTheDocument();
    expect(await screen.findByRole("alert")).toHaveTextContent("Media unavailable");
    expect(invoke).toHaveBeenCalledWith("list_archive_extras_cmd", { volumeOnePath: "F:\\archive" });
  });

  it("reports unavailable archive media", async () => {
    const archived = entry("manual", false, "archive");
    archived.shelfArchives = [{
      archiveId: "archive", store: "manual", storeAppId: "archive", title: "Test game",
      buildVersion: "1", mediaLabel: "USB", shelfId: null, volumeCount: 1,
      originalSizeBytes: 1, compressedSizeBytes: 1, archivePath: "F:\\archive",
      archivedAt: "2026-01-01",
    }];
    invoke.mockRejectedValueOnce("Drive missing");
    show([archived]);
    await userEvent.setup().click(screen.getByRole("button", { name: "Browse archived extras" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Drive missing");
  });

  it("previews archived images and PDFs", async () => {
    const archived = entry("manual", false, "archive");
    archived.shelfArchives = [{
      archiveId: "archive", store: "manual", storeAppId: "archive", title: "Test game",
      buildVersion: "1", mediaLabel: "USB", shelfId: null, volumeCount: 1,
      originalSizeBytes: 1, compressedSizeBytes: 1, archivePath: "F:\\archive",
      archivedAt: "2026-01-01",
    }];
    invoke.mockImplementation(async (cmd: string, args: { relativePath?: string }) => {
      if (cmd === "list_archive_extras_cmd") return [
        { relativePath: ".coldshelf/extras/map.png", fileName: "map.png", sizeBytes: 1, mimeType: "image/png", blake3: "" },
        { relativePath: ".coldshelf/extras/map.pdf", fileName: "map.pdf", sizeBytes: 1, mimeType: "application/pdf", blake3: "" },
      ];
      if (cmd === "read_archive_extra_preview_cmd") {
        const pdf = args.relativePath?.endsWith(".pdf");
        return { relativePath: args.relativePath, sizeBytes: 1, mimeType: pdf ? "application/pdf" : "image/png", dataUrl: pdf ? "data:application/pdf;base64,AA==" : "data:image/png;base64,AA==", textContent: null };
      }
      return "requested";
    });
    const user = userEvent.setup();
    show([archived]);
    await user.click(screen.getByRole("button", { name: "Browse archived extras" }));
    expect(await screen.findByRole("img", { name: "map.png" })).toHaveAttribute("src", "data:image/png;base64,AA==");
    await user.click(screen.getByRole("button", { name: /next extra/i }));
    expect(await screen.findByTitle("map.pdf")).toHaveAttribute("src", "data:application/pdf;base64,AA==");
  });

  it("requests Steam installation and then opens the selected store copy", async () => {
    const user = userEvent.setup();
    show([entry("steam", false, "620"), entry("epic", true, "epic-id")]);
    const dialog = screen.getByRole("dialog");
    expect(dialog.querySelector('[data-store-theme="steam"]')).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Install with Steam" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "steam", appId: "620", installed: false, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent("does not confirm");
    await user.click(screen.getByRole("tab", { name: /Epic Games/i }));
    expect(dialog.querySelector('[data-store-theme="epic"]')).not.toBeNull();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Play with Epic Games" }));
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "epic", appId: "epic-id", installed: true, installPath: null, executableRelPath: null,
    });
  });

  it("reports failed handoffs without claiming success", async () => {
    invoke.mockRejectedValueOnce("Client not found");
    const user = userEvent.setup();
    show([entry("steam", true, "620")]);
    await user.click(screen.getByRole("button", { name: "Play with Steam" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "steam", appId: "620", installed: true, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("alert")).toHaveTextContent("Client not found");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("explains when Epic opens the install dialog vs library fallback", async () => {
    invoke.mockResolvedValueOnce("epicInstall");
    const user = userEvent.setup();
    const rendered = show([entry("epic", false, "epic-id")]);
    await user.click(screen.getByRole("button", { name: "Install with Epic Games" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "epic", appId: "epic-id", installed: false, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Confirm the install location and click Install in Epic Games Launcher",
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    rendered.unmount();

    invoke.mockResolvedValueOnce("epicLibrary");
    show([entry("epic", false, "epic-id")]);
    await user.click(screen.getByRole("button", { name: "Install with Epic Games" }));
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "epic", appId: "epic-id", installed: false, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent("Select the game in Epic Games Launcher");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("requests an installed Xbox game's package launch", async () => {
    const user = userEvent.setup();
    const xbox = entry("xbox", true, "9ABC1234DEF5");
    xbox.installPath = "C:\\Games\\Example";
    show([xbox]);
    await user.click(screen.getByRole("button", { name: "Play with Xbox" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "xbox", appId: "9ABC1234DEF5", installed: true, installPath: xbox.installPath, executableRelPath: null,
    });

  });

  it("launches installed EA games and opens EA App for uninstalled games", async () => {
    const user = userEvent.setup();
    const game = entry("ea", true, "123");
    game.installPath = "C:\\Games\\Example";
    const rendered = show([game]);
    await user.click(screen.getByRole("button", { name: "Play with EA app" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "ea", appId: "123", installed: true, installPath: game.installPath, executableRelPath: null,
    });
    rendered.unmount();
    invoke.mockResolvedValueOnce("eaClient");
    const uninstalled = entry("ea", false, "offer");
    show([uninstalled]);
    await user.click(screen.getByRole("button", { name: "Open in EA app" }));
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "ea",
      appId: "offer",
      installed: false,
      installPath: null,
      executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent("EA app was opened");
  });

  it("uses the Ubisoft install URI for a numeric game ID and preserves client fallback", async () => {
    const user = userEvent.setup();
    const installed = entry("ubisoft", true, "local-id");
    const installedModal = show([installed]);
    invoke.mockResolvedValueOnce("ubisoftClient");
    await user.click(screen.getByRole("button", { name: "Play with Ubisoft Connect" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "ubisoft", appId: "local-id", installed: true, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Select the game there and choose Play or Install; ColdShelf did not launch or install it",
    );
    installedModal.unmount();

    const installedNumeric = entry("ubisoft", true, "609");
    const installedNumericModal = show([installedNumeric]);
    invoke.mockResolvedValueOnce("ubisoftLaunch");
    await user.click(screen.getByRole("button", { name: "Play with Ubisoft Connect" }));
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "ubisoft", appId: "609", installed: true, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "A Ubisoft Connect launch request was sent",
    );
    installedNumericModal.unmount();

    const uninstalled = entry("ubisoft", false, "609");
    const uninstalledModal = show([uninstalled]);
    invoke.mockResolvedValueOnce("ubisoftInstall");
    await user.click(screen.getByRole("button", { name: "Install with Ubisoft Connect" }));
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "ubisoft", appId: "609", installed: false, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "An Ubisoft Connect install URI was sent",
    );
    uninstalledModal.unmount();

    const unknownId = entry("ubisoft", false, "cloud-space-id");
    invoke.mockResolvedValueOnce("ubisoftClient");
    show([unknownId]);
    await user.click(screen.getByRole("button", { name: "Install with Ubisoft Connect" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Select the game there and choose Play or Install",
    );
  });

  it("requests Amazon game launch and shows install options without claiming a download", async () => {
    const user = userEvent.setup();
    const installed = entry("amazon", true, "installed-id");
    installed.title = "Sample Installed Entry";
    const rendered = show([installed]);
    await user.click(screen.getByRole("button", { name: "Play with Amazon Games" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "amazon", appId: "installed-id", installed: true, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent("does not confirm");
    rendered.unmount();

    const uninstalled = entry("amazon", false, "owned-id");
    uninstalled.title = "Sample Uninstalled Entry";
    invoke.mockResolvedValueOnce("amazonInstall");
    show([uninstalled]);
    await user.click(screen.getByRole("button", { name: "Open Amazon Games Install Options" }));
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "amazon", appId: "owned-id", installed: false, installPath: null, executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent("does not confirm that a download started");
  });

  it("launches installed GOG games and opens an uninstalled game's Galaxy page", async () => {
    const user = userEvent.setup();
    const installed = entry("gog", true, "1163487128");
    installed.title = "Sample GOG Installed Entry";
    installed.installPath = "C:\\Games\\SampleGog";
    invoke.mockResolvedValueOnce("gogGame");
    const rendered = show([installed]);
    await user.click(screen.getByRole("button", { name: "Play GOG Game" }));
    expect(invoke).toHaveBeenCalledWith("open_game_in_store_cmd", {
      store: "gog",
      appId: "1163487128",
      installed: true,
      installPath: installed.installPath,
      executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "launch request for the installed GOG game",
    );
    rendered.unmount();

    const uninstalled = entry("gog", false, "1854689188");
    uninstalled.title = "Sample GOG Uninstalled Entry";
    invoke.mockResolvedValueOnce("gogInstall");
    const uninstalledModal = show([uninstalled]);
    await user.click(screen.getByRole("button", { name: "Install with GOG Galaxy" }));
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "gog",
      appId: "1854689188",
      installed: false,
      installPath: null,
      executableRelPath: null,
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "GOG Galaxy received the install request",
    );
    uninstalledModal.unmount();
  });

  it("explains that an uninstalled game must be selected in the Xbox app", async () => {
    invoke.mockResolvedValueOnce("xboxApp");
    const user = userEvent.setup();
    show([entry("xbox", false, "9ABC1234DEF5")]);
    await user.click(screen.getByRole("button", { name: "Open Xbox App" }));
    expect(await screen.findByRole("status")).toHaveTextContent("could not be matched reliably");
  });

  it("explains that opening an Xbox product does not start installation", async () => {
    invoke.mockResolvedValueOnce("xboxProduct");
    const user = userEvent.setup();
    show([entry("xbox", false, "example")]);
    await user.click(screen.getByRole("button", { name: "Open Xbox App" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Select Install in the Xbox app");
  });

  it("supports Linux handoff, manual local launch, PlayStation web fallback, and store-themed buttons", async () => {
    const user = userEvent.setup();

    const steamModal = show([entry("steam", true, "620")], "linux");
    const steamBtn = within(screen.getByRole("dialog")).getByRole("button", { name: "Play with Steam" });
    expect(steamBtn.className).toContain("#1b2838");
    await user.click(steamBtn);
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "steam", appId: "620", installed: true, installPath: null, executableRelPath: null,
    });
    steamModal.unmount();

    const manual = entry("manual", true, "manual-sample");
    manual.installPath = "/opt/games/sample";
    manual.executableRelPath = "bin/start.sh";
    invoke.mockResolvedValueOnce("manualLaunch");
    const manualModal = show([manual], "linux");
    const manualBtn = screen.getByRole("button", { name: "Play Local Game" });
    expect(manualBtn.className).toContain("#f59e0b");
    await user.click(manualBtn);
    expect(invoke).toHaveBeenLastCalledWith("open_game_in_store_cmd", {
      store: "manual",
      appId: "manual-sample",
      installed: true,
      installPath: "/opt/games/sample",
      executableRelPath: "bin/start.sh",
    });
    expect(await screen.findByRole("status")).toHaveTextContent("Local game executable launch requested");
    manualModal.unmount();

    invoke.mockResolvedValueOnce("storeWebFallback");
    const psModal = show([entry("playstation", false, "psn-id")], "linux");
    expect(within(screen.getByRole("dialog")).getByText(/^BETA$/)).toBeInTheDocument();
    const psBtn = screen.getByRole("button", { name: "Open PlayStation Store" });
    expect(psBtn.className).toContain("#003791");
    await user.click(psBtn);
    expect(await screen.findByRole("status")).toHaveTextContent("official store web page");
    psModal.unmount();

    const uninstalledManual = show([entry("manual", false, "manual-uninstalled")], "windows");
    expect(screen.queryByRole("button", { name: "Play Local Game" })).not.toBeInTheDocument();
    uninstalledManual.unmount();
  });
});
