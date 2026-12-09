import { afterEach, describe, expect, it } from "vitest";
import i18n from "../i18n";
import type {
  BundleScenario,
  RestoreResult,
  ShelfHealthReport,
  ShelfRepairReport,
} from "../types/ipc";
import {
  formatDuration,
  formatJobProgressSummary,
  formatLocaleDate,
  getIntlLocale,
  localizeAccountLabel,
  localizeAuthMode,
  localizeBestFitFallback,
  localizeBuildVersion,
  localizeBundleScenario,
  localizeBusType,
  localizeEligibilityReason,
  localizeHealthMessage,
  localizeJobPhase,
  localizeMediaLabel,
  localizeMediaRecommendationLabel,
  localizeMetadataProvider,
  localizePlatform,
  localizeRepairMessage,
  localizeRestorePostAction,
} from "../utils/i18nFormat";

describe("i18nFormat helpers (EN/TR)", () => {
  afterEach(async () => {
    await i18n.changeLanguage("en");
  });

  it("maps every supported language to a regional Intl locale", () => {
    expect(getIntlLocale("en")).toBe("en-US");
    expect(getIntlLocale("tr-TR")).toBe("tr-TR");
    expect(getIntlLocale("es-MX")).toBe("es-ES");
    expect(getIntlLocale("fr")).toBe("fr-FR");
    expect(getIntlLocale("de-AT")).toBe("de-DE");
    expect(getIntlLocale("pt-PT")).toBe("pt-BR");
    expect(getIntlLocale("zh-CN")).toBe("zh-CN");
    expect(getIntlLocale("ru")).toBe("ru-RU");
    expect(getIntlLocale("ja")).toBe("ja-JP");
    expect(getIntlLocale("ar")).toBe("ar-SA");
    expect(getIntlLocale("unsupported")).toBe("en-US");
  });

  it("localizes platforms, bus types, eligibility reasons, job phases, providers, and build versions in TR", async () => {
    await i18n.changeLanguage("tr");
    const t = i18n.t.bind(i18n);

    expect(localizePlatform(t, "windows")).toBe("Windows");
    expect(localizePlatform(t, "linux")).toBe("Linux / Steam Deck");
    expect(localizeBusType(t, "file_backed_virtual")).toBe("Sanal Disk");
    expect(localizeBusType(t, "unknown")).toBe("Bilinmiyor");

    expect(
      localizeEligibilityReason(t, {
        eligibility: "blocked_internal_fixed",
        busType: "nvme",
        eligibilityReason: "Internal fixed drive",
      }),
    ).toContain("Dahili sabit disk (NVMe)");

    expect(localizeJobPhase(t, "archiving")).toBe("Arşivleniyor");
    expect(localizeJobPhase(t, "building_iso")).toBe("ISO Oluşturuluyor");
    expect(localizeJobPhase(t, "vault_packing")).toBe("Kasa Paketleniyor");
    expect(localizeJobPhase(t, "restoring")).toBe("Geri Yükleniyor");
    expect(localizeJobPhase(t, "verifying")).toBe("BLAKE3 Doğrulanıyor");

    expect(localizeMetadataProvider(t, "wikipedia")).toBe("Vikipedi");
    expect(localizeMetadataProvider(t, "epic_graphql")).toBe("Epic Games");
    expect(localizeBuildVersion(t, "unknown")).toBe("Bilinmiyor");
    expect(localizeBuildVersion(t, "cloud")).toBe("Bulutta");
    expect(localizeBuildVersion(t, "1.4.2")).toBe("1.4.2");

    expect(localizeAuthMode(t, "webview_session")).toBe("Uygulama İçi Oturum");
    expect(localizeAccountLabel(t, "gog", "GOG Account")).toBe("GOG Hesabı");
    expect(localizeAccountLabel(t, "gog", "alice_gog")).toBe("alice_gog");
    expect(localizeMediaLabel(t, "ISO (Dvd5)")).toBe("ISO (DVD-5)");
    expect(
      localizeBestFitFallback(t, {
        candidates: [],
        fallbackReason: "No eligible removable drives",
      }),
    ).toContain("çıkarılabilir");
    expect(
      localizeMediaRecommendationLabel(t, {
        preset: "single_drive",
        label: "512 GB External SSD / SD",
        isOptical: false,
      }),
    ).toBe("512 GB Harici SSD / SD");
    expect(formatLocaleDate("2026-11-26T12:00:00Z", "tr")).toBe("26.11.2026");
  });

  it("localizes vault planner scenarios, health reports, and store post-restore notices in TR", async () => {
    await i18n.changeLanguage("tr");
    const t = i18n.t.bind(i18n);

    const sameStore: BundleScenario = {
      id: "auto-same-store-steam",
      kind: "same_store",
      reasonBadge: "same_store",
      title: "Steam Library Vault",
      description: "Packs 3 installed Steam titles together cleanly.",
      suggestedVaultLabel: "Vault - Steam",
      games: [
        {
          game: {
            title: "Alpha",
            store: "steam",
            storeAppId: "1",
            buildVersion: "1.0",
            installPath: "C:\\Games\\Alpha",
            installDirName: "Alpha",
            sizeBytes: 1000,
            platform: "windows",
          },
          estimatedBytes: 800,
          isAnchor: false,
          affinityTag: "steam",
        },
      ],
      totalEstimatedBytes: 800,
      remainingFreeBytes: 200,
      utilizationPct: 80,
    };

    const locSameStore = localizeBundleScenario(t, sameStore);
    expect(locSameStore.title).toBe("Steam Kütüphane Kasası");
    expect(locSameStore.description).toContain("Steam oyununu");
    expect(locSameStore.suggestedVaultLabel).toBe("Kasa - Steam");

    const bestFit: BundleScenario = {
      ...sameStore,
      id: "auto-best-fit",
      kind: "best_fit",
      title: "Space Maximizer (Optimal Fit)",
      description: "Uses 0/1 knapsack",
      suggestedVaultLabel: "Vault - USB-128 Max Fit",
    };
    expect(localizeBundleScenario(t, bestFit, "USB-128").title).toBe(
      "Alan Maksimizasyonu (En İyi Dolum)",
    );

    const health: ShelfHealthReport = {
      volumeDir: "E:\\Vault",
      status: "healthy",
      redundancyPct: 10,
      totalDataShards: 10,
      totalParityShards: 2,
      damagedDataShards: [],
      damagedParityShards: [],
      damagedFiles: [],
      message: "All 10 data shards and 2 parity shards passed BLAKE3 verification.",
    };
    expect(localizeHealthMessage(t, health)).toContain("10 veri parçası");

    const repair: ShelfRepairReport = {
      volumeDir: "E:\\Vault",
      repaired: true,
      repairedDataShards: 1,
      repairedParityShards: 0,
      finalStatus: "healthy",
      message: "Repaired",
    };
    expect(localizeRepairMessage(t, repair)).toContain("1 veri parçası");

    const restore: RestoreResult = {
      archiveId: "a1",
      gameTitle: "Demo Game",
      destinationDir: "D:\\Games\\Demo",
      restoredFiles: 12,
      postAction: {
        message: "Restored Steam manifest...",
        launchUri: "steam://validate/10",
        registrationStatus: "registered",
        requiresLauncherRestart: true,
      },
    };
    expect(localizeRestorePostAction(t, restore, "steam")).toContain("Steam bildirimi");

    const epicRegistered: RestoreResult = {
      archiveId: "a2",
      gameTitle: "20XX",
      destinationDir: "C:\\Users\\Melih\\Epic Games\\TwentyXX",
      restoredFiles: 3743,
      postAction: {
        message: "Registered Epic",
        launchUri: "com.epicgames.launcher://apps/ns%3Aitem%3AQuail?action=launch&silent=true",
        registrationStatus: "registered",
        requiresLauncherRestart: true,
      },
    };
    expect(localizeRestorePostAction(t, epicRegistered)).toContain("Epic Games");
    expect(localizeRestorePostAction(t, epicRegistered)).toContain("yeniden başlatın");

    const gogElevation: RestoreResult = {
      archiveId: "a3",
      gameTitle: "The Coma",
      destinationDir: "C:\\GOG Games\\The Coma",
      restoredFiles: 100,
      postAction: {
        message: "Elevation needed",
        launchUri: "goggalaxy://openGameView/1163487128",
        registrationStatus: "requires_elevation",
        requiresLauncherRestart: false,
      },
    };
    expect(localizeRestorePostAction(t, gogElevation, "gog")).toContain("yönetici izni");

    await i18n.changeLanguage("en");
    const tEn = i18n.t.bind(i18n);
    expect(localizeRestorePostAction(tEn, epicRegistered, "epic")).toContain("Restart Epic Games Launcher");
    expect(localizeRestorePostAction(tEn, gogElevation, "gog")).toContain("administrator permission");
    expect(
      localizeRestorePostAction(
        tEn,
        {
          ...epicRegistered,
          postAction: {
            message: "Manual Epic step",
            launchUri: null,
            registrationStatus: "manual_action_required",
            requiresLauncherRestart: false,
          },
        },
        "epic",
      ),
    ).toContain("resume/verify");
  });

  it("formats durations dynamically in hours, minutes, and seconds for EN and TR", async () => {
    await i18n.changeLanguage("tr");
    const tTr = i18n.t.bind(i18n);
    expect(formatDuration(tTr, 9747)).toBe("2 sa 42 dk 27 sn");
    expect(formatDuration(tTr, 11720)).toBe("3 sa 15 dk 20 sn");
    expect(formatDuration(tTr, 3600)).toBe("1 sa");
    expect(formatDuration(tTr, 125)).toBe("2 dk 5 sn");
    expect(formatDuration(tTr, 60)).toBe("1 dk");
    expect(formatDuration(tTr, 45)).toBe("45 sn");
    expect(formatDuration(tTr, 0)).toBe("0 sn");
    expect(formatDuration(tTr, null)).toBe("hesaplanıyor...");

    await i18n.changeLanguage("en");
    const tEn = i18n.t.bind(i18n);
    expect(formatDuration(tEn, 9747)).toBe("2h 42m 27s");
    expect(formatDuration(tEn, 11720)).toBe("3h 15m 20s");
    expect(formatDuration(tEn, 3600)).toBe("1h");
    expect(formatDuration(tEn, 125)).toBe("2m 5s");
    expect(formatDuration(tEn, 45)).toBe("45s");
    expect(formatDuration(tEn, 0)).toBe("0s");
    expect(formatDuration(tEn, undefined)).toBe("calculating...");
  });

  it("formats file-count phases with file counts and byte phases with byte units", async () => {
    await i18n.changeLanguage("en");
    const tEn = i18n.t.bind(i18n);
    expect(
      formatJobProgressSummary(tEn, {
        phase: "backing_up_and_installing",
        bytesProcessed: 120,
        totalBytes: 3746,
        bytesPerSec: 0,
        etaSeconds: null,
      }),
    ).toBe("120 / 3746 files");
    expect(
      formatJobProgressSummary(tEn, {
        phase: "restoring",
        bytesProcessed: 1024 * 1024,
        totalBytes: 4 * 1024 * 1024,
        bytesPerSec: 0,
        etaSeconds: null,
      }),
    ).toBe("1.00 MiB / 4.00 MiB");

    await i18n.changeLanguage("tr");
    const tTr = i18n.t.bind(i18n);
    expect(
      formatJobProgressSummary(tTr, {
        phase: "cleaning_workspace",
        bytesProcessed: 400,
        totalBytes: 1000,
        bytesPerSec: 0,
        etaSeconds: null,
      }),
    ).toBe("400 / 1000 dosya");
  });
});
