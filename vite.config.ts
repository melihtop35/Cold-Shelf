import { configDefaults, defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { textScalePostcss } from "./src/theme/textScalePostcss";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  css: {
    postcss: {
      plugins: [textScalePostcss()],
    },
  },
  clearScreen: false,
  optimizeDeps: {
    entries: ["index.html"],
  },
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"],
    },
  },
  test: {
    exclude: [...configDefaults.exclude, "**/target/**"],
    environment: "jsdom",
    setupFiles: "./src/test/setup.ts",
    globals: true,
  },
});
