import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

interface SettingsCategoryHeaderProps {
  icon: LucideIcon;
  title: string;
  description: string;
  badge?: ReactNode;
}

export function SettingsCategoryHeader({
  icon: Icon,
  title,
  description,
  badge,
}: SettingsCategoryHeaderProps) {
  return (
    <header className="flex flex-wrap items-start justify-between gap-3 border-b border-white/[0.08] pb-4">
      <div className="flex items-start gap-3">
        <span className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-md border border-amber-500/35 bg-amber-500/10 text-amber-400">
          <Icon className="h-4.5 w-4.5" aria-hidden="true" />
        </span>
        <div className="min-w-0">
          <h2 className="text-lg font-bold tracking-tight text-white">{title}</h2>
          <p className="mt-0.5 text-xs leading-relaxed text-zinc-400">{description}</p>
        </div>
      </div>
      {badge}
    </header>
  );
}

interface SettingsSectionCardProps {
  icon?: LucideIcon;
  title: string;
  description?: string;
  badge?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
  testId?: string;
}

export function SettingsSectionCard({
  icon: Icon,
  title,
  description,
  badge,
  actions,
  children,
  className = "",
  testId,
}: SettingsSectionCardProps) {
  return (
    <section
      data-testid={testId}
      className={`@container space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5 ${className}`}
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0 space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            {Icon && <Icon className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />}
            <h3 className="text-sm font-semibold text-white">{title}</h3>
            {badge}
          </div>
          {description && (
            <p className="text-xs leading-relaxed text-zinc-400">{description}</p>
          )}
        </div>
        {actions && <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div>}
      </div>
      <div className="space-y-2.5">{children}</div>
    </section>
  );
}

interface SettingsToggleRowProps {
  label: string;
  hint?: string;
  checked: boolean;
  disabled?: boolean;
  error?: string | null;
  onChange: (checked: boolean) => void;
}

export function SettingsToggleRow({
  label,
  hint,
  checked,
  disabled = false,
  error,
  onChange,
}: SettingsToggleRowProps) {
  return (
    <label
      className={`flex items-start justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-3.5 py-3 @lg:items-center ${
        disabled ? "cursor-not-allowed opacity-60" : "cursor-pointer hover:border-white/15"
      }`}
    >
      <span className="min-w-0 flex-1 space-y-0.5">
        <span className="block text-sm font-medium text-white">{label}</span>
        {hint && <span className="block text-xs leading-relaxed text-zinc-400">{hint}</span>}
        {error && (
          <span role="alert" className="block break-words text-xs text-amber-300">
            {error}
          </span>
        )}
      </span>
      <span className="relative inline-flex h-5 w-9 shrink-0 items-center">
        <input
          type="checkbox"
          role="switch"
          aria-label={label}
          checked={checked}
          disabled={disabled}
          onChange={(e) => onChange(e.target.checked)}
          className="peer sr-only"
        />
        <span
          aria-hidden="true"
          className="h-5 w-9 rounded-full border border-white/15 bg-[color:var(--surface-plate)] transition-colors motion-reduce:transition-none peer-checked:border-amber-400 peer-checked:bg-amber-500 peer-focus-visible:outline peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-[color:var(--focus-ring)] peer-disabled:opacity-50"
        />
        <span
          aria-hidden="true"
          className="pointer-events-none absolute start-0.5 top-0.5 h-4 w-4 rounded-full bg-zinc-200 shadow-sm transition-transform motion-reduce:transition-none peer-checked:bg-zinc-950 ltr:peer-checked:translate-x-4 rtl:peer-checked:-translate-x-4"
        />
      </span>
    </label>
  );
}

interface SettingsControlRowProps {
  label: string;
  hint?: string;
  children: ReactNode;
  className?: string;
}

export function SettingsControlRow({
  label,
  hint,
  children,
  className = "",
}: SettingsControlRowProps) {
  return (
    <div
      className={`flex flex-col gap-3 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-3.5 py-3 @xl:flex-row @xl:items-center @xl:justify-between ${className}`}
    >
      <div className="min-w-0 flex-1 space-y-0.5">
        <p className="text-sm font-medium text-white">{label}</p>
        {hint && <p className="text-xs leading-relaxed text-zinc-400">{hint}</p>}
      </div>
      <div className="flex flex-wrap items-center gap-1.5">{children}</div>
    </div>
  );
}
