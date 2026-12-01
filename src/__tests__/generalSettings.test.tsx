import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { GeneralSettings } from "../components/settings/GeneralSettings";
import { DEFAULT_STORE_PRIORITY_ORDER } from "../types/ipc";
import { UPDATE_CHECK_REQUEST_EVENT } from "../utils/updates";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

function renderGeneralSettings() {
  return render(
    <GeneralSettings
      currentLang="en"
      hideDuplicates
      fuzzyDuplicateMatching
      storePriorityOrder={[...DEFAULT_STORE_PRIORITY_ORDER]}
      libraryHeroRotationMode="random"
      splitOverrideCount={0}
      resetNotice={null}
      onToggleHideDuplicates={vi.fn()}
      onToggleFuzzyMatching={vi.fn()}
      onLibraryHeroRotationModeChange={vi.fn()}
      onMoveStorePriority={vi.fn()}
      onResetSplitOverrides={vi.fn()}
    />,
  );
}

describe("general settings update controls", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    window.__TAURI_INTERNALS__ = {};
  });

  afterEach(() => {
    cleanup();
    delete window.__TAURI_INTERNALS__;
  });

  it("shows a manual check for supported installations", async () => {
    mocks.invoke.mockResolvedValue("windows");
    const checkUpdates = vi.fn();
    window.addEventListener(UPDATE_CHECK_REQUEST_EVENT, checkUpdates);
    renderGeneralSettings();

    const button = await screen.findByRole("button", { name: "Check for updates" });
    expect(screen.queryByText(/Automatic updates are not available/)).not.toBeInTheDocument();
    fireEvent.click(button);
    expect(checkUpdates).toHaveBeenCalledOnce();
    window.removeEventListener(UPDATE_CHECK_REQUEST_EVENT, checkUpdates);
  });

  it("shows the unsupported explanation only for unsupported installations", async () => {
    mocks.invoke.mockResolvedValue("unsupported");
    renderGeneralSettings();

    await waitFor(() => expect(screen.getByText(/Automatic updates are not available/)).toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "Check for updates" })).not.toBeInTheDocument();
  });
});
