import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { AboutSettings } from "../components/settings/AboutSettings";
import { GeneralSettings } from "../components/settings/GeneralSettings";
import { UPDATE_CHECK_REQUEST_EVENT } from "../utils/updates";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

function renderGeneralSettings(onLanguageChange = vi.fn()) {
  return render(<GeneralSettings onLanguageChange={onLanguageChange} />);
}

function renderAboutSettings(props: Partial<React.ComponentProps<typeof AboutSettings>> = {}) {
  return render(<AboutSettings {...props} />);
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
    renderAboutSettings();

    const button = await screen.findByRole("button", { name: "Check for updates" });
    expect(screen.queryByText(/Automatic updates are not available/)).not.toBeInTheDocument();
    fireEvent.click(button);
    expect(checkUpdates).toHaveBeenCalledOnce();
    window.removeEventListener(UPDATE_CHECK_REQUEST_EVENT, checkUpdates);
  });

  it("shows the unsupported explanation only for unsupported installations", async () => {
    mocks.invoke.mockResolvedValue("unsupported");
    renderAboutSettings();

    await waitFor(() => expect(screen.getByText(/Automatic updates are not available/)).toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "Check for updates" })).not.toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: "Include beta releases" })).not.toBeInTheDocument();
  });

  it("renders and toggles the opt-in beta release setting", async () => {
    mocks.invoke.mockResolvedValue("windows");
    const onToggle = vi.fn();
    renderAboutSettings({
      includeBetaUpdates: false,
      onToggleIncludeBetaUpdates: onToggle,
    });

    const toggle = await screen.findByRole("switch", { name: "Include beta releases" });
    expect(toggle).not.toBeChecked();
    fireEvent.click(toggle);
    expect(onToggle).toHaveBeenCalledWith(true);
  });

  it("selects and persists a language from the multilingual selector", () => {
    const onLanguageChange = vi.fn();
    renderGeneralSettings(onLanguageChange);

    const selector = screen.getByRole("combobox", { name: "Language" });
    expect(selector).toHaveValue("en");

    fireEvent.change(selector, { target: { value: "tr" } });

    expect(i18n.language).toBe("tr");
    expect(onLanguageChange).toHaveBeenCalledWith("tr");
  });

  it("offers every supported language and enables right-to-left layout for Arabic", () => {
    renderGeneralSettings();

    const selector = screen.getByRole("combobox", { name: "Language" });
    const labels = Array.from(selector.querySelectorAll("option"), (option) => option.textContent);
    expect(labels).toEqual([
      "English",
      "Türkçe",
      "Español",
      "Français",
      "Deutsch",
      "Português",
      "简体中文",
      "Русский",
      "日本語",
      "العربية",
    ]);

    fireEvent.change(selector, { target: { value: "ar" } });
    expect(document.documentElement.lang).toBe("ar");
    expect(document.documentElement.dir).toBe("rtl");
  });
});
