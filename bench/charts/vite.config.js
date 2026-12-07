// The chart comparison's pages: the real LayerChart and ECharts examples, run unchanged.
//
//   npx vite --config charts/vite.config.js          develop (examples compile on demand)
//   npx vite build --config charts/vite.config.js    charts/dist/, production builds
//
// The examples come from charts/vendor/ (npm run charts:fetch). What they take from their docs
// sites is provided here: $lib (the docs' own helpers), $static, and SvelteKit's $app modules.

import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { defineConfig, transformWithOxc } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

const here = import.meta.dirname;
const vendor = resolve(here, 'vendor');

/** Imports the examples need that aren't installed become modules that throw when used, so that
 * one missing package fails one example, not the build. */
function missingAsError() {
  return {
    name: 'missing-as-error',
    enforce: 'post',
    async resolveId(id, importer, options) {
      if (id.startsWith('\0') || id.startsWith('.') || id.startsWith('/') || /^[A-Za-z]:/.test(id)) return null;
      const found = await this.resolve(id, importer, { ...options, skipSelf: true });
      if (found) return found;
      return `\0missing:${id}`;
    },
    load(id) {
      if (!id.startsWith('\0missing:')) return null;
      const name = id.slice('\0missing:'.length);
      return `const fail = () => { throw new Error(${JSON.stringify(`not installed: ${name}`)}); };
export default new Proxy(fail, { get: fail, apply: fail });
export const __missing = ${JSON.stringify(name)};`;
    },
  };
}

/** ECharts gallery examples as their code compiled to JavaScript, a string run with the gallery's
 * globals: `import … from '….ts?example'`. */
function galleryExamples() {
  return {
    name: 'gallery-examples',
    async load(id) {
      if (!id.endsWith('.ts?example')) return null;
      const file = id.slice(0, -'?example'.length);
      const source = (await import('node:fs')).readFileSync(file, 'utf8');
      const { code } = await transformWithOxc(source, file, { lang: 'ts' });
      // Imports are types only; the gallery runs examples as scripts.
      const script = code.replace(/^\s*import[^;]*;\s*$/gm, '').replace(/^\s*export\s*\{\s*\};?\s*$/gm, '');
      return `export default ${JSON.stringify(script)};`;
    },
  };
}

/** The gallery's data files at /echarts-root/, as its ROOT_PATH. */
function galleryRoot() {
  const root = resolve(vendor, 'echarts');
  return {
    name: 'gallery-root',
    configureServer(server) {
      server.middlewares.use('/echarts-root', async (req, res, next) => {
        const fs = await import('node:fs');
        const file = resolve(root, '.' + decodeURIComponent(req.url.split('?')[0]));
        if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) return next();
        fs.createReadStream(file).pipe(res);
      });
    },
  };
}

/** ECharts' default font on Windows, Microsoft YaHei, at /fonts/, for the CPUI side of
 * live.html: the same faces the browser draws ECharts with. Only these two files are served. */
function systemFonts() {
  const dir = process.env.WINDIR ? resolve(process.env.WINDIR, 'Fonts') : null;
  const names = new Set(['msyh.ttc', 'msyhbd.ttc']);
  return {
    name: 'system-fonts',
    configureServer(server) {
      server.middlewares.use('/fonts', async (req, res, next) => {
        const fs = await import('node:fs');
        const name = decodeURIComponent(req.url.split('?')[0]).replace(/^\//, '');
        if (!dir || !names.has(name) || !fs.existsSync(resolve(dir, name))) return next();
        res.setHeader('Content-Type', 'font/collection');
        res.setHeader('Cache-Control', 'max-age=86400');
        fs.createReadStream(resolve(dir, name)).pipe(res);
      });
    },
  };
}

export default defineConfig({
  root: here,
  base: './',
  // The docs' static files: data at /data/…
  publicDir: resolve(vendor, 'layerchart/static'),
  plugins: [
    svelte({ compilerOptions: { experimental: { async: true } } }),
    tailwindcss(),
    galleryExamples(),
    galleryRoot(),
    systemFonts(),
    missingAsError(),
  ],
  resolve: {
    alias: [
      { find: '$app/server', replacement: resolve(here, 'src/shims/app-server.js') },
      { find: '$app/environment', replacement: resolve(here, 'src/shims/app-environment.js') },
      { find: '$app/state', replacement: resolve(here, 'src/shims/app-state.js') },
      { find: '$lib', replacement: resolve(vendor, 'layerchart/lib') },
      { find: '$static', replacement: resolve(vendor, 'layerchart/static') },
    ],
  },
  server: { fs: { allow: [resolve(here, '../..')] } },
  build: {
    target: 'es2022',
    outDir: resolve(here, 'dist'),
    emptyOutDir: true,
    rollupOptions: { input: { lc: resolve(here, 'lc.html'), ec: resolve(here, 'ec.html'), live: resolve(here, 'live.html') }, shimMissingExports: true },
  },
});

export const vendorReady = existsSync(resolve(vendor, 'layerchart/examples'));
