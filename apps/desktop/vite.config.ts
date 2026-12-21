import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const page = (file: string) => fileURLToPath(new URL(file, import.meta.url));

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  resolve: {
    alias: { '@': page('./src') },
    dedupe: ['react', 'react-dom'],
  },
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    target: 'chrome105',
    outDir: 'dist',
    // The four React windows share a build. The native overlay renders pets separately.
    rollupOptions: {
      input: {
        settings: page('settings.html'),
        chat: page('chat.html'),
        import: page('import.html'),
        notes: page('notes.html'),
      },
    },
  },
  worker: {
    // The importer builds packs in features/pet-import/worker.ts.
    format: 'es',
  },
});
