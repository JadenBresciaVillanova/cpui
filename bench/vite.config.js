import { resolve } from 'node:path';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

const here = import.meta.dirname;
const pages = ['index', 'compare', 'live', 'svelte', 'echarts-svelte', 'cpui', 'blank', 'shadcn', 'echarts'];

export default defineConfig({
  // Relative URLs, so that dist/ works from any server: the runner's, or Live Server.
  base: './',
  plugins: [svelte(), react(), tailwindcss()],
  resolve: {
    alias: {
      // shadcn-svelte's components import from $lib (src/lib); the React ones from @ (src).
      $lib: resolve(here, 'src/lib'),
      '@': resolve(here, 'src'),
    },
  },
  // The fonts come from the repository's assets/.
  server: { fs: { allow: ['..'] } },
  build: {
    target: 'es2022',
    rollupOptions: {
      input: Object.fromEntries(pages.map((page) => [page, resolve(here, `${page}.html`)])),
    },
  },
});
