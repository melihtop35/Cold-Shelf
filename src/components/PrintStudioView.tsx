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
        className="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/60 p-5"
      >
        <div className="grid gap-4 md:grid-cols-2">
          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.print.gameLabel")}</span>
            <select
              value={selectedKey}
              onChange={(e) => handleSelectGame(e.target.value)}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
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

          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.print.templateLabel")}</span>
            <select
              value={template}
              onChange={(e) => {
                const next = e.target.value as CaseTemplate;
                setTemplate(next);
                setOutputPdfPath(buildDefaultPdfPath(defaultTempDir, title, next));
              }}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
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
          <label className="space-y-1 text-xs text-slate-300 sm:col-span-2">
            <span>{t("views.print.titleLabel")}</span>
            <input
              required
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>

          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.print.storeLabel")}</span>
            <select
              value={store}
              onChange={(e) => setStore(e.target.value as StoreKind)}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            >
              {(["steam", "gog", "epic", "amazon", "manual"] as StoreKind[]).map((s) => (
                <option key={s} value={s}>
                  {t(`stores.${s}`)}
                </option>
              ))}
            </select>
          </label>

          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.print.versionLabel")}</span>
            <input
              value={buildVersion}
              onChange={(e) => setBuildVersion(e.target.value)}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>
        </div>

        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <label className="space-y-1 text-xs text-slate-300 sm:col-span-2">
            <span>{t("views.print.archiveIdLabel")}</span>
            <input
              value={archiveId}
              onChange={(e) => setArchiveId(e.target.value)}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>

          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.print.volumeLabel")}</span>
            <input
              type="number"
              min={1}
              value={volumeIndex}
              onChange={(e) => setVolumeIndex(Math.max(1, Number(e.target.value) || 1))}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>

          <label className="space-y-1 text-xs text-slate-300">
            <span>{t("views.print.totalVolumesLabel")}</span>
            <input
              type="number"
              min={1}
              value={totalVolumes}
              onChange={(e) => setTotalVolumes(Math.max(1, Number(e.target.value) || 1))}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
            />
          </label>
        </div>

        <label className="block space-y-1 text-xs text-slate-300">
          <span>{t("views.print.outputPdfLabel")}</span>
          <input
            required
            value={outputPdfPath}
            onChange={(e) => setOutputPdfPath(e.target.value)}
            className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
          />
        </label>

        {artwork && (
          <div className="rounded-xl border border-sky-500/30 bg-sky-500/10 p-3 text-xs text-sky-200">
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
            className="inline-flex items-center gap-2 rounded-xl border border-slate-700 bg-slate-950 px-4 py-2 text-xs font-medium text-slate-200 hover:border-sky-500 disabled:opacity-50"
          >
            <ImageIcon className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
            {t("views.print.fetchArtButton")}
          </button>

          <button
            type="submit"
            disabled={generating}
            className="inline-flex items-center gap-2 rounded-xl bg-sky-500 px-5 py-2 text-xs font-semibold text-slate-950 disabled:opacity-50"
          >
            <Printer className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.print.generateButton")}
          </button>
        </div>
      </form>

      {error && (
        <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {result && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2">
            <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
            <span>
              {t("views.print.generatedOk", {
                width: result.pageWidthMm,
                height: result.pageHeightMm,
                bytes: formatBytes(result.bytesWritten),
                path: result.outputPdfPath,
              })}
            </span>
          </div>
          <span className="inline-flex items-center gap-1 rounded-md border border-emerald-500/30 bg-emerald-950/50 px-2.5 py-1 text-[11px]">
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
