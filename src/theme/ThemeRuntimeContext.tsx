import { createContext, useContext } from "react";
import type { ThemeMotion, ThemePackageRuntimePayload } from "../types/ipc";
import { DEFAULT_SDK_CONTEXT, type ThemeSdkContext } from "./sdkContext";

export interface ThemeRuntimeContextValue {
  runtime: ThemePackageRuntimePayload | null;
  enabled: boolean;
  safeMode: boolean;
  motion: ThemeMotion;
  context: ThemeSdkContext;
}

const DEFAULT_RUNTIME_VALUE: ThemeRuntimeContextValue = {
  runtime: null,
  enabled: false,
  safeMode: false,
  motion: "full",
  context: DEFAULT_SDK_CONTEXT,
};

export const ThemeRuntimeContext = createContext<ThemeRuntimeContextValue>(DEFAULT_RUNTIME_VALUE);

export function useThemeRuntime(): ThemeRuntimeContextValue {
  return useContext(ThemeRuntimeContext);
}
