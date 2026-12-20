import { defineConfig } from 'vite';
import { resolve } from 'node:path';

const host = process.env.TAURI_DEV_HOST;

// `vite --mode mock` (npm run dev:mock) swaps the Tauri APIs for the dev-only
// fakes in dev/tauri-mock so pages render in a plain browser with synthetic
// data. `vite build` never uses this mode, so the mock never ships.
const mockAliases = (mode) => mode === 'mock'
  ? {
      '@tauri-apps/api/core': resolve(__dirname, 'dev/tauri-mock/core.js'),
      '@tauri-apps/api/event': resolve(__dirname, 'dev/tauri-mock/event.js'),
      '@tauri-apps/api/window': resolve(__dirname, 'dev/tauri-mock/window.js'),
      '@tauri-apps/api/app': resolve(__dirname, 'dev/tauri-mock/app.js'),
      '@tauri-apps/plugin-dialog': resolve(__dirname, 'dev/tauri-mock/dialog.js'),
      '@tauri-apps/plugin-opener': resolve(__dirname, 'dev/tauri-mock/opener.js'),
    }
  : {};

export default defineConfig(({ mode }) => ({
  root: 'src',
  resolve: { alias: mockAliases(mode) },
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    target:
      process.env.TAURI_ENV_PLATFORM == 'windows'
        ? 'chrome105'
        : 'safari13',
    outDir: '../dist',
    emptyOutDir: true,
    minify: !process.env.TAURI_ENV_DEBUG ? 'esbuild' : false,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    // Split vendor code into separate chunks. Keeps the main app bundle
    // under the 500 kB warn threshold and lets the browser cache vendor
    // chunks across rebuilds (they change much less often than app code).
    rollupOptions: {
      // Multi-page: main app, Cockpit window (opened by the backend) and the
      // Remote Deck page the LAN server serves to tablets. Static files for
      // the deck (wake video, manifest) live in src/public/.
      input: {
        main: resolve(__dirname, 'src/index.html'),
        cockpit: resolve(__dirname, 'src/cockpit.html'),
        deck: resolve(__dirname, 'src/deck.html'),
      },
      output: {
        manualChunks: {
          'vendor-tauri': [
            '@tauri-apps/api/core',
            '@tauri-apps/api/event',
            '@tauri-apps/api/window',
            '@tauri-apps/plugin-dialog',
            '@tauri-apps/plugin-opener',
          ],
          'vendor-i18n': ['i18next'],
          // The app's translations (every namespace); its own chunk keeps the
          // main bundle under the warn threshold.
          'app-i18n': [resolve(__dirname, 'src/i18n.js')],
        },
      },
    },
  },
}));
