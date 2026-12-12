import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../../hooks/useGamepad";
import { useFocusTrap } from "../../hooks/useFocusTrap";
import { useScrollLock } from "../../hooks/useScrollLock";
import { patchPersonalGameGroups, type ControllerGlyphStyle, type GroupedGameEntry, type PersonalGameCopy, type PersonalGamePatch, type PersonalPlayStatus } from "../../types/ipc";
import { activateFocusedElement, focusFirstInScope, moveSpatialFocus, scrollActiveScope } from "../../utils/gamepadSpatialNav";
import type { ControllerFamily } from "../../utils/gamepadEngine";
import { personalGameTitle } from "../../utils/personalFilters";
import { ConsoleKeyboardModal } from "../console/ConsoleKeyboardModal";

const STATUSES: PersonalPlayStatus[] = ["unspecified", "playing", "completed", "planned", "abandoned"];
const INITIAL_BULK_VISIBLE = 80;
const BULK_VISIBLE_STEP = 80;

function copiesOf(group: GroupedGameEntry): PersonalGameCopy[] {
  const personal = new Map((group.personal ?? []).map((copy) => [copy.gameKey, copy.data]));
  return group.copies.map((copy) => {
    const gameKey = `${copy.store}:${copy.storeAppId}`;
    return { gameKey, data: personal.get(gameKey) ?? null };
  }).sort((a, b) => a.gameKey.localeCompare(b.gameKey));
}

function signature(group: GroupedGameEntry): string {
  return JSON.stringify(copiesOf(group).map((copy) => copy.gameKey));
}

function hasConflict(group: GroupedGameEntry): boolean {
  const data = copiesOf(group).flatMap((copy) => copy.data ? [copy.data] : []);
  return data.some((value) => JSON.stringify(value) !== JSON.stringify(data[0]));
}

