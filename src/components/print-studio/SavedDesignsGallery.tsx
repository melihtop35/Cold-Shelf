import { Copy, ExternalLink, FolderOpen, Pencil, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { BoxArtDesign, SavedPrintDesign } from "../../types/ipc";
import { formatLocaleDateTime } from "../../utils/i18nFormat";

interface SavedDesignsGalleryProps {
  designs: SavedPrintDesign[];
  onOpenPdf: (path: string) => void;
  onRevealFolder: (path: string) => void;
  onEditDesign: (saved: SavedPrintDesign, parsed: BoxArtDesign | null) => void;
  onDuplicateDesign: (saved: SavedPrintDesign, parsed: BoxArtDesign | null) => void;
  onDeleteDesign: (designId: string) => void;
}

function parseDesignJson(raw: string): BoxArtDesign | null {
  try {
    return JSON.parse(raw) as BoxArtDesign;
  } catch {
    return null;
  }
}

export function SavedDesignsGallery({
  designs,
  onOpenPdf,
  onRevealFolder,
  onEditDesign,
  onDuplicateDesign,
  onDeleteDesign,
}: SavedDesignsGalleryProps) {
  const { t, i18n } = useTranslation();

  if (designs.length === 0) {
    return (
      <div className="rounded-sm border border-dashed border-white/15 bg-[#090A0D] p-5 text-center text-xs text-zinc-400">
        {t("views.print.savedEmpty")}
      </div>
    );
  }

  return (
    <div className="space-y-2.5">
      {designs.map((item) => {
        const parsed = parseDesignJson(item.designJson);
        return (
          <article
            key={item.designId}
            className="space-y-2 rounded-sm border border-white/[0.08] bg-[#090A0D] p-2.5"
          >
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <h4 className="truncate text-xs font-bold text-white">{item.gameTitle}</h4>
                <p className="truncate font-mono text-[10px] text-amber-400">
                  {t(`views.print.templates.${item.templateKind}`)}
                </p>
                <p className="font-mono text-[10px] text-zinc-500">
                  {formatLocaleDateTime(item.updatedAt, i18n.language)}
                </p>
              </div>
              {parsed && (
                <span
                  className="h-4 w-4 shrink-0 rounded-sm border border-white/15"
                  style={{ backgroundColor: parsed.palette.accent }}
                />
              )}
            </div>

            {item.pdfPath && (
              <p className="truncate font-mono text-[10px] text-zinc-400" title={item.pdfPath}>
                {item.pdfPath}
              </p>
            )}

            <div className="flex flex-wrap gap-1.5">
              {item.pdfPath && (
                <>
                  <button
                    type="button"
                    onClick={() => onOpenPdf(item.pdfPath!)}
                    className="inline-flex items-center gap-1 rounded-sm bg-emerald-500/20 px-2 py-1 text-[10px] font-semibold text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
                  >
                    <ExternalLink className="h-3 w-3" aria-hidden="true" />
                    {t("views.print.actions.openPdf")}
                  </button>
                  <button
                    type="button"
                    onClick={() => onRevealFolder(item.pdfPath!)}
                    className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-2 py-1 text-[10px] text-zinc-200 hover:border-amber-400"
                  >
                    <FolderOpen className="h-3 w-3" aria-hidden="true" />
                    {t("views.print.actions.showInFolder")}
                  </button>
                </>
              )}
              <button
                type="button"
                onClick={() => onEditDesign(item, parsed)}
                className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2 py-1 text-[10px] text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
              >
                <Pencil className="h-3 w-3" aria-hidden="true" />
                {t("views.print.actions.editDesign")}
              </button>
              <button
                type="button"
                onClick={() => onDuplicateDesign(item, parsed)}
                className="inline-flex items-center gap-1 rounded-sm border border-white/15 px-2 py-1 text-[10px] text-zinc-300 hover:text-white"
              >
                <Copy className="h-3 w-3" aria-hidden="true" />
                {t("views.print.actions.duplicateDesign")}
              </button>
              <button
                type="button"
                onClick={() => onDeleteDesign(item.designId)}
                className="inline-flex items-center gap-1 rounded-sm border border-rose-500/30 px-2 py-1 text-[10px] text-rose-300 hover:bg-rose-500/20"
              >
                <Trash2 className="h-3 w-3" aria-hidden="true" />
                {t("views.print.actions.deleteDesign")}
              </button>
            </div>
          </article>
        );
      })}
    </div>
  );
}
