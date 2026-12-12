import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    // Windows jsdom reports win32, while four existing default-platform tests
    // intentionally exercise the Linux browser fallback. Pin that test environment
    // consistently; explicit Windows/macOS UA tests still exercise those platforms.
    environmentOptions: { jsdom: { userAgent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 jsdom/30.1.3" } },
    globals: true,
    include: ["src/**/*.test.{ts,tsx}"],
    setupFiles: ["src/test/setup.ts"],
    restoreMocks: true,
    // CI runners are slower than a laptop: user-event heavy tests exceeded the 5 s default.
    testTimeout: 20_000,
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,tsx}"],
      exclude: [
        "src/**/*.test.{ts,tsx}",
        "src/**/*.d.ts",
        "src/main.tsx",
        "src/vite-env.d.ts",
        "src/test/**",
        "**/fixtures/**",
      ],
      thresholds: { lines: 90, branches: 90, functions: 90, statements: 90 },
      reporter: ["text", "text-summary", "lcovonly"],
    },
  },
});
