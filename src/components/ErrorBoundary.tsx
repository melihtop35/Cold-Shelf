import { AlertTriangle, ChevronDown, RotateCcw } from "lucide-react";
import { Component, type ErrorInfo, type ReactNode } from "react";
import i18n from "../i18n";
import { logFrontendError } from "../types/ipc";

interface ErrorBoundaryProps {
  viewName: string;
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
  errorStack: string;
  showDetails: boolean;
  language: string;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  public state: ErrorBoundaryState = {
    hasError: false,
    errorMessage: "",
    errorStack: "",
    showDetails: false,
    language: i18n.language,
  };

  private handleLanguageChanged = (lng: string) => {
    this.setState({ language: lng });
  };

  public componentDidMount(): void {
    i18n.on("languageChanged", this.handleLanguageChanged);
  }

  public componentWillUnmount(): void {
    i18n.off("languageChanged", this.handleLanguageChanged);
  }

  public static getDerivedStateFromError(error: Error): Partial<ErrorBoundaryState> {
    return {
      hasError: true,
      errorMessage: error.message || String(error),
      errorStack: error.stack || "",
    };
  }

  public componentDidCatch(error: Error, info: ErrorInfo): void {
    const stack = [error.stack, info.componentStack].filter(Boolean).join("\n");
    void logFrontendError(`ErrorBoundary:${this.props.viewName}`, error.message || String(error), stack);
  }

  private handleReset = () => {
    this.setState({
      hasError: false,
      errorMessage: "",
      errorStack: "",
      showDetails: false,
    });
  };

  public render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    return (
      <div
        role="alert"
        className="rounded-md border border-rose-500/40 bg-[color:var(--surface-panel)] p-6 text-[color:var(--text-primary)] shadow-lg"
      >
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex items-start gap-3">
            <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-rose-400" aria-hidden="true" />
            <div className="space-y-1">
              <h2 className="text-sm font-bold text-white">
                {i18n.t("errorBoundary.title", { view: this.props.viewName })}
              </h2>
              <p className="text-xs text-zinc-400">{i18n.t("errorBoundary.body")}</p>
            </div>
          </div>

          <button
            type="button"
            onClick={this.handleReset}
            className="inline-flex items-center gap-1.5 rounded-sm bg-amber-500 px-3.5 py-2 text-xs font-bold text-zinc-950 transition-colors hover:bg-amber-400"
          >
            <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
            {i18n.t("errorBoundary.reloadView")}
          </button>
        </div>

        <div className="mt-4 border-t border-white/[0.06] pt-3">
          <button
            type="button"
            onClick={() => this.setState((s) => ({ ...s, showDetails: !s.showDetails }))}
            className="inline-flex items-center gap-1 font-mono text-[11px] text-zinc-400 hover:text-zinc-200"
          >
            <ChevronDown
              className={`h-3.5 w-3.5 transition-transform ${this.state.showDetails ? "rotate-180" : ""}`}
              aria-hidden="true"
            />
            {i18n.t("errorBoundary.detailsToggle")}
          </button>

          {this.state.showDetails && (
            <pre className="mt-2 max-h-48 overflow-auto rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 font-mono text-[11px] text-rose-300">
              {this.state.errorMessage}
              {this.state.errorStack ? `\n\n${this.state.errorStack}` : ""}
            </pre>
          )}
        </div>
      </div>
    );
  }
}
