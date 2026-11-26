import { CheckCircle2, Gamepad2, ShieldCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { LanguageSwitcher } from "./components/LanguageSwitcher";
import { Sidebar, type NavSection } from "./components/Sidebar";
import { useGamepad } from "./hooks/useGamepad";
import { setAppLanguage, type SupportedLanguage } from "./i18n";
import { getAppInfo, isTauriRuntime, type AppInfo } from "./types/ipc";

export function App() {
  const { t, i18n } = useTranslation();
  const [activeSection, setActiveSection] = useState<NavSection>("library");
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const gamepad = useGamepad();

  useEffect(() => {
    let mounted = true;
    void getAppInfo().then((info) => {
      if (mounted) {
        setAppInfo(info);
      }
    });
    return () => {
      mounted = false;
    };
  }, []);

  const currentLang: SupportedLanguage = i18n.language === "tr" ? "tr" : "en";
  const platformLabel =
    appInfo?.platform === "linux" ? t("app.platformLinux") : t("app.platformWindows");

  return (
    <div className="flex min-h-screen bg-slate-950 text-slate-100">
      <Sidebar activeSection={activeSection} onSelect={setActiveSection} />

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex flex-wrap items-center justify-between gap-4 border-b border-slate-800/80 bg-slate-950/80 px-6 py-4 backdrop-blur">
          <div className="min-w-0">
            <h1 className="truncate text-lg font-semibold text-white">
              {t(`views.${activeSection}.title`)}
            </h1>
            <p className="truncate text-xs text-slate-400">{t("app.tagline")}</p>
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <span className="inline-flex items-center gap-1.5 rounded-full border border-slate-800 bg-slate-900 px-3 py-1 text-xs text-slate-300">
              <Gamepad2 className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
              {gamepad.hasGamepad
                ? t("gamepad.connected", { count: gamepad.connectedCount })
                : t("gamepad.disconnected")}
            </span>

            {appInfo && (
              <span className="rounded-full border border-slate-800 bg-slate-900 px-3 py-1 text-xs text-slate-300">
                {isTauriRuntime() ? t("app.runtimeTauri") : t("app.runtimeBrowser")} ·{" "}
                {platformLabel} · {t("app.specLabel", { version: appInfo.specVersion })} ·{" "}
                {t("app.coreLabel", { version: appInfo.coreVersion })}
              </span>
            )}

            <LanguageSwitcher />
          </div>
        </header>

        <main className="flex-1 space-y-6 p-6">
          <p className="text-sm text-slate-300">{t(`views.${activeSection}.subtitle`)}</p>

          {activeSection === "settings" ? (
            <div className="grid gap-6 lg:grid-cols-2">
              <section className="rounded-2xl border border-slate-800 bg-slate-900/60 p-5">
                <h2 className="text-base font-semibold text-white">
                  {t("views.settings.languageSection")}
                </h2>
                <p className="mt-1 text-sm text-slate-400">
                  {t("views.settings.languageHint")}
                </p>
                <div className="mt-4 flex gap-3">
                  <button
                    type="button"
                    onClick={() => setAppLanguage("en")}
                    className={`rounded-xl border px-4 py-2 text-sm font-medium transition-colors ${
                      currentLang === "en"
                        ? "border-sky-500 bg-sky-500/15 text-sky-200"
                        : "border-slate-700 bg-slate-800/60 text-slate-300 hover:bg-slate-800"
                    }`}
                  >
                    {t("language.englishFull")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setAppLanguage("tr")}
                    className={`rounded-xl border px-4 py-2 text-sm font-medium transition-colors ${
                      currentLang === "tr"
                        ? "border-sky-500 bg-sky-500/15 text-sky-200"
                        : "border-slate-700 bg-slate-800/60 text-slate-300 hover:bg-slate-800"
                    }`}
                  >
                    {t("language.turkishFull")}
                  </button>
                </div>
              </section>

              <section className="rounded-2xl border border-slate-800 bg-slate-900/60 p-5">
                <h2 className="text-base font-semibold text-white">
                  {t("views.settings.defaultsSection")}
                </h2>
                <dl className="mt-4 space-y-3 text-sm">
                  <div className="flex items-center justify-between border-b border-slate-800/70 pb-2">
                    <dt className="text-slate-400">{t("views.settings.compressionLabel")}</dt>
                    <dd className="font-medium text-slate-200">
                      {t("views.settings.compressionValue")}
                    </dd>
                  </div>
                  <div className="flex items-center justify-between border-b border-slate-800/70 pb-2">
                    <dt className="text-slate-400">{t("views.settings.chunkLimitLabel")}</dt>
                    <dd className="font-medium text-slate-200">
                      {t("views.settings.chunkLimitValue")}
                    </dd>
                  </div>
                  <div className="flex items-center justify-between">
                    <dt className="text-slate-400">{t("views.settings.specLabel")}</dt>
                    <dd className="font-medium text-slate-200">
                      {t("views.settings.specValue")}
                    </dd>
                  </div>
                </dl>
              </section>
            </div>
          ) : (
            <section className="rounded-2xl border border-dashed border-slate-700 bg-slate-900/40 p-8">
              <div className="flex flex-wrap items-start justify-between gap-4">
                <div className="max-w-2xl space-y-2">
                  <h2 className="text-base font-semibold text-white">
                    {t(`views.${activeSection}.emptyTitle`)}
                  </h2>
                  <p className="text-sm text-slate-400">
                    {t(`views.${activeSection}.emptyDescription`)}
                  </p>
                </div>
                {activeSection === "library" && (
                  <span className="rounded-full border border-sky-500/30 bg-sky-500/10 px-3 py-1 text-xs font-medium text-sky-300">
                    {t("views.library.storesBadge")}
                  </span>
                )}
              </div>
            </section>
          )}

          <section className="grid gap-4 rounded-2xl border border-slate-800/90 bg-slate-900/50 p-5 lg:grid-cols-2">
            <div className="space-y-2">
              <div className="flex items-center gap-2 text-sky-400">
                <ShieldCheck className="h-4 w-4" aria-hidden="true" />
                <h2 className="text-sm font-semibold text-white">
                  {t("status.foundationTitle")}
                </h2>
              </div>
              <p className="text-sm text-slate-400">{t("status.foundationBody")}</p>
            </div>

            <div className="space-y-2">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                {t("status.principlesTitle")}
              </h3>
              <ul className="grid gap-1.5 text-sm text-slate-300 sm:grid-cols-2">
                {(
                  [
                    "status.principleCore",
                    "status.principleFormats",
                    "status.principleIso",
                    "status.principleCleanRoom",
                  ] as const
                ).map((key) => (
                  <li key={key} className="flex items-center gap-2">
                    <CheckCircle2
                      className="h-3.5 w-3.5 shrink-0 text-emerald-400"
                      aria-hidden="true"
                    />
                    <span>{t(key)}</span>
                  </li>
                ))}
              </ul>
            </div>
          </section>
        </main>
      </div>
    </div>
  );
}

export default App;
