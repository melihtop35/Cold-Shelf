import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { AppearanceSettings } from "../components/settings/AppearanceSettings";
import { mockIpc } from "../test/ipcMocks";
import type { AppSettings, ThemeImportPreview } from "../types/ipc";

const mocks = vi.hoisted(() => ({
  saveSettings: vi.fn(),
  pickThemeImport: vi.fn(),
}));

vi.mock("../types/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../types/ipc")>()),
  saveSettings: mocks.saveSettings,
  pickThemeImport: mocks.pickThemeImport,
}));

const PREVIEW: ThemeImportPreview = {
  theme: {
    id: "custom-ice",
    name: "Ice",
    author: "Tester",
    tokens: {
      accent: "#60a5fa",
      surfaceBase: "#05070c",
      surfacePanel: "#0b0f18",
      surfacePlate: "#121826",
      textPrimary: "#e8eef8",
      textMuted: "#9aa8bf",
      focusRing: "#60a5fa",
      consoleFocus: "#93c5fd",
    },
  },
  contrast: {
    textOnSurface: 15.2,
    mutedOnSurface: 7.1,
    focusOnSurface: 7.4,
    consoleFocusOnSurface: 10.3,
    accentOnSurface: 7.4,
  },
  replacesExisting: false,
};

function renderAppearance() {
  const settings: AppSettings = mockIpc.getSettings();
  const onSettingsSaved = vi.fn();
  render(<AppearanceSettings settings={settings} onSettingsSaved={onSettingsSaved} />);
  return { settings, onSettingsSaved };
}

describe("appearance settings", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    mocks.saveSettings.mockImplementation(async (settings: AppSettings) => settings);
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("persists a preset selection through save_settings", async () => {
    const { onSettingsSaved } = renderAppearance();
    fireEvent.click(screen.getByRole("radio", { name: /Midnight/ }));

    await waitFor(() => expect(onSettingsSaved).toHaveBeenCalled());
    const saved = mocks.saveSettings.mock.calls[0][0] as AppSettings;
    expect(saved.appearance.desktop.themeId).toBe("midnight");
    expect(saved.appearance.console.themeId).toBe("obsidian");
  });

  it("persists the text size separately from the interface size", async () => {
    const { onSettingsSaved } = renderAppearance();
    const textSize = screen.getByRole("radiogroup", { name: "Text size" });
    fireEvent.click(within(textSize).getByRole("radio", { name: "Extra large" }));

    await waitFor(() => expect(onSettingsSaved).toHaveBeenCalled());
    const saved = mocks.saveSettings.mock.calls[0][0] as AppSettings;
    expect(saved.appearance.desktop.textScale).toBe("extra_large");
    expect(saved.appearance.desktop.uiScale).toBe("default");
  });

  it("shows an import preview and saves the theme only after confirmation", async () => {
    mocks.pickThemeImport.mockResolvedValue(PREVIEW);
    const { onSettingsSaved } = renderAppearance();

    fireEvent.click(screen.getByRole("button", { name: "Import theme" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Ice");
    expect(dialog).toHaveTextContent("15.20:1");
    expect(mocks.saveSettings).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Add theme" }));
    await waitFor(() => expect(onSettingsSaved).toHaveBeenCalled());
    const saved = mocks.saveSettings.mock.calls[0][0] as AppSettings;
    expect(saved.appearance.customThemes).toEqual([PREVIEW.theme]);
    expect(saved.appearance.desktop.themeId).toBe("custom-ice");
  });
});
