import process from "node:process";

import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

// Set by the Tauri CLI when developing for a phone on the local network.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [
    tailwindcss(),
    sveltekit({
      // Tauri has no server to render pages, so the app is built as static
      // files with one entry page: https://svelte.dev/docs/kit/single-page-apps
      adapter: adapter({ fallback: "index.html" }),
    }),
  ],

  // Keep Rust compiler errors visible in the same terminal.
  clearScreen: false,
  server: {
    // Tauri loads the dev build from this exact address.
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
  },
});
