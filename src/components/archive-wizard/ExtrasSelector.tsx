import {
  Archive,
  BookOpen,
  ChevronDown,
  ChevronUp,
  File,
  FilePlus2,
  FileText,
  Folder,
  FolderPlus,
  Image,
  Link2,
  Music,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  inspectArchiveExtraPaths,
  pickArchiveExtraFiles,
  pickArchiveExtraFolder,
  type StagedExtraItemDto,
} from "../../types/ipc";
import { MiniProgressBar } from "../MiniProgressBar";

interface ExtrasSelectorProps {
  extras: StagedExtraItemDto[];
  notes: Record<string, string>;
  onChangeNote: (path: string, note: string) => void;
  onAddExtras: (items: StagedExtraItemDto[]) => void;
  onRemoveExtra: (path: string) => void;
  onClearExtras: () => void;
}

function CategoryIcon({ category }: { category: string }) {
  const cls = "h-3.5 w-3.5 shrink-0 text-amber-400";
  switch (category) {
    case "manual":
      return <BookOpen className={cls} aria-hidden="true" />;
    case "image":
      return <Image className={cls} aria-hidden="true" />;
    case "save":
      return <Archive className={cls} aria-hidden="true" />;
    case "audio_video":
      return <Music className={cls} aria-hidden="true" />;
    case "note":
      return <FileText className={cls} aria-hidden="true" />;
    case "folder":
      return <Folder className={cls} aria-hidden="true" />;
    default:
      return <File className={cls} aria-hidden="true" />;
  }
}

