import { Archive, Disc3, HardDrive, Library, Printer, Settings, Snowflake } from "lucide-react";
import { useTranslation } from "react-i18next";

export type NavSection = "library" | "media" | "archive" | "restore" | "print" | "settings";

interface SidebarProps {
  activeSection: NavSection;
  onSelect: (section: NavSection) => void;
}

const NAV_ITEMS: Array<{
  id: NavSection;
  labelKey: string;
  Icon: typeof Library;
}> = [
  { id: "library", labelKey: "nav.library", Icon: Library },
  { id: "media", labelKey: "nav.media", Icon: Disc3 },
  { id: "archive", labelKey: "nav.archive", Icon: Archive },
  { id: "restore", labelKey: "nav.restore", Icon: HardDrive },
  { id: "print", labelKey: "nav.print", Icon: Printer },
  { id: "settings", labelKey: "nav.settings", Icon: Settings },
];

export function Sidebar({ activeSection, onSelect }: SidebarProps) {
  const { t } = useTranslation();

  return (
    <aside className="flex w-64 shrink-0 flex-col border-r border-slate-800/80 bg-slate-900/60 p-4">
      <div className="mb-6 flex items-center gap-3 px-2">
        <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-sky-500/15 text-sky-400 ring-1 ring-sky-500/30">
          <Snowflake className="h-5 w-5" aria-hidden="true" />
        </div>
        <div className="min-w-0">
          <p className="truncate text-base font-bold tracking-tight text-white">
            {t("app.name")}
          </p>
          <p className="truncate text-xs text-sky-400">{t("app.phaseBadge")}</p>
        </div>
      </div>

      <nav className="flex flex-1 flex-col gap-1.5" aria-label={t("nav.ariaLabel")}>
        {NAV_ITEMS.map(({ id, labelKey, Icon }) => {
          const active = activeSection === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onSelect(id)}
              aria-current={active ? "page" : undefined}
              className={`flex items-center gap-3 rounded-xl px-3.5 py-2.5 text-left text-sm font-medium transition-all ${
                active
                  ? "bg-sky-500/15 text-sky-300 ring-1 ring-sky-500/40"
                  : "text-slate-300 hover:bg-slate-800/80 hover:text-white"
              }`}
            >
              <Icon className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span className="truncate">{t(labelKey)}</span>
            </button>
          );
        })}
      </nav>
    </aside>
  );
}
