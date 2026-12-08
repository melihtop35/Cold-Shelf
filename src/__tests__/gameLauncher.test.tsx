import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { GameDetailModal } from "../components/GameDetailModal";
import { GameActivity } from "../components/GameActivity";
import { ConsoleGameSheet } from "../components/console/ConsoleGameSheet";
import type { GroupedGameEntry, UnifiedGameEntry } from "../types/ipc";

const invoke = vi.fn();
const activityInvoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, ...args: unknown[]) => (
    cmd === "get_steam_game_activity_cmd" || cmd === "get_store_game_activity_cmd"
      ? activityInvoke(cmd, ...args)
      : cmd === "get_activity_executable_cmd"
      ? Promise.resolve([null, null])
      : invoke(cmd, ...args)
  ),
}));
vi.mock("../hooks/useLocalActivity", () => ({
  useLocalActivity: () => ({ snapshot: { games: {}, error: null }, error: null }),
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
    activityInvoke.mockReset().mockResolvedValue({
      playtimeMinutes: null, lastPlayed: null, achievements: null,
    });
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    delete window.__TAURI_INTERNALS__;
  });

  it("keeps all available game actions together, including splitting a duplicate", async () => {
    const installed = entry("epic", true, "epic-id");
    installed.installPath = "C:\\Games\\Test";
    installed.installedGame = {
      title: installed.title, store: installed.store, storeAppId: installed.storeAppId,
      buildVersion: installed.buildVersion, installPath: installed.installPath,
      installDirName: "Test", sizeBytes: 0, platform: "windows",
    };
    installed.shelfArchives = [{
      archiveId: "archive", store: "epic", storeAppId: "epic-id", title: "Test game",
      buildVersion: "1", mediaLabel: "USB", shelfId: null, volumeCount: 1,
      originalSizeBytes: 1, compressedSizeBytes: 1, archivePath: "F:\\archive",
      archivedAt: "2026-01-01",
    }];
    const onSplitCopy = vi.fn();
    render(
      <GameDetailModal
        group={group(installed, entry("steam", false, "620"))}
        platform="windows"
        onClose={() => {}}
        onArchiveGame={() => {}}
        onRestoreArchivePath={() => {}}
        onPrintBoxArt={() => {}}
        onFixMatch={() => {}}
        onSplitCopy={onSplitCopy}
      />,
    );

    const actions = [
      "Play with Epic Games", "Archive to Cold Storage", "Restore from Shelf",
      "Print Box Art", "Fix Match", "Open Install Folder", "Split Duplicate (Show Separately)",
    ].map((name) => screen.getByRole("button", { name }));
    const actionBar = actions[0].parentElement;
    expect(actions.every((button) => button.parentElement === actionBar)).toBe(true);
    await userEvent.setup().click(actions[6]);
    expect(onSplitCopy).toHaveBeenCalledWith("epic:epic-id");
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

    it("loads Steam activity and keeps partial failures distinct from zero playtime", async () => {
      activityInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "get_steam_game_activity_cmd") return {
          playtimeMinutes: 0, lastPlayed: null, playtimeError: null,
          achievements: null, achievementsError: "Steam returned HTTP 403",
        };
        return "requested";
      });
      const user = userEvent.setup();
      show([entry("steam", false, "620"), entry("epic", true, "epic-id")]);
      expect(await screen.findByText("0h 0m")).toBeInTheDocument();
      expect(screen.getByText("Playtime:").parentElement).toHaveTextContent("0h 0m");
      expect(screen.getByText("Last played:").parentElement).toHaveTextContent("No last-played date is available.");
      expect(screen.getByRole("alert")).toHaveTextContent("Achievements could not be retrieved.");
      expect(screen.queryByText(/Steam returned HTTP 403/)).not.toBeInTheDocument();
      expect(activityInvoke).toHaveBeenCalledWith("get_steam_game_activity_cmd", { appId: "620", language: "en" });
      await user.click(screen.getByRole("tab", { name: /Epic Games/i }));
      expect(screen.queryByText("0h 0m")).not.toBeInTheDocument();
    });

    it("shows achievement details and reports connection failures", async () => {
      vi.spyOn(console, "warn").mockImplementation(() => {});
      activityInvoke.mockImplementationOnce(async () => ({
        playtimeMinutes: 61, lastPlayed: 1700000000, playtimeError: null,
        achievements: [
          { id: "FIRST", name: "First step", description: "Start the game", unlocked: true, unlockedAt: 1700000000 },
          { id: "SECRET", name: null, description: null, unlocked: false, unlockedAt: null },
        ], achievementsError: null,
      })).mockRejectedValueOnce("Not linked").mockResolvedValueOnce({
        playtimeMinutes: 0, lastPlayed: null, achievements: [],
      });
      const user = userEvent.setup();
      show([entry("steam", false, "620")]);
      expect(await screen.findByText("Achievements: 1 / 2")).toBeInTheDocument();
      expect(screen.getByRole("progressbar", { name: "Achievements: 1 / 2" })).toHaveAttribute("aria-valuenow", "50");
      expect(screen.getByText("First step")).toBeInTheDocument();
      expect(screen.getByText("Start the game")).toBeInTheDocument();
      expect(screen.getByText("SECRET")).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "Refresh" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("Activity could not be retrieved from Steam. Please try again.");
      expect(screen.queryByText(/Not linked/)).not.toBeInTheDocument();
      expect(screen.queryByText("First step")).not.toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "Refresh" }));
      expect(await screen.findByText("0h 0m")).toBeInTheDocument();
      expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    });

  it.each(["steam", "xbox", "playstation", "epic", "gog", "ea", "ubisoft"] as const)(
    "shows localized field and request statuses without exposing service errors for %s",
    async (store) => {
      vi.spyOn(console, "warn").mockImplementation(() => {});
      const requestError = new Error("account error: Invalid session; HTTP 401 Unauthorized");
      const partialActivity = {
        playtimeMinutes: null, lastPlayed: null, achievements: null,
        playtimeError: "account error: Statistics denied; HTTP 403",
        lastPlayedError: "account error: Invalid play history",
        achievementsError: "account error: Invalid achievement schema",
      };
      activityInvoke.mockResolvedValueOnce(partialActivity).mockResolvedValueOnce(partialActivity).mockRejectedValueOnce(requestError);
      render(<GameActivity store={store} appId="game" />);
      const user = userEvent.setup();
      expect(await screen.findAllByRole("alert")).toHaveLength(3);
      expect(screen.getByText("Playtime could not be retrieved.")).toBeInTheDocument();
      expect(screen.getByText("The last-played date could not be retrieved.")).toBeInTheDocument();
      expect(screen.getByText("Achievements could not be retrieved.")).toBeInTheDocument();
      expect(screen.queryByText(/account error:|HTTP \d{3}|Invalid play history/)).not.toBeInTheDocument();
      expect(screen.queryByText("No last-played date is available.")).not.toBeInTheDocument();

      await act(async () => { await i18n.changeLanguage("tr"); });
      expect(await screen.findByText("Oynama süresi alınamadı.")).toBeInTheDocument();
      expect(screen.getByText("Son oynama bilgisi alınamadı.")).toBeInTheDocument();
      expect(screen.getByText("Başarımlar alınamadı.")).toBeInTheDocument();

      await user.click(screen.getByRole("button", { name: "Yenile" }));
      expect(await screen.findByRole("alert")).toHaveTextContent(
        `${i18n.t(`stores.${store}`)} etkinlik bilgileri alınamadı. Lütfen tekrar deneyin.`,
      );
      expect(screen.queryByText(/account error:|HTTP \d{3}|Invalid session/)).not.toBeInTheDocument();
    },
  );

  it("distinguishes unavailable activity from failed requests in Turkish", async () => {
    await i18n.changeLanguage("tr");
    activityInvoke.mockResolvedValueOnce({
      playtimeMinutes: null, lastPlayed: null, achievements: null,
      playtimeError: null, lastPlayedError: null, achievementsError: null,
    });
    render(<GameActivity store="gog" appId="game" />);
    expect(await screen.findByText("Oynama süresi kullanılamıyor.")).toBeInTheDocument();
    expect(screen.getByText("Son oynama bilgisi yok.")).toBeInTheDocument();
    expect(screen.getByText("Başarımlar kullanılamıyor.")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("loads activity for the selected Xbox or PlayStation copy without leaking it to other stores", async () => {
    activityInvoke.mockImplementation(async (cmd: string, args: { store?: string }) => {
      if (cmd === "get_store_game_activity_cmd") return {
        playtimeMinutes: args.store === "playstation" ? 61 : args.store === "epic" ? 120 : null, lastPlayed: null, playtimeError: null,
        achievements: args.store === "epic" || args.store === "gog" ? null : [{ id: "1", name: `${args.store} achievement`, description: null, unlocked: false, unlockedAt: null }],
        achievementsError: null,
      };
      return "requested";
    });
    const user = userEvent.setup();
    show([entry("xbox", false, "9ABC12345678"), entry("playstation", false, "PPSA12345_00"), entry("epic", false, "epic"), entry("gog", false, "gog"), entry("ea", false, "ea-id"), entry("ubisoft", false, "ubi-id")]);
    expect(await screen.findByText("xbox achievement")).toBeInTheDocument();
    expect(screen.getByText("Playtime:").parentElement).toHaveTextContent("Playtime is unavailable.");
    expect(activityInvoke).toHaveBeenCalledWith("get_store_game_activity_cmd", { store: "xbox", appId: "9ABC12345678", language: "en" });
    await user.click(screen.getByRole("tab", { name: /PlayStation/i }));
    expect(screen.queryByText("xbox achievement")).not.toBeInTheDocument();
    expect(await screen.findByText("playstation achievement")).toBeInTheDocument();
    expect(screen.getByText("Playtime:").parentElement).toHaveTextContent("1h 1m");
    await user.click(screen.getByRole("tab", { name: /Epic Games/i }));
    expect(await screen.findByText("Achievements are unavailable.")).toBeInTheDocument();
    expect(screen.getByText("Playtime:").parentElement).toHaveTextContent("2h 0m");
    expect(screen.getByText("Last played:").parentElement).toHaveTextContent("Epic's cloud API does not provide a last-played date; no matching Epic Launcher record was found on this computer.");
    expect(activityInvoke).toHaveBeenCalledWith("get_store_game_activity_cmd", { store: "epic", appId: "epic", language: "en" });
    await user.click(screen.getByRole("tab", { name: /GOG/i }));
    expect(await screen.findByText("Achievements are unavailable.")).toBeInTheDocument();
    expect(activityInvoke).toHaveBeenCalledWith("get_store_game_activity_cmd", { store: "gog", appId: "gog", language: "en" });
    expect(screen.queryByText("playstation achievement")).not.toBeInTheDocument();
    expect(screen.queryByText("Epic's cloud API does not provide a last-played date; no matching Epic Launcher record was found on this computer.")).not.toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: /EA/i }));
    expect(await screen.findByText("ea achievement")).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: /Ubisoft/i }));
    expect(screen.getByText("Ubisoft playtime comes from game statistics and may be incomplete.")).toBeInTheDocument();
    expect(await screen.findByText("ubisoft achievement")).toBeInTheDocument();
    expect(screen.queryByText("ea achievement")).not.toBeInTheDocument();
  });

  it("keeps last played visible when playtime fails", async () => {
    activityInvoke.mockResolvedValueOnce({
      playtimeMinutes: null, lastPlayed: 1700000000, playtimeError: "Statistics denied",
      achievements: null, achievementsError: null,
    });

    show([entry("xbox", false, "9ABC12345678")]);
    expect(await screen.findByRole("alert")).toHaveTextContent("Playtime could not be retrieved.");
    expect(screen.getByText("Last played:").parentElement).toHaveTextContent(new Date(1700000000 * 1000).toLocaleDateString("en"));
  });

  it.each([
    { lastPlayed: 1700000000, lastPlayedError: null },
    { lastPlayed: null, lastPlayedError: "History denied" },
  ])("does not replace an Epic date or error with an unsupported-data hint: %j", async (lastPlayedFields) => {
    activityInvoke.mockResolvedValueOnce({
      playtimeMinutes: 61, playtimeError: null,
      achievements: [], achievementsError: null,
      ...lastPlayedFields,
    });
    show([entry("epic", false, "epic")]);
    await screen.findByText("No achievements reported.");
    expect(screen.queryByText("Epic's cloud API does not provide a last-played date; no matching Epic Launcher record was found on this computer.")).not.toBeInTheDocument();
    if (lastPlayedFields.lastPlayed != null) {
      expect(screen.getByText("Last played:").parentElement).toHaveTextContent(new Date(lastPlayedFields.lastPlayed * 1000).toLocaleDateString("en"));
      expect(screen.getByText("Last played:").parentElement).toHaveTextContent("Source: Epic Launcher — this computer");
    } else {
      expect(screen.getByRole("alert")).toHaveTextContent("The last-played date could not be retrieved.");
      expect(screen.queryByText("Source: Epic Launcher — this computer")).not.toBeInTheDocument();
    }
  });

  it("preserves achievements when last played fails", async () => {
    activityInvoke.mockResolvedValueOnce({
      playtimeMinutes: null, lastPlayed: null, lastPlayedError: "History denied", playtimeError: null,
      achievements: [{ id: "1", name: "First", description: null, unlocked: true, unlockedAt: null }],
      achievementsError: null,
    });
    show([entry("ubisoft", false, "game")]);
    expect(await screen.findByRole("alert")).toHaveTextContent("The last-played date could not be retrieved.");
    expect(screen.getByText("First")).toBeInTheDocument();
  });

  it("shows an empty achievement list without a misleading progress indicator", async () => {
    activityInvoke.mockResolvedValueOnce({
      playtimeMinutes: 0, lastPlayed: null, lastPlayedError: null, playtimeError: null,
      achievements: [], achievementsError: null,
    });
    show([entry("steam", false, "620")]);
    expect(await screen.findByText("No achievements reported.")).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  });

  it("shows Amazon activity as unavailable without offering a load action", async () => {
    show([entry("amazon", false, "amazon-id")]);
    expect(screen.getByText("Activity and achievements are not currently available for this store.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Refresh" })).not.toBeInTheDocument();
    await act(async () => { await Promise.resolve(); });
    expect(invoke).not.toHaveBeenCalled();
    expect(activityInvoke).not.toHaveBeenCalled();
  });

  it("loads once in StrictMode and ignores late responses when the selected game or language changes", async () => {
    const pending = new Map<string, (value: unknown) => void>();
    activityInvoke.mockImplementation((_cmd: string, args: { appId: string; language: string }) =>
      new Promise((resolve) => pending.set(`${args.appId}:${args.language}`, resolve)));
    const rendered = render(<StrictMode><GameActivity store="steam" appId="old" /></StrictMode>);
    await waitFor(() => expect(activityInvoke).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("button", { name: "Loading..." })).toBeDisabled();

    rendered.rerender(<StrictMode><GameActivity store="steam" appId="new" /></StrictMode>);
    await waitFor(() => expect(activityInvoke).toHaveBeenCalledTimes(2));
    await act(async () => { await i18n.changeLanguage("tr"); });
    await waitFor(() => expect(activityInvoke).toHaveBeenCalledTimes(3));
    expect(activityInvoke).toHaveBeenLastCalledWith("get_steam_game_activity_cmd", { appId: "new", language: "tr" });

    const activity = (minutes: number) => ({ playtimeMinutes: minutes, lastPlayed: null, achievements: [] });
    await act(async () => { pending.get("new:tr")!(activity(120)); });
    expect(await screen.findByText("2 sa 0 dk")).toBeInTheDocument();
    await act(async () => {
      pending.get("old:en")!(activity(60));
      pending.get("new:en")!(activity(180));
    });
    expect(screen.getByText("2 sa 0 dk")).toBeInTheDocument();
    expect(screen.queryByText("1 sa 0 dk")).not.toBeInTheDocument();
    expect(screen.queryByText("3 sa 0 dk")).not.toBeInTheDocument();
    rendered.unmount();
  });

  it("automatically loads the selected copy in console mode", async () => {
    const user = userEvent.setup();
    render(<ConsoleGameSheet group={group(entry("steam", false, "620"), entry("epic", false, "epic"))}
      onClose={() => {}} onRestoreArchivePath={() => {}} onPersonalDataSaved={() => {}}
      glyphStyle="auto" controllerFamily="xbox" />);
    await waitFor(() => expect(activityInvoke).toHaveBeenCalledWith(
      "get_steam_game_activity_cmd", { appId: "620", language: "en" },
    ));
    await user.click(screen.getByRole("button", { name: /Epic Games/i }));
    await waitFor(() => expect(activityInvoke).toHaveBeenCalledWith(
      "get_store_game_activity_cmd", { store: "epic", appId: "epic", language: "en" },
    ));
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
