import { defineConfig } from 'vitest/config';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Em desenvolvimento (`npm run dev`), /api vai para o servidor local em Rust.
export default defineConfig({
  plugins: [svelte()],
  build: {
    // O editor (CodeMirror) é a maior parte do pacote; num app local isso não pesa.
    chunkSizeWarningLimit: 800,
  },
  server: {
    port: 5173,
    proxy: { '/api': 'http://127.0.0.1:4000' },
  },
  test: {
    include: ['src/**/*.test.ts'],
  },
});
