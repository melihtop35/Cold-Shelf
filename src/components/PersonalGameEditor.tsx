import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  reconcilePersonalGameGroup,
  savePersonalGameGroup,
  getPersonalGameHistory,
  readLocalImageDataUrl,
  uploadPersonalArtwork,
  type PersonalGameCopy,
  type PersonalGameData,
  type PersonalGameRevision,
  type PersonalPlayStatus,
} from "../types/ipc";

const EMPTY: PersonalGameData = {
  favorite: false,
  playStatus: "unspecified",
  tags: [],
  collections: [],
  notes: "",
};

const STATUSES: PersonalPlayStatus[] = ["unspecified", "playing", "completed", "planned", "abandoned"];

type TextEditor = (label: string, value: string, onChange: (value: string) => void) => void;

function ArtworkPreview({ token, label }: { token: string; label: string }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState(false);
  useEffect(() => {
    let active = true;
    setUrl(null);
    setError(false);
    void readLocalImageDataUrl(token).then((value) => {
      if (active) { setUrl(value); setError(!value); }
    }).catch(() => { if (active) setError(true); });
    return () => { active = false; };
  }, [token]);
  return error
    ? <p role="alert" className="text-xs text-amber-300">{t("personalGame.artworkUnavailable", { label })}</p>
    : url ? <img src={url} alt={label} className="max-h-28 max-w-48 object-contain" /> : null;
}

export function PersonalGameEditor({ keys, onSaved, onEditText }: {
  keys: string[];
  onSaved?: (copies: PersonalGameCopy[]) => void;
  onEditText?: TextEditor;
}) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(false);
  return (
    <section className="space-y-3 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-4">
      <button type="button" aria-expanded={expanded} onClick={() => setExpanded((current) => !current)}
        className="text-sm font-bold text-white">{t("personalGame.title")}</button>
      {expanded && <PersonalGameForm keys={keys} onSaved={onSaved} onEditText={onEditText} />}
    </section>
  );
}

