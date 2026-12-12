import { FolderOpen, Pencil, Play, Plus, Save, Terminal, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  deleteGameLaunchAction,
  listGameLaunchActions,
  pickGameActionExecutable,
  pickGameActionWorkingDir,
  previewGameLaunchAction,
  runGameLaunchAction,
  saveGameLaunchAction,
  type GameActionLaunchResult,
  type GameLaunchAction,
  type ResolvedGameLaunchAction,
  type UnifiedGameEntry,
} from "../types/ipc";

interface GameLaunchActionsPanelProps {
  game: UnifiedGameEntry;
  compact?: boolean;
}

function makeActionId(label: string): string {
  const slug = label
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32);
  const suffix = Math.random().toString(36).slice(2, 8);
  return `${slug || "action"}-${suffix}`;
}

export function GameLaunchActionsPanel({
  game,
  compact = false,
}: GameLaunchActionsPanelProps) {
  const { t } = useTranslation();
  const gameKey = `${game.store}:${game.storeAppId}`;

  const [open, setOpen] = useState(compact);
  const [actions, setActions] = useState<GameLaunchAction[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [editorOpen, setEditorOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [label, setLabel] = useState("");
  const [executablePath, setExecutablePath] = useState("");
  const [argsText, setArgsText] = useState("");
  const [workingDir, setWorkingDir] = useState("");
  const [sortOrder, setSortOrder] = useState(0);
  const [busy, setBusy] = useState(false);
  const [runningId, setRunningId] = useState<string | null>(null);
  const [preview, setPreview] = useState<ResolvedGameLaunchAction | null>(null);
  const [launchResult, setLaunchResult] = useState<GameActionLaunchResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setError(null);
    setLaunchResult(null);
    setPreview(null);
    if (typeof listGameLaunchActions !== "function") {
      setActions([]);
      setLoaded(true);
      return;
    }
    void listGameLaunchActions(gameKey)
      .then((items) => {
        if (!active) return;
        setActions(Array.isArray(items) ? items : []);
        setLoaded(true);
      })
      .catch((err) => {
        if (!active) return;
        setError(err instanceof Error ? err.message : String(err));
        setLoaded(true);
      });
    return () => {
      active = false;
    };
  }, [open, gameKey]);

  function openNewForm() {
    setEditingId(null);
    setLabel("");
    setExecutablePath("");
    setArgsText("");
    setWorkingDir("");
    setSortOrder(actions.length);
    setError(null);
    setPreview(null);
    setEditorOpen(true);
  }

  function openEditForm(action: GameLaunchAction) {
    setEditingId(action.id);
    setLabel(action.label);
    setExecutablePath(action.executablePath);
    setArgsText(action.args.join("\n"));
    setWorkingDir(action.workingDir ?? "");
    setSortOrder(action.sortOrder);
    setError(null);
    setPreview(null);
    setEditorOpen(true);
  }

  async function handleBrowseExecutable() {
    if (typeof pickGameActionExecutable !== "function") return;
    setError(null);
    try {
      const picked = await pickGameActionExecutable(game.installPath);
      if (picked) setExecutablePath(picked);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleBrowseWorkingDir() {
    if (typeof pickGameActionWorkingDir !== "function") return;
    setError(null);
    try {
      const picked = await pickGameActionWorkingDir(game.installPath);
      if (picked) setWorkingDir(picked);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleSave() {
    if (typeof saveGameLaunchAction !== "function") return;
    setError(null);
    setLaunchResult(null);
    setBusy(true);
    try {
      const args = argsText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line.length > 0);
      const next = await saveGameLaunchAction({
        id: editingId ?? makeActionId(label),
        gameKey,
        label: label.trim(),
        executablePath: executablePath.trim(),
        args,
        workingDir: workingDir.trim() || null,
        sortOrder: Number.isFinite(sortOrder) ? Math.max(0, Math.floor(sortOrder)) : 0,
      });
      setActions(Array.isArray(next) ? next : []);
      setEditorOpen(false);
      setEditingId(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleDelete(actionId: string) {
    if (typeof deleteGameLaunchAction !== "function") return;
    setError(null);
    setLaunchResult(null);
    setBusy(true);
    try {
      const next = await deleteGameLaunchAction(gameKey, actionId);
      setActions(Array.isArray(next) ? next : []);
      if (preview?.actionId === actionId) setPreview(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handlePreview(actionId: string) {
    if (typeof previewGameLaunchAction !== "function") return;
    setError(null);
    setBusy(true);
    try {
      const resolved = await previewGameLaunchAction(gameKey, actionId, game.installPath);
      setPreview(resolved);
    } catch (err) {
      setPreview(null);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleRun(actionId: string) {
    if (typeof runGameLaunchAction !== "function") return;
    setError(null);
    setLaunchResult(null);
    setRunningId(actionId);
    try {
      const result = await runGameLaunchAction(gameKey, actionId, game.installPath);
      setLaunchResult(result);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRunningId(null);
    }
  }

  if (compact) {
    if (!loaded || actions.length === 0) return null;
    return (
      <div className="space-y-2">
        <div className="flex flex-wrap items-center gap-2">
          {actions.map((action) => (
            <button
              key={action.id}
              type="button"
              disabled={runningId !== null}
              onClick={() => void handleRun(action.id)}
              className="inline-flex items-center gap-1.5 rounded-sm border border-sky-400/40 bg-sky-500/15 px-3 py-2 text-xs font-bold text-sky-100 hover:bg-sky-500/25 disabled:opacity-50"
            >
              <Play className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{action.label}</span>
            </button>
          ))}
        </div>
        {launchResult && (
          <p role="status" className="text-xs text-emerald-300">
            {t("gameActions.launchedStatus", {
              label: launchResult.label,
              pid: launchResult.pid,
            })}
          </p>
        )}
        {error && (
          <p role="alert" className="text-xs text-rose-300">
            {t("common.errorPrefix")}: {error}
          </p>
        )}
      </div>
    );
  }

  return (
    <section className="space-y-3 rounded-md border border-white/10 bg-[#0c0f15] p-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen((prev) => !prev)}
          className="text-left text-sm font-bold text-white hover:text-sky-200"
        >
          {t("gameActions.title")}
        </button>
        {open && (
          <button
            type="button"
            onClick={openNewForm}
            className="inline-flex items-center gap-1.5 rounded-sm border border-sky-400/40 bg-sky-500/15 px-3 py-1.5 text-xs font-semibold text-sky-100 hover:bg-sky-500/25"
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{t("gameActions.addAction")}</span>
          </button>
        )}
      </div>

      {!open ? null : (
        <div className="space-y-3">
          <p className="text-xs leading-relaxed text-zinc-400">{t("gameActions.hint")}</p>

      {launchResult && (
        <p
          role="status"
          className="rounded-sm border border-emerald-400/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-200"
        >
          {t("gameActions.launchedStatus", {
            label: launchResult.label,
            pid: launchResult.pid,
          })}
        </p>
      )}

      {error && (
        <p
          role="alert"
          className="rounded-sm border border-rose-400/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
        >
          {t("common.errorPrefix")}: {error}
        </p>
      )}

      {loaded && actions.length === 0 && !editorOpen && (
        <p className="text-xs text-zinc-400">{t("gameActions.empty")}</p>
      )}

      {actions.length > 0 && (
        <ul className="space-y-2">
          {actions.map((action) => (
            <li
              key={action.id}
              className="flex flex-wrap items-center justify-between gap-3 rounded-sm border border-white/10 bg-[#12151E] px-3 py-2.5"
            >
              <div className="min-w-0 flex-1">
                <p className="text-xs font-semibold text-white">{action.label}</p>
                <p className="mt-0.5 break-all font-mono text-[11px] text-zinc-400">
                  {action.executablePath}
                  {action.args.length > 0
                    ? ` · ${t("gameActions.argCount", { count: action.args.length })}`
                    : ""}
                  {action.workingDir ? ` · cwd: ${action.workingDir}` : ""}
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  disabled={busy || runningId !== null}
                  onClick={() => void handleRun(action.id)}
                  className="inline-flex items-center gap-1 rounded-sm bg-sky-500 px-2.5 py-1.5 text-xs font-bold text-zinc-950 hover:bg-sky-400 disabled:opacity-50"
                >
                  <Play className="h-3 w-3" aria-hidden="true" />
                  <span>
                    {runningId === action.id ? t("gameActions.launching") : t("gameActions.run")}
                  </span>
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handlePreview(action.id)}
                  aria-label={`${t("gameActions.preview")} ${action.label}`}
                  className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-2 py-1.5 text-xs text-zinc-200 hover:border-white/30 disabled:opacity-50"
                >
                  <Terminal className="h-3 w-3" aria-hidden="true" />
                  <span>{t("gameActions.preview")}</span>
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => openEditForm(action)}
                  aria-label={`${t("gameActions.edit")} ${action.label}`}
                  className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-2 py-1.5 text-xs text-zinc-200 hover:border-white/30 disabled:opacity-50"
                >
                  <Pencil className="h-3 w-3" aria-hidden="true" />
                  <span>{t("gameActions.edit")}</span>
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleDelete(action.id)}
                  aria-label={`${t("gameActions.delete")} ${action.label}`}
                  className="inline-flex items-center gap-1 rounded-sm border border-rose-500/30 px-2 py-1.5 text-xs text-rose-200 hover:bg-rose-500/15 disabled:opacity-50"
                >
                  <Trash2 className="h-3 w-3" aria-hidden="true" />
                  <span>{t("gameActions.delete")}</span>
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}

      {preview && (
        <div className="space-y-1.5 rounded-sm border border-sky-400/25 bg-black/30 p-3 font-mono text-[11px] text-zinc-200">
          <div className="flex items-center justify-between gap-2">
            <span className="font-semibold text-sky-200">
              {t("gameActions.previewTitle", { label: preview.label })}
            </span>
            <button
              type="button"
              onClick={() => setPreview(null)}
              aria-label={t("drawer.close")}
              className="text-zinc-400 hover:text-white"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
          <p className="break-all">
            <span className="text-zinc-500">{t("gameActions.executableField")}: </span>
            {preview.executable}
          </p>
          <p className="break-all">
            <span className="text-zinc-500">{t("gameActions.workingDirField")}: </span>
            {preview.workingDir}
          </p>
          <div>
            <span className="text-zinc-500">{t("gameActions.argvField")}:</span>
            {preview.args.length === 0 ? (
              <span className="ml-1 text-zinc-400">{t("gameActions.noArgs")}</span>
            ) : (
              <ol className="mt-1 space-y-0.5 pl-4 text-zinc-300">
                {preview.args.map((arg, index) => (
                  <li key={`${index}-${arg}`} className="list-decimal break-all">
                    {arg}
                  </li>
                ))}
              </ol>
            )}
          </div>
        </div>
      )}

      {editorOpen && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleSave();
          }}
          className="space-y-3 rounded-sm border border-white/15 bg-[#12151E] p-3.5"
        >
          <div className="grid gap-3 sm:grid-cols-2">
            <label className="block text-xs text-zinc-300">
              <span>{t("gameActions.labelField")}</span>
              <input
                type="text"
                required
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                placeholder={t("gameActions.labelPlaceholder")}
                className="mt-1 block w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
              />
            </label>
            <label className="block text-xs text-zinc-300">
              <span>{t("gameActions.sortOrderField")}</span>
              <input
                type="number"
                min={0}
                value={sortOrder}
                onChange={(e) => setSortOrder(Number(e.target.value) || 0)}
                className="mt-1 block w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
              />
            </label>
          </div>

          <div className="space-y-1">
            <label htmlFor={`action-exe-${gameKey}`} className="block text-xs text-zinc-300">
              {t("gameActions.executableField")}
            </label>
            <div className="flex gap-2">
              <input
                id={`action-exe-${gameKey}`}
                type="text"
                required
                value={executablePath}
                onChange={(e) => setExecutablePath(e.target.value)}
                placeholder={t("gameActions.executablePlaceholder")}
                className="min-w-0 flex-1 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
              />
              <button
                type="button"
                onClick={() => void handleBrowseExecutable()}
                className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-2.5 py-1.5 text-xs text-zinc-200 hover:border-white/30"
              >
                <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{t("gameActions.browse")}</span>
              </button>
            </div>
          </div>

          <div className="space-y-1">
            <label htmlFor={`action-wd-${gameKey}`} className="block text-xs text-zinc-300">
              {t("gameActions.workingDirField")}
            </label>
            <div className="flex gap-2">
              <input
                id={`action-wd-${gameKey}`}
                type="text"
                value={workingDir}
                onChange={(e) => setWorkingDir(e.target.value)}
                placeholder={t("gameActions.workingDirPlaceholder")}
                className="min-w-0 flex-1 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
              />
              <button
                type="button"
                onClick={() => void handleBrowseWorkingDir()}
                className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-2.5 py-1.5 text-xs text-zinc-200 hover:border-white/30"
              >
                <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{t("gameActions.browse")}</span>
              </button>
            </div>
          </div>

          <div className="space-y-1">
            <label htmlFor={`action-args-${gameKey}`} className="block text-xs text-zinc-300">
              {t("gameActions.argsField")}
            </label>
            <textarea
              id={`action-args-${gameKey}`}
              rows={3}
              value={argsText}
              onChange={(e) => setArgsText(e.target.value)}
              placeholder={t("gameActions.argsPlaceholder")}
              className="mt-1 block w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
            <p className="mt-1 block text-[11px] text-zinc-400">
              {t("gameActions.argsHint")}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="submit"
              disabled={busy}
              className="inline-flex items-center gap-1.5 rounded-sm bg-sky-500 px-3 py-1.5 text-xs font-bold text-zinc-950 hover:bg-sky-400 disabled:opacity-50"
            >
              <Save className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{t("gameActions.save")}</span>
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => setEditorOpen(false)}
              className="rounded-sm border border-white/15 px-3 py-1.5 text-xs text-zinc-200 hover:border-white/30"
            >
              {t("gameActions.cancel")}
            </button>
          </div>
        </form>
      )}
        </div>
      )}
    </section>
  );
}
