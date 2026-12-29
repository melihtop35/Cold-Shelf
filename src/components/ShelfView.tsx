import {
  AlertTriangle,
  Box,
  Disc3,
  HardDrive,
  LayoutGrid,
  Library,
  Loader2,
  Paintbrush,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../hooks/useGamepad";
import { useTaskProgress } from "../hooks/useTaskProgress";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";
import {
  archiveAvailable,
  deleteShelfArchive,
  formatBytes,
  listSavedPrintDesigns,
  savePrintDesign,
  type BoxArtDesign,
  type BoxArtTemplate,
  type SavedPrintDesign,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";
import {
  extractAmbientPalette,
  getCachedAmbientPalette,
  type AmbientPalette,
} from "../utils/ambientPalette";
import { resolveCachedImageDataUrl, useCachedImageDataUrl } from "../utils/artworkCache";
import { formatLocaleDate, localizeMediaLabel } from "../utils/i18nFormat";
import { playConsoleSelectSound } from "../utils/soundFx";
import {
  activateFocusedElement,
  focusFirstInScope,
  moveSpatialFocus,
  scrollActiveScope,
} from "../utils/gamepadSpatialNav";
import { BoxArt3DViewer } from "./print-studio/BoxArt3DViewer";
import { ArchiveHealthDashboard } from "./ArchiveHealthDashboard";
import { GameRecoverabilityOverview } from "./GameRecoverabilityOverview";
import { ThemeComponentHost } from "../theme/ThemeComponentHost";
import { buildAutoDesign, normalizeBoxArtDesign } from "./print-studio/templates";

interface ShelfViewProps {
  games: UnifiedGameEntry[];
  soundEnabled: boolean;
  dynamicAmbientLighting: boolean;
  designsVersion?: number;
  onFocusGame: (
    title: string,
    store: StoreKind,
    appId: string,
    imagePath?: string | null,
  ) => void;
  onRestoreArchivePath: (path: string) => void;
  onPrintBoxArt: (game: UnifiedGameEntry, existingDesignId?: string | null) => void;
  onInspectMediaPath: (path: string) => void;
  onShelfChanged?: () => void;
  gamepadEnabled?: boolean;
}

export type ShelfRackViewMode = "spines" | "showcase";

interface ParsedSavedDesign {
  saved: SavedPrintDesign;
  design: BoxArtDesign;
}

const SPINE_STRIPES = [
  "#F59E0B",
  "#10B981",
  "#F97316",
  "#2DD4BF",
  "#F43F5E",
];

function inferMediaTypeTag(mediaLabel: string, archivePath: string): string {
  const lower = `${mediaLabel} ${archivePath}`.toLowerCase();
  if (lower.includes(".iso") || lower.includes("dvd") || lower.includes("bd")) return "ISO";
  if (lower.includes("sd")) return "SD";
  return "USB";
}

function spineDimensionsClass(template?: BoxArtTemplate): string {
  switch (template) {
    case "dvd_case":
      return "h-[22rem] w-[5.4rem] sm:h-[25rem] sm:w-[5.9rem]";
    case "cd_jewel":
      return "h-[17.5rem] w-[5.5rem] sm:h-[19.5rem] sm:w-[6rem]";
    case "game_card":
      return "h-[16rem] w-[4.6rem] sm:h-[18rem] sm:w-[5rem]";
    case "papercraft_insert":
      return "h-[20.5rem] w-[5.1rem] sm:h-[23rem] sm:w-[5.5rem]";
    case "sticker_sheet":
      return "h-[19.5rem] w-[4.9rem] sm:h-[22rem] sm:w-[5.3rem]";
    case "bluray_case":
    default:
      return "h-[21rem] w-[5.25rem] sm:h-[24rem] sm:w-[5.75rem]";
  }
}

function showcaseDimensionsClass(template?: BoxArtTemplate): string {
  switch (template) {
    case "cd_jewel":
      return "h-[15.5rem] w-[13.5rem] sm:h-[17rem] sm:w-[14.75rem]";
    case "game_card":
      return "h-[16rem] w-[11rem] sm:h-[17.5rem] sm:w-[12rem]";
    case "dvd_case":
      return "h-[20.5rem] w-[14rem] sm:h-[22.5rem] sm:w-[15rem]";
    default:
      return "h-[19.5rem] w-[13.5rem] sm:h-[21.5rem] sm:w-[14.5rem]";
  }
}

function designFontClass(fontFamily?: string): string {
  switch (fontFamily) {
    case "serif":
      return "font-serif";
    case "mono":
      return "font-mono";
    default:
      return "font-sans";
  }
}

interface ShelfItemProps {
  game: UnifiedGameEntry;
  idx: number;
  isSelected: boolean;
  dynamicAmbientLighting: boolean;
  customDesign: BoxArtDesign | null;
  viewMode: ShelfRackViewMode;
  registerRef: (idx: number, el: HTMLButtonElement | null) => void;
  onHoverChange: (idx: number | null) => void;
  onSelect: (idx: number, openInspector: boolean) => void;
}

const ShelfRackItem = memo(function ShelfRackItem({
  game,
  idx,
  isSelected,
  dynamicAmbientLighting,
  customDesign,
  viewMode,
  registerRef,
  onHoverChange,
  onSelect,
}: ShelfItemProps) {
  const { t } = useTranslation();
  const rec = game.shelfArchives[0];
  const mediaTag = inferMediaTypeTag(rec.mediaLabel, rec.archivePath);
  const catNum = customDesign?.catalogNumber || `#${String(idx + 1).padStart(3, "0")}`;
  const defaultAccent = SPINE_STRIPES[idx % SPINE_STRIPES.length];

  const coverPath =
    customDesign?.coverImagePath ??
    game.metadata?.coverPath ??
    customDesign?.heroImagePath ??
    game.metadata?.heroPath ??
    game.metadata?.iconPath ??
    null;
  const spineArtPath = customDesign?.spineImagePath ?? coverPath;
  const artUrl = useCachedImageDataUrl(viewMode === "spines" ? spineArtPath : coverPath);
  const logoUrl = useCachedImageDataUrl(customDesign?.logoImagePath ?? game.metadata?.logoPath ?? null);

  const [palette, setPalette] = useState<AmbientPalette | null>(() =>
    getCachedAmbientPalette(coverPath),
  );

  useEffect(() => {
    setPalette(getCachedAmbientPalette(coverPath));
  }, [coverPath]);

  const ensurePalette = useCallback(() => {
    if (!dynamicAmbientLighting || !coverPath || palette) return;
    const cached = getCachedAmbientPalette(coverPath);
    if (cached) {
      setPalette(cached);
      return;
    }
    void resolveCachedImageDataUrl(coverPath).then((dataUrl) => {
      if (!dataUrl) return;
      void extractAmbientPalette(dataUrl, coverPath).then((extracted) => {
        setPalette(extracted);
      });
    });
  }, [dynamicAmbientLighting, coverPath, palette]);

  useEffect(() => {
    if (isSelected) {
      ensurePalette();
    }
  }, [isSelected, ensurePalette]);

  const itemStyle = useMemo(() => {
    const style: Record<string, string> = {
      animationDelay: `${Math.min(idx, 12) * 35}ms`,
    };
    if (dynamicAmbientLighting && palette) {
      style["--card-primary"] = palette.primaryRgb;
      style["--card-glow"] = palette.glowRgb;
    }
    if (customDesign) {
      style["--spine-bg"] = customDesign.palette.surface;
      style["--spine-alt"] = customDesign.palette.surfaceAlt;
      style["--spine-accent"] = customDesign.palette.accent;
      style["--spine-plastic"] = customDesign.casePlasticColor;
      style["--spine-border"] = `${customDesign.palette.accent}66`;
    } else {
      style["--spine-accent"] = defaultAccent;
    }
    return style as CSSProperties;
  }, [idx, dynamicAmbientLighting, palette, customDesign, defaultAccent]);

  const accentColor = customDesign?.palette.accent ?? defaultAccent;
  const badgeBg = customDesign?.palette.badgeBg ?? defaultAccent;
  const badgeText = customDesign?.palette.badgeText ?? "#090A0D";
  const textPrimary = customDesign?.palette.textPrimary ?? "#F4F5F8";
  const displayTitle = customDesign?.title || game.title;
  const fontCls = designFontClass(customDesign?.fontFamily);

  if (viewMode === "showcase") {
    return (
      <button
        ref={(el) => registerRef(idx, el)}
        type="button"
        aria-label={game.title}
        style={itemStyle}
        data-selected={isSelected ? "true" : undefined}
        onMouseEnter={() => {
          ensurePalette();
          onHoverChange(idx);
        }}
        onMouseLeave={() => onHoverChange(null)}
        onClick={() => onSelect(idx, true)}
        onFocus={() => {
          ensurePalette();
          onSelect(idx, false);
        }}
        className={`shelf-showcase-card group relative flex shrink-0 overflow-hidden rounded-[4px] border text-left shadow-xl ${showcaseDimensionsClass(
          customDesign?.template,
        )}`}
      >
        {/* Molded Spine Hinge Edge */}
        <div
          className="relative z-10 flex h-full w-3 shrink-0 flex-col items-center justify-between border-r border-black/40 py-2"
          style={{ backgroundColor: customDesign?.casePlasticColor ?? "#14161c" }}
        >
          <span
            className="h-2.5 w-1.5 rounded-[1px]"
            style={{ backgroundColor: accentColor }}
          />
          <span className="h-6 w-px bg-white/25" />
          <span className="h-1.5 w-1.5 rounded-full bg-white/25" />
        </div>

        {/* Cover Surface */}
        <div
          className="relative flex min-w-0 flex-1 flex-col justify-between overflow-hidden"
          style={{
            backgroundColor: customDesign?.palette.surface ?? "#0D0F14",
            borderColor: accentColor,
          }}
        >
          {artUrl && (
            <img
              src={artUrl}
              alt=""
              aria-hidden="true"
              decoding="async"
              className="absolute inset-0 h-full w-full object-cover opacity-80 transition-transform duration-500 group-hover:scale-105"
            />
          )}
          <div
            className="absolute inset-0"
            style={{
              background:
                "linear-gradient(180deg, rgba(9,10,13,0.72) 0%, rgba(9,10,13,0.12) 42%, rgba(9,10,13,0.88) 100%)",
            }}
          />
          <div className="shelf-showcase-sheen pointer-events-none absolute inset-0" />

          {/* Header Bar */}
          <div
            className="relative z-10 flex items-center justify-between px-2.5 py-1.5 font-mono text-[9px] font-bold tracking-wider"
            style={{
              borderBottom: `1px solid ${accentColor}55`,
              backgroundColor: "rgba(9,10,13,0.76)",
              color: accentColor,
            }}
          >
            <span className="truncate">{t(`stores.${game.store}`)}</span>
            <span
              className="rounded-[2px] px-1.5 py-0.5 text-[8px] font-black"
              style={{ backgroundColor: badgeBg, color: badgeText }}
            >
              {catNum}
            </span>
          </div>

          {/* Center Logo or Title */}
          <div className="relative z-10 my-auto px-2.5 text-center">
            {logoUrl ? (
              <img
                src={logoUrl}
                alt=""
                aria-hidden="true"
                className="mx-auto max-h-14 max-w-[85%] object-contain drop-shadow-[0_2px_8px_rgba(0,0,0,0.9)]"
              />
            ) : (
              !artUrl && <Disc3 className="mx-auto h-9 w-9 text-amber-400" aria-hidden="true" />
            )}
          </div>

          {/* Bottom Collector Footer */}
          <div className="relative z-10 border-t border-white/15 bg-black/75 px-2.5 py-2 backdrop-blur-[2px]">
            <p
              className={`truncate text-xs font-extrabold leading-tight ${fontCls}`}
              style={{ color: textPrimary }}
            >
              {displayTitle}
            </p>
            <div className="mt-1 flex items-center justify-between font-mono text-[9px] text-zinc-400">
              <span>{rec.vaultLabel ? `V:${mediaTag}` : mediaTag}</span>
              {customDesign && (
                <span style={{ color: accentColor }}>
                  {t(`views.shelf.templateShort.${customDesign.template}`, {
                    defaultValue: "Case",
                  })}
                </span>
              )}
            </div>
          </div>
        </div>
      </button>
    );
  }

  return (
    <button
      ref={(el) => registerRef(idx, el)}
      type="button"
      aria-label={game.title}
      style={itemStyle}
      data-selected={isSelected ? "true" : undefined}
      onMouseEnter={() => {
        ensurePalette();
        onHoverChange(idx);
      }}
      onMouseLeave={() => onHoverChange(null)}
      onClick={() => onSelect(idx, true)}
      onFocus={() => {
        ensurePalette();
        onSelect(idx, false);
      }}
      className={`shelf-spine-card group relative flex shrink-0 flex-col overflow-hidden rounded-[3px] border text-left ${spineDimensionsClass(
        customDesign?.template,
      )}`}
    >
      {/* Molded Top Plastic Cap */}
      <div className="shelf-spine-plastic-cap shrink-0" />

      {/* Catalog Header Stamp */}
      <div
        className="shelf-spine-stamp relative z-10 w-full px-1 py-1.5 text-center"
        style={{ backgroundColor: badgeBg, color: badgeText }}
      >
        <p className="font-mono text-[9px] font-black tracking-[0.12em]">
          {t("views.shelf.spineVaultTag")}
        </p>
        <p className="font-mono text-[10px] font-extrabold">{catNum}</p>
      </div>

      {/* Spine Art Window */}
      <div className="shelf-spine-art relative h-18 shrink-0 overflow-hidden sm:h-20">
        {artUrl && (
          <img
            src={artUrl}
            alt=""
            aria-hidden="true"
            decoding="async"
            className="absolute inset-0 h-full w-full object-cover"
          />
        )}
        <div className="shelf-spine-art-shade absolute inset-0" />
        <div
          className="absolute inset-x-0 bottom-0 h-0.5"
          style={{ backgroundColor: accentColor }}
        />
      </div>

      {/* Vertical Spine Title */}
      <div className="shelf-spine-title relative flex min-h-0 flex-1 items-center justify-center overflow-hidden px-1.5">
        <span
          className={`[writing-mode:vertical-rl] rotate-180 truncate text-[13px] tracking-wide sm:text-sm ${
            customDesign?.spineTitleBold !== false ? "font-bold" : "font-medium"
          } ${fontCls}`}
          style={{ color: textPrimary }}
        >
          {displayTitle}
        </span>
      </div>

      {/* Store & Media Tag */}
      <div className="shelf-spine-label relative z-10 border-t px-1 py-2 text-center font-mono">
        <p className="truncate text-[10px] font-bold uppercase" style={{ color: accentColor }}>
          {t(`stores.${game.store}`)}
        </p>
        <p className="mt-0.5 truncate text-[10px] font-semibold tracking-wide text-zinc-200">
          {rec.vaultLabel ? `V:${mediaTag}` : mediaTag}
        </p>
      </div>
    </button>
  );
});

export function ShelfView({
  games,
  soundEnabled,
  dynamicAmbientLighting,
  designsVersion = 0,
  onFocusGame,
  onRestoreArchivePath,
  onPrintBoxArt,
  onInspectMediaPath,
  onShelfChanged,
  gamepadEnabled = true,
}: ShelfViewProps) {
  const { t, i18n } = useTranslation();
  const shelfGames = useMemo(
    () => games.filter((g) => g.status.archivedOnShelf && g.shelfArchives.length > 0),
    [games],
  );
  const shelfArchives = useMemo(() => {
    const seen = new Set<string>();
    return shelfGames.flatMap((game) => game.shelfArchives).filter((archive) => {
      const key = `${archive.archiveId}\0${archive.archivePath}`;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
  }, [shelfGames]);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [selectedArchive, setSelectedArchive] = useState<{ gameKey: string; archiveId: string } | null>(null);
  const [hoveredIndex, setHoveredIndex] = useState<number | null>(null);
  const [viewMode, setViewMode] = useState<ShelfRackViewMode>("spines");
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [flipped, setFlipped] = useState(false);
  const [inspect3d, setInspect3d] = useState(false);
  const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
  const [deleteFilesFromDisk, setDeleteFilesFromDisk] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const deleteProgress = useTaskProgress("delete_archive", deleting);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);
  const [errorNotice, setErrorNotice] = useState<string | null>(null);

  // All saved designs grouped by gameKey (newest first) + per-game active override ID
  const [savedByGame, setSavedByGame] = useState<Record<string, ParsedSavedDesign[]>>({});
  const [activeDesignOverrides, setActiveDesignOverrides] = useState<Record<string, string>>({});

  // Spotlight & pointer tilt refs
  const rackInteriorRef = useRef<HTMLDivElement | null>(null);
  const inspectorRef = useRef<HTMLElement | null>(null);
  const itemRefs = useRef<Map<number, HTMLButtonElement | null>>(new Map());
  const [spotlightX, setSpotlightX] = useState<number | null>(null);
  const [caseTilt, setCaseTilt] = useState({ rx: 0, ry: 0, sx: 50, sy: 30 });

  const loadDesigns = useCallback(async () => {
    try {
      const list = await listSavedPrintDesigns();
      const grouped: Record<string, ParsedSavedDesign[]> = {};
      for (const item of list) {
        try {
          const parsed = normalizeBoxArtDesign(
            JSON.parse(item.designJson) as Partial<BoxArtDesign>,
          );
          const entry: ParsedSavedDesign = {
            saved: item,
            design: { ...parsed, designId: item.designId },
          };
          if (!grouped[item.gameKey]) {
            grouped[item.gameKey] = [];
          }
          grouped[item.gameKey].push(entry);
        } catch {
          // ignore malformed design JSON
        }
      }
      setSavedByGame(grouped);
    } catch {
      // keep existing designs on transient failure
    }
  }, []);

  useEffect(() => {
    void loadDesigns();
  }, [loadDesigns, designsVersion]);

  const registerItemRef = useCallback((idx: number, el: HTMLButtonElement | null) => {
    if (el) {
      itemRefs.current.set(idx, el);
    } else {
      itemRefs.current.delete(idx);
    }
  }, []);

  // Recompute spotlight position whenever hovered/selected item or viewMode changes
  useEffect(() => {
    const targetIdx = hoveredIndex ?? selectedIndex;
    const itemEl = itemRefs.current.get(targetIdx);
    const containerEl = rackInteriorRef.current;
    if (!itemEl || !containerEl) {
      setSpotlightX(null);
      return;
    }
    const left = itemEl.offsetLeft + itemEl.offsetWidth / 2 - containerEl.scrollLeft;
    if (left > 0) {
      setSpotlightX(left);
    }
  }, [hoveredIndex, selectedIndex, viewMode, shelfGames.length]);

  const getActiveDesignForGame = useCallback(
    (game: UnifiedGameEntry | null): {
      design: BoxArtDesign | null;
      savedList: ParsedSavedDesign[];
      activeSaved: ParsedSavedDesign | null;
      isDefaultOverride: boolean;
    } => {
      if (!game) {
        return { design: null, savedList: [], activeSaved: null, isDefaultOverride: false };
      }
      const key = `${game.store}:${game.storeAppId}`;
      const savedList = savedByGame[key] ?? [];
      const overrideId = activeDesignOverrides[key];
      if (overrideId === "__default__") {
        return { design: null, savedList, activeSaved: null, isDefaultOverride: true };
      }
      const matched = overrideId
        ? savedList.find((s) => s.saved.designId === overrideId) ?? savedList[0] ?? null
        : savedList[0] ?? null;
      return {
        design: matched?.design ?? null,
        savedList,
        activeSaved: matched,
        isDefaultOverride: false,
      };
    },
    [savedByGame, activeDesignOverrides],
  );

  const selectedGame = shelfGames[selectedIndex] ?? null;
  const selectedBundle = useMemo(
    () => getActiveDesignForGame(selectedGame),
    [getActiveDesignForGame, selectedGame],
  );

  const selectedDesign = useMemo(() => {
    if (!selectedGame) return null;
    if (selectedBundle.design) return selectedBundle.design;
    return buildAutoDesign(selectedGame, `#${String(selectedIndex + 1).padStart(3, "0")}`);
  }, [selectedGame, selectedBundle.design, selectedIndex]);

  // Resolve artwork preferring the active BoxArtDesign slots, falling back to game metadata
  const coverUrl = useCachedImageDataUrl(
    selectedDesign?.coverImagePath ?? selectedGame?.metadata?.coverPath,
  );
  const heroUrl = useCachedImageDataUrl(
    selectedDesign?.heroImagePath ??
      selectedDesign?.coverImagePath ??
      selectedGame?.metadata?.heroPath ??
      selectedGame?.metadata?.coverPath,
  );
  const logoUrl = useCachedImageDataUrl(
    selectedDesign?.logoImagePath ?? selectedGame?.metadata?.logoPath,
  );
  const backBgUrl = useCachedImageDataUrl(selectedDesign?.backBgImagePath ?? null);

  const selectedGameKey = selectedGame ? `${selectedGame.store}:${selectedGame.storeAppId}` : null;
  const activeArchive = selectedGame?.shelfArchives.find(
    (archive) => selectedArchive?.gameKey === selectedGameKey && archive.archiveId === selectedArchive.archiveId,
  ) ?? selectedGame?.shelfArchives[0] ?? null;
  const [archiveAvailability, setArchiveAvailability] = useState<boolean | null>(null);
  const [availabilityError, setAvailabilityError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    setArchiveAvailability(null);
    setAvailabilityError(null);
    if (inspectorOpen && activeArchive) {
      void archiveAvailable(activeArchive.archivePath).then((available) => {
        if (active) setArchiveAvailability(available);
      }).catch((err: unknown) => {
        if (active) setAvailabilityError(err instanceof Error ? err.message : String(err));
      });
    }
    return () => { active = false; };
  }, [inspectorOpen, activeArchive?.archivePath]);
  const vaultSiblings = useMemo(() => {
    if (!activeArchive?.vaultId) return [];
    return shelfGames.filter((g) =>
      g.shelfArchives.some((a) => a.vaultId && a.vaultId === activeArchive.vaultId),
    );
  }, [activeArchive, shelfGames]);

  useEffect(() => {
    if (selectedIndex >= shelfGames.length && shelfGames.length > 0) {
      setSelectedIndex(0);
    }
  }, [selectedIndex, shelfGames.length]);

  const selectAndFocus = useCallback(
    (idx: number, openInspector = false) => {
      if (shelfGames.length === 0) return;
      const bounded = (idx + shelfGames.length) % shelfGames.length;
      setSelectedIndex(bounded);
      const g = shelfGames[bounded];
      playConsoleSelectSound(soundEnabled);
      const bundle = getActiveDesignForGame(g);
      onFocusGame(
        g.title,
        g.store,
        g.storeAppId,
        bundle.design?.coverImagePath ??
          g.metadata?.coverPath ??
          g.metadata?.heroPath ??
          g.metadata?.iconPath ??
          null,
      );
      if (openInspector) {
        setFlipped(false);
        setDeleteConfirmOpen(false);
        setDeleteFilesFromDisk(false);
        setErrorNotice(null);
        setInspectorOpen(true);
      }
    },
    [onFocusGame, shelfGames, soundEnabled, getActiveDesignForGame],
  );

  const handleActivateSavedVariant = useCallback(
    async (game: UnifiedGameEntry, targetId: string) => {
      const key = `${game.store}:${game.storeAppId}`;
      setActiveDesignOverrides((prev) => ({ ...prev, [key]: targetId }));
      if (targetId === "__default__") return;
      const list = savedByGame[key] ?? [];
      const found = list.find((s) => s.saved.designId === targetId);
      if (!found) return;
      try {
        await savePrintDesign(found.design, found.saved.pdfPath ?? null);
        await loadDesigns();
      } catch {
        // Keep local override active even if touch-save fails in preview
      }
    },
    [savedByGame, loadDesigns],
  );

  const handleConfirmDelete = async () => {
    if (!selectedGame || !activeArchive) return;
    setDeleting(true);
    setErrorNotice(null);
    setStatusNotice(null);
    try {
      const res = await deleteShelfArchive(activeArchive.archiveId, deleteFilesFromDisk);
      setDeleteConfirmOpen(false);
      setDeleteFilesFromDisk(false);
      if (selectedGame.shelfArchives.length <= 1) {
        setInspectorOpen(false);
        setInspect3d(false);
      }
      if (deleteFilesFromDisk && res.storageWasOffline) {
        setStatusNotice(
          t("views.shelf.deleteSuccessStorageOffline", { title: selectedGame.title }),
        );
      } else if (res.deletedFromStorage) {
        setStatusNotice(
          t("views.shelf.deleteSuccessWithStorage", { title: selectedGame.title }),
        );
      } else {
        setStatusNotice(
          t("views.shelf.deleteSuccessCatalogOnly", { title: selectedGame.title }),
        );
      }
      onShelfChanged?.();
    } catch (err) {
      setErrorNotice(err instanceof Error ? err.message : String(err));
    } finally {
      setDeleting(false);
    }
  };

  const handleInspectorPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const nx = (e.clientX - rect.left) / rect.width;
    const ny = (e.clientY - rect.top) / rect.height;
    setCaseTilt({
      rx: Number(((0.5 - ny) * 12).toFixed(2)),
      ry: Number(((nx - 0.5) * 14).toFixed(2)),
      sx: Number((nx * 100).toFixed(1)),
      sy: Number((ny * 100).toFixed(1)),
    });
  };

  const resetInspectorTilt = () => setCaseTilt({ rx: 0, ry: 0, sx: 50, sy: 30 });

  useGamepad(
    (action) => {
      if (action === "scroll_up") {
        scrollActiveScope(-140);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(140);
        return true;
      }
      if (deleteConfirmOpen) {
        if (action === "cancel") {
          if (!deleting) {
            setDeleteConfirmOpen(false);
          }
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(action);
          return true;
        }
        if (action === "confirm") {
          activateFocusedElement();
          return true;
        }
        return false;
      }
      if (inspectorOpen) {
        const scope = inspectorRef.current ?? undefined;
        if (action === "cancel") {
          setInspectorOpen(false);
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(action, scope);
          return true;
        }
        if (action === "confirm") {
          const active =
            typeof document !== "undefined" && document.activeElement instanceof HTMLElement
              ? document.activeElement
              : null;
          if (active && scope?.contains(active)) {
            activateFocusedElement(scope);
          } else {
            setFlipped((f) => !f);
          }
          return true;
        }
        return false;
      }
      if (shelfGames.length === 0) return false;
      if (action === "left") {
        selectAndFocus(selectedIndex - 1);
        return true;
      }
      if (action === "right") {
        selectAndFocus(selectedIndex + 1);
        return true;
      }
      if (action === "confirm") {
        setFlipped(false);
        setInspectorOpen(true);
        if (typeof document !== "undefined" && document.documentElement.dataset.inputMode === "gamepad") {
          window.requestAnimationFrame(() => {
            focusFirstInScope(inspectorRef.current ?? undefined);
          });
        }
        return true;
      }
      return false;
    },
    { priority: 50, enabled: gamepadEnabled },
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (shelfGames.length === 0) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        selectAndFocus(selectedIndex - 1);
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        selectAndFocus(selectedIndex + 1);
      } else if (e.key === "Enter" && !inspectorOpen) {
        setFlipped(false);
        setInspectorOpen(true);
      } else if (e.key === "Escape" && inspectorOpen && !deleting) {
        setInspectorOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [shelfGames.length, selectedIndex, inspectorOpen, deleting, selectAndFocus]);

  if (shelfGames.length === 0) {
    return (
      <div className="space-y-4">
        <ThemeComponentHost slot="shelf_header" />
        {statusNotice && (
          <div className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-200">
            {statusNotice}
          </div>
        )}
        <div
          data-testid="shelf-empty-state"
          className="shelf-rack rounded-md p-4 sm:p-6"
        >
          <div className="shelf-rack-interior flex flex-col items-center justify-center gap-4 px-6 py-14 text-center">
            <div className="console-chamfer-sm flex h-16 w-16 items-center justify-center border border-amber-500/40 bg-amber-500/10 text-amber-400 shadow-lg">
              <Disc3 className="h-8 w-8" aria-hidden="true" />
            </div>
            <div className="max-w-lg space-y-1.5">
              <p className="text-base font-bold text-white">{t("views.shelf.emptyTitle")}</p>
              <p className="text-xs leading-relaxed text-zinc-300">{t("views.shelf.emptyBody")}</p>
            </div>
            <div className="mt-2 grid w-full max-w-2xl gap-2.5 text-left sm:grid-cols-3">
              <div className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)]/90 p-3">
                <p className="font-mono text-[10px] font-bold uppercase tracking-wider text-amber-300">
                  {t("views.shelf.emptySteps.step1Title")}
                </p>
                <p className="mt-1 text-[11px] leading-snug text-zinc-300">
                  {t("views.shelf.emptySteps.step1Body")}
                </p>
              </div>
              <div className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)]/90 p-3">
                <p className="font-mono text-[10px] font-bold uppercase tracking-wider text-amber-300">
                  {t("views.shelf.emptySteps.step2Title")}
                </p>
                <p className="mt-1 text-[11px] leading-snug text-zinc-300">
                  {t("views.shelf.emptySteps.step2Body")}
                </p>
              </div>
              <div className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)]/90 p-3">
                <p className="font-mono text-[10px] font-bold uppercase tracking-wider text-amber-300">
                  {t("views.shelf.emptySteps.step3Title")}
                </p>
                <p className="mt-1 text-[11px] leading-snug text-zinc-300">
                  {t("views.shelf.emptySteps.step3Body")}
                </p>
              </div>
            </div>
          </div>
          <div className="shelf-ledge h-4 rounded-b-sm" />
        </div>
      </div>
    );
  }

  const catalogIdText =
    selectedDesign?.catalogNumber || `#${String(selectedIndex + 1).padStart(3, "0")}`;
  const ratioPct =
    activeArchive && activeArchive.originalSizeBytes > 0
      ? Math.round((activeArchive.compressedSizeBytes / activeArchive.originalSizeBytes) * 100)
      : 100;

  const frontAccent = selectedDesign?.palette.accent ?? "#F59E0B";
  const frontSurface = selectedDesign?.palette.surface ?? "#0D0F14";
  const backSurface = selectedDesign?.palette.surfaceAlt ?? "#090A0D";
  const frontText = selectedDesign?.palette.textPrimary ?? "#FFFFFF";
  const backMuted = selectedDesign?.palette.textMuted ?? "#A1A1AA";
  const badgeBg = selectedDesign?.palette.badgeBg ?? frontAccent;
  const badgeText = selectedDesign?.palette.badgeText ?? "#090A0D";
  const activeFrontCover = coverUrl ?? heroUrl;
  const frontDescription =
    selectedDesign?.subtitle ||
    selectedDesign?.description ||
    selectedGame?.metadata?.description ||
    null;

  return (
    <div className="space-y-5">
      <ThemeComponentHost slot="shelf_header" />
      <ArchiveHealthDashboard archives={shelfArchives} onInspect={onInspectMediaPath} />
      {statusNotice && (
        <div className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-200">
          {statusNotice}
        </div>
      )}
      {errorNotice && (
        <div className="rounded-sm border border-rose-500/40 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-200">
          {errorNotice}
        </div>
      )}

      {/* Rack Control Bar: Hint + Display Mode Switcher + Counter */}
      <div className="flex flex-wrap items-center justify-between gap-3 font-mono text-xs text-zinc-400">
        <span>{t("views.shelf.keyboardHint")}</span>
        <div className="flex items-center gap-3">
          <div
            role="group"
            aria-label={t("views.shelf.viewModeSpines")}
            className="inline-flex rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-0.5 text-[11px]"
          >
            <button
              type="button"
              aria-pressed={viewMode === "spines"}
              onClick={() => setViewMode("spines")}
              className={`inline-flex items-center gap-1.5 rounded-sm px-2.5 py-1 font-medium transition-colors ${
                viewMode === "spines"
                  ? "bg-amber-500 text-zinc-950 font-bold"
                  : "text-zinc-300 hover:text-white"
              }`}
            >
              <Library className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.shelf.viewModeSpines")}
            </button>
            <button
              type="button"
              aria-pressed={viewMode === "showcase"}
              onClick={() => setViewMode("showcase")}
              className={`inline-flex items-center gap-1.5 rounded-sm px-2.5 py-1 font-medium transition-colors ${
                viewMode === "showcase"
                  ? "bg-amber-500 text-zinc-950 font-bold"
                  : "text-zinc-300 hover:text-white"
              }`}
            >
              <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.shelf.viewModeShowcase")}
            </button>
          </div>
          <span>
            {selectedIndex + 1} / {shelfGames.length}
          </span>
        </div>
      </div>

      {/* Physical Shelf Cabinet */}
      <div className="shelf-rack rounded-md p-3 sm:p-5">
        <div
          ref={rackInteriorRef}
          onScroll={() => {
            const targetIdx = hoveredIndex ?? selectedIndex;
            const itemEl = itemRefs.current.get(targetIdx);
            const containerEl = rackInteriorRef.current;
            if (itemEl && containerEl && itemEl.offsetLeft > 0) {
              setSpotlightX(
                itemEl.offsetLeft + itemEl.offsetWidth / 2 - containerEl.scrollLeft,
              );
            }
          }}
          className="shelf-rack-interior flex items-end gap-2.5 overflow-x-auto px-3 pb-5 pt-7 sm:gap-3 sm:px-5 sm:pb-6 sm:pt-8"
        >
          {/* Gliding Overhead Warm Collector Spotlight */}
          {spotlightX !== null && (
            <div
              aria-hidden="true"
              className="shelf-spotlight"
              style={{ transform: `translateX(${spotlightX - 120}px)` }}
            />
          )}

          {shelfGames.map((game, idx) => {
            const rec = game.shelfArchives[0];
            const bundle = getActiveDesignForGame(game);
            return (
              <ShelfRackItem
                key={`${game.store}-${game.storeAppId}-${rec.archiveId}`}
                game={game}
                idx={idx}
                isSelected={idx === selectedIndex}
                dynamicAmbientLighting={dynamicAmbientLighting}
                customDesign={bundle.design}
                viewMode={viewMode}
                registerRef={registerItemRef}
                onHoverChange={setHoveredIndex}
                onSelect={selectAndFocus}
              />
            );
          })}
        </div>

        <div className="shelf-ledge h-4 rounded-b-sm" />
      </div>

      {/* Selected Case Quick Bar when full 3D inspector is collapsed */}
      {!inspectorOpen && selectedGame && activeArchive && (
        <section
          data-testid="shelf-quick-bar"
          aria-label={selectedGame.title}
          className="flex flex-wrap items-center justify-between gap-4 rounded-md border border-white/[0.1] bg-[color:var(--surface-panel)] p-4"
        >
          <div className="min-w-0 space-y-1">
            <div className="flex flex-wrap items-center gap-2 font-mono text-[11px]">
              <span className="font-bold text-amber-300">{catalogIdText}</span>
              <span className="text-zinc-300">{t(`stores.${selectedGame.store}`)}</span>
              <span className="text-zinc-400">·</span>
              <span className="text-zinc-300">
                {localizeMediaLabel(t, activeArchive.mediaLabel)}
              </span>
              <span className="text-zinc-400">·</span>
              <span className="text-emerald-300">
                {formatBytes(activeArchive.originalSizeBytes)} →{" "}
                {formatBytes(activeArchive.compressedSizeBytes)} ({ratioPct}%)
              </span>
            </div>
            <h2 className="truncate text-lg font-bold text-white">{selectedGame.title}</h2>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => {
                setFlipped(false);
                setInspectorOpen(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-sm bg-amber-500 px-3.5 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
            >
              <Box className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.shelf.inspectCaseAction")}
            </button>
            <button
              type="button"
              onClick={() => onRestoreArchivePath(activeArchive.archivePath)}
              className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/45 bg-emerald-500/15 px-3 py-2 text-xs font-semibold text-emerald-200 hover:bg-emerald-500 hover:text-zinc-950"
            >
              <HardDrive className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.shelf.restoreAction")}
            </button>
            <button
              type="button"
              onClick={() =>
                onPrintBoxArt(
                  selectedGame,
                  selectedBundle.isDefaultOverride
                    ? null
                    : selectedBundle.activeSaved?.saved.designId ?? null,
                )
              }
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
            >
              <Paintbrush className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
              {t("views.shelf.printArtAction")}
            </button>
          </div>
        </section>
      )}

      {/* 3D CSS Case Inspector + Box Art Integration */}
      {inspectorOpen && selectedGame && activeArchive && selectedDesign && (
        <section
          ref={inspectorRef}
          aria-label={selectedGame.title}
          className="shelf-inspector grid gap-6 rounded-md border border-[rgb(var(--ambient-primary)/0.4)] bg-[color:var(--surface-panel)] p-6 lg:grid-cols-[270px_1fr]"
        >
          <div className="flex flex-col items-center gap-3">
            <div
              className="case-perspective h-[21rem] w-[15.5rem]"
              onPointerMove={handleInspectorPointerMove}
              onPointerLeave={resetInspectorTilt}
            >
              <div
                className="shelf-inspector-case-tilt h-full w-full"
                style={
                  {
                    "--tilt-x": `${caseTilt.rx}deg`,
                    "--tilt-y": `${caseTilt.ry}deg`,
                    "--sheen-x": `${caseTilt.sx}%`,
                    "--sheen-y": `${caseTilt.sy}%`,
                  } as CSSProperties
                }
              >
                <div
                  className={`case-3d-inner h-full w-full ${flipped ? "case-3d-flipped" : ""}`}
                >
                  {/* Front Face — faithfully reflects active BoxArtDesign */}
                  <div
                    className="case-face absolute inset-0 flex overflow-hidden rounded-md border-2 shadow-2xl"
                    style={{
                      backgroundColor: frontSurface,
                      borderColor: `${frontAccent}88`,
                    }}
                  >
                    {/* Molded Plastic Left Hinge Edge */}
                    <div
                      className="flex h-full w-3 shrink-0 flex-col items-center justify-between border-r border-black/40 py-3"
                      style={{ backgroundColor: selectedDesign.casePlasticColor }}
                    >
                      <span
                        className="h-3 w-1.5 rounded-[1px]"
                        style={{ backgroundColor: frontAccent }}
                      />
                      <span className="h-10 w-px bg-white/25" />
                      <span className="h-2 w-1.5 rounded-[1px] bg-white/20" />
                    </div>

                    <div className="relative flex min-w-0 flex-1 flex-col justify-between overflow-hidden">
                      {activeFrontCover && (
                        <img
                          src={activeFrontCover}
                          alt={selectedDesign.title || selectedGame.title}
                          decoding="async"
                          className="absolute inset-0 h-full w-full object-cover"
                          style={{
                            opacity:
                              selectedDesign.frontStyle === "header_band" ? 0.55 : 0.72,
                          }}
                        />
                      )}
                      <div
                        className="absolute inset-0"
                        style={{
                          background: `linear-gradient(180deg, rgba(9,10,13,0.68) 0%, rgba(9,10,13,${
                            selectedDesign.frontOverlayOpacity * 0.35
                          }) 42%, rgba(9,10,13,${Math.min(
                            0.94,
                            selectedDesign.frontOverlayOpacity + 0.16,
                          )}) 100%)`,
                        }}
                      />
                      <div className="shelf-inspector-sheen absolute inset-0" />

                      {/* Header Badge Strip */}
                      <div
                        className="relative z-10 flex items-center justify-between px-3 py-2 font-mono text-[10px] font-bold tracking-widest"
                        style={{
                          backgroundColor: "rgba(9,10,13,0.78)",
                          borderBottom: `1px solid ${frontAccent}55`,
                          color: frontAccent,
                        }}
                      >
                        <span className="truncate">
                          {selectedDesign.editionBadge ?? t("views.shelf.caseHeaderBadge")}
                        </span>
                        {selectedDesign.showCatalogNumber && (
                          <span
                            className="rounded-[2px] px-1.5 py-0.5 text-[9px] font-black"
                            style={{ backgroundColor: badgeBg, color: badgeText }}
                          >
                            {catalogIdText}
                          </span>
                        )}
                      </div>

                      {/* Center Logo + Title */}
                      <div className="relative z-10 my-auto space-y-2.5 px-3 text-center">
                        {selectedDesign.showLogo && logoUrl ? (
                          <img
                            src={logoUrl}
                            alt=""
                            aria-hidden="true"
                            className="mx-auto max-h-16 max-w-[88%] object-contain drop-shadow-[0_2px_10px_rgba(0,0,0,0.9)]"
                          />
                        ) : (
                          !activeFrontCover && (
                            <Disc3
                              className="mx-auto h-12 w-12"
                              style={{ color: frontAccent }}
                              aria-hidden="true"
                            />
                          )
                        )}
                        <h3
                          className={`line-clamp-3 rounded-sm bg-black/75 px-2.5 py-1.5 text-base font-extrabold ${designFontClass(
                            selectedDesign.fontFamily,
                          )}`}
                          style={{ color: frontText }}
                        >
                          {selectedDesign.title || selectedGame.title}
                        </h3>
                      </div>

                      {/* Case Footer */}
                      <div
                        className="relative z-10 flex items-center justify-between border-t px-3 py-2 font-mono text-[10px]"
                        style={{
                          borderColor: `${frontAccent}40`,
                          backgroundColor: "rgba(9,10,13,0.86)",
                          color: frontText,
                        }}
                      >
                        <span className="truncate">
                          {localizeMediaLabel(t, activeArchive.mediaLabel)}
                        </span>
                        <span style={{ color: frontAccent }}>
                          {t("views.shelf.volumeTag", { count: activeArchive.volumeCount })}
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* Back Face — faithfully reflects saved palette & blurb */}
                  <div
                    className="case-face-back absolute inset-0 flex flex-col justify-between overflow-hidden rounded-md border-2 p-4 shadow-2xl"
                    style={{
                      backgroundColor: backSurface,
                      borderColor: `${frontAccent}77`,
                      color: frontText,
                    }}
                  >
                    {backBgUrl && (
                      <img
                        src={backBgUrl}
                        alt=""
                        aria-hidden="true"
                        className="absolute inset-0 h-full w-full object-cover opacity-15"
                      />
                    )}
                    <div className="relative z-10 space-y-2 text-xs">
                      <div className="flex items-center justify-between gap-2 border-b border-white/10 pb-1.5">
                        <p className="truncate font-bold">{selectedDesign.title || selectedGame.title}</p>
                        <span
                          className="shrink-0 rounded-[2px] px-1.5 py-0.5 font-mono text-[9px] font-bold"
                          style={{ backgroundColor: badgeBg, color: badgeText }}
                        >
                          {t(`views.shelf.templateShort.${selectedDesign.template}`, {
                            defaultValue: selectedDesign.template,
                          })}
                        </span>
                      </div>
                      {frontDescription && (
                        <p
                          className="line-clamp-3 text-[11px] leading-relaxed"
                          style={{ color: backMuted }}
                        >
                          {frontDescription}
                        </p>
                      )}
                      <div className="space-y-1 font-mono text-[11px]">
                        <p>
                          {t("views.shelf.catalogNumber")}: {catalogIdText}
                        </p>
                        <p>
                          {t("views.shelf.rawVsCompressed")}:{" "}
                          {formatBytes(activeArchive.originalSizeBytes)} →{" "}
                          {formatBytes(activeArchive.compressedSizeBytes)}
                        </p>
                        <p>
                          {t("views.shelf.compressionRatio")}: {ratioPct}%
                        </p>
                        <p>
                          {t("views.shelf.mediaType")}:{" "}
                          {localizeMediaLabel(t, activeArchive.mediaLabel)}
                        </p>
                        <p>
                          {t("views.shelf.archivedDate")}:{" "}
                          {formatLocaleDate(activeArchive.archivedAt, i18n.language)}
                        </p>
                      </div>
                    </div>

                    <div className="relative z-10 flex items-center justify-between gap-2 border-t border-white/10 pt-2">
                      <p className="truncate font-mono text-[10px]" style={{ color: backMuted }}>
                        {activeArchive.archiveId}
                      </p>
                      {/* Tactile Archival Barcode Motif */}
                      <div
                        aria-hidden="true"
                        className="flex h-4 shrink-0 items-stretch gap-px rounded-[1px] bg-white/90 px-1.5 py-0.5"
                      >
                        <span className="w-[2px] bg-zinc-950" />
                        <span className="w-[1px] bg-zinc-950" />
                        <span className="w-[3px] bg-zinc-950" />
                        <span className="w-[1px] bg-zinc-950" />
                        <span className="w-[2px] bg-zinc-950" />
                        <span className="w-[1px] bg-zinc-950" />
                        <span className="w-[2px] bg-zinc-950" />
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </div>

            <button
              type="button"
              onClick={() => setFlipped((f) => !f)}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3.5 py-1.5 font-mono text-xs font-medium text-zinc-200 hover:border-amber-400"
            >
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              {flipped ? t("views.shelf.flipToFront") : t("views.shelf.flipToBack")}
            </button>
          </div>

          <div className="flex flex-col justify-between space-y-4">
            <div className="flex items-start justify-between gap-4">
              <div>
                <div className="flex flex-wrap items-center gap-2 font-mono">
                  <span className="text-xs font-bold text-amber-400">
                    {catalogIdText} · {localizeMediaLabel(t, activeArchive.mediaLabel)}
                  </span>
                  <span
                    className={`inline-flex items-center gap-1 rounded-sm border px-2 py-0.5 text-[10px] font-semibold ${
                      selectedBundle.activeSaved
                        ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-200"
                        : "border-white/15 bg-[color:var(--surface-base)] text-zinc-400"
                    }`}
                  >
                    <Sparkles className="h-3 w-3" aria-hidden="true" />
                    {selectedBundle.activeSaved
                      ? t("views.shelf.customDesignBadge")
                      : t("views.shelf.autoDesignBadge")}
                  </span>
                  {activeArchive.vaultLabel && (
                    <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 text-[11px] font-semibold text-amber-200">
                      {t("views.shelf.vaultSharedBadge", { label: activeArchive.vaultLabel })}
                    </span>
                  )}
                </div>
                <h2 className="mt-1 text-2xl font-bold text-white">{selectedGame.title}</h2>
                {selectedGame.shelfArchives.length > 1 && <label className="mt-2 block text-xs text-zinc-300">
                  <span>{t("shelfArchives.select")}</span>
                  <select value={activeArchive.archiveId} disabled={deleting || deleteConfirmOpen}
                    onChange={(event) => {
                      setSelectedArchive({ gameKey: `${selectedGame.store}:${selectedGame.storeAppId}`, archiveId: event.target.value });
                      setStatusNotice(null);
                      setErrorNotice(null);
                    }} className="mt-1 block max-w-full rounded border border-white/15 bg-[color:var(--surface-base)] p-1 text-zinc-200">
                    {selectedGame.shelfArchives.map((archive) => <option value={archive.archiveId} key={archive.archiveId}>
                      {formatLocaleDate(archive.archivedAt, i18n.language)} · {archive.archivePath}
                    </option>)}
                  </select>
                </label>}
                <p className="mt-1 truncate font-mono text-xs text-zinc-400">
                  {activeArchive.archivePath}
                </p>
                {(archiveAvailability === false || availabilityError) && (
                  <p role="status" className="mt-1 text-xs text-amber-300">
                    {t("views.shelf.archiveUnavailable")}
                    {availabilityError && `: ${availabilityError}`}
                  </p>
                )}
              </div>
              <button
                type="button"
                onClick={() => setInspectorOpen(false)}
                aria-label={t("views.shelf.closeInspector")}
                className="rounded-sm border border-white/15 bg-[color:var(--surface-base)] p-1.5 text-zinc-400 hover:text-white"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            <div className="grid gap-3 font-mono sm:grid-cols-3">
              <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs">
                <p className="text-zinc-500">{t("views.shelf.rawVsCompressed")}</p>
                <p className="mt-1 font-semibold text-white">
                  {formatBytes(activeArchive.originalSizeBytes)} →{" "}
                  {formatBytes(activeArchive.compressedSizeBytes)}
                </p>
              </div>
              <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs">
                <p className="text-zinc-500">{t("views.shelf.compressionRatio")}</p>
                <p className="mt-1 font-semibold text-emerald-400">{ratioPct}%</p>
              </div>
              <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs">
                <p className="text-zinc-500">{t("views.shelf.archivedDate")}</p>
                <p className="mt-1 font-semibold text-white">
                  {formatLocaleDate(activeArchive.archivedAt, i18n.language)}
                </p>
              </div>
            </div>

            {/* Saved Box Art Variants Switcher */}
            {selectedBundle.savedList.length > 0 && (
              <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs">
                <p className="font-mono text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
                  {t("views.shelf.designVariantsLabel")} ({selectedBundle.savedList.length})
                </p>
                <div className="mt-2 flex flex-wrap gap-1.5">
                  {selectedBundle.savedList.map((entry) => {
                    const isActive =
                      selectedBundle.activeSaved?.saved.designId === entry.saved.designId;
                    return (
                      <button
                        key={entry.saved.designId}
                        type="button"
                        onClick={() =>
                          void handleActivateSavedVariant(selectedGame, entry.saved.designId)
                        }
                        className={`inline-flex items-center gap-1.5 rounded-sm border px-2.5 py-1 text-[11px] font-medium transition-colors ${
                          isActive
                            ? "border-amber-500 bg-amber-500/20 text-amber-200"
                            : "border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:border-white/25"
                        }`}
                      >
                        <span
                          className="h-2.5 w-2.5 rounded-full border border-white/30"
                          style={{ backgroundColor: entry.design.palette.accent }}
                        />
                        <span>{entry.design.title || selectedGame.title}</span>
                        <span className="font-mono text-[10px] opacity-75">
                          {entry.design.catalogNumber}
                        </span>
                      </button>
                    );
                  })}
                  <button
                    type="button"
                    onClick={() => void handleActivateSavedVariant(selectedGame, "__default__")}
                    className={`rounded-sm border px-2.5 py-1 text-[11px] font-medium transition-colors ${
                      selectedBundle.isDefaultOverride
                        ? "border-amber-500 bg-amber-500/20 text-amber-200"
                        : "border-white/10 bg-[color:var(--surface-plate)] text-zinc-400 hover:border-white/25 hover:text-zinc-200"
                    }`}
                  >
                    {t("views.shelf.defaultDesignOption")}
                  </button>
                </div>
              </div>
            )}

            {vaultSiblings.length > 1 && (
              <div className="rounded-sm border border-amber-500/30 bg-amber-500/10 p-3 text-xs">
                <p className="font-mono font-semibold text-amber-200">
                  {t("views.shelf.vaultSiblingsLabel")} ({vaultSiblings.length})
                </p>
                <div className="mt-1.5 flex flex-wrap gap-1.5">
                  {vaultSiblings.map((sib) => (
                    <span
                      key={`${sib.store}:${sib.storeAppId}`}
                      className="rounded-sm border border-amber-500/30 bg-[color:var(--surface-base)] px-2 py-0.5 text-[11px] text-zinc-200"
                    >
                      {sib.title}
                    </span>
                  ))}
                </div>
              </div>
            )}

            <GameRecoverabilityOverview
              game={selectedGame}
              selectedArchiveId={activeArchive.archiveId}
              onInspectArchivePath={onInspectMediaPath}
            />

            <div className="flex flex-wrap gap-2.5">
              <button
                type="button"
                onClick={() => onRestoreArchivePath(activeArchive.archivePath)}
                className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
              >
                <HardDrive className="h-4 w-4" aria-hidden="true" />
                {t("views.shelf.restoreAction")}
              </button>
              <button
                type="button"
                onClick={() =>
                  onPrintBoxArt(
                    selectedGame,
                    selectedBundle.isDefaultOverride
                      ? null
                      : selectedBundle.activeSaved?.saved.designId ?? null,
                  )
                }
                className="inline-flex items-center gap-2 rounded-sm border border-amber-500/45 bg-amber-500/10 px-4 py-2 text-xs font-semibold text-amber-200 hover:bg-amber-500/20"
              >
                <Paintbrush className="h-4 w-4 text-amber-400" aria-hidden="true" />
                {t("views.shelf.customizeCaseAction")}
              </button>
              <button
                type="button"
                onClick={() => onInspectMediaPath(activeArchive.archivePath)}
                className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-4 py-2 text-xs font-medium text-zinc-200 hover:border-emerald-400"
              >
                <ShieldCheck className="h-4 w-4 text-emerald-400" aria-hidden="true" />
                {t("views.shelf.healthCheckAction")}
              </button>
              <button
                type="button"
                onClick={() => setInspect3d((v) => !v)}
                className={`inline-flex items-center gap-2 rounded-sm border px-4 py-2 text-xs font-medium ${
                  inspect3d
                    ? "border-amber-400 bg-amber-500/20 text-amber-300"
                    : "border-white/15 bg-[color:var(--surface-plate)] text-zinc-200 hover:border-amber-400"
                }`}
              >
                <Box className="h-4 w-4 text-amber-400" aria-hidden="true" />
                {inspect3d ? t("views.shelf.close3dToggle") : t("views.shelf.inspect3dToggle")}
              </button>
              <button
                type="button"
                disabled={deleting}
                onClick={() => {
                  setDeleteConfirmOpen((v) => !v);
                  setDeleteFilesFromDisk(false);
                  setErrorNotice(null);
                }}
                className="inline-flex items-center gap-2 rounded-sm border border-rose-500/35 bg-rose-500/10 px-4 py-2 text-xs font-medium text-rose-300 hover:border-rose-400 hover:bg-rose-500/20 disabled:opacity-50"
              >
                <Trash2 className="h-4 w-4" aria-hidden="true" />
                {t("views.shelf.deleteAction")}
              </button>
            </div>

            {deleteConfirmOpen && (
              <div className="space-y-3 rounded-sm border border-rose-500/45 bg-rose-950/30 p-3.5 text-xs">
                <div className="flex items-start gap-2 text-rose-200">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-400" aria-hidden="true" />
                  <div className="space-y-1">
                    <p className="font-bold text-white">{t("views.shelf.deleteConfirmTitle")}</p>
                    <p className="text-zinc-300">
                      {t("views.shelf.deleteConfirmBody", {
                        title: selectedGame.title,
                        path: activeArchive.archivePath,
                      })}
                    </p>
                  </div>
                </div>
                <label className="flex cursor-pointer items-center gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-zinc-200">
                  <input
                    type="checkbox"
                    disabled={deleting}
                    checked={deleteFilesFromDisk}
                    onChange={(e) => setDeleteFilesFromDisk(e.target.checked)}
                    className="h-4 w-4 accent-rose-500 disabled:opacity-50"
                  />
                  <span>{t("views.shelf.deleteFilesOption")}</span>
                </label>
                {deleting && (
                  <div
                    data-testid="shelf-delete-progress"
                    className="rounded-sm border border-rose-500/35 bg-[color:var(--surface-base)] p-2.5"
                  >
                    <MiniProgressBar
                      {...formatTaskProgressText(
                        t,
                        deleteProgress,
                        t(
                          deleteFilesFromDisk
                            ? "progress.actions.deletingArchive"
                            : "progress.actions.removingFromShelf",
                        ),
                      )}
                      tone="rose"
                      size="sm"
                    />
                  </div>
                )}
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    disabled={deleting}
                    onClick={() => void handleConfirmDelete()}
                    className="inline-flex items-center gap-1.5 rounded-sm bg-rose-600 px-3.5 py-1.5 font-bold text-white hover:bg-rose-500 disabled:opacity-50"
                  >
                    {deleting ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
                    ) : (
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                    )}
                    {t(deleting ? "views.shelf.deletingButton" : "views.shelf.deleteConfirmButton")}
                  </button>
                  <button
                    type="button"
                    disabled={deleting}
                    onClick={() => {
                      setDeleteConfirmOpen(false);
                      setDeleteFilesFromDisk(false);
                    }}
                    className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-zinc-200 hover:border-white/30"
                  >
                    {t("views.shelf.deleteCancelButton")}
                  </button>
                </div>
              </div>
            )}
          </div>
        </section>
      )}

      {inspectorOpen && inspect3d && selectedDesign && (
        <section className="rounded-md border border-white/10 bg-[color:var(--surface-panel)] p-4">
          <BoxArt3DViewer
            design={selectedDesign}
            coverUrl={coverUrl}
            heroUrl={heroUrl}
            logoUrl={logoUrl}
            backBgUrl={backBgUrl}
            qrMatrix={null}
          />
        </section>
      )}
    </div>
  );
}
