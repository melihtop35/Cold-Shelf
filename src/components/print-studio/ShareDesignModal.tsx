import {
  AlertTriangle,
  Check,
  Copy,
  Download,
  FileArchive,
  Share2,
  Sparkles,
  Upload,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  exportDesignCsbox,
  exportDesignShareCode,
  importDesignCsbox,
  importDesignShareCode,
  type BoxArtDesign,
  type CsboxExportResult,
  type ImportedDesignResult,
  type ShareCodeExportResult,
} from "../../types/ipc";

interface ShareDesignModalProps {
  open: boolean;
  onClose: () => void;
  design: BoxArtDesign;
  slotSourceUrls: Record<string, string>;
  selectedGameKey: string;
  onImportedDesign: (result: ImportedDesignResult) => void;
}

export function ShareDesignModal({
  open,
  onClose,
  design,
  slotSourceUrls,
  selectedGameKey,
  onImportedDesign,
}: ShareDesignModalProps) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<"export" | "import">("export");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [shareCodeResult, setShareCodeResult] = useState<ShareCodeExportResult | null>(null);
  const [copied, setCopied] = useState(false);
  const [csboxResult, setCsboxResult] = useState<CsboxExportResult | null>(null);

  const [importCode, setImportCode] = useState("");
  const [bindToSelectedGame, setBindToSelectedGame] = useState(true);

  useEffect(() => {
    if (!open) return;
    setError(null);
    setCopied(false);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  useEffect(() => {
    setShareCodeResult(null);
    setCsboxResult(null);
    setCopied(false);
  }, [design]);

  if (!open) return null;

  const targetKey = bindToSelectedGame && selectedGameKey ? selectedGameKey : null;

  async function handleGenerateShareCode() {
    setBusy(true);
    setError(null);
    setCopied(false);
    try {
      const res = await exportDesignShareCode(design, slotSourceUrls);
      setShareCodeResult(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleCopyCode() {
    if (!shareCodeResult) return;
    try {
      await navigator.clipboard?.writeText(shareCodeResult.code);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      // ignore clipboard permission issues in restricted contexts
    }
  }

  async function handleExportCsbox() {
    setBusy(true);
    setError(null);
    try {
      const res = await exportDesignCsbox(design, slotSourceUrls, null);
      if (res) {
        setCsboxResult(res);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleImportShareCode() {
    if (!importCode.trim()) return;
    setBusy(true);
    setError(null);
    try {
      const res = await importDesignShareCode(importCode.trim(), targetKey);
      onImportedDesign(res);
      setImportCode("");
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleImportCsbox() {
    setBusy(true);
    setError(null);
    try {
      const res = await importDesignCsbox(null, targetKey);
      if (res) {
        onImportedDesign(res);
        onClose();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t("views.print.share.modalTitle")}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="w-full max-w-lg rounded-md border border-white/15 bg-[color:var(--surface-panel)] shadow-2xl">
        <div className="flex items-center justify-between border-b border-white/[0.08] px-4 py-3">
          <div className="flex items-center gap-2">
            <Share2 className="h-4 w-4 text-amber-400" aria-hidden="true" />
            <h3 className="text-sm font-bold text-white">
              {t("views.print.share.modalTitle")}
            </h3>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("drawer.close")}
            className="rounded-sm border border-white/10 p-1 text-zinc-400 hover:text-white"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div className="grid grid-cols-2 border-b border-white/[0.08] bg-[color:var(--surface-base)] p-1.5">
          <button
            type="button"
            onClick={() => {
              setTab("export");
              setError(null);
            }}
            className={`inline-flex items-center justify-center gap-1.5 rounded-sm px-3 py-1.5 text-xs font-bold ${
              tab === "export"
                ? "bg-amber-500 text-zinc-950"
                : "text-zinc-400 hover:text-white"
            }`}
          >
            <Upload className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.print.share.tabExport")}
          </button>
          <button
            type="button"
            onClick={() => {
              setTab("import");
              setError(null);
            }}
            className={`inline-flex items-center justify-center gap-1.5 rounded-sm px-3 py-1.5 text-xs font-bold ${
              tab === "import"
                ? "bg-amber-500 text-zinc-950"
                : "text-zinc-400 hover:text-white"
            }`}
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.print.share.tabImport")}
          </button>
        </div>

        <div className="space-y-4 p-4 text-xs">
          {tab === "export" ? (
            <>
              <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
                <div className="flex items-center justify-between gap-2">
                  <div>
                    <h4 className="font-bold text-white">
                      {t("views.print.share.shortCodeTitle")}
                    </h4>
                    <p className="mt-0.5 text-[11px] text-zinc-400">
                      {t("views.print.share.shortCodeDesc")}
                    </p>
                  </div>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleGenerateShareCode()}
                    className="inline-flex shrink-0 items-center gap-1.5 rounded-sm bg-amber-500 px-3 py-1.5 font-bold text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
                  >
                    <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.print.share.generateCodeButton")}
                  </button>
                </div>

                {shareCodeResult && (
                  <div className="space-y-2 pt-1">
                    <div className="flex items-center justify-between font-mono text-[10px] text-zinc-400">
                      <span>
                        {t("views.print.share.codeStats", {
                          chars: shareCodeResult.codeLength,
                          remote: shareCodeResult.remoteAssetCount,
                        })}
                      </span>
                      <button
                        type="button"
                        onClick={() => void handleCopyCode()}
                        className="inline-flex items-center gap-1 rounded-xs border border-amber-500/40 bg-amber-500/15 px-2 py-0.5 font-sans text-[10px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
                      >
                        {copied ? (
                          <Check className="h-3 w-3" aria-hidden="true" />
                        ) : (
                          <Copy className="h-3 w-3" aria-hidden="true" />
                        )}
                        {copied
                          ? t("views.print.share.copied")
                          : t("views.print.share.copyCode")}
                      </button>
                    </div>
                    <textarea
                      readOnly
                      rows={3}
                      value={shareCodeResult.code}
                      aria-label={t("views.print.share.shortCodeTitle")}
                      className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2 font-mono text-[11px] text-amber-200"
                    />
                    {shareCodeResult.hasLocalOnlyAssets && (
                      <div className="flex items-start gap-2 rounded-sm border border-amber-500/40 bg-amber-500/10 p-2.5 text-[11px] text-amber-200">
                        <AlertTriangle
                          className="mt-0.5 h-4 w-4 shrink-0 text-amber-400"
                          aria-hidden="true"
                        />
                        <span>
                          {t("views.print.share.localOnlyWarning", {
                            slots: shareCodeResult.localOnlySlots
                              .map((s) => t(`views.print.slots.${s}`))
                              .join(", "),
                          })}
                        </span>
                      </div>
                    )}
                  </div>
                )}
              </div>

              <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
                <div className="flex items-center justify-between gap-2">
                  <div>
                    <h4 className="font-bold text-white">
                      {t("views.print.share.csboxTitle")}
                    </h4>
                    <p className="mt-0.5 text-[11px] text-zinc-400">
                      {t("views.print.share.csboxDesc")}
                    </p>
                  </div>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleExportCsbox()}
                    className="inline-flex shrink-0 items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-3 py-1.5 font-bold text-emerald-200 hover:bg-emerald-500 hover:text-zinc-950 disabled:opacity-50"
                  >
                    <FileArchive className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.print.share.exportCsboxButton")}
                  </button>
                </div>

                {csboxResult && (
                  <p className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 p-2 font-mono text-[11px] text-emerald-300">
                    {t("views.print.share.csboxExportedOk", {
                      count: csboxResult.embeddedAssetCount,
                      path: csboxResult.outputPath,
                    })}
                  </p>
                )}
              </div>
            </>
          ) : (
            <>
              <label className="flex items-center gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-[11px] text-zinc-300">
                <input
                  type="checkbox"
                  checked={bindToSelectedGame}
                  onChange={(e) => setBindToSelectedGame(e.target.checked)}
                  className="accent-amber-500"
                />
                <span>{t("views.print.share.bindToCurrentGame")}</span>
              </label>

              <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
                <h4 className="font-bold text-white">
                  {t("views.print.share.importCodeTitle")}
                </h4>
                <textarea
                  rows={3}
                  value={importCode}
                  onChange={(e) => setImportCode(e.target.value)}
                  placeholder="CS1-..."
                  aria-label={t("views.print.share.importCodeTitle")}
                  className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2 font-mono text-[11px] text-white placeholder:text-zinc-600"
                />
                <button
                  type="button"
                  disabled={busy || !importCode.trim()}
                  onClick={() => void handleImportShareCode()}
                  className="inline-flex items-center gap-1.5 rounded-sm bg-amber-500 px-3.5 py-1.5 font-bold text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
                >
                  <Download className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.print.share.importCodeButton")}
                </button>
              </div>

              <div className="flex items-center justify-between gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
                <div>
                  <h4 className="font-bold text-white">
                    {t("views.print.share.importCsboxTitle")}
                  </h4>
                  <p className="mt-0.5 text-[11px] text-zinc-400">
                    {t("views.print.share.importCsboxDesc")}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleImportCsbox()}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-3 py-1.5 font-bold text-emerald-200 hover:bg-emerald-500 hover:text-zinc-950 disabled:opacity-50"
                >
                  <FileArchive className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.print.share.importCsboxButton")}
                </button>
              </div>
            </>
          )}

          {error && (
            <p className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-2 text-[11px] text-rose-300">
              {t("common.errorPrefix")}: {error}
            </p>
          )}
        </div>
      </div>
    </div>
  );
}
