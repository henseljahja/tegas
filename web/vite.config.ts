import { resolve } from "node:path";
import { defineConfig } from "vite";

export default defineConfig({
  // Relative addresses: the built folder works under any path of any host.
  base: "./",
  build: {
    target: "es2022",
    // No data: addresses and no inline script, for the content security policy.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    chunkSizeWarningLimit: 2000,
    rolldownOptions: {
      input: {
        sign: resolve(import.meta.dirname, "index.html"),
        editor: resolve(import.meta.dirname, "editor.html"),
      },
    },
  },
  // The templates of the editor are the sample documents of the repository.
  server: { fs: { allow: [".."] } },
});
