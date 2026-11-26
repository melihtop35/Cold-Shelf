import { FilePlus2, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

interface ExtrasSelectorProps {
  extraFiles: string[];
  onAddExtra: (path: string) => void;
  onRemoveExtra: (path: string) => void;
}

export function ExtrasSelector({ extraFiles, onAddExtra, onRemoveExtra }: ExtrasSelectorProps) {
  const { t } = useTranslation();
  const [extraInput, setExtraInput] = useState("");

  function handleAdd() {
    const trimmed = extraInput.trim();
    if (!trimmed) return;
    onAddExtra(trimmed);
    setExtraInput("");
  }

  return (
    <div className="space-y-2 rounded-sm border border-white/10 bg-[#090A0D] p-3">
      <p className="text-xs font-medium text-zinc-200">
        {t("views.archive.extrasSectionTitle")}
      </p>
      <div className="flex flex-wrap gap-2">
        <input
          value={extraInput}
          onChange={(e) => setExtraInput(e.target.value)}
          placeholder={t("views.archive.extrasPlaceholder")}
          className="min-w-56 flex-1 rounded-sm border border-white/10 bg-[#111318] px-3 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500"
        />
        <button
          type="button"
          onClick={handleAdd}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400"
        >
          <FilePlus2 className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
          {t("views.archive.extrasAddButton")}
        </button>
      </div>
      {extraFiles.length === 0 ? (
        <p className="text-[11px] text-zinc-500">{t("views.archive.extrasEmpty")}</p>
      ) : (
        <div className="flex flex-wrap gap-1.5">
          {extraFiles.map((file) => (
            <span
              key={file}
              className="inline-flex items-center gap-1 rounded-sm border border-amber-500/35 bg-amber-500/10 px-2.5 py-1 font-mono text-[11px] text-amber-200"
            >
              <span className="max-w-56 truncate">{file}</span>
              <button
                type="button"
                onClick={() => onRemoveExtra(file)}
                aria-label={t("views.archive.removeExtraAria", { file })}
                className="text-amber-300 hover:text-white"
              >
                <X className="h-3 w-3" aria-hidden="true" />
              </button>
            </span>
          ))}
        </div>
      )}
    </div>
  );
}
