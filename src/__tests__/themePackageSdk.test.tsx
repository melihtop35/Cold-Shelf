import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";
import { AppearanceSettings } from "../components/settings/AppearanceSettings";
import { mockIpc } from "../test/ipcMocks";
import { applyThemePackageRuntime, clearThemePackageRuntime } from "../theme/packageRuntime";
import { DEFAULT_SDK_CONTEXT, interpolateSdkTemplate } from "../theme/sdkContext";
import { ThemeBackgroundLayer } from "../theme/ThemeBackgroundLayer";
import { ThemeComponentHost } from "../theme/ThemeComponentHost";
import { ThemeRuntimeContext } from "../theme/ThemeRuntimeContext";
import type {
  AppSettings,
  ThemePackageImportPreview,
  ThemePackageRuntimePayload,
} from "../types/ipc";

const mocks = vi.hoisted(() => ({
  saveSettings: vi.fn(),
  pickThemePackageImport: vi.fn(),
  installThemePackage: vi.fn(),
  uninstallThemePackage: vi.fn(),
  removeTrustedThemeKey: vi.fn(),
  exportThemeSdkStarter: vi.fn(),
}));

vi.mock("../types/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../types/ipc")>()),
  saveSettings: mocks.saveSettings,
  pickThemePackageImport: mocks.pickThemePackageImport,
  installThemePackage: mocks.installThemePackage,
  uninstallThemePackage: mocks.uninstallThemePackage,
  removeTrustedThemeKey: mocks.removeTrustedThemeKey,
  exportThemeSdkStarter: mocks.exportThemeSdkStarter,
}));

const SAMPLE_RUNTIME: ThemePackageRuntimePayload = {
  themeId: "custom-neon",
  sanitizedCss: `:root[data-theme="custom-neon"][data-code-theme="active"] .card { background-image: url("theme-asset://assets/images/bg.png"); }`,
  assetFilePaths: {
    "assets/images/bg.png": "data:image/png;base64,AAAA",
  },
  fontFaces: [
    {
      family: "Neon Sans",
      assetPath: "assets/fonts/neon.woff2",
      filePath: "data:font/woff2;base64,BBBB",
      mime: "font/woff2",
      weight: "400",
      style: "normal",
    },
  ],
  background: {
    kind: "image",
    assetPath: "assets/images/bg.png",
    filePath: "data:image/png;base64,AAAA",
    mime: "image/png",
    opacity: 0.4,
    blurPx: 8,
    surfaces: ["desktop"],
  },
  components: [
    {
      id: "vault-banner",
      name: "Vault Banner",
      slot: "library_header",
      mode: "declarative",
      heightPx: 56,
      dataScopes: ["theme_tokens"],
      entryPath: "components/vault-banner.json",
      declarativeTree: {
        sdkVersion: 1,
        root: {
          kind: "row",
          gapPx: 8,
          children: [
            { kind: "text", value: "Theme: {{theme.name}}" },
            { kind: "text", value: "Hidden: {{library.totalGames}}" },
          ],
        },
      },
    },
    {
      id: "widget",
      name: "Telemetry Widget",
      slot: "library_footer",
      mode: "sandbox_iframe",
      heightPx: 48,
      dataScopes: ["library_summary"],
      entryPath: "components/widget.html",
      declarativeTree: null,
    },
  ],
  warnings: [],
};

const SAMPLE_PREVIEW: ThemePackageImportPreview = {
  sourcePath: "C:/themes/neon.cstheme",
  theme: {
    id: "custom-neon",
    name: "Neon Vault",
    author: "Melih",
    tokens: {
      accent: "#38bdf8",
      surfaceBase: "#070b14",
      surfacePanel: "#0d1424",
      surfacePlate: "#141d30",
      textPrimary: "#e2e8f0",
      textMuted: "#94a3b8",
      focusRing: "#38bdf8",
      consoleFocus: "#7dd3fc",
    },
    package: {
      formatVersion: 2,
      version: "1.2.0",
      description: "Neon theme package",
      license: "MIT",
      surfaces: ["desktop", "console"],
      permissions: {
        customCss: true,
        customFonts: true,
        customImages: true,
        customVideo: false,
        sandboxComponents: true,
      },
      trustState: "signed_untrusted_key",
      signerKeyId: "0123456789abcdef",
      signerPublicKey: "AAAA",
      hasCustomCss: true,
      assetCount: 2,
      componentCount: 1,
      totalSizeBytes: 24576,
      packageDigest: "abcd",
    },
  },
  contrast: {
    textOnSurface: 14.5,
    mutedOnSurface: 6.4,
    focusOnSurface: 8.2,
    consoleFocusOnSurface: 10.1,
    accentOnSurface: 8.2,
  },
  replacesExisting: false,
  cssRuleCount: 4,
  cssKeyframeCount: 1,
  cssWarnings: ["Clamped z-index 999 to 25 to keep safety dialogs accessible."],
  assets: [],
  components: [
    {
      id: "vault-banner",
      name: "Vault Banner",
      slot: "library_header",
      mode: "declarative",
      entry: "components/vault-banner.json",
      heightPx: 48,
      sha256: "0".repeat(64),
      dataScopes: ["theme_tokens"],
    },
  ],
  trustState: "signed_untrusted_key",
  signerKeyId: "0123456789abcdef",
  signerPublicKey: "AAAA",
};