export function ExtrasSelector({
  extras,
  notes,
  onChangeNote,
  onAddExtras,
  onRemoveExtra,
  onClearExtras,
}: ExtrasSelectorProps) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(extras.length > 0);
  const [showPasteInput, setShowPasteInput] = useState(false);
  const [extraInput, setExtraInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    if (extras.length > 0) {
      setExpanded(true);
    }
  }, [extras.length]);

  const totalExtrasBytes = extras.reduce((acc, item) => acc + item.sizeBytes, 0);

  async function handlePickFiles() {
    setBusy(true);
    setLocalError(null);
    try {
      const picked = await pickArchiveExtraFiles();
      if (picked.length > 0) {
        onAddExtras(picked);
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handlePickFolder() {
    setBusy(true);
    setLocalError(null);
    try {
      const picked = await pickArchiveExtraFolder();
      if (picked) {
        onAddExtras([picked]);
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleAddPath() {
    const trimmed = extraInput.trim();
    if (!trimmed) return;
    setBusy(true);
    setLocalError(null);
    try {
      const inspected = await inspectArchiveExtraPaths([trimmed]);
      if (inspected.length > 0) {
        onAddExtras(inspected);
        setExtraInput("");
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)]">
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((v) => !v)}
        className="flex w-full items-center justify-between gap-3 px-3.5 py-2.5 text-left hover:bg-white/[0.03]"
      >
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <FilePlus2 className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
          <span className="text-xs font-semibold text-zinc-200">
            {t("views.archive.extrasSectionTitle")}
          </span>
          {extras.length > 0 ? (
            <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-amber-200">
              {t("views.archive.extrasSummaryBadge", {
                count: extras.length,
                size: formatBytes(totalExtrasBytes),
              })}
            </span>
          ) : (
            <span className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-1.5 py-0.5 font-mono text-[10px] text-zinc-400">
              {t("views.archive.extrasEmptyBadge")}
            </span>
          )}
        </div>
        {expanded ? (
          <ChevronUp className="h-4 w-4 shrink-0 text-zinc-400" aria-hidden="true" />
        ) : (
          <ChevronDown className="h-4 w-4 shrink-0 text-zinc-400" aria-hidden="true" />
        )}
      </button>

      {expanded && (
        <div className="space-y-3 border-t border-white/[0.08] p-3.5">
          <p className="text-[11px] leading-relaxed text-zinc-400">
            {t("views.archive.extrasSectionSubtitle")}
          </p>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handlePickFiles()}
              className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-200 hover:bg-amber-500 hover:text-zinc-950 disabled:opacity-50"
            >
              <FilePlus2 className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.archive.extrasPickFilesButton")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handlePickFolder()}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400 disabled:opacity-50"
            >
              <FolderPlus className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
              {t("views.archive.extrasPickFolderButton")}
            </button>
            <button
              type="button"
              onClick={() => setShowPasteInput((v) => !v)}
              className={`inline-flex items-center gap-1.5 rounded-sm border px-2.5 py-1.5 text-xs font-medium ${
                showPasteInput
                  ? "border-amber-500/40 bg-amber-500/10 text-amber-200"
                  : "border-white/10 bg-[color:var(--surface-panel)] text-zinc-400 hover:text-zinc-200"
              }`}
            >
              <Link2 className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.archive.extrasPastePathToggle")}
            </button>

            {extras.length >= 2 && (
              <button
                type="button"
                onClick={onClearExtras}
                className="ml-auto inline-flex items-center gap-1 rounded-sm border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-[11px] font-medium text-rose-200 hover:bg-rose-500/20"
              >
                <Trash2 className="h-3 w-3" aria-hidden="true" />
                {t("views.archive.extrasClearAllButton")}
              </button>
            )}
          </div>

          {showPasteInput && (
            <div className="flex flex-wrap gap-2">
              <input
                value={extraInput}
                onChange={(e) => setExtraInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    void handleAddPath();
                  }
                }}
                placeholder={t("views.archive.extrasPlaceholder")}
                className="min-w-56 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-3 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500"
              />
              <button
                type="button"
                disabled={busy || !extraInput.trim()}
                onClick={() => void handleAddPath()}
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400 disabled:opacity-50"
              >
                {t("views.archive.extrasAddButton")}
              </button>
            </div>
          )}

          {busy && (
            <MiniProgressBar
              label={t("progress.actions.inspectingExtras")}
              size="xs"
            />
          )}

          {localError && (
            <p className="rounded-sm border border-rose-500/40 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-200">
              {localError}
            </p>
          )}

          {extras.length === 0 ? (
            <p className="text-[11px] text-zinc-500">{t("views.archive.extrasEmpty")}</p>
          ) : (
            <div className="space-y-1.5">
              {extras.map((item) => (
                <div
                  key={item.path}
                  className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-2.5 py-1.5 text-xs"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-2">
                      <CategoryIcon category={item.category} />
                      <span className="shrink-0 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-1.5 py-0.5 font-mono text-[10px] text-zinc-300">
                        {t(`views.archive.extrasCategories.${item.category}`, {
                          defaultValue: item.category,
                        })}
                      </span>
                      <span className="truncate font-medium text-white" title={item.path}>
                        {item.fileName}
                      </span>
                      {item.isDir && (
                        <span className="shrink-0 font-mono text-[10px] text-zinc-400">
                          · {t("views.archive.extrasFolderFileCount", { count: item.fileCount })}
                        </span>
                      )}
                    </div>
                    <div className="flex shrink-0 items-center gap-2">
                      <span className="font-mono text-[11px] text-amber-200">
                        {formatBytes(item.sizeBytes)}
                      </span>
                      <button
                        type="button"
                        onClick={() => onRemoveExtra(item.path)}
                        aria-label={t("views.archive.removeExtraAria", { file: item.fileName })}
                        className="rounded-sm p-0.5 text-zinc-400 hover:bg-white/10 hover:text-white"
                      >
                        <X className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                    </div>
                  </div>
                  {item.category !== "image" && (
                    <textarea
                      aria-label={t("views.archive.extraNoteLabel", { file: item.fileName })}
                      placeholder={t("views.archive.extraNotePlaceholder")}
                      value={notes[item.path] ?? ""}
                      onChange={(event) => onChangeNote(item.path, event.target.value)}
                      maxLength={2000}
                      rows={2}
                      className="mt-2 w-full resize-y rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2 text-xs text-zinc-200 placeholder:text-zinc-500"
                    />
                  )}
                </div>
              ))}
              <p className="pt-1 text-right font-mono text-[11px] text-amber-300">
                {t("views.archive.extrasTotalFooter", {
                  size: formatBytes(totalExtrasBytes),
                })}
              </p>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
