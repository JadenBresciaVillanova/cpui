// The launcher: a link to each framework, scene and size, with the heads-up display on.

// CPUI's native app isn't a page: npm run compare opens it next to these.
const scenes = {
  components: { fws: ['cpui', 'shadcn-svelte', 'shadcn'], rows: [6] },
  list: { fws: ['cpui', 'shadcn-svelte', 'shadcn'], rows: [1000, 10000, 100000, 1000000] },
  table: { fws: ['cpui', 'shadcn-svelte', 'shadcn'], rows: [1000, 10000, 100000, 1000000] },
  cards: { fws: ['cpui', 'shadcn-svelte', 'shadcn'], rows: [100, 1000, 5000] },
  chart: { fws: ['cpui', 'echarts-svelte', 'shadcn-svelte', 'echarts', 'shadcn'], rows: [1000, 10000, 100000, 1000000] },
};
const names = { cpui: 'CPUI (WASM)', 'shadcn-svelte': 'shadcn-svelte', 'echarts-svelte': 'ECharts (Svelte)', shadcn: 'shadcn/ui (React)', echarts: 'ECharts (JS)' };
const page = { cpui: 'cpui', 'shadcn-svelte': 'svelte', 'echarts-svelte': 'echarts-svelte', shadcn: 'shadcn', echarts: 'echarts' };

let html = '';
for (const [scene, { fws, rows }] of Object.entries(scenes)) {
  html += `<table><tr><th>${scene}</th>${rows.map((n) => `<th>${n.toLocaleString()}</th>`).join('')}</tr>`;
  for (const fw of fws) {
    html += `<tr><td>${names[fw]}</td>`;
    for (const n of rows) html += `<td><a href="${page[fw]}.html?scene=${scene}&rows=${n}&hud">open</a></td>`;
    html += '</tr>';
  }
  html += '</table>';
}
document.getElementById('scenes').innerHTML = html;
