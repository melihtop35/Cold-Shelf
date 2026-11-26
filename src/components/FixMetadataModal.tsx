import { Check, Search, Sparkles, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useScrollLock } from "../hooks/useScrollLock";
import {
  applyMetadataMatch,
  searchMetadataCandidates,
  type GameRichMetadata,
  type MetadataSearchCandidate,
  type UnifiedGameEntry,
} from "../types/ipc";
import { localizeMetadataProvider } from "../utils/i18nFormat";

interface FixMetadataModalProps {
  game: UnifiedGameEntry;
  onClose: () => void;
  onApplied: (metadata: GameRichMetadata) => void;
}

export function FixMetadataModal({ game, onClose, onApplied }: FixMetadataModalProps) {
  const { t } = useTranslation();
  useScrollLock(true);
  const [query, setQuery] = useState(game.title);
  const [loading, setLoading] = useState(false);
  const [applyingId, setApplyingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [candidates, setCandidates] = useState<MetadataSearchCandidate[]>([]);
  const [thumbStep, setThumbStep] = useState<Record<string, number>>({});

  async function runSearch(searchTerm: string) {
    const trimmed = searchTerm.trim();
    if (!trimmed) return;
    setLoading(true);
    setError(null);
    setThumbStep({});
    try {
      const list = await searchMetadataCandidates(trimmed, game.store);
      const hasConfident = list.some((c) => c.confidence >= 0.25);
      setCandidates(hasConfident ? list.filter((c) => c.confidence >= 0.25) : list);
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
      role="dialog"
      aria-modal="true"
      aria-label={t("fixMatch.modalTitle")}
      className="fixed inset-0 z-50 flex items-center justify-center overscroll-contain bg-black/80 p-4"
    >
      <div className="flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-md border border-white/15 bg-[#111318] shadow-2xl">
        <div className="flex items-center justify-between gap-3 border-b border-white/[0.08] bg-[#090A0D] px-5 py-3.5">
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
            className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[#181B22] px-2.5 py-1 font-mono text-xs text-zinc-200 hover:border-amber-400"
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
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("fixMatch.searchPlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] py-1.5 pl-8 pr-3 text-xs text-white placeholder:text-zinc-500"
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

        <div className="flex-1 space-y-2.5 overflow-y-auto overscroll-contain p-5">
          {error && (
            <p className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-2.5 text-xs text-rose-300">
              {t("common.errorPrefix")}: {error}
            </p>
          )}

          {!loading && candidates.length === 0 && (
            <p className="py-8 text-center text-xs text-zinc-400">{t("fixMatch.noCandidates")}</p>
          )}

          {candidates.map((cand) => {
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
                  <div className="h-16 w-11 shrink-0 overflow-hidden rounded-sm border border-white/10 bg-[#181B22]">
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