function PersonalGameForm({ keys, onSaved, onEditText }: {
  keys: string[];
  onSaved?: (copies: PersonalGameCopy[]) => void;
  onEditText?: TextEditor;
}) {
  const { t } = useTranslation();
  const signature = useMemo(() => JSON.stringify([...new Set(keys)].sort()), [keys]);
  const signatureRef = useRef(signature);
  signatureRef.current = signature;
  const [copies, setCopies] = useState<PersonalGameCopy[] | null>(null);
  const [data, setData] = useState<PersonalGameData>(EMPTY);
  const [tags, setTags] = useState("");
  const [collections, setCollections] = useState("");
  const [conflict, setConflict] = useState(false);
  const [resolvingConflict, setResolvingConflict] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [history, setHistory] = useState<PersonalGameRevision[] | null>(null);

  function chooseData(next: PersonalGameData) {
    setData(next);
    setTags(next.tags.join(", "));
    setCollections(next.collections.join(", "));
    setConflict(false);
  }

  useEffect(() => {
    let active = true;
    setCopies(null);
    setError(null);
    setSaved(false);
    setHistory(null);
    const gameKeys: string[] = JSON.parse(signature);
    void reconcilePersonalGameGroup(gameKeys).then((result) => {
      if (!active) return;
      setCopies(result);
      const values = result.flatMap((copy) => copy.data ? [copy.data] : []);
      if (values.some((value) => JSON.stringify(value) !== JSON.stringify(values[0]))) {
        setConflict(true);
        setResolvingConflict(true);
      } else {
        setResolvingConflict(false);
        chooseData(values[0] ?? EMPTY);
      }
    }).catch((reason: unknown) => {
      if (active) setError(reason instanceof Error ? reason.message : String(reason));
    });
    return () => { active = false; };
  }, [signature]);

  async function save() {
    if (!copies || conflict) return;
    setBusy(true);
    setError(null);
    setSaved(false);
    const parseList = (value: string) => [...new Set(value.split(",").map((item) => item.trim()).filter(Boolean))];
    const next: PersonalGameData = { ...data, tags: parseList(tags), collections: parseList(collections) };
    if (next.platformLabel !== undefined) {
      const trimmed = next.platformLabel.trim();
      if (trimmed) next.platformLabel = trimmed;
      else delete next.platformLabel;
    }
    if (next.edition !== undefined) {
      const trimmed = next.edition.trim();
      if (trimmed) next.edition = trimmed;
      else delete next.edition;
    }
    if (next.rating === undefined || next.rating < 1 || next.rating > 5) {
      delete next.rating;
    }
    try {
      await savePersonalGameGroup(copies, next);
      const savedCopies = copies.map((copy) => ({ ...copy, data: next }));
      onSaved?.(savedCopies);
      if (signatureRef.current !== signature) return;
      setCopies(savedCopies);
      chooseData(next);
      setResolvingConflict(false);
      setSaved(true);
      setHistory(null);
    } catch (reason) {
      if (signatureRef.current === signature) setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function loadHistory() {
    setBusy(true);
    setError(null);
    try {
      const revisions = await getPersonalGameHistory(JSON.parse(signature));
      if (signatureRef.current === signature) setHistory(revisions);
    } catch (reason) {
      if (signatureRef.current === signature) setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function uploadArtwork(field: "coverOverride" | "heroOverride", file: File) {
    setError(null);
    if (file.size > 10 * 1024 * 1024) {
      setError(t("personalGame.artworkTooLarge"));
      return;
    }
    setBusy(true);
    try {
      const base64 = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => typeof reader.result === "string" ? resolve(reader.result) : reject(new Error("Cannot read image"));
        reader.onerror = () => reject(reader.error ?? new Error("Cannot read image"));
        reader.readAsDataURL(file);
      });
      const token = await uploadPersonalArtwork(base64);
      if (signatureRef.current === signature) setData((current) => ({ ...current, [field]: token }));
    } catch (reason) {
      if (signatureRef.current === signature) setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }

  function artworkField(field: "coverOverride" | "heroOverride", label: string) {
    const token = data[field];
    return (
      <div className="space-y-2 text-xs text-zinc-300">
        <label className="block space-y-1">
          <span>{label}</span>
          <input type="file" accept="image/png,image/jpeg,image/webp" disabled={busy} className={`${inputClass} file:mr-2 file:rounded file:border-0 file:bg-white/10 file:px-2 file:py-1 file:text-white`}
            onChange={(event) => {
              const file = event.currentTarget.files?.[0];
              event.currentTarget.value = "";
              if (file) void uploadArtwork(field, file);
            }} />
        </label>
        {token && <>
          <ArtworkPreview token={token} label={label} />
          <button type="button" disabled={busy} className="rounded border border-white/15 px-2 py-1 text-white"
            onClick={() => setData((current) => ({ ...current, [field]: undefined }))}>{t("personalGame.clearArtwork")}</button>
        </>}
      </div>
    );
  }

  const inputClass = "w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2 py-1.5 text-sm text-white";
  function textField(label: string, value: string, onChange: (value: string) => void, multiline = false) {
    if (onEditText) {
      return (
        <div className="space-y-1 text-xs text-zinc-300">
          <span>{label}</span>
          <button type="button" aria-label={label} className={`${inputClass} text-left`}
            onClick={() => onEditText(label, value, onChange)}>{value || "—"}</button>
        </div>
      );
    }
    return (
      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{label}</span>
        {multiline
          ? <textarea className={inputClass} value={value} onChange={(event) => onChange(event.target.value)} />
          : <input className={inputClass} value={value} onChange={(event) => onChange(event.target.value)} />}
      </label>
    );
  }
  return (
    <div className="space-y-3" aria-busy={busy}>
      {error && <p role="alert" className="text-xs text-amber-300">{error}</p>}
      {copies && conflict ? (
        <div className="space-y-2">
          <p className="text-xs text-amber-300">{t("personalGame.conflict")}</p>
          {copies.flatMap((copy) => copy.data ? [{ gameKey: copy.gameKey, data: copy.data }] : []).map((copy) => (
            <div key={copy.gameKey} className="space-y-1 rounded border border-white/15 p-2 text-xs text-zinc-300">
              <p className="font-semibold text-white">{copy.gameKey}</p>
              <p>{t("personalGame.favorite")}: {copy.data.favorite ? "✓" : "—"}</p>
              <p>{t("personalGame.status")}: {t(`personalGame.statuses.${copy.data.playStatus}`)}</p>
              <p>{t("personalGame.tags")}: {copy.data.tags.join(", ") || "—"}</p>
              <p>{t("personalGame.collections")}: {copy.data.collections.join(", ") || "—"}</p>
              <p className="whitespace-pre-wrap">{t("personalGame.notes")}: {copy.data.notes || "—"}</p>
              <p>{t("personalGame.titleOverride")}: {copy.data.titleOverride || "—"}</p>
              <p>{t("personalGame.platformLabel")}: {copy.data.platformLabel || "—"}</p>
              <p>{t("personalGame.edition")}: {copy.data.edition || "—"}</p>
              <p>{t("personalGame.rating")}: {copy.data.rating ? t("personalGame.ratingStars", { count: copy.data.rating }) : t("personalGame.unrated")}</p>
              <p className="whitespace-pre-wrap">{t("personalGame.descriptionOverride")}: {copy.data.descriptionOverride || "—"}</p>
              {copy.data.coverOverride && <ArtworkPreview token={copy.data.coverOverride} label={t("personalGame.coverOverride")} />}
              {copy.data.heroOverride && <ArtworkPreview token={copy.data.heroOverride} label={t("personalGame.heroOverride")} />}
              <button type="button" className="rounded border border-white/15 px-2 py-1 text-white"
                onClick={() => chooseData(copy.data)}>{t("personalGame.choose")}</button>
            </div>
          ))}
        </div>
      ) : copies ? (
        <>
          {resolvingConflict && <p className="text-xs text-amber-300">{t("personalGame.conflict")}</p>}
          <label className="flex items-center gap-2 text-sm text-white">
            <input type="checkbox" checked={data.favorite} onChange={(event) => setData({ ...data, favorite: event.target.checked })} />
            {t("personalGame.favorite")}
          </label>
          {onEditText ? (
            <div className="space-y-1 text-xs text-zinc-300">
              <span>{t("personalGame.status")}</span>
              <button type="button" aria-label={t("personalGame.status")} className={`${inputClass} text-left`}
                onClick={() => setData((current) => ({ ...current, playStatus: STATUSES[(STATUSES.indexOf(current.playStatus) + 1) % STATUSES.length] }))}>
                {t(`personalGame.statuses.${data.playStatus}`)}
              </button>
            </div>
          ) : (
            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("personalGame.status")}</span>
              <select className={inputClass} value={data.playStatus} onChange={(event) => {
                const status = STATUSES.find((item) => item === event.target.value);
                if (status) setData({ ...data, playStatus: status });
              }}>
                {STATUSES.map((status) => <option key={status} value={status}>{t(`personalGame.statuses.${status}`)}</option>)}
              </select>
            </label>
          )}
          {textField(t("personalGame.tags"), tags, setTags)}
          {textField(t("personalGame.collections"), collections, setCollections)}
          {textField(t("personalGame.platformLabel"), data.platformLabel ?? "", (value) =>
            setData((current) => {
              const copy = { ...current };
              if (value) copy.platformLabel = value;
              else delete copy.platformLabel;
              return copy;
            }),
          )}
          {textField(t("personalGame.edition"), data.edition ?? "", (value) =>
            setData((current) => {
              const copy = { ...current };
              if (value) copy.edition = value;
              else delete copy.edition;
              return copy;
            }),
          )}
          {onEditText ? (
            <div className="space-y-1 text-xs text-zinc-300">
              <span>{t("personalGame.rating")}</span>
              <button
                type="button"
                aria-label={t("personalGame.rating")}
                className={`${inputClass} text-left`}
                onClick={() =>
                  setData((current) => {
                    const copy = { ...current };
                    const nextRating = ((copy.rating ?? 0) + 1) % 6;
                    if (nextRating === 0) delete copy.rating;
                    else copy.rating = nextRating;
                    return copy;
                  })
                }
              >
                {data.rating
                  ? t("personalGame.ratingStars", { count: data.rating })
                  : t("personalGame.unrated")}
              </button>
            </div>
          ) : (
            <label className="block space-y-1 text-xs text-zinc-300">
              <span>{t("personalGame.rating")}</span>
              <select
                className={inputClass}
                value={data.rating ? String(data.rating) : ""}
                onChange={(event) => {
                  const val = Number.parseInt(event.target.value, 10);
                  setData((current) => {
                    const copy = { ...current };
                    if (val >= 1 && val <= 5) copy.rating = val;
                    else delete copy.rating;
                    return copy;
                  });
                }}
              >
                <option value="">{t("personalGame.unrated")}</option>
                {[5, 4, 3, 2, 1].map((n) => (
                  <option key={n} value={String(n)}>
                    {t("personalGame.ratingStars", { count: n })}
                  </option>
                ))}
              </select>
            </label>
          )}
          {textField(t("personalGame.notes"), data.notes, (value) => setData((current) => ({ ...current, notes: value })), true)}
          {textField(t("personalGame.titleOverride"), data.titleOverride ?? "", (value) => setData((current) => ({ ...current, titleOverride: value || undefined })))}
          {textField(t("personalGame.descriptionOverride"), data.descriptionOverride ?? "", (value) => setData((current) => ({ ...current, descriptionOverride: value || undefined })), true)}
          {artworkField("coverOverride", t("personalGame.coverOverride"))}
          {artworkField("heroOverride", t("personalGame.heroOverride"))}
          <p className="text-xs text-zinc-400">{t("personalGame.overrideHint")}</p>
          <button type="button" disabled={busy} onClick={() => void save()} className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-semibold text-black disabled:opacity-50">
            {t("personalGame.save")}
          </button>
          {saved && <span role="status" className="ml-2 text-xs text-emerald-300">{t("personalGame.saved")}</span>}
        </>
      ) : !error && <p className="text-xs text-zinc-400">{t("common.loading")}</p>}
      {copies && (
        <div className="space-y-2 border-t border-white/10 pt-3">
          <button type="button" disabled={busy} onClick={() => void loadHistory()}
            className="rounded border border-white/15 px-2 py-1 text-xs text-white disabled:opacity-50">
            {t("personalGame.history")}
          </button>
          {history && (
            <div className="space-y-2">
              <p className="text-xs text-zinc-400">{t("personalGame.historyHint")}</p>
              {history.length === 0 && <p className="text-xs text-zinc-400">{t("personalGame.historyEmpty")}</p>}
              {history.map((revision) => (
                <div key={revision.id} className="space-y-1 rounded border border-white/15 p-2 text-xs text-zinc-300">
                  <p className="font-semibold text-white">{revision.gameKey} · {new Date(revision.savedAt * 1000).toLocaleString()}</p>
                  <p>{t("personalGame.favorite")}: {revision.data.favorite ? "✓" : "—"}</p>
                  <p>{t("personalGame.status")}: {t(`personalGame.statuses.${revision.data.playStatus}`)}</p>
                  <p>{t("personalGame.tags")}: {revision.data.tags.join(", ") || "—"}</p>
                  <p>{t("personalGame.collections")}: {revision.data.collections.join(", ") || "—"}</p>
                  <p className="whitespace-pre-wrap">{t("personalGame.notes")}: {revision.data.notes || "—"}</p>
                  <p>{t("personalGame.titleOverride")}: {revision.data.titleOverride || "—"}</p>
                  <p>{t("personalGame.platformLabel")}: {revision.data.platformLabel || "—"}</p>
                  <p>{t("personalGame.edition")}: {revision.data.edition || "—"}</p>
                  <p>{t("personalGame.rating")}: {revision.data.rating ? t("personalGame.ratingStars", { count: revision.data.rating }) : t("personalGame.unrated")}</p>
                  <p className="whitespace-pre-wrap">{t("personalGame.descriptionOverride")}: {revision.data.descriptionOverride || "—"}</p>
                  {revision.data.coverOverride && <ArtworkPreview token={revision.data.coverOverride} label={t("personalGame.coverOverride")} />}
                  {revision.data.heroOverride && <ArtworkPreview token={revision.data.heroOverride} label={t("personalGame.heroOverride")} />}
                  <button type="button" className="rounded border border-white/15 px-2 py-1 text-white"
                    onClick={() => { if (conflict) setResolvingConflict(true); chooseData(revision.data); setHistory(null); setSaved(false); }}>
                    {t("personalGame.choose")}
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
