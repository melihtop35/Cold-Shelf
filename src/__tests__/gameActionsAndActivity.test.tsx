import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { GameLaunchActionsPanel } from "../components/GameLaunchActionsPanel";
import { LocalActivity } from "../components/LocalActivity";
import type {
  GameActionLaunchResult,
  GameLaunchAction,
  LocalActivityTrackingConfig,
  LocalActivityTrackingStatus,
  ResolvedGameLaunchAction,
  UnifiedGameEntry,
} from "../types/ipc";

const ipc = vi.hoisted(() => ({
  listGameLaunchActions: vi.fn<(gameKey: string) => Promise<GameLaunchAction[]>>(),
  saveGameLaunchAction: vi.fn<(action: GameLaunchAction) => Promise<GameLaunchAction[]>>(),
  deleteGameLaunchAction: vi.fn<(gameKey: string, actionId: string) => Promise<GameLaunchAction[]>>(),
  previewGameLaunchAction:
    vi.fn<(gameKey: string, actionId: string, installPath?: string | null) => Promise<ResolvedGameLaunchAction>>(),
  runGameLaunchAction:
    vi.fn<(gameKey: string, actionId: string, installPath?: string | null) => Promise<GameActionLaunchResult>>(),
  pickGameActionExecutable: vi.fn<(initialDir?: string | null) => Promise<string | null>>(),
  pickGameActionWorkingDir: vi.fn<(initialDir?: string | null) => Promise<string | null>>(),
  getActivityExecutable: vi.fn<(gameKey: string) => Promise<[string | null, string | null]>>(),
  pickActivityExecutable: vi.fn<(gameKey: string) => Promise<string | null>>(),
  clearActivityExecutable: vi.fn<(gameKey: string) => Promise<void>>(),
  getActivityTrackingConfig: vi.fn<(gameKey: string) => Promise<LocalActivityTrackingStatus>>(),
  saveActivityTrackingConfig:
    vi.fn<(config: LocalActivityTrackingConfig) => Promise<LocalActivityTrackingStatus>>(),
  clearActivityTrackingConfig: vi.fn<(gameKey: string) => Promise<LocalActivityTrackingStatus>>(),
  pickActivityRelativeExecutable:
    vi.fn<(gameKey: string, allowLauncher: boolean) => Promise<string | null>>(),
}));

vi.mock("../types/ipc", () => ipc);
vi.mock("../hooks/useLocalActivity", () => ({
  useLocalActivity: () => ({
    snapshot: {
      games: {
        "steam:42": { elapsedMillis: 7_200_000, lastPlayed: 1_700_000_000 },
      },
      error: null,
    },
    error: null,
  }),
}));

const SAMPLE_GAME: UnifiedGameEntry = {
  title: "Test RPG",
  store: "steam",
  storeAppId: "42",
  buildVersion: "1.0",
  installPath: "C:\\Games\\Test RPG",
  installDirName: "Test RPG",
  executableRelPath: "bin/game.exe",
  sizeBytes: 1024,
  platform: "windows",
  status: {
    installed: true,
    archivedOnShelf: false,
    ownedCloudOnly: false,
  },
  shelfArchives: [],
  installedGame: null,
  metadata: null,
};

