import { Cloud, Disc3, HardDrive, HardDriveDownload, Play, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useFocusTrap } from "../../hooks/useFocusTrap";
import { useGamepad } from "../../hooks/useGamepad";
import { useScrollLock } from "../../hooks/useScrollLock";
import {
  formatBytes,
  listArchiveExtras,
  mergeGroupMetadata,
  openGameInStore,
  type ExtraFileEntry,
  type GroupedGameEntry,
  type PersonalGameCopy,
  type ControllerGlyphStyle,
  type StoreHandoff,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { useCachedImageDataUrl } from "../../utils/artworkCache";
import {
  activateFocusedElement,
  focusFirstInScope,
  moveSpatialFocus,
  scrollActiveScope,
} from "../../utils/gamepadSpatialNav";
import { triggerFeedback } from "../../utils/haptics";
import { localizeBuildVersion, localizeMediaLabel } from "../../utils/i18nFormat";
import { personalGameCover, personalGameDescription, personalGameHero, personalGameTitle } from "../../utils/personalFilters";
import { ExtrasViewer } from "../ExtrasViewer";
import { GameActivity } from "../GameActivity";
import { GameLaunchActionsPanel } from "../GameLaunchActionsPanel";
import { PersonalGameEditor } from "../PersonalGameEditor";
import { LocalActivity } from "../LocalActivity";
import { getStoreButtonTheme, StoreIcon } from "../StoreIcon";
import type { ControllerFamily } from "../../utils/gamepadEngine";
import { ConsoleKeyboardModal } from "./ConsoleKeyboardModal";
import {
  CONSOLE_STORE_NOTICE_KEYS,
  getConsoleStoreActionLabelKey,
} from "./consoleStoreAction";

interface ConsoleGameSheetProps {
  group: GroupedGameEntry;
  initialCopyKey?: string;
  onClose: () => void;
  onRestoreArchivePath: (path: string) => void;
  onPersonalDataSaved: (copies: PersonalGameCopy[]) => void;
  glyphStyle: ControllerGlyphStyle;
  controllerFamily: ControllerFamily;
}

function makeCopyKey(entry: UnifiedGameEntry): string {
  return `${entry.store}:${entry.storeAppId}`;
}

export function ConsoleGameSheet({
  group,
  initialCopyKey,
  onClose,
  onRestoreArchivePath,
  onPersonalDataSaved,
  glyphStyle,
  controllerFamily,
}: ConsoleGameSheetProps) {
  const { t } = useTranslation();
  useScrollLock(true);
  const sheetRef = useRef<HTMLDivElement | null>(null);
  useFocusTrap(sheetRef, true);
  const [selectedCopyKey, setSelectedCopyKey] = useState<string>(
    () => initialCopyKey || makeCopyKey(group.primary),
  );
  const [openingStore, setOpeningStore] = useState(false);
  const [storeResult, setStoreResult] = useState<{
    error?: string;
    notice?: Exclude<StoreHandoff, "requested">;
  } | null>(null);
  const [extrasPath, setExtrasPath] = useState("");
  const [extras, setExtras] = useState<ExtraFileEntry[]>([]);
  const [extrasLoading, setExtrasLoading] = useState(false);
  const [extrasError, setExtrasError] = useState<string | null>(null);
  const [keyboardField, setKeyboardField] = useState<{
    label: string;
    value: string;
    onChange: (value: string) => void;
  } | null>(null);

  useEffect(() => {
    setSelectedCopyKey(initialCopyKey || makeCopyKey(group.primary));
    setExtrasPath("");
    setStoreResult(null);
  }, [group.groupId, group.primary, initialCopyKey]);

  useEffect(() => {
    window.requestAnimationFrame(() => {
      focusFirstInScope(sheetRef.current ?? undefined);
    });
  }, [group.groupId]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (keyboardField) return;
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, keyboardField]);

  useGamepad(
    (action) => {
      const scope = sheetRef.current ?? undefined;
      if (action === "cancel") {
        triggerFeedback("cancel");
        onClose();
        return true;
      }
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        moveSpatialFocus(action, scope);
        triggerFeedback("focus_tick");
        return true;
      }
      if (action === "confirm") {
        activateFocusedElement(scope);
        return true;
      }
      if (action === "scroll_up") {
        scrollActiveScope(-110);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(110);
        return true;
      }
      return true;
    },
    { priority: 90 },
  );

  const game = group.copies.find((c) => makeCopyKey(c) === selectedCopyKey) ?? group.primary;
  const meta = mergeGroupMetadata(game, group.copies);
  const displayTitle = personalGameTitle(group, game);
  const displayDescription = personalGameDescription(group, meta?.description);
  const coverPath = personalGameCover(group, meta?.coverPath);
  const heroUrl = useCachedImageDataUrl(personalGameHero(group, meta?.heroPath ?? coverPath));
  const coverUrl = useCachedImageDataUrl(coverPath);
  const logoUrl = useCachedImageDataUrl(meta?.logoPath);
  const firstShelf = game.shelfArchives[0] ?? null;

  const archives = group.copies
    .flatMap((copy) => copy.shelfArchives)
    .filter(
      (archive, idx, all) =>
        all.findIndex((other) => other.archivePath === archive.archivePath) === idx,
    );

  useEffect(() => {
    if (!extrasPath) return;
    let cancelled = false;
    setExtras([]);
    setExtrasError(null);
    setExtrasLoading(true);
    void listArchiveExtras(extrasPath)
      .then((items) => {
        if (!cancelled) setExtras(items);
      })
      .catch((err) => {
        if (!cancelled) setExtrasError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (!cancelled) setExtrasLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [extrasPath]);

  async function handleLaunchOrInstall() {
    setStoreResult(null);
    setOpeningStore(true);
    try {
      const result = await openGameInStore(
        game.store,
        game.storeAppId,
        game.status.installed,
        game.installPath,
        game.executableRelPath ?? null,
      );
      triggerFeedback("confirm");
      setStoreResult({ notice: result === "requested" ? undefined : result });
    } catch (err) {
      triggerFeedback("warning");
      setStoreResult({ error: err instanceof Error ? err.message : String(err) });
    } finally {
      setOpeningStore(false);
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={displayTitle}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/82 p-4 backdrop-blur-sm"
    >
      <div
        ref={sheetRef}
        className="console-chamfer relative max-h-[calc(100dvh-2rem)] w-full max-w-4xl overflow-y-auto overscroll-contain border border-white/15 bg-[#0B0D13] shadow-2xl"
      >
        {/* Top Hero Banner */}
        <div className="relative min-h-52 overflow-hidden bg-[#12151E]">
          {heroUrl && (
            <img
              src={heroUrl}
              alt=""
              aria-hidden="true"
              className="absolute inset-0 h-full w-full object-cover opacity-45"
            />
          )}
          <div
            aria-hidden="true"
            className="absolute inset-0 bg-gradient-to-t from-[#0B0D13] via-[#0B0D13]/55 to-transparent"
          />
          <button
            type="button"
            onClick={onClose}
            aria-label={t("drawer.close")}
            className="absolute right-4 top-4 z-10 rounded-sm border border-white/20 bg-[color:var(--surface-base)]/80 p-2 text-zinc-200 hover:border-amber-400 hover:text-white"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>

          <div className="relative flex min-h-52 items-end gap-4 px-4 pb-4 pt-16 sm:px-6">
            {coverUrl && (
              <img
                src={coverUrl}
                alt={displayTitle}
                className="hidden h-28 w-20 shrink-0 rounded-xs border border-white/20 object-cover shadow-xl sm:block"
              />
            )}
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2 font-mono text-[11px] uppercase tracking-wider">
                <span className="inline-flex items-center gap-1.5 rounded-xs border border-amber-500/45 bg-amber-500/15 px-2 py-0.5 font-bold text-amber-300">
                  <StoreIcon store={game.store} size={13} />
                  {t(`stores.${game.store}`)}
                </span>
                {game.status.installed ? (
                  <span className="inline-flex items-center gap-1 rounded-xs border border-emerald-500/45 bg-emerald-500/15 px-2 py-0.5 font-bold text-emerald-300">
                    <HardDrive className="h-3 w-3" aria-hidden="true" />
                    {t("views.library.statusBadges.installed")}
                  </span>
                ) : firstShelf ? (
                  <span className="inline-flex items-center gap-1 rounded-xs border border-amber-500/45 bg-amber-500/15 px-2 py-0.5 font-bold text-amber-300">
                    <Disc3 className="h-3 w-3" aria-hidden="true" />
                    {t("views.library.statusBadges.onShelf", {
                      media: localizeMediaLabel(t, firstShelf.mediaLabel),
                    })}
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1 rounded-xs border border-sky-400/40 bg-sky-500/15 px-2 py-0.5 font-semibold text-sky-200">
                    <Cloud className="h-3 w-3" aria-hidden="true" />
                    {t("views.library.statusBadges.notInstalled")}
                  </span>
                )}
              </div>

              {logoUrl && displayTitle === game.title ? (
                <img
                  src={logoUrl}
                  alt={displayTitle}
                  className="mt-2 max-h-14 max-w-full object-contain"
                />
              ) : (
                <h2 className="mt-1.5 text-2xl font-extrabold tracking-tight text-white [overflow-wrap:anywhere]">
                  {displayTitle}
                </h2>
              )}
            </div>
          </div>
        </div>

        {/* Scrollable Content */}
        <div className="space-y-5 px-4 py-6 sm:px-6">
          <LocalActivity key={`local:${makeCopyKey(game)}`} gameKey={makeCopyKey(game)} installed={game.status.installed && Boolean(game.installPath)} />
          <PersonalGameEditor
            key={JSON.stringify(group.copies.map(makeCopyKey).sort())}
            keys={group.copies.map(makeCopyKey)}
            onSaved={onPersonalDataSaved}
            onEditText={(label, value, onChange) => setKeyboardField({ label, value, onChange })}
          />
          {/* Play / Install Primary Actions */}
          <div className="flex flex-wrap items-center gap-3">
            {game.status.installed ? (
              <button
                type="button"
                disabled={openingStore}
                onClick={() => void handleLaunchOrInstall()}
                className="console-chamfer-sm inline-flex items-center gap-2 bg-emerald-500 px-5 py-2.5 text-sm font-extrabold uppercase tracking-wider text-zinc-950 hover:bg-emerald-400 disabled:opacity-60"
              >
                <Play className="h-4 w-4 fill-current" aria-hidden="true" />
                {openingStore
                  ? t("gameDetail.openingStore")
                  : t(getConsoleStoreActionLabelKey(game.store, true))}
              </button>
            ) : firstShelf ? (
              <button
                type="button"
                onClick={() => {
                  triggerFeedback("confirm");
                  onClose();
                  onRestoreArchivePath(firstShelf.archivePath);
                }}
                className="console-chamfer-sm inline-flex items-center gap-2 bg-amber-500 px-5 py-2.5 text-sm font-extrabold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
              >
                <HardDriveDownload className="h-4 w-4" aria-hidden="true" />
                {t("console.actions.installFromArchive")}
              </button>
            ) : null}

            {!game.status.installed && (
              <button
                type="button"
                disabled={openingStore}
                onClick={() => void handleLaunchOrInstall()}
                className={`inline-flex items-center gap-2 rounded-sm border px-4 py-2.5 text-xs font-bold uppercase tracking-wider disabled:opacity-60 ${getStoreButtonTheme(game.store).buttonClass}`}
              >
                <StoreIcon store={game.store} size={14} />
                {openingStore
                  ? t("gameDetail.openingStore")
                  : t(getConsoleStoreActionLabelKey(game.store, false))}
              </button>
            )}
          </div>

          {storeResult?.error && (
            <p className="rounded-sm border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
              {storeResult.error}
            </p>
          )}
          {storeResult && !storeResult.error && (
            <p className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-200">
              {t(
                storeResult.notice
                  ? CONSOLE_STORE_NOTICE_KEYS[storeResult.notice]
                  : "gameDetail.storeHandoffNotice",
              )}
            </p>
          )}
          <GameLaunchActionsPanel key={`actions:${makeCopyKey(game)}`} game={game} compact />

          {/* Copy Selector when multiple store copies exist */}
          {group.copies.length > 1 && (
            <div className="space-y-2">
              <p className="font-mono text-[11px] uppercase tracking-wider text-zinc-400">
                {t("gameDetail.availableCopies", { count: group.copies.length })}
              </p>
              <div className="flex flex-wrap gap-2">
                {group.copies.map((copy) => {
                  const key = makeCopyKey(copy);
                  const active = key === makeCopyKey(game);
                  return (
                    <button
                      key={key}
                      type="button"
                      onClick={() => setSelectedCopyKey(key)}
                      className={`inline-flex items-center gap-2 rounded-sm border px-3 py-2 text-xs font-semibold transition-colors ${
                        active
                          ? "border-amber-400 bg-amber-500/15 text-amber-200"
                          : "border-white/10 bg-[#141720] text-zinc-300 hover:text-white"
                      }`}
                    >
                      <StoreIcon store={copy.store} size={14} />
                      <span>{t(`stores.${copy.store}`)}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {game.store !== "manual" && (
            <GameActivity key={makeCopyKey(game)} appId={game.storeAppId} store={game.store} />
          )}

          {/* Description & Specs */}
          <p className="text-sm leading-relaxed text-zinc-300 [overflow-wrap:anywhere]">
            {displayDescription || t("views.library.noHeroDescription")}
          </p>

          <div className="grid gap-3 rounded-md border border-white/[0.08] bg-[#12151E] p-4 sm:grid-cols-4">
            <div>
              <p className="font-mono text-[10px] uppercase text-zinc-500">
                {t("gameDetail.sizeLabel")}
              </p>
              <p className="mt-0.5 font-mono text-sm font-semibold text-white">
                {game.sizeBytes > 0 ? formatBytes(game.sizeBytes) : "—"}
              </p>
            </div>
            <div>
              <p className="font-mono text-[10px] uppercase text-zinc-500">
                {t("gameDetail.buildLabel")}
              </p>
              <p className="mt-0.5 font-mono text-sm font-semibold text-white">
                {localizeBuildVersion(t, game.buildVersion)}
              </p>
            </div>
            <div>
              <p className="font-mono text-[10px] uppercase text-zinc-500">
                {t("console.sheet.developer")}
              </p>
              <p className="mt-0.5 truncate text-sm font-semibold text-white">
                {meta?.developer || "—"}
              </p>
            </div>
            <div>
              <p className="font-mono text-[10px] uppercase text-zinc-500">
                {t("console.sheet.releaseYear")}
              </p>
              <p className="mt-0.5 font-mono text-sm font-semibold text-white">
                {meta?.releaseYear || "—"}
              </p>
            </div>
          </div>

          {/* Extras Viewer for archived copies */}
          {archives.length > 0 && (
            <div className="space-y-2 rounded-md border border-white/[0.08] bg-[#12151E] p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-mono text-xs font-semibold uppercase tracking-wider text-zinc-300">
                  {t("gameDetail.extrasToggle")}
                </span>
                <div className="flex flex-wrap gap-2">
                  {archives.map((arch) => (
                    <button
                      key={arch.archiveId}
                      type="button"
                      onClick={() =>
                        setExtrasPath((cur) => (cur === arch.archivePath ? "" : arch.archivePath))
                      }
                      className="rounded-sm border border-amber-500/40 bg-amber-500/12 px-2.5 py-1 font-mono text-[11px] font-semibold text-amber-300 hover:bg-amber-500/25"
                    >
                      {localizeMediaLabel(t, arch.mediaLabel)}
                    </button>
                  ))}
                </div>
              </div>
              {extrasPath && extrasLoading && (
                <p className="text-xs text-zinc-400">{t("gameDetail.extrasLoading")}</p>
              )}
              {extrasPath && extrasError && (
                <p className="text-xs text-rose-300">
                  {t("gameDetail.extrasError", { error: extrasError })}
                </p>
              )}
              {extrasPath && !extrasLoading && !extrasError && (
                <ExtrasViewer volumeOnePath={extrasPath} extras={extras} />
              )}
            </div>
          )}
        </div>
      </div>
      <ConsoleKeyboardModal
        open={keyboardField !== null}
        title={keyboardField?.label}
        showFilterChips={false}
        value={keyboardField?.value ?? ""}
        glyphStyle={glyphStyle}
        controllerFamily={controllerFamily}
        onChange={(value) => {
          if (!keyboardField) return;
          keyboardField.onChange(value);
          setKeyboardField({ ...keyboardField, value });
        }}
        onClose={() => setKeyboardField(null)}
      />
    </div>
  );
}
