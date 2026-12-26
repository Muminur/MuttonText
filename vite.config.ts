/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import path from "path";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [react()],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "src"),
    },
  },

  // Vitest configuration
  test: {
    globals: true,
    include: ["src/**/*.{test,spec}.{ts,tsx}"], // not the Playwright tests in e2e/
    environment: "jsdom",
    setupFiles: ["./src/test-setup.ts"],
    css: true,
    coverage: {
      provider: "v8",
      reporter: ["text", "lcov"],
      include: ["src/**"],
      exclude: [
        "src/**/__tests__/**",
        "src/**/*.{test,spec}.{ts,tsx}",
        "src/test-setup.ts",
        "src/**/*.d.ts",
        "src/lib/types.ts", // type declarations only
      ],
      // No thresholds yet: the test suite is still very small.
    },
  },

  // Otherwise the HTML report of Playwright counts as a page of the app.
  optimizeDeps: { entries: ["index.html"] },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri` and what Playwright writes
      ignored: ["**/src-tauri/**", "**/test-results/**", "**/playwright-report/**"],
    },
  },
}));