describe("Phase 2.25 game actions & advanced local activity", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    vi.resetAllMocks();
    ipc.listGameLaunchActions.mockResolvedValue([]);
    ipc.getActivityExecutable.mockResolvedValue([null, null]);
    ipc.getActivityTrackingConfig.mockResolvedValue({
      config: {
        gameKey: "steam:42",
        trackingMode: "automatic",
        primaryExecutable: null,
        additionalExecutables: [],
        launcherExecutable: null,
        ignoredExecutables: [],
        allowExternalChildren: false,
      },
      validationWarnings: [],
      pollIntervalSeconds: 5,
      maxGapSeconds: 12,
    });
  });

  afterEach(cleanup);

  it("creates, previews, runs, edits, deletes actions and surfaces launch errors safely", async () => {
    const user = userEvent.setup();
    const savedAction: GameLaunchAction = {
      id: "directx-12-mod",
      gameKey: "steam:42",
      label: "DirectX 12 Mod",
      executablePath: "bin/game_dx12.exe",
      args: ["-dx12", '--profile="Custom & Safe; $(whoami)"', "{install_dir}/mods"],
      workingDir: "bin",
      sortOrder: 0,
    };

    ipc.saveGameLaunchAction.mockResolvedValueOnce([savedAction]).mockResolvedValueOnce([
      { ...savedAction, label: "DirectX 12 Updated" },
    ]);
    ipc.previewGameLaunchAction.mockResolvedValue({
      actionId: savedAction.id,
      label: savedAction.label,
      executable: "C:\\Games\\Test RPG\\bin\\game_dx12.exe",
      args: [
        "-dx12",
        '--profile="Custom & Safe; $(whoami)"',
        "C:\\Games\\Test RPG/mods",
      ],
      workingDir: "C:\\Games\\Test RPG\\bin",
      commandPreview: '"C:\\Games\\Test RPG\\bin\\game_dx12.exe" -dx12',
    });
    ipc.runGameLaunchAction
      .mockResolvedValueOnce({
        actionId: savedAction.id,
        label: savedAction.label,
        executable: "C:\\Games\\Test RPG\\bin\\game_dx12.exe",
        workingDir: "C:\\Games\\Test RPG\\bin",
        pid: 8812,
      })
      .mockRejectedValueOnce("Executable missing or failed to spawn");
    ipc.deleteGameLaunchAction.mockResolvedValue([]);

    render(<GameLaunchActionsPanel game={SAMPLE_GAME} />);
    await user.click(screen.getByRole("button", { name: "Alternative launch actions" }));
    expect(await screen.findByText("No alternative launch actions saved for this copy.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Add action" }));
    await user.type(screen.getByLabelText("Action label"), "DirectX 12 Mod");
    await user.type(screen.getByLabelText("Executable"), "bin/game_dx12.exe");
    await user.type(screen.getByLabelText("Working directory (optional)"), "bin");
    fireEvent.change(screen.getByLabelText("Arguments (one per line)"), {
      target: {
        value: '-dx12\n--profile="Custom & Safe; $(whoami)"\n{install_dir}/mods',
      },
    });
    await user.click(screen.getByRole("button", { name: "Save action" }));

    await waitFor(() => expect(ipc.saveGameLaunchAction).toHaveBeenCalledTimes(1));
    expect(ipc.saveGameLaunchAction.mock.calls[0][0].args).toEqual([
      "-dx12",
      '--profile="Custom & Safe; $(whoami)"',
      "{install_dir}/mods",
    ]);
    expect(await screen.findByText("DirectX 12 Mod")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Preview command DirectX 12 Mod" }));
    expect(await screen.findByText("Resolved command for DirectX 12 Mod")).toBeInTheDocument();
    expect(screen.getByText('--profile="Custom & Safe; $(whoami)"')).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Launch" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Launched 'DirectX 12 Mod' (PID 8812).",
    );

    await user.click(screen.getByRole("button", { name: "Launch" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Executable missing or failed to spawn",
    );

    await user.click(screen.getByRole("button", { name: "Edit DirectX 12 Mod" }));
    const labelInput = screen.getByLabelText("Action label");
    await user.clear(labelInput);
    await user.type(labelInput, "DirectX 12 Updated");
    await user.click(screen.getByRole("button", { name: "Save action" }));
    expect(await screen.findByText("DirectX 12 Updated")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Delete DirectX 12 Updated" }));
    expect(await screen.findByText("No alternative launch actions saved for this copy.")).toBeInTheDocument();
  });

  it("configures LauncherToChild tracking, additional/ignored exes, external children, and reset", async () => {
    const user = userEvent.setup();
    ipc.pickActivityRelativeExecutable
      .mockResolvedValueOnce("launcher/bootstrap.exe")
      .mockResolvedValueOnce("bin/game_dx12.exe");
    ipc.saveActivityTrackingConfig.mockResolvedValue({
      config: {
        gameKey: "steam:42",
        trackingMode: "launcher_to_child",
        primaryExecutable: null,
        additionalExecutables: ["bin/game_dx12.exe"],
        launcherExecutable: "launcher/bootstrap.exe",
        ignoredExecutables: ["crashpad_handler.exe"],
        allowExternalChildren: true,
      },
      validationWarnings: ["Configured launcher binary validated"],
      pollIntervalSeconds: 5,
      maxGapSeconds: 12,
    });
    ipc.clearActivityTrackingConfig.mockResolvedValue({
      config: {
        gameKey: "steam:42",
        trackingMode: "automatic",
        primaryExecutable: null,
        additionalExecutables: [],
        launcherExecutable: null,
        ignoredExecutables: [],
        allowExternalChildren: false,
      },
      validationWarnings: [],
      pollIntervalSeconds: 5,
      maxGapSeconds: 12,
    });

    render(<LocalActivity gameKey="steam:42" installed />);
    expect(
      screen.getByText(/Local playtime estimates PC runtime independently of store activity/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Advanced process tracking" }));
    expect(await screen.findByText(/Polling every 5s; gaps over 12s/i)).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Process matching mode"), "launcher_to_child");
    await user.click(screen.getByRole("button", { name: "Choose launcher executable" }));
    await waitFor(() =>
      expect(ipc.pickActivityRelativeExecutable).toHaveBeenCalledWith("steam:42", true),
    );
    expect(await screen.findByText("launcher/bootstrap.exe")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Add executable" }));
    expect(await screen.findByText("bin/game_dx12.exe")).toBeInTheDocument();

    await user.type(screen.getByPlaceholderText("e.g. crashpad_handler.exe"), "crashpad_handler.exe");
    await user.click(screen.getByRole("button", { name: "Add" }));
    expect(screen.getByText("crashpad_handler.exe")).toBeInTheDocument();

    await user.click(screen.getByRole("checkbox", { name: /Track spawned child processes/i }));
    await user.click(screen.getByRole("button", { name: "Save tracking rules" }));

    await waitFor(() => expect(ipc.saveActivityTrackingConfig).toHaveBeenCalledTimes(1));
    expect(ipc.saveActivityTrackingConfig.mock.calls[0][0]).toMatchObject({
      gameKey: "steam:42",
      trackingMode: "launcher_to_child",
      launcherExecutable: "launcher/bootstrap.exe",
      additionalExecutables: ["bin/game_dx12.exe"],
      ignoredExecutables: ["crashpad_handler.exe"],
      allowExternalChildren: true,
    });
    expect(await screen.findByRole("status")).toHaveTextContent("Process tracking rules saved.");
    expect(screen.getByRole("alert")).toHaveTextContent("Configured launcher binary validated");

    await user.click(screen.getByRole("button", { name: "Reset all tracking overrides" }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Reset to automatic process detection.",
    );
    expect(ipc.clearActivityTrackingConfig).toHaveBeenCalledWith("steam:42");
  });
});
