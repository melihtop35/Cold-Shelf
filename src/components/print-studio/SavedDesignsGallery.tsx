import {
  Check,
  ExternalLink,
  FolderKanban,
  FolderOpen,
  LayoutGrid,
  List,
  Pencil,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { BoxArtDesign, BoxArtTemplate, SavedPrintDesign } from "../../types/ipc";
import { useCachedImageDataUrl } from "../../utils/artworkCache";
import { formatLocaleDateTime } from "../../utils/i18nFormat";
import { ALL_TEMPLATES } from "./templates";

export type SavedDesignSortMode = "newest" | "oldest" | "title_asc" | "game_asc";
export type SavedDesignViewMode = "cards" | "compact" | "grouped";

interface SavedDesignsGalleryProps {
  designs: SavedPrintDesign[];
  activeDesignId?: string | null;
  selectedGameKey?: string;
  onOpenPdf: (path: string) => void;
  onRevealFolder: (path: string) => void;
  onEditDesign: (saved: SavedPrintDesign, parsed: BoxArtDesign | null) => void;
  onApplyDesign: (saved: SavedPrintDesign, parsed: BoxArtDesign | null) => void;
  onDeleteDesign: (designId: string) => void;
}

interface ParsedDesignEntry {
  item: SavedPrintDesign;
  parsed: BoxArtDesign | null;
  isPrimaryForGame: boolean;
  gameVariantCount: number;
}

function parseDesignJson(raw: string): BoxArtDesign | null {
  try {
    return JSON.parse(raw) as BoxArtDesign;
  } catch {
    return null;
  }
}

function DesignThumb({
  thumbPath,
  accent,
}: {
  thumbPath: string | null;
  accent?: string;
}) {
  const thumbUrl = useCachedImageDataUrl(thumbPath);
  if (thumbUrl) {
    return (
      <img
        src={thumbUrl}
        alt=""
        aria-hidden="true"
        className="h-10 w-7 shrink-0 rounded-xs border border-white/15 object-cover"
      />
    );
  }
  return (
    <span
      className="h-4 w-4 shrink-0 rounded-sm border border-white/15"
      style={{ backgroundColor: accent ?? "#F59E0B" }}
    />
  );
}

interface DesignCardProps {
  entry: ParsedDesignEntry;
  activeDesignId?: string | null;
  hideGameName?: boolean;
  onOpenPdf: (path: string) => void;
  onRevealFolder: (path: string) => void;
  onEditDesign: (saved: SavedPrintDesign, parsed: BoxArtDesign | null) => void;
  onApplyDesign: (saved: SavedPrintDesign, parsed: BoxArtDesign | null) => void;
  onDeleteDesign: (designId: string) => void;
}

function SavedDesignCard({
  entry,
  activeDesignId,
  hideGameName = false,
  onOpenPdf,
  onRevealFolder,
  onEditDesign,
  onApplyDesign,
  onDeleteDesign,
}: DesignCardProps) {
  const { t, i18n } = useTranslation();
  const { item, parsed, isPrimaryForGame, gameVariantCount } = entry;
  const isEditing = Boolean(activeDesignId && item.designId === activeDesignId);
  const displayTitle = parsed?.title || item.gameTitle;
  const thumbPath = parsed?.coverImagePath ?? item.previewThumbPath ?? null;

  return (
    <article
      className={`space-y-2 rounded-sm border p-2.5 transition-colors ${
        isEditing
          ? "border-amber-500/60 bg-amber-500/10"
          : "border-white/[0.08] bg-[color:var(--surface-base)]"
      }`}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-start gap-2">
          <DesignThumb thumbPath={thumbPath} accent={parsed?.palette.accent} />
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1">
              <h4 className="truncate text-xs font-bold text-white">
                {hideGameName && parsed?.subtitle ? parsed.subtitle : displayTitle}
              </h4>
              {isEditing && (
                <span className="rounded-xs border border-amber-400/50 bg-amber-500/20 px-1 py-0.5 font-mono text-[8px] font-bold uppercase text-amber-200">
                  {t("views.print.savedGallery.editingBadge")}
                </span>
              )}
              {gameVariantCount > 1 && isPrimaryForGame && (
                <span className="rounded-xs border border-emerald-400/40 bg-emerald-500/15 px-1 py-0.5 font-mono text-[8px] font-bold uppercase text-emerald-300">
                  {t("views.print.savedGallery.activeBadge")}
                </span>
              )}
            </div>
            {parsed?.subtitle && !(hideGameName && parsed.subtitle) && (
              <p className="truncate text-[10px] text-zinc-400">{parsed.subtitle}</p>
            )}
            <p className="truncate font-mono text-[10px] text-amber-400">
              {parsed?.catalogNumber ? `${parsed.catalogNumber} · ` : ""}
              {t(`views.print.templates.${item.templateKind}`)}
            </p>
            <p className="font-mono text-[10px] text-zinc-500">
              {formatLocaleDateTime(item.updatedAt, i18n.language)}
            </p>
          </div>
        </div>
        {parsed && (
          <span
            className="h-3.5 w-3.5 shrink-0 rounded-sm border border-white/15"
            style={{ backgroundColor: parsed.palette.accent }}
          />
        )}
      </div>

      {item.pdfPath && (
        <p className="truncate font-mono text-[10px] text-zinc-400" title={item.pdfPath}>
          {item.pdfPath}
        </p>
      )}

      <div className="flex flex-wrap gap-1.5">
        {item.pdfPath && (
          <>
            <button
              type="button"
              onClick={() => onOpenPdf(item.pdfPath!)}
              className="inline-flex items-center gap-1 rounded-sm bg-emerald-500/20 px-2 py-1 text-[10px] font-semibold text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
            >
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
              {t("views.print.actions.openPdf")}
            </button>
            <button
              type="button"
              onClick={() => onRevealFolder(item.pdfPath!)}
              className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-2 py-1 text-[10px] text-zinc-200 hover:border-amber-400"
            >
              <FolderOpen className="h-3 w-3" aria-hidden="true" />
              {t("views.print.actions.showInFolder")}
            </button>
          </>
        )}
        <button
          type="button"
          onClick={() => onEditDesign(item, parsed)}
          className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2 py-1 text-[10px] text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
        >
          <Pencil className="h-3 w-3" aria-hidden="true" />
          {t("views.print.actions.editDesign")}
        </button>
        <button
          type="button"
          onClick={() => onApplyDesign(item, parsed)}
          className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-2 py-1 text-[10px] font-semibold text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
        >
          <Check className="h-3 w-3" aria-hidden="true" />
          {t("views.print.actions.applyDesign")}
        </button>
        <button
          type="button"
          onClick={() => onDeleteDesign(item.designId)}
          className="inline-flex items-center gap-1 rounded-sm border border-rose-500/30 px-2 py-1 text-[10px] text-rose-300 hover:bg-rose-500/20"
        >
          <Trash2 className="h-3 w-3" aria-hidden="true" />
          {t("views.print.actions.deleteDesign")}
        </button>
      </div>
    </article>
  );
}

export function SavedDesignsGallery({
  designs,
  activeDesignId,
  selectedGameKey,
  onOpenPdf,
  onRevealFolder,
  onEditDesign,
  onApplyDesign,
  onDeleteDesign,
}: SavedDesignsGalleryProps) {
  const { t } = useTranslation();
  const [search, setSearch] = useState("");
  const [templateFilter, setTemplateFilter] = useState<"all" | BoxArtTemplate>("all");
  const [sortBy, setSortBy] = useState<SavedDesignSortMode>("newest");
  const [onlySelectedGame, setOnlySelectedGame] = useState(false);
  const [onlyWithPdf, setOnlyWithPdf] = useState(false);
  const [viewMode, setViewMode] = useState<SavedDesignViewMode>("cards");

  const parsedEntries = useMemo<ParsedDesignEntry[]>(() => {
    const countsByGame = new Map<string, number>();
    for (const item of designs) {
      countsByGame.set(item.gameKey, (countsByGame.get(item.gameKey) ?? 0) + 1);
    }
    const seenGame = new Set<string>();
    return designs.map((item) => {
      const isPrimaryForGame = !seenGame.has(item.gameKey);
      seenGame.add(item.gameKey);
      return {
        item,
        parsed: parseDesignJson(item.designJson),
        isPrimaryForGame,
        gameVariantCount: countsByGame.get(item.gameKey) ?? 1,
      };
    });
  }, [designs]);

  const filteredEntries = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = parsedEntries.filter(({ item, parsed }) => {
      if (templateFilter !== "all" && item.templateKind !== templateFilter) {
        return false;
      }
      if (onlySelectedGame && selectedGameKey && item.gameKey !== selectedGameKey) {
        return false;
      }
      if (onlyWithPdf && !item.pdfPath) {
        return false;
      }
      if (q) {
        const templateLabel = t(`views.print.templates.${item.templateKind}`).toLowerCase();
        const haystack = [
          item.gameTitle,
          parsed?.title ?? "",
          parsed?.subtitle ?? "",
          parsed?.catalogNumber ?? "",
          templateLabel,
        ]
          .join(" ")
          .toLowerCase();
        if (!haystack.includes(q)) return false;
      }
      return true;
    });

    const sorted = [...list];
    sorted.sort((a, b) => {
      switch (sortBy) {
        case "oldest":
          return a.item.updatedAt.localeCompare(b.item.updatedAt);
        case "title_asc":
          return (a.parsed?.title || a.item.gameTitle).localeCompare(
            b.parsed?.title || b.item.gameTitle,
          );
        case "game_asc":
          return (
            a.item.gameTitle.localeCompare(b.item.gameTitle) ||
            b.item.updatedAt.localeCompare(a.item.updatedAt)
          );
        case "newest":
        default:
          return b.item.updatedAt.localeCompare(a.item.updatedAt);
      }
    });
    return sorted;
  }, [parsedEntries, search, templateFilter, onlySelectedGame, selectedGameKey, onlyWithPdf, sortBy, t]);

  const groupedEntries = useMemo(() => {
    const map = new Map<string, { gameKey: string; gameTitle: string; items: ParsedDesignEntry[] }>();
    for (const entry of filteredEntries) {
      const existing = map.get(entry.item.gameKey);
      if (existing) {
        existing.items.push(entry);
      } else {
        map.set(entry.item.gameKey, {
          gameKey: entry.item.gameKey,
          gameTitle: entry.item.gameTitle,
          items: [entry],
        });
      }
    }
    return [...map.values()];
  }, [filteredEntries]);

  const hasActiveFilters =
    search.trim().length > 0 ||
    templateFilter !== "all" ||
    onlySelectedGame ||
    onlyWithPdf ||
    sortBy !== "newest";

  const resetFilters = () => {
    setSearch("");
    setTemplateFilter("all");
    setOnlySelectedGame(false);
    setOnlyWithPdf(false);
    setSortBy("newest");
  };

  if (designs.length === 0) {
    return (
      <div className="p-2">
        <div className="rounded-sm border border-dashed border-white/15 bg-[color:var(--surface-base)] p-5 text-center text-xs text-zinc-400">
          {t("views.print.savedEmpty")}
        </div>
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Filter & View Controls */}
      <div className="space-y-1.5 border-b border-white/[0.06] p-2">
        <div className="relative">
          <Search
            className="pointer-events-none absolute left-2 top-1/2 h-3 w-3 -translate-y-1/2 text-zinc-500"
            aria-hidden="true"
          />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t("views.print.savedGallery.searchPlaceholder")}
            aria-label={t("views.print.savedGallery.searchPlaceholder")}
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] py-1 pl-7 pr-6 text-[11px] text-white placeholder:text-zinc-500"
          />
          {search && (
            <button
              type="button"
              onClick={() => setSearch("")}
              aria-label={t("views.print.savedGallery.clearSearch")}
              className="absolute right-1.5 top-1/2 -translate-y-1/2 text-zinc-500 hover:text-white"
            >
              <X className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
        </div>

        <div className="grid grid-cols-2 gap-1.5">
          <select
            value={templateFilter}
            aria-label={t("views.print.savedGallery.allTemplates")}
            onChange={(e) => setTemplateFilter(e.target.value as "all" | BoxArtTemplate)}
            className="min-w-0 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-1.5 py-1 text-[10px] text-zinc-200"
          >
            <option value="all">{t("views.print.savedGallery.allTemplates")}</option>
            {ALL_TEMPLATES.map((tpl) => (
              <option key={tpl} value={tpl}>
                {t(`views.shelf.templateShort.${tpl}`, {
                  defaultValue: t(`views.print.templates.${tpl}`),
                })}
              </option>
            ))}
          </select>

          <select
            value={sortBy}
            aria-label={t("views.print.savedGallery.sortNewest")}
            onChange={(e) => setSortBy(e.target.value as SavedDesignSortMode)}
            className="min-w-0 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-1.5 py-1 text-[10px] text-zinc-200"
          >
            <option value="newest">{t("views.print.savedGallery.sortNewest")}</option>
            <option value="oldest">{t("views.print.savedGallery.sortOldest")}</option>
            <option value="title_asc">{t("views.print.savedGallery.sortTitleAsc")}</option>
            <option value="game_asc">{t("views.print.savedGallery.sortGameAsc")}</option>
          </select>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-1">
          <div className="flex flex-wrap items-center gap-1">
            {selectedGameKey && (
              <button
                type="button"
                aria-pressed={onlySelectedGame}
                onClick={() => setOnlySelectedGame((v) => !v)}
                className={`rounded-sm border px-1.5 py-0.5 text-[10px] font-medium transition-colors ${
                  onlySelectedGame
                    ? "border-amber-400 bg-amber-500/20 text-amber-200"
                    : "border-white/10 bg-[color:var(--surface-base)] text-zinc-400 hover:text-white"
                }`}
              >
                {t("views.print.savedGallery.onlyCurrentGame")}
              </button>
            )}
            <button
              type="button"
              aria-pressed={onlyWithPdf}
              onClick={() => setOnlyWithPdf((v) => !v)}
              className={`rounded-sm border px-1.5 py-0.5 text-[10px] font-medium transition-colors ${
                onlyWithPdf
                  ? "border-emerald-400 bg-emerald-500/20 text-emerald-200"
                  : "border-white/10 bg-[color:var(--surface-base)] text-zinc-400 hover:text-white"
              }`}
            >
              {t("views.print.savedGallery.onlyWithPdf")}
            </button>
          </div>

          <div className="flex items-center gap-1.5 font-mono text-[10px] text-zinc-500">
            <span>
              {t("views.print.savedGallery.countSummary", {
                shown: filteredEntries.length,
                total: designs.length,
              })}
            </span>
            {hasActiveFilters && (
              <button
                type="button"
                onClick={resetFilters}
                className="text-amber-400 underline hover:text-amber-300"
              >
                {t("views.print.savedGallery.clearFilters")}
              </button>
            )}
          </div>
        </div>

        {/* Display Mode Switcher */}
        <div className="grid grid-cols-3 gap-1 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-0.5">
          {(
            [
              ["cards", LayoutGrid, "viewCards"],
              ["compact", List, "viewCompact"],
              ["grouped", FolderKanban, "viewGrouped"],
            ] as const
          ).map(([mode, Icon, labelKey]) => (
            <button
              key={mode}
              type="button"
              aria-pressed={viewMode === mode}
              onClick={() => setViewMode(mode)}
              className={`inline-flex items-center justify-center gap-1 rounded-xs px-1.5 py-1 text-[10px] font-semibold transition-colors ${
                viewMode === mode
                  ? "bg-amber-500 text-zinc-950"
                  : "text-zinc-400 hover:text-white"
              }`}
            >
              <Icon className="h-3 w-3" aria-hidden="true" />
              <span className="truncate">{t(`views.print.savedGallery.${labelKey}`)}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Scrollable Results */}
      <div className="flex-1 space-y-2 overflow-y-auto overscroll-contain p-2">
        {filteredEntries.length === 0 ? (
          <div className="space-y-2 rounded-sm border border-dashed border-white/15 bg-[color:var(--surface-base)] p-4 text-center text-xs text-zinc-400">
            <p>{t("views.print.savedFilterEmpty")}</p>
            <button
              type="button"
              onClick={resetFilters}
              className="rounded-sm border border-amber-500/40 bg-amber-500/10 px-2.5 py-1 text-[11px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
            >
              {t("views.print.savedGallery.clearFilters")}
            </button>
          </div>
        ) : viewMode === "compact" ? (
          <div className="space-y-1">
            {filteredEntries.map(({ item, parsed }) => {
              const isEditing = Boolean(activeDesignId && item.designId === activeDesignId);
              const title = parsed?.title || item.gameTitle;
              return (
                <div
                  key={item.designId}
                  className={`flex items-center justify-between gap-1.5 rounded-sm border px-2 py-1.5 ${
                    isEditing
                      ? "border-amber-500/60 bg-amber-500/10"
                      : "border-white/[0.08] bg-[color:var(--surface-base)]"
                  }`}
                >
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span
                      className="h-2.5 w-2.5 shrink-0 rounded-full border border-white/20"
                      style={{ backgroundColor: parsed?.palette.accent ?? "#F59E0B" }}
                    />
                    <div className="min-w-0">
                      <div className="truncate text-[11px] font-semibold text-white">
                        {title}
                      </div>
                      <div className="truncate font-mono text-[9px] text-zinc-500">
                        {t(`views.shelf.templateShort.${item.templateKind}`, {
                          defaultValue: item.templateKind,
                        })}
                        {parsed?.catalogNumber ? ` · ${parsed.catalogNumber}` : ""}
                      </div>
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    {item.pdfPath && (
                      <button
                        type="button"
                        title={t("views.print.actions.openPdf")}
                        aria-label={`${t("views.print.actions.openPdf")} ${title}`}
                        onClick={() => onOpenPdf(item.pdfPath!)}
                        className="rounded-xs border border-emerald-500/35 bg-emerald-500/10 p-1 text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
                      >
                        <ExternalLink className="h-3 w-3" aria-hidden="true" />
                      </button>
                    )}
                    <button
                      type="button"
                      title={t("views.print.actions.editDesign")}
                      aria-label={`${t("views.print.actions.editDesign")} ${title}`}
                      onClick={() => onEditDesign(item, parsed)}
                      className="rounded-xs border border-amber-500/40 bg-amber-500/10 p-1 text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
                    >
                      <Pencil className="h-3 w-3" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      title={t("views.print.actions.applyDesign")}
                      aria-label={`${t("views.print.actions.applyDesign")} ${title}`}
                      onClick={() => onApplyDesign(item, parsed)}
                      className="rounded-xs border border-emerald-500/35 bg-emerald-500/10 p-1 text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
                    >
                      <Check className="h-3 w-3" aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      title={t("views.print.actions.deleteDesign")}
                      aria-label={`${t("views.print.actions.deleteDesign")} ${title}`}
                      onClick={() => onDeleteDesign(item.designId)}
                      className="rounded-xs border border-rose-500/30 p-1 text-rose-300 hover:bg-rose-500/20"
                    >
                      <Trash2 className="h-3 w-3" aria-hidden="true" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        ) : viewMode === "grouped" ? (
          <div className="space-y-3">
            {groupedEntries.map((group) => (
              <section key={group.gameKey} className="space-y-1.5">
                <div className="flex items-center justify-between border-b border-white/[0.08] px-1 pb-1">
                  <span className="truncate text-[11px] font-bold text-zinc-200">
                    {group.gameTitle}
                  </span>
                  <span className="rounded-xs bg-white/10 px-1.5 py-0.5 font-mono text-[9px] text-amber-300">
                    {group.items.length}
                  </span>
                </div>
                <div className="space-y-1.5">
                  {group.items.map((entry) => (
                    <SavedDesignCard
                      key={entry.item.designId}
                      entry={entry}
                      activeDesignId={activeDesignId}
                      hideGameName={group.items.length > 1}
                      onOpenPdf={onOpenPdf}
                      onRevealFolder={onRevealFolder}
                      onEditDesign={onEditDesign}
                      onApplyDesign={onApplyDesign}
                      onDeleteDesign={onDeleteDesign}
                    />
                  ))}
                </div>
              </section>
            ))}
          </div>
        ) : (
          filteredEntries.map((entry) => (
            <SavedDesignCard
              key={entry.item.designId}
              entry={entry}
              activeDesignId={activeDesignId}
              onOpenPdf={onOpenPdf}
              onRevealFolder={onRevealFolder}
              onEditDesign={onEditDesign}
              onApplyDesign={onApplyDesign}
              onDeleteDesign={onDeleteDesign}
            />
          ))
        )}
      </div>
    </div>
  );
}
