import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { detectControllerFamily, gamepadEngine, resetGamepadEngineForTests } from "../utils/gamepadEngine";
import { getFocusableElements } from "../utils/gamepadSpatialNav";
import { mockIpc } from "../test/ipcMocks";

const mockInvoke = vi.fn();
const mockListen = vi.fn(async () => () => {});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: () => mockListen(),
}));

import { App } from "../App";
import { ConsoleKeyboardModal } from "../components/console/ConsoleKeyboardModal";
import { ConsoleSettingsView } from "../components/console/ConsoleSettingsView";
import { GameDetailModal } from "../components/GameDetailModal";
import { TopConsoleBar } from "../components/TopConsoleBar";
import { BulkPersonalEditor } from "../components/library/BulkPersonalEditor";
import { LibraryFilterBar } from "../components/library/LibraryFilterBar";

function makeFakeGamepad(overrides: Partial<Gamepad>): Gamepad {
  return {
    axes: [0, 0, 0, 0],
    buttons: Array.from({ length: 16 }, () => ({ pressed: false, touched: false, value: 0 })),
    connected: true,
    id: "Xbox Wireless Controller",
    index: 0,
    mapping: "standard",
    timestamp: 0,
    vibrationActuator: null,
    hapticActuators: [],
    ...overrides,
  } as unknown as Gamepad;
}

