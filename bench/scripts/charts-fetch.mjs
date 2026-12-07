// Downloads the example sources the chart comparison runs, at pinned commits, into
// charts/vendor/ (not committed):
//
//   layerchart/  techniq/layerchart docs: examples/, lib/ and static/data/
//   echarts/     apache/echarts-examples: examples/ts/, data/ and the gallery list
//
//   npm run charts:fetch            once, or after changing a pin below
//
// They run as their authors wrote them; only $lib, $static and randomness are provided by the
// harness, so that both sides get the same data.

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const bench = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const vendor = join(bench, 'charts', 'vendor');

const SOURCES = [
  {
    name: 'layerchart',
    repo: 'techniq/layerchart',
    commit: 'd86f9580c1fa121414739099c6e82a834fd4d0cf',
    // Paths in the archive, below its top folder, and where they go.
    keep: { 'docs/src/examples': 'examples', 'docs/src/lib': 'lib', 'docs/static/data': 'static/data' },
  },
  {
    name: 'echarts',
    repo: 'apache/echarts-examples',
    commit: '88ca004030e999073a15303e5fe32462b8fefae2',
    keep: { 'public/examples/ts': 'examples/ts', 'public/data/asset': 'data/asset', 'src/data': 'list' },
  },
];

async function download(url, file) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  writeFileSync(file, Buffer.from(await res.arrayBuffer()));
}

function run(cmd, args, cwd) {
  const r = spawnSync(cmd, args, { cwd, stdio: 'inherit' });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')} failed`);
}

for (const s of SOURCES) {
  const out = join(vendor, s.name);
  const stamp = join(out, '.commit');
  if (existsSync(stamp) && (await import('node:fs')).readFileSync(stamp, 'utf8') === s.commit) {
    console.log(`${s.name}: up to date`);
    continue;
  }
  rmSync(out, { recursive: true, force: true });
  const tmp = join(vendor, `.${s.name}`);
  rmSync(tmp, { recursive: true, force: true });
  mkdirSync(tmp, { recursive: true });
  const archive = join(tmp, 'source.tar.gz');
  console.log(`${s.name}: downloading ${s.repo}@${s.commit.slice(0, 10)}…`);
  await download(`https://codeload.github.com/${s.repo}/tar.gz/${s.commit}`, archive);
  const top = `${s.repo.split('/')[1]}-${s.commit}`;
  // Only the folders kept; tar (bsdtar on Windows) reads gzip itself.
  run('tar', ['-xzf', 'source.tar.gz', ...Object.keys(s.keep).map((p) => `${top}/${p}`)], tmp);
  for (const [from, to] of Object.entries(s.keep)) {
    const dest = join(out, to);
    mkdirSync(dirname(dest), { recursive: true });
    (await import('node:fs')).renameSync(join(tmp, top, from), dest);
  }
  rmSync(tmp, { recursive: true, force: true });
  writeFileSync(stamp, s.commit);
  console.log(`${s.name}: done`);
}