describe("Phase 2.30 theme package runtime & SDK", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    mocks.saveSettings.mockImplementation(async (s: AppSettings) => s);
    clearThemePackageRuntime(document.documentElement);
  });

  afterEach(() => {
    cleanup();
    clearThemePackageRuntime(document.documentElement);
    vi.clearAllMocks();
  });

  it("injects scoped CSS and @font-face when enabled and clears in Safe Mode", () => {
    const applied = applyThemePackageRuntime(document.documentElement, SAMPLE_RUNTIME, {
      enabled: true,
      safeMode: false,
      expectedThemeId: "custom-neon",
    });
    expect(applied).toBe(true);
    expect(document.documentElement.dataset.codeTheme).toBe("active");
    expect(document.getElementById("coldshelf-custom-theme-fonts")?.textContent).toContain("Neon Sans");
    expect(document.getElementById("coldshelf-custom-theme-css")?.textContent).toContain(
      "data:image/png;base64,AAAA",
    );

    // Safe mode tears down everything immediately.
    const safeApplied = applyThemePackageRuntime(document.documentElement, SAMPLE_RUNTIME, {
      enabled: true,
      safeMode: true,
      expectedThemeId: "custom-neon",
    });
    expect(safeApplied).toBe(false);
    expect(document.documentElement.dataset.codeTheme).toBeUndefined();
    expect(document.getElementById("coldshelf-custom-theme-css")).toBeNull();
    expect(document.getElementById("coldshelf-custom-theme-fonts")).toBeNull();
  });

  it("rejects unsafe CSS fragments at runtime as defense-in-depth", () => {
    const malicious: ThemePackageRuntimePayload = {
      ...SAMPLE_RUNTIME,
      sanitizedCss: `.x { background: url("https://evil.test/a.png"); }`,
    };
    const ok = applyThemePackageRuntime(document.documentElement, malicious, {
      enabled: true,
      safeMode: false,
      expectedThemeId: "custom-neon",
    });
    expect(ok).toBe(false);
    expect(document.getElementById("coldshelf-custom-theme-css")).toBeNull();
  });

  it("renders background images on matching surfaces and suppresses video when motion is reduced", () => {
    const { rerender } = render(
      <ThemeBackgroundLayer
        runtime={SAMPLE_RUNTIME}
        surface="desktop"
        enabled={true}
        safeMode={false}
        motion="full"
      />,
    );
    expect(screen.getByTestId("theme-background-layer")).toBeInTheDocument();

    rerender(
      <ThemeBackgroundLayer
        runtime={SAMPLE_RUNTIME}
        surface="console"
        enabled={true}
        safeMode={false}
        motion="full"
      />,
    );
    expect(screen.queryByTestId("theme-background-layer")).toBeNull();

    const videoRuntime: ThemePackageRuntimePayload = {
      ...SAMPLE_RUNTIME,
      background: {
        ...SAMPLE_RUNTIME.background!,
        kind: "video",
        mime: "video/webm",
        filePath: "data:video/webm;base64,CCCC",
      },
    };
    rerender(
      <ThemeBackgroundLayer
        runtime={videoRuntime}
        surface="desktop"
        enabled={true}
        safeMode={false}
        motion="reduced"
      />,
    );
    expect(screen.queryByTestId("theme-background-layer")).toBeNull();

    rerender(
      <ThemeBackgroundLayer
        runtime={videoRuntime}
        surface="desktop"
        enabled={true}
        safeMode={false}
        motion="full"
      />,
    );
    expect(screen.getByTestId("theme-background-layer")).toBeInTheDocument();
  });

  it("enforces SDK data scopes for declarative nodes and strict iframe sandbox flags", () => {
    expect(
      interpolateSdkTemplate("{{theme.name}} {{library.totalGames}}", {
        ...DEFAULT_SDK_CONTEXT,
        theme: { ...DEFAULT_SDK_CONTEXT.theme, name: "Neon Vault" },
        library: { ...DEFAULT_SDK_CONTEXT.library, totalGames: 42 },
      }, ["theme_tokens"]),
    ).toBe("Neon Vault ");

    render(
      <ThemeRuntimeContext.Provider
        value={{
          runtime: SAMPLE_RUNTIME,
          enabled: true,
          safeMode: false,
          motion: "full",
          context: {
            ...DEFAULT_SDK_CONTEXT,
            theme: { ...DEFAULT_SDK_CONTEXT.theme, name: "Neon Vault" },
            library: { ...DEFAULT_SDK_CONTEXT.library, totalGames: 42 },
          },
        }}
      >
        <ThemeComponentHost slot="library_header" />
        <ThemeComponentHost slot="library_footer" />
      </ThemeRuntimeContext.Provider>,
    );

    expect(screen.getByText("Theme: Neon Vault")).toBeInTheDocument();
    expect(screen.getByText("Hidden:")).toBeInTheDocument();

    const iframe = screen.getByTitle("Telemetry Widget") as HTMLIFrameElement;
    expect(iframe.getAttribute("sandbox")).toBe("allow-scripts");
    expect(iframe.getAttribute("sandbox")).not.toContain("allow-same-origin");
    expect(iframe.getAttribute("referrerpolicy")).toBe("no-referrer");

    // Resize message from iframe window is clamped to 32..=180.
    Object.defineProperty(iframe, "contentWindow", { value: window, configurable: true });
    fireEvent(
      window,
      new MessageEvent("message", {
        source: window,
        data: { type: "coldshelf:sdk:resize", componentId: "widget", height: 999 },
      }),
    );
    expect(iframe.style.height).toBe("180px");
  });

  it("previews .cstheme package trust, permissions, warnings, and installs only after confirmation", async () => {
    mocks.pickThemePackageImport.mockResolvedValue(SAMPLE_PREVIEW);
    const settings: AppSettings = mockIpc.getSettings();
    const updatedSettings: AppSettings = {
      ...settings,
      appearance: {
        ...settings.appearance,
        codeThemesEnabled: true,
        customThemes: [SAMPLE_PREVIEW.theme],
        desktop: { ...settings.appearance.desktop, themeId: "custom-neon" },
      },
    };
    mocks.installThemePackage.mockResolvedValue(updatedSettings);
    const onSaved = vi.fn();

    render(<AppearanceSettings settings={settings} onSettingsSaved={onSaved} />);
    fireEvent.click(screen.getByRole("button", { name: "Import package (.cstheme)" }));

    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Neon Vault");
    expect(dialog).toHaveTextContent("0123456789abcdef");
    expect(dialog).toHaveTextContent("Scoped custom CSS");
    expect(dialog).toHaveTextContent("Clamped z-index 999 to 25");
    expect(mocks.installThemePackage).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("checkbox", { name: /Trust publisher key 0123456789abcdef/i }));
    fireEvent.click(screen.getByRole("button", { name: "Install package" }));

    await waitFor(() => expect(onSaved).toHaveBeenCalledWith(updatedSettings));
    expect(mocks.installThemePackage).toHaveBeenCalledWith(
      "C:/themes/neon.cstheme",
      true,
      true,
      "Melih",
      "desktop",
    );
  });

  it("toggles Safe Mode and uninstalls v2 packages via uninstallThemePackage", async () => {
    const base: AppSettings = mockIpc.getSettings();
    const withPkg: AppSettings = {
      ...base,
      appearance: {
        ...base.appearance,
        codeThemesEnabled: true,
        customThemes: [SAMPLE_PREVIEW.theme],
        trustedThemeKeys: [
          { keyId: "0123456789abcdef", label: "Melih", publicKey: "AAAA" },
        ],
      },
    };
    mocks.uninstallThemePackage.mockResolvedValue(base);
    mocks.removeTrustedThemeKey.mockResolvedValue(withPkg);
    const onSaved = vi.fn();

    render(<AppearanceSettings settings={withPkg} onSettingsSaved={onSaved} />);
    fireEvent.click(screen.getByRole("switch", { name: /Theme safe mode/i }));
    await waitFor(() => expect(mocks.saveSettings).toHaveBeenCalled());
    expect((mocks.saveSettings.mock.calls[0][0] as AppSettings).appearance.themeSafeMode).toBe(true);

    fireEvent.click(screen.getByRole("button", { name: "Delete Neon Vault" }));
    await waitFor(() => expect(mocks.uninstallThemePackage).toHaveBeenCalledWith("custom-neon"));

    fireEvent.click(screen.getByRole("button", { name: "Remove trusted key 0123456789abcdef" }));
    await waitFor(() => expect(mocks.removeTrustedThemeKey).toHaveBeenCalledWith("0123456789abcdef"));
  });
});
