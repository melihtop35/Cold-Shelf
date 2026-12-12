import { Check, HelpCircle, Search, Sparkles, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../hooks/useGamepad";
import { useFocusTrap } from "../hooks/useFocusTrap";
import { useScrollLock } from "../hooks/useScrollLock";
import {
  activateFocusedElement,
  focusFirstInScope,
  moveSpatialFocus,
  scrollActiveScope,
} from "../utils/gamepadSpatialNav";
import {
  applyMetadataMatch,
  searchMetadataCandidates,
  type GameRichMetadata,
  type MetadataSearchCandidate,
  type UnifiedGameEntry,
} from "../types/ipc";
import { localizeMetadataProvider } from "../utils/i18nFormat";
import {
  clearFilterTokens,
  insertFilterToken,
  matchesCandidateFilters,
  parseSearchQuery,
  removeFilterToken,
} from "../utils/searchFilters";
import { MiniProgressBar } from "./MiniProgressBar";

interface FixMetadataModalProps {
  game: UnifiedGameEntry;
  onClose: () => void;
  onApplied: (metadata: GameRichMetadata) => void;
}

const FIX_MATCH_FILTER_CHIPS = [
  { prefix: "#year:", hintKey: "searchFilters.items.year" },
  { prefix: "#tag:", hintKey: "searchFilters.items.tag" },
  { prefix: "#provider:", hintKey: "searchFilters.items.provider" },
  { prefix: "#dev:", hintKey: "searchFilters.items.dev" },
  { prefix: "#pub:", hintKey: "searchFilters.items.pub" },
  { prefix: "#id:", hintKey: "searchFilters.items.id" },
] as const;

export function FixMetadataModal({ game, onClose, onApplied }: FixMetadataModalProps) {
  const { t } = useTranslation();
  useScrollLock(true);
  const [query, setQuery] = useState(game.title);
  const [loading, setLoading] = useState(false);
  const [applyingId, setApplyingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [candidates, setCandidates] = useState<MetadataSearchCandidate[]>([]);
  const [thumbStep, setThumbStep] = useState<Record<string, number>>({});
  const [showFilterHelp, setShowFilterHelp] = useState(false);
  const [lastSubmittedQuery, setLastSubmittedQuery] = useState(game.title);
  const [lastSearchedText, setLastSearchedText] = useState(game.title.trim().toLowerCase());
  const inputRef = useRef<HTMLInputElement | null>(null);
  const modalRef = useRef<HTMLDivElement | null>(null);
  useFocusTrap(modalRef, true, { initialFocusRef: inputRef });

  const parsedQuery = useMemo(() => parseSearchQuery(query), [query]);

  async function runSearch(searchTerm: string) {
    const trimmed = searchTerm.trim();
    if (!trimmed) return;
    const parsed = parseSearchQuery(trimmed);
    if (!parsed.textQuery.trim()) return;
    setLoading(true);
    setError(null);
    setThumbStep({});
    try {
      const list = await searchMetadataCandidates(trimmed, game.store);
      const hasConfident = list.some((c) => c.confidence >= 0.25);
      setCandidates(hasConfident ? list.filter((c) => c.confidence >= 0.25) : list);
      setLastSubmittedQuery(trimmed);
      setLastSearchedText(parsed.textQuery.trim().toLowerCase());
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void runSearch(game.title);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [game.store, game.storeAppId]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  useEffect(() => {
    if (typeof document !== "undefined" && document.documentElement.dataset.inputMode === "gamepad") {
      focusFirstInScope(modalRef.current ?? undefined);
    }
  }, [game.store, game.storeAppId]);

  useGamepad(
    (action) => {
      const scope = modalRef.current ?? undefined;
      if (action === "cancel") {
        if (typeof document !== "undefined" && document.activeElement === inputRef.current) {
          inputRef.current?.blur();
          return true;
        }
        onClose();
        return true;
      }
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        moveSpatialFocus(action, scope);
        return true;
      }
      if (action === "confirm") {
        activateFocusedElement(scope);
        return true;
      }
      if (action === "scroll_up") {
        scrollActiveScope(-140);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(140);
        return true;
      }
      return true;
    },
    { priority: 95 },
  );

  const isLocalFilterActive =
    parsedQuery.filters.length > 0 &&
    (parsedQuery.textQuery.trim().toLowerCase() === lastSearchedText ||
      parsedQuery.textQuery.trim() === "");

  const visibleCandidates = useMemo(() => {
    if (!isLocalFilterActive) return candidates;
    return candidates.filter((cand) => matchesCandidateFilters(cand, parsedQuery));
  }, [candidates, isLocalFilterActive, parsedQuery]);

  function handleInsertChip(prefix: string) {
    setQuery((prev) => insertFilterToken(prev, prefix));
    requestAnimationFrame(() => {
      const el = inputRef.current;
      if (!el) return;
      el.focus();
      const len = el.value.length;
      el.setSelectionRange(len, len);
    });
  }

  function handleUpdateQueryAndMaybeResearch(nextQuery: string) {
    setQuery(nextQuery);
    if (parseSearchQuery(lastSubmittedQuery).filters.length > 0) {
      void runSearch(nextQuery);
    }
  }

  async function handleApply(candidate: MetadataSearchCandidate) {
    const candKey = `${candidate.provider}:${candidate.providerId}`;
    setApplyingId(candKey);
    setError(null);
    try {
      const gameKey = `${game.store}:${game.storeAppId}`;
      const applied = await applyMetadataMatch(gameKey, candidate);
      onApplied(applied);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setApplyingId(null);
    }
  }

  return (
    <div
      ref={modalRef}
      role="dialog"
      aria-modal="true"
      aria-label={t("fixMatch.modalTitle")}
      className="fixed inset-0 z-50 flex items-center justify-center overscroll-contain bg-black/80 p-4"
    >
      <div className="flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-md border border-white/15 bg-[color:var(--surface-panel)] shadow-2xl">
        <div className="flex items-center justify-between gap-3 border-b border-white/[0.08] bg-[color:var(--surface-base)] px-5 py-3.5">
          <div className="min-w-0">
            <h2 className="flex items-center gap-2 text-sm font-bold text-white">
              <Sparkles className="h-4 w-4 text-amber-400" aria-hidden="true" />
              {t("fixMatch.modalTitle")}
            </h2>
            <p className="truncate font-mono text-[11px] text-zinc-400">
              {game.title} · {t(`stores.${game.store}`)} ({game.storeAppId})
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("drawer.close")}
            className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1 font-mono text-xs text-zinc-200 hover:border-amber-400"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
            {t("drawer.close")}
          </button>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            void runSearch(query);
          }}
          className="flex items-center gap-2 border-b border-white/[0.06] bg-[#0D0F14] px-5 py-3"
        >
          <div className="relative flex-1">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500"
              aria-hidden="true"
            />
            <input
              ref={inputRef}
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("fixMatch.searchPlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] py-1.5 pl-8 pr-3 text-xs text-white placeholder:text-zinc-500"
            />
          </div>
          <button
            type="submit"
            disabled={loading}
            className="rounded-sm bg-amber-500 px-4 py-1.5 text-xs font-bold text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
          >
            {loading ? t("common.loading") : t("fixMatch.searchButton")}
          </button>
        </form>

        <div
          data-testid="fix-match-filter-bar"
          className="space-y-2 border-b border-white/[0.06] bg-[#0B0D12] px-5 py-2"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="font-mono text-[10px] uppercase tracking-wider text-zinc-500">
                {t("searchFilters.label")}
              </span>
              {FIX_MATCH_FILTER_CHIPS.map((chip) => (
                <button
                  key={chip.prefix}
                  type="button"
                  title={t(chip.hintKey)}
                  onClick={() => handleInsertChip(chip.prefix)}
                  className="rounded-sm border border-white/10 bg-[#141720] px-1.5 py-0.5 font-mono text-[10px] text-amber-300/90 transition-colors hover:border-amber-400/60 hover:bg-amber-500/15 hover:text-amber-200"
                >
                  {chip.prefix}
                </button>
              ))}
            </div>
            <button
              type="button"
              aria-expanded={showFilterHelp}
              onClick={() => setShowFilterHelp((prev) => !prev)}
              className={`inline-flex items-center gap-1 rounded-sm border px-2 py-0.5 font-mono text-[10px] transition-colors ${
                showFilterHelp
                  ? "border-amber-400/60 bg-amber-500/15 text-amber-300"
                  : "border-white/10 bg-[#141720] text-zinc-400 hover:text-zinc-200"
              }`}
            >
              <HelpCircle className="h-3 w-3" aria-hidden="true" />
              {t("searchFilters.helpToggle")}
            </button>
          </div>

          {showFilterHelp && (
            <div
              data-testid="fix-match-filter-help"
              className="rounded-sm border border-amber-500/25 bg-[color:var(--surface-base)] p-2.5 text-[11px] text-zinc-300"
            >
              <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                {FIX_MATCH_FILTER_CHIPS.map((chip) => (
                  <div key={chip.prefix} className="flex items-baseline gap-1.5">
                    <code className="shrink-0 rounded bg-amber-500/10 px-1 py-0.5 font-mono text-[10px] text-amber-300">
                      {chip.prefix}
                    </code>
                    <span className="text-[10px] text-zinc-400">{t(chip.hintKey)}</span>
                  </div>
                ))}
              </div>
              <p className="mt-2 border-t border-white/[0.06] pt-1.5 font-mono text-[10px] text-zinc-400">
                <span className="text-zinc-500">{t("searchFilters.exampleLabel")} </span>
                <span className="text-amber-200">{t("searchFilters.exampleFixMatch")}</span>
              </p>
            </div>
          )}

          {parsedQuery.filters.length > 0 && (
            <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
              <div className="flex flex-wrap items-center gap-1.5">
                {parsedQuery.filters.map((token, idx) => (
                  <button
                    key={`${token.rawToken}-${idx}`}
                    type="button"
                    aria-label={t("searchFilters.removeFilter", { token: token.rawToken })}
                    onClick={() =>
                      handleUpdateQueryAndMaybeResearch(removeFilterToken(query, token))
                    }
                    className="inline-flex items-center gap-1 rounded-sm border border-amber-500/45 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] text-amber-200 hover:border-amber-400 hover:bg-amber-500/25"
                  >
                    <span>{token.rawToken}</span>
                    <X className="h-2.5 w-2.5" aria-hidden="true" />
                  </button>
                ))}
                {parsedQuery.filters.length > 1 && (
                  <button
                    type="button"
                    onClick={() => handleUpdateQueryAndMaybeResearch(clearFilterTokens(query))}
                    className="font-mono text-[10px] text-zinc-400 underline-offset-2 hover:text-white hover:underline"
                  >
                    {t("searchFilters.clearAll")}
                  </button>
                )}
              </div>
              {isLocalFilterActive && candidates.length > 0 && (
                <span className="font-mono text-[10px] text-zinc-400">
                  {t("searchFilters.showingCount", {
                    shown: visibleCandidates.length,
                    total: candidates.length,
                  })}
                </span>
              )}
            </div>
          )}
        </div>

        <div className="flex-1 space-y-2.5 overflow-y-auto overscroll-contain p-5">
          {(loading || applyingId !== null) && (
            <div className="rounded-sm border border-amber-500/30 bg-[color:var(--surface-base)] p-2.5">
              <MiniProgressBar
                label={
                  applyingId !== null
                    ? t("progress.actions.applyingMetadata")
                    : t("progress.actions.searchingMetadata")
                }
                size="xs"
              />
            </div>
          )}

          {error && (
            <p className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-2.5 text-xs text-rose-300">
              {t("common.errorPrefix")}: {error}
            </p>
          )}

          {!loading && visibleCandidates.length === 0 && (
            <div className="space-y-3 py-8 text-center">
              <p className="text-xs text-zinc-400">
                {candidates.length > 0 && parsedQuery.filters.length > 0
                  ? t("fixMatch.noFilteredCandidates")
                  : t("fixMatch.noCandidates")}
              </p>
              {parsedQuery.filters.length > 0 && (
                <div className="flex flex-wrap items-center justify-center gap-2">
                  <button
                    type="button"
                    onClick={() => handleUpdateQueryAndMaybeResearch(clearFilterTokens(query))}
                    className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1 font-mono text-[11px] text-zinc-200 hover:border-amber-400"
                  >
                    {t("searchFilters.clearAll")}
                  </button>
                  {query.trim() !== lastSubmittedQuery &&
                    parsedQuery.textQuery.trim().length > 0 && (
                      <button
                        type="button"
                        onClick={() => void runSearch(query)}
                        className="rounded-sm bg-amber-500 px-3 py-1 text-[11px] font-bold text-zinc-950 hover:bg-amber-400"
                      >
                        {t("fixMatch.searchWithFilters")}
                      </button>
                    )}
                </div>
              )}
            </div>
          )}

          {visibleCandidates.map((cand) => {
            const key = `${cand.provider}:${cand.providerId}`;
            const busy = applyingId === key;
            const steamFallbackHeader =
              cand.provider === "steam"
                ? `https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/${cand.providerId}/header.jpg`
                : null;
            const thumbUrls = Array.from(
              new Set(
                [cand.coverUrl, cand.previewUrl, cand.heroUrl, steamFallbackHeader].filter(
                  (u): u is string => Boolean(u && u.trim().length > 0),
                ),
              ),
            );
            const idx = thumbStep[key] ?? 0;
            const activeThumbUrl = idx < thumbUrls.length ? thumbUrls[idx] : null;
            return (
              <div
                key={key}
                className="flex items-center justify-between gap-3 rounded-sm border border-white/[0.08] bg-[#0D0F14] p-3"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <div className="h-16 w-11 shrink-0 overflow-hidden rounded-sm border border-white/10 bg-[color:var(--surface-plate)]">
                    {activeThumbUrl ? (
                      <img
                        src={activeThumbUrl}
                        alt={cand.title}
                        loading="lazy"
                        decoding="async"
                        referrerPolicy="no-referrer"
                        onError={() =>
                          setThumbStep((prev) => ({ ...prev, [key]: (prev[key] ?? 0) + 1 }))
                        }
                        className="h-full w-full object-cover"
                      />
                    ) : (
                      <div className="flex h-full w-full items-center justify-center font-mono text-[9px] uppercase text-zinc-500">
                        {localizeMetadataProvider(t, cand.provider).slice(0, 4)}
                      </div>
                    )}
                  </div>
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="truncate text-xs font-bold text-white">{cand.title}</span>
                      <span className="rounded-sm border border-amber-500/35 bg-amber-500/10 px-1.5 py-0.5 font-mono text-[9px] uppercase text-amber-300">
                        {localizeMetadataProvider(t, cand.provider)}
                      </span>
                      <span className="font-mono text-[10px] text-emerald-400">
                        {Math.round(cand.confidence * 100)}%
                      </span>
                    </div>
                    <p className="truncate font-mono text-[10px] text-zinc-400">
                      {[cand.releaseYear, cand.developer, cand.providerId]
                        .filter(Boolean)
                        .join(" · ")}
                    </p>
                    {cand.genres.length > 0 && (
                      <div className="flex flex-wrap items-center gap-1">
                        {cand.genres.slice(0, 3).map((genre) => (
                          <span
                            key={genre}
                            className="rounded-sm border border-white/10 bg-[#141720] px-1.5 py-0.5 font-mono text-[9px] text-zinc-300"
                          >
                            {genre}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </div>

                <button
                  type="button"
                  disabled={Boolean(applyingId)}
                  onClick={() => void handleApply(cand)}
                  className="inline-flex shrink-0 items-center gap-1 rounded-sm border border-emerald-500/45 bg-emerald-500/15 px-3 py-1.5 text-xs font-semibold text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950 disabled:opacity-50"
                >
                  <Check className="h-3.5 w-3.5" aria-hidden="true" />
                  {busy ? t("common.loading") : t("fixMatch.applyButton")}
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