describe("Phase 2.28 accessibility, focus traps, and device validation", () => {
  const originalGetGamepads = navigator.getGamepads;

  beforeEach(async () => {
    await i18n.changeLanguage("en");
    mockInvoke.mockReset();
    mockListen.mockClear();
    resetGamepadEngineForTests();
    (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};

    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "get_app_info":
          return mockIpc.getAppInfo();
        case "get_settings":
          return { ...mockIpc.getSettings(), uiMode: "desktop" };
        case "save_settings":
          return { ...mockIpc.getSettings(), uiMode: "desktop" };
        case "get_cached_grouped_library_cmd":
        case "get_grouped_library_cmd":
          return mockIpc.getGroupedLibrary().slice(0, 2);
        case "get_catalog_stats":
        case "get_catalog_stats_cmd":
          return mockIpc.getCatalogStats();
        case "update_installation_kind":
          return "unsupported";
        case "list_storage_devices":
          return [];
        case "consume_launch_restore_intent_cmd":
          return null;
        case "get_native_gamepad_state_cmd":
          return { connectedCount: 0, source: "xinput" };
        case "get_local_activity_cmd":
          return { games: {}, error: null };
        case "reconcile_personal_game_group_cmd":
          return [];
        case "list_game_launch_actions_cmd":
          return [];
        case "get_activity_tracking_config_cmd":
          return {
            gameKey: "steam:100",
            mode: "automatic",
            additionalExecutables: [],
            ignoredExecutables: [],
            allowExternalChildren: false,
            status: "inactive",
          };
        case "list_emulator_presets_cmd":
          return [];
        case "get_emulator_game_config_cmd":
          return null;
        case "get_game_activity_cmd":
          return null;
        case "list_game_save_backups_cmd":
          return [];
        case "list_verified_save_locations_cmd":
          return [];
        case "list_archive_folders_cmd":
          return [];
        case "list_remembered_archive_locations_cmd":
          return [];
        case "get_scheduled_backup_status_cmd":
          return { enabled: false, dir: null, lastPath: null, lastAt: null, availableBackups: [] };
        case "get_autostart_status_cmd":
          return { enabled: false, supported: true };
        default:
          return null;
      }
    });
  });

  afterEach(() => {
    cleanup();
    resetGamepadEngineForTests();
    Object.defineProperty(navigator, "getGamepads", {
      configurable: true,
      value: originalGetGamepads,
    });
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("provides a skip-to-main link and announces active section changes politely", async () => {
    render(<App />);

    const skipLink = await screen.findByRole("link", { name: "Skip to main content" });
    expect(skipLink).toHaveAttribute("href", "#main-content");

    const main = document.getElementById("main-content");
    expect(main).not.toBeNull();
    expect(main?.tagName).toBe("MAIN");
    expect(main).toHaveAttribute("tabindex", "-1");

    const liveRegion = screen.getByText("Active section: Unified Library");
    expect(liveRegion).toHaveAttribute("aria-live", "polite");

    const nav = screen.getByRole("navigation", { name: "Primary navigation" });
    fireEvent.click(within(nav).getByRole("button", { name: "Settings & Accounts" }));

    await waitFor(() => {
      expect(screen.getByText("Active section: Settings & Accounts")).toBeInTheDocument();
    });
  });

  it("exposes accessible names on TopConsoleBar step buttons and aria-pressed on LibraryFilterBar", () => {
    const onSelect = vi.fn();
    render(
      <>
        <TopConsoleBar
          activeSection="library"
          onSelect={onSelect}
          eligibleDriveCount={0}
          metadataSync={{ syncing: false, completed: 0, total: 0 }}
        />
        <LibraryFilterBar
          statusFilter="installed"
          onChangeStatusFilter={vi.fn()}
          storeFilter="steam"
          onChangeStoreFilter={vi.fn()}
          search=""
          onChangeSearch={vi.fn()}
          searchInputRef={createRef<HTMLInputElement>()}
          sortBy="title"
          onToggleSort={vi.fn()}
          onToggleManualForm={vi.fn()}
          onOpenArchiveDrawer={vi.fn()}
          metadataSyncing={false}
          onSyncMetadata={vi.fn()}
          loading={false}
          onRefresh={vi.fn()}
        />
      </>,
    );

    const prevBtn = screen.getByRole("button", { name: "Previous section" });
    const nextBtn = screen.getByRole("button", { name: "Next section" });
    expect(prevBtn).toBeInTheDocument();
    expect(nextBtn).toBeInTheDocument();

    const statusGroup = screen.getByRole("group", { name: "Status filters" });
    expect(within(statusGroup).getByRole("button", { name: "Installed on PC" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(within(statusGroup).getByRole("button", { name: "All Games" })).toHaveAttribute(
      "aria-pressed",
      "false",
    );

    const storeGroup = screen.getByRole("group", { name: "Store filters" });
    expect(within(storeGroup).getByRole("button", { name: "Steam" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(
      screen.getByRole("textbox", { name: /Search title/i }),
    ).toBeInTheDocument();
  });

  it("traps Tab/Shift+Tab inside GameDetailModal and restores focus to the invoking button on Escape", async () => {
    const group = mockIpc.getGroupedLibrary()[0];

    function Harness() {
      const [open, setOpen] = useState(false);
      return (
        <div>
          <button type="button" onClick={() => setOpen(true)}>
            Open Details
          </button>
          {open && (
            <GameDetailModal
              group={group}
              platform="windows"
              onClose={() => setOpen(false)}
              onArchiveGame={vi.fn()}
              onRestoreArchivePath={vi.fn()}
              onPrintBoxArt={vi.fn()}
              onFixMatch={vi.fn()}
            />
          )}
        </div>
      );
    }

    render(<Harness />);
    const opener = screen.getByRole("button", { name: "Open Details" });
    opener.focus();
    expect(document.activeElement).toBe(opener);

    fireEvent.click(opener);
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => {
      expect(dialog.contains(document.activeElement)).toBe(true);
    });

    const focusables = getFocusableElements(dialog);
    expect(focusables.length).toBeGreaterThan(1);
    const first = focusables[0];
    const last = focusables[focusables.length - 1];

    last.focus();
    fireEvent.keyDown(document, { key: "Tab" });
    expect(document.activeElement).toBe(first);

    first.focus();
    fireEvent.keyDown(document, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(last);

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(document.activeElement).toBe(opener);
    });
  });

  it("traps Tab/Shift+Tab inside BulkPersonalEditor and restores focus on close", async () => {
    const groups = mockIpc.getGroupedLibrary().slice(0, 1);

    function Harness() {
      const [open, setOpen] = useState(false);
      return (
        <div>
          <button type="button" onClick={() => setOpen(true)}>
            Open Bulk Editor
          </button>
          {open && <BulkPersonalEditor groups={groups} onClose={() => setOpen(false)} />}
        </div>
      );
    }

    render(<Harness />);
    const opener = screen.getByRole("button", { name: "Open Bulk Editor" });
    opener.focus();
    fireEvent.click(opener);

    const dialog = await screen.findByRole("dialog", { name: "Bulk edit" });
    await waitFor(() => {
      expect(dialog.contains(document.activeElement)).toBe(true);
    });

    const focusables = getFocusableElements(dialog);
    const first = focusables[0];
    const last = focusables[focusables.length - 1];

    last.focus();
    fireEvent.keyDown(document, { key: "Tab" });
    expect(document.activeElement).toBe(first);

    first.focus();
    fireEvent.keyDown(document, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(last);

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(document.activeElement).toBe(opener);
    });
  });

  it("shows a generic text placeholder instead of search filter syntax when ConsoleKeyboardModal hides filter chips", () => {
    render(
      <ConsoleKeyboardModal
        open={true}
        value=""
        title="Notes"
        showFilterChips={false}
        glyphStyle="auto"
        controllerFamily="xbox"
        onChange={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    expect(screen.getByText("Enter text...")).toBeInTheDocument();
    expect(screen.queryByText(/#year:2024/i)).not.toBeInTheDocument();
  });

  it("classifies Steam Deck, PlayStation, and Nintendo controllers and surfaces non-standard mapping warnings", async () => {
    expect(
      detectControllerFamily(
        [makeFakeGamepad({ id: "Valve Steam Virtual Gamepad (Vendor: 28de)" })],
        0,
      ),
    ).toBe("xbox");
    expect(
      detectControllerFamily(
        [makeFakeGamepad({ id: "DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c)" })],
        0,
      ),
    ).toBe("playstation");
    expect(
      detectControllerFamily(
        [makeFakeGamepad({ id: "Nintendo Switch Pro Controller (Vendor: 057e)" })],
        0,
      ),
    ).toBe("generic");

    const nonStandardPad = makeFakeGamepad({
      id: "Retro USB Pad (Vendor: 0079)",
      mapping: "" as GamepadMappingType,
    });
    Object.defineProperty(navigator, "getGamepads", {
      configurable: true,
      value: () => [nonStandardPad],
    });

    render(
      <ConsoleSettingsView
        appInfo={mockIpc.getAppInfo()}
        settings={{ ...mockIpc.getSettings(), uiMode: "console" }}
        gamepadEnabled={true}
        onUpdateSettings={vi.fn()}
        onSettingsSaved={vi.fn()}
        onToggleFullscreen={vi.fn()}
        onExitConsoleMode={vi.fn()}
        onRefreshLibrary={vi.fn()}
      />,
    );

    act(() => {
      window.dispatchEvent(new Event("gamepadconnected"));
    });

    expect(gamepadEngine.getState().hasNonStandardMapping).toBe(true);
    expect(await screen.findByText(/Retro USB Pad/)).toBeInTheDocument();
    expect(screen.getByText(/Non-standard controller mapping detected/i)).toBeInTheDocument();
  });
});
