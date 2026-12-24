import { defineConfig } from "vitest/config";

// Unit tests of the logic in src/lib that needs no browser. What is drawn is
// tested in a real browser instead: see playwright.config.ts and tests/.
export default defineConfig({
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
});
