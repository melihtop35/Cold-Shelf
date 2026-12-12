import { useTranslation } from "react-i18next";
import type { BoxArtDesign } from "../../../types/ipc";

interface TextAndTelemetryControlsProps {
  design: BoxArtDesign;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
}

export function TextAndTelemetryControls({
  design,
  onChangeDesign,
}: TextAndTelemetryControlsProps) {
  const { t } = useTranslation();

  return (
    <>
      <div className="space-y-2">
        <div className="text-xs font-semibold text-white">
          {t("views.print.sections.collectorBadges")}
        </div>
        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.editionBadge")}</span>
            <input
              value={design.editionBadge ?? ""}
              onChange={(e) =>
                onChangeDesign({ editionBadge: e.target.value || null })
              }
              placeholder="COLLECTOR'S EDITION"
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1 text-xs text-white"
            />
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.ageRating")}</span>
            <select
              value={design.ageRating ?? ""}
              onChange={(e) =>
                onChangeDesign({ ageRating: e.target.value || null })
              }
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2 py-1 text-xs text-white"
            >
              <option value="">{t("views.print.noneOption")}</option>
              {[
                "PEGI 3",
                "PEGI 7",
                "PEGI 12",
                "PEGI 16",
                "PEGI 18",
                "ESRB E",
                "ESRB T",
                "ESRB M",
                "ALL AGES",
              ].map((r) => (
                <option key={r} value={r}>
                  {r}
                </option>
              ))}
            </select>
          </label>
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.featureTags")}</span>
          <input
            value={design.featureTags.join(", ")}
            onChange={(e) =>
              onChangeDesign({
                featureTags: e.target.value
                  .split(",")
                  .map((s) => s.trim())
                  .filter(Boolean),
              })
            }
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
      </div>

      {/* Text Overrides */}
      <div className="space-y-2 border-t border-white/[0.06] pt-3">
        <div className="text-xs font-semibold text-white">
          {t("views.print.sections.textOverrides")}
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.title")}</span>
          <input
            value={design.title}
            onChange={(e) => onChangeDesign({ title: e.target.value })}
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.subtitle")}</span>
          <input
            value={design.subtitle ?? ""}
            onChange={(e) => onChangeDesign({ subtitle: e.target.value || null })}
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.catalogNumber")}</span>
            <input
              value={design.catalogNumber}
              onChange={(e) => onChangeDesign({ catalogNumber: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.releaseYear")}</span>
            <input
              value={design.releaseYear ?? ""}
              onChange={(e) =>
                onChangeDesign({ releaseYear: e.target.value || null })
              }
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.developer")}</span>
          <input
            value={design.developer ?? ""}
            onChange={(e) =>
              onChangeDesign({ developer: e.target.value || null })
            }
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.genres")}</span>
          <input
            value={design.genres.join(", ")}
            onChange={(e) =>
              onChangeDesign({
                genres: e.target.value
                  .split(",")
                  .map((s) => s.trim())
                  .filter(Boolean),
              })
            }
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.description")}</span>
          <textarea
            rows={3}
            value={design.description ?? ""}
            onChange={(e) =>
              onChangeDesign({ description: e.target.value || null })
            }
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <div className="grid grid-cols-2 gap-2">
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.buildVersion")}</span>
            <input
              value={design.buildVersion}
              onChange={(e) => onChangeDesign({ buildVersion: e.target.value })}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
          <label className="space-y-1 text-[11px] text-zinc-400">
            <span>{t("views.print.fields.mediaLabel")}</span>
            <input
              value={design.mediaLabel ?? ""}
              onChange={(e) =>
                onChangeDesign({ mediaLabel: e.target.value || null })
              }
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
            />
          </label>
        </div>
        <label className="block space-y-1 text-[11px] text-zinc-400">
          <span>{t("views.print.fields.coverPath")}</span>
          <input
            value={design.coverImagePath ?? ""}
            onChange={(e) =>
              onChangeDesign({ coverImagePath: e.target.value || null })
            }
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-xs text-white"
          />
        </label>
      </div>
    </>
  );
}
