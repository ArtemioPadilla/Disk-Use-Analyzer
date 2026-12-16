// Build of the menu-bar panel, separate from the Astro site: `npm run
// build:panel` → dist-panel/ (Tauri's frontendDist), `npm run panel:dev`
// serves it with synthetic data. Shares React, vitest and lib/ with the web.

import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';

/** Tauri loads `index.html`; the source page is `panel.html`. */
function comoIndex(): Plugin {
  return {
    name: 'panel-como-index',
    enforce: 'post',
    generateBundle(_, bundle) {
      const pagina = bundle['panel.html'];
      if (pagina) pagina.fileName = 'index.html';
    },
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        const r = req as { url?: string };
        if (r.url === '/' || r.url?.startsWith('/?')) r.url = `/panel.html${r.url.slice(1)}`;
        next();
      });
    },
  };
}

export default defineConfig({
  base: './',
  publicDir: false,
  plugins: [react(), comoIndex()],
  build: {
    outDir: 'dist-panel',
    emptyOutDir: true,
    // WKWebView on the oldest macOS the app supports.
    target: 'safari14',
    rollupOptions: { input: 'panel.html' },
  },
  server: { port: 3100, strictPort: false },
});
