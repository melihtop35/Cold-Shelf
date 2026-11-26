import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import i18n from "./i18n";
import "./index.css";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { logFrontendError } from "./types/ipc";

if (typeof window !== "undefined") {
  window.addEventListener("error", (event) => {
    const msg = event.message || String(event.error || "Uncaught window error");
    const stack =
      event.error instanceof Error ? event.error.stack : `${event.filename}:${event.lineno}:${event.colno}`;
    void logFrontendError("window.onerror", msg, stack);
  });

  window.addEventListener("unhandledrejection", (event) => {
    const reason = event.reason;
    const msg = reason instanceof Error ? reason.message : String(reason ?? "Unhandled promise rejection");
    const stack = reason instanceof Error ? reason.stack : undefined;
    void logFrontendError("unhandledrejection", msg, stack);
  });
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary viewName={i18n.t("app.name")}>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
