import { CheckCircle2, FileDown, Image as ImageIcon, Printer } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  fetchGameArtwork,
  formatBytes,
  generateCasePdf,
  type ArtworkBundle,
  type CaseTemplate,
  type PrintCaseResult,
  type StoreKind,
  type UnifiedGameEntry,
} from "../types/ipc";

interface PrintStudioViewProps {
  games: UnifiedGameEntry[];
  defaultTempDir: string;
  initialGame?: UnifiedGameEntry | null;
}

const TEMPLATES: CaseTemplate[] = [
  "ps4_ps5_bluray",
  "standard_dvd",
  "cd_jewel",
  "media_sticker_sheet",
];

function buildDefaultPdfPath(baseDir: string, title: string, template: CaseTemplate): string {
  const slug =
    title
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "") || "game";
  const sep = baseDir.includes("\\") ? "\\" : "/";
  const root = baseDir ? (baseDir.endsWith(sep) ? baseDir.slice(0, -1) : baseDir) : ".";
  return `${root}${sep}${slug}-${template}-a4.pdf`;
}

export function PrintStudioView({ games, defaultTempDir, initialGame }: PrintStudioViewProps) {
  const { t } = useTranslation();
  const [selectedKey, setSelectedKey] = useState("");
  const [title, setTitle] = useState("Portal 2");
  const [store, setStore] = useState<StoreKind>("steam");
  const [appId, setAppId] = useState("620");
  const [buildVersion, setBuildVersion] = useState("1.0");
  const [archiveId, setArchiveId] = useState("");
  const [volumeIndex, setVolumeIndex] = useState(1);
  const [totalVolumes, setTotalVolumes] = useState(1);
  const [template, setTemplate] = useState<CaseTemplate>("ps4_ps5_bluray");
  const [outputPdfPath, setOutputPdfPath] = useState(() =>
    buildDefaultPdfPath(defaultTempDir, "Portal 2", "ps4_ps5_bluray"),
  );

  const [artwork, setArtwork] = useState<ArtworkBundle | null>(null);
  const [fetchingArt, setFetchingArt] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [result, setResult] = useState<PrintCaseResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!initialGame) return;
    const key = `${initialGame.store}:${initialGame.storeAppId}`;
    const firstShelf = initialGame.shelfArchives[0];
    setSelectedKey(key);
    setTitle(initialGame.title);
    setStore(initialGame.store);
    setAppId(initialGame.storeAppId);
    setBuildVersion(
      initialGame.installedGame?.buildVersion ??
        firstShelf?.buildVersion ??
        initialGame.buildVersion ??
        "1.0",
    );
    setArchiveId(firstShelf?.archiveId ?? "");
    setTotalVolumes(firstShelf?.volumeCount ?? 1);
    setVolumeIndex(1);
    setOutputPdfPath(buildDefaultPdfPath(defaultTempDir, initialGame.title, template));
    if (initialGame.metadata?.coverPath) {
      setArtwork({
        gameTitle: initialGame.title,
        source: initialGame.metadata.source,
        coverPath: initialGame.metadata.coverPath,
        gridPath: initialGame.metadata.coverPath,
        heroPath: initialGame.metadata.heroPath,
        logoPath: initialGame.metadata.logoPath,
        notes: [],
      });
    }
  }, [initialGame, defaultTempDir, template]);

  function handleSelectGame(key: string) {
    setSelectedKey(key);
    setResult(null);
    setArtwork(null);
    const match = games.find((g) => `${g.store}:${g.storeAppId}` === key);
    if (!match) return;
    const nextTitle = match.title;
    const firstShelf = match.shelfArchives[0];
    setTitle(nextTitle);
    setStore(match.store);
    setAppId(match.storeAppId);
    setBuildVersion(match.installedGame?.buildVersion ?? firstShelf?.buildVersion ?? match.buildVersion ?? "1.0");
    setArchiveId(firstShelf?.archiveId ?? "");
    setTotalVolumes(firstShelf?.volumeCount ?? 1);
    setVolumeIndex(1);
    setOutputPdfPath(buildDefaultPdfPath(defaultTempDir, nextTitle, template));
    if (match.metadata?.coverPath) {
      setArtwork({
        gameTitle: match.title,
        source: match.metadata.source,
        coverPath: match.metadata.coverPath,
        gridPath: match.metadata.coverPath,
        heroPath: match.metadata.heroPath,
        logoPath: match.metadata.logoPath,
        notes: [],
      });
    }
  }

  async function handleFetchArt() {
    setError(null);
    setFetchingArt(true);
    try {
      const bundle = await fetchGameArtwork(title.trim(), store, appId.trim());
      setArtwork(bundle);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setFetchingArt(false);
    }
  }

  async function handleGenerate(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setResult(null);
    setGenerating(true);
    try {
      const res = await generateCasePdf({
        template,
        title: title.trim(),
        store,
        buildVersion: buildVersion.trim() || "1.0",
        archiveId: archiveId.trim() || null,
        volumeIndex,
        totalVolumes,
        coverImagePath: artwork?.coverPath ?? null,
        outputPdfPath: outputPdfPath.trim(),
      });
      setResult(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setGenerating(false);
    }
  }

  return (
    <div className="space-y-5">
      <form
        onSubmit={handleGenerate}
        className="space-y-4 rounded-md border border-white/[0.08] bg-[#111318] p-5"
      >
        <div className="grid gap-4 md:grid-cols-2">
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.print.gameLabel")}</span>
            <select
              value={selectedKey}
              onChange={(e) => handleSelectGame(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            >
              <option value="">{t("views.print.customEntryOption")}</option>
              {games.map((g) => {
                const k = `${g.store}:${g.storeAppId}`;
                return (
                  <option key={k} value={k}>
                    {g.title} ({t(`stores.${g.store}`)})
                  </option>
                );
              })}
            </select>
          </label>

          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.print.templateLabel")}</span>
            <select
              value={template}
              onChange={(e) => {
                const next = e.target.value as CaseTemplate;
                setTemplate(next);
                setOutputPdfPath(buildDefaultPdfPath(defaultTempDir, title, next));
              }}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            >
              {TEMPLATES.map((tpl) => (
                <option key={tpl} value={tpl}>
                  {t(`views.print.templates.${tpl}`)}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <label className="space-y-1 text-xs text-zinc-300 sm:col-span-2">
            <span>{t("views.print.titleLabel")}</span>
            <input
              required
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            />
          </label>

          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.print.storeLabel")}</span>
            <select
              value={store}
              onChange={(e) => setStore(e.target.value as StoreKind)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            >
              {(["steam", "gog", "epic", "amazon", "manual"] as StoreKind[]).map((s) => (
                <option key={s} value={s}>
                  {t(`stores.${s}`)}
                </option>
              ))}
            </select>
          </label>

          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.print.versionLabel")}</span>
            <input
              value={buildVersion}
              onChange={(e) => setBuildVersion(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white"
            />
          </label>
        </div>

        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <label className="space-y-1 text-xs text-zinc-300 sm:col-span-2">
            <span>{t("views.print.archiveIdLabel")}</span>
            <input
              value={archiveId}
              onChange={(e) => setArchiveId(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white"
            />
          </label>

          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.print.volumeLabel")}</span>
            <input
              type="number"
              min={1}
              value={volumeIndex}
              onChange={(e) => setVolumeIndex(Math.max(1, Number(e.target.value) || 1))}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white"
            />
          </label>

          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.print.totalVolumesLabel")}</span>
            <input
              type="number"
              min={1}
              value={totalVolumes}
              onChange={(e) => setTotalVolumes(Math.max(1, Number(e.target.value) || 1))}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white"
            />
          </label>
        </div>

        <label className="block space-y-1 text-xs text-zinc-300">
          <span>{t("views.print.outputPdfLabel")}</span>
          <input
            required
            value={outputPdfPath}
            onChange={(e) => setOutputPdfPath(e.target.value)}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white"
          />
        </label>

        {artwork && (
          <div className="rounded-sm border border-amber-500/35 bg-amber-500/10 p-3 font-mono text-xs text-amber-200">
            {artwork.coverPath
              ? t("views.print.artStatusFound", {
                  source: artwork.source,
                  path: artwork.coverPath,
                })
              : t("views.print.artStatusMissing")}
          </div>
        )}

        <div className="flex flex-wrap gap-3">
          <button
            type="button"
            disabled={fetchingArt || !title.trim()}
            onClick={() => void handleFetchArt()}
            className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[#181B22] px-4 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400 disabled:opacity-50"
          >
            <ImageIcon className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("views.print.fetchArtButton")}
          </button>

          <button
            type="submit"
            disabled={generating}
            className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-5 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
          >
            <Printer className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.print.generateButton")}
          </button>
        </div>
      </form>

      {error && (
        <div className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {result && (
        <div className="flex items-center justify-between gap-3 rounded-md border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2">
            <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
            <span className="font-mono">
              {t("views.print.generatedOk", {
                width: result.pageWidthMm,
                height: result.pageHeightMm,
                bytes: formatBytes(result.bytesWritten),
                path: result.outputPdfPath,
              })}
            </span>
          </div>
          <span className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/30 bg-[#090A0D] px-2.5 py-1 font-mono text-[11px]">
            <FileDown className="h-3 w-3" aria-hidden="true" />
            {result.embeddedCoverImage
              ? t("views.print.embeddedCoverYes")
              : t("views.print.embeddedCoverNo")}
          </span>
        </div>
      )}
    </div>
  );
}