export function BulkPersonalEditor({ groups, onSaved, onClose, consoleKeyboard }: {
  groups: GroupedGameEntry[];
  onSaved?: (copies: PersonalGameCopy[]) => void;
  onClose: () => void;
  consoleKeyboard?: { glyphStyle: ControllerGlyphStyle; controllerFamily: ControllerFamily };
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, true);
  const [visibleCount, setVisibleCount] = useState(INITIAL_BULK_VISIBLE);
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const preparedGroups = useMemo(
    () =>
      groups.map((group) => ({
        group,
        key: signature(group),
        conflict: hasConflict(group),
        title: personalGameTitle(group, group.primary),
      })),
    [groups],
  );
  useEffect(() => {
    setVisibleCount(INITIAL_BULK_VISIBLE);
  }, [groups]);
  const [fields, setFields] = useState({
    favorite: false,
    playStatus: false,
    tags: false,
    collections: false,
    platformLabel: false,
    edition: false,
    rating: false,
  });
  const [favorite, setFavorite] = useState(true);
  const [status, setStatus] = useState<PersonalPlayStatus>("unspecified");
  const [tags, setTags] = useState("");
  const [collections, setCollections] = useState("");
  const [platformLabel, setPlatformLabel] = useState("");
  const [edition, setEdition] = useState("");
  const [rating, setRating] = useState<number>(0);
  const [preview, setPreview] = useState<{ groups: PersonalGameCopy[][]; patch: PersonalGamePatch; titles: string[] } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [keyboardField, setKeyboardField] = useState<{
    label: string;
    value: string;
    onChange: (value: string) => void;
  } | null>(null);
  useScrollLock(true);

  useEffect(() => {
    const frame = window.requestAnimationFrame(() => focusFirstInScope(ref.current ?? undefined));
    return () => window.cancelAnimationFrame(frame);
  }, [preview]);

  useEffect(() => {
    const keydown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy && !keyboardField) {
        event.preventDefault();
        if (preview) setPreview(null); else onClose();
      }
    };
    window.addEventListener("keydown", keydown);
    return () => window.removeEventListener("keydown", keydown);
  }, [busy, keyboardField, onClose, preview]);

  useGamepad((action) => {
    if (action === "cancel") {
      if (!busy) { if (preview) setPreview(null); else onClose(); }
      return true;
    }
    if (action === "up" || action === "down" || action === "left" || action === "right") {
      moveSpatialFocus(action, ref.current ?? undefined);
      return true;
    }
    if (action === "confirm") return activateFocusedElement(ref.current ?? undefined);
    if (action === "scroll_up" || action === "scroll_down") {
      scrollActiveScope(action === "scroll_up" ? -110 : 110);
      return true;
    }
    return true;
  }, { priority: 92 });

  function prepare() {
    setError(null);
    const chosen = groups.filter((group) => selected.has(signature(group)) && !hasConflict(group));
    if (chosen.length !== selected.size) {
      setError(t("personalGame.bulk.selectionChanged"));
      return;
    }
    const list = (value: string) => [...new Set(value.split(",").map((item) => item.trim()).filter(Boolean))];
    setPreview({
      groups: chosen.map(copiesOf),
      titles: chosen.map((group) => personalGameTitle(group, group.primary)),
      patch: {
        ...(fields.favorite ? { favorite } : {}),
        ...(fields.playStatus ? { playStatus: status } : {}),
        ...(fields.tags ? { tags: list(tags) } : {}),
        ...(fields.collections ? { collections: list(collections) } : {}),
        ...(fields.platformLabel ? { platformLabel: platformLabel.trim() } : {}),
        ...(fields.edition ? { edition: edition.trim() } : {}),
        ...(fields.rating ? { rating } : {}),
      },
    });
  }

  async function apply() {
    if (!preview) return;
    setBusy(true);
    setError(null);
    try {
      const changed = await patchPersonalGameGroups(preview.groups, preview.patch);
      onSaved?.(changed);
      onClose();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }

  const input = "rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2 py-1.5 text-sm text-white";
  const canPreview = selected.size > 0 && Object.values(fields).some(Boolean);
  return (
    <div role="dialog" aria-modal="true" aria-label={t("personalGame.bulk.title")}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4">
      <div ref={ref} className="max-h-[90vh] w-full max-w-2xl space-y-4 overflow-y-auto rounded-md border border-white/15 bg-[color:var(--surface-panel)] p-5 text-sm text-white">
        <h2 className="text-lg font-bold">{t("personalGame.bulk.title")}</h2>
        {error && <p role="alert" className="text-amber-300">{error}</p>}
        {preview ? (
          <>
            <p>{t("personalGame.bulk.review")}</p>
            <ul className="max-h-40 list-disc overflow-y-auto pl-5">{preview.titles.map((title, index) => <li key={index}>{title}</li>)}</ul>
            <dl className="space-y-1">
              {preview.patch.favorite != null && <div><dt className="inline">{t("personalGame.favorite")}: </dt><dd className="inline">{t(preview.patch.favorite ? "personalGame.bulk.enabled" : "personalGame.bulk.disabled")}</dd></div>}
              {preview.patch.playStatus != null && <div><dt className="inline">{t("personalGame.status")}: </dt><dd className="inline">{t(`personalGame.statuses.${preview.patch.playStatus}`)}</dd></div>}
              {preview.patch.tags != null && <div><dt className="inline">{t("personalGame.tags")}: </dt><dd className="inline">{preview.patch.tags.join(", ") || "—"}</dd></div>}
              {preview.patch.collections != null && <div><dt className="inline">{t("personalGame.collections")}: </dt><dd className="inline">{preview.patch.collections.join(", ") || "—"}</dd></div>}
              {preview.patch.platformLabel != null && <div><dt className="inline">{t("personalGame.platformLabel")}: </dt><dd className="inline">{preview.patch.platformLabel || "—"}</dd></div>}
              {preview.patch.edition != null && <div><dt className="inline">{t("personalGame.edition")}: </dt><dd className="inline">{preview.patch.edition || "—"}</dd></div>}
              {preview.patch.rating != null && <div><dt className="inline">{t("personalGame.rating")}: </dt><dd className="inline">{preview.patch.rating === 0 ? t("personalGame.unrated") : t("personalGame.ratingStars", { count: preview.patch.rating })}</dd></div>}
            </dl>
            <div className="flex gap-2">
              <button type="button" className={input} disabled={busy} onClick={() => setPreview(null)}>{t("personalGame.bulk.back")}</button>
              <button type="button" className="rounded-sm bg-amber-500 px-3 py-2 font-semibold text-black disabled:opacity-50" disabled={busy} onClick={() => void apply()}>{t("personalGame.bulk.apply")}</button>
            </div>
          </>
        ) : (
          <>
            <p>{t("personalGame.bulk.choose")}</p>
            <div className="max-h-48 space-y-2 overflow-y-auto rounded border border-white/10 p-2">
              {preparedGroups.slice(0, visibleCount).map(({ key, conflict, title }) => {
                return <label key={key} className="flex items-start gap-2">
                  <input type="checkbox" checked={selected.has(key)} disabled={conflict}
                    onChange={(event) => setSelected((previous) => {
                      const next = new Set(previous);
                      if (event.target.checked) next.add(key); else next.delete(key);
                      return next;
                    })} />
                  <span>{title}{conflict && ` — ${t("personalGame.bulk.conflict")}`}</span>
                </label>;
              })}
              {preparedGroups.length > visibleCount && (
                <button
                  type="button"
                  onClick={() => setVisibleCount((prev) => prev + BULK_VISIBLE_STEP)}
                  className="mt-1 w-full rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 font-mono text-xs text-zinc-200 hover:border-amber-400 hover:text-white"
                >
                  {t("views.library.loadMoreGames", {
                    remaining: preparedGroups.length - visibleCount,
                  })}
                </button>
              )}
            </div>
            <p>{t("personalGame.bulk.fields")}</p>
            <div className="space-y-2">
              <label className="flex items-center gap-2"><input type="checkbox" checked={fields.favorite} onChange={(event) => setFields((v) => ({ ...v, favorite: event.target.checked }))} />{t("personalGame.favorite")}</label>
              {fields.favorite && <button type="button" className={input} onClick={() => setFavorite((value) => !value)}>{t(favorite ? "personalGame.bulk.enabled" : "personalGame.bulk.disabled")}</button>}
              <label className="flex items-center gap-2"><input type="checkbox" checked={fields.playStatus} onChange={(event) => setFields((v) => ({ ...v, playStatus: event.target.checked }))} />{t("personalGame.status")}</label>
              {fields.playStatus && <button type="button" className={input} onClick={() => setStatus((value) => STATUSES[(STATUSES.indexOf(value) + 1) % STATUSES.length])}>{t(`personalGame.statuses.${status}`)}</button>}
              <label className="flex items-center gap-2"><input type="checkbox" checked={fields.tags} onChange={(event) => setFields((v) => ({ ...v, tags: event.target.checked }))} />{t("personalGame.tags")}</label>
              {fields.tags && (consoleKeyboard
                ? <button type="button" aria-label={t("personalGame.tags")} className={input} onClick={() => setKeyboardField({ label: t("personalGame.tags"), value: tags, onChange: setTags })}>{tags || "—"}</button>
                : <input aria-label={t("personalGame.tags")} className={input} value={tags} onChange={(event) => setTags(event.target.value)} />)}
              <label className="flex items-center gap-2"><input type="checkbox" checked={fields.collections} onChange={(event) => setFields((v) => ({ ...v, collections: event.target.checked }))} />{t("personalGame.collections")}</label>
              {fields.collections && (consoleKeyboard
                ? <button type="button" aria-label={t("personalGame.collections")} className={input} onClick={() => setKeyboardField({ label: t("personalGame.collections"), value: collections, onChange: setCollections })}>{collections || "—"}</button>
                : <input aria-label={t("personalGame.collections")} className={input} value={collections} onChange={(event) => setCollections(event.target.value)} />)}
              <label className="flex items-center gap-2"><input type="checkbox" checked={fields.platformLabel} onChange={(event) => setFields((v) => ({ ...v, platformLabel: event.target.checked }))} />{t("personalGame.platformLabel")}</label>
              {fields.platformLabel && (consoleKeyboard
                ? <button type="button" aria-label={t("personalGame.platformLabel")} className={input} onClick={() => setKeyboardField({ label: t("personalGame.platformLabel"), value: platformLabel, onChange: setPlatformLabel })}>{platformLabel || "—"}</button>
                : <input aria-label={t("personalGame.platformLabel")} className={input} value={platformLabel} onChange={(event) => setPlatformLabel(event.target.value)} />)}
              <label className="flex items-center gap-2"><input type="checkbox" checked={fields.edition} onChange={(event) => setFields((v) => ({ ...v, edition: event.target.checked }))} />{t("personalGame.edition")}</label>
              {fields.edition && (consoleKeyboard
                ? <button type="button" aria-label={t("personalGame.edition")} className={input} onClick={() => setKeyboardField({ label: t("personalGame.edition"), value: edition, onChange: setEdition })}>{edition || "—"}</button>
                : <input aria-label={t("personalGame.edition")} className={input} value={edition} onChange={(event) => setEdition(event.target.value)} />)}
              <label className="flex items-center gap-2"><input type="checkbox" checked={fields.rating} onChange={(event) => setFields((v) => ({ ...v, rating: event.target.checked }))} />{t("personalGame.rating")}</label>
              {fields.rating && (consoleKeyboard
                ? <button type="button" aria-label={t("personalGame.rating")} className={input} onClick={() => setRating((value) => (value + 1) % 6)}>{rating ? t("personalGame.ratingStars", { count: rating }) : t("personalGame.unrated")}</button>
                : (
                <select aria-label={t("personalGame.rating")} className={input} value={String(rating)} onChange={(event) => setRating(Number.parseInt(event.target.value, 10) || 0)}>
                  <option value="0">{t("personalGame.unrated")}</option>
                  {[5, 4, 3, 2, 1].map((n) => (
                    <option key={n} value={String(n)}>{t("personalGame.ratingStars", { count: n })}</option>
                  ))}
                </select>
              ))}
            </div>
            <p className="text-xs text-zinc-400">{t("personalGame.bulk.replaceHint")}</p>
            <div className="flex gap-2">
              <button type="button" className={input} onClick={onClose}>{t("common.cancel")}</button>
              <button type="button" className="rounded-sm bg-amber-500 px-3 py-2 font-semibold text-black disabled:opacity-50" disabled={!canPreview} onClick={prepare}>{t("personalGame.bulk.preview")}</button>
            </div>
          </>
        )}
      </div>
      {consoleKeyboard && <ConsoleKeyboardModal
        open={keyboardField !== null}
        title={keyboardField?.label}
        showFilterChips={false}
        value={keyboardField?.value ?? ""}
        glyphStyle={consoleKeyboard.glyphStyle}
        controllerFamily={consoleKeyboard.controllerFamily}
        onChange={(value) => {
          if (!keyboardField) return;
          keyboardField.onChange(value);
          setKeyboardField({ ...keyboardField, value });
        }}
        onClose={() => setKeyboardField(null)}
      />}
    </div>
  );
}
