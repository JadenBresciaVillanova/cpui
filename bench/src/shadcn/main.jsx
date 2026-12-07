import { scene, rows } from '../harness.js';
import '../index.css';
import { createRoot } from 'react-dom/client';
import { makeRows, makeSeries } from '../data.js';

// Each scene is its own chunk, so a page downloads only the code of the scene it shows.
const scenes = {
  list: () => import('./List.jsx'),
  table: () => import('./Table.jsx'),
  cards: () => import('./Cards.jsx'),
  chart: () => import('./Chart.jsx'),
  components: () => import('./Components.jsx'),
};

const { default: Scene } = await (scenes[scene] || scenes.list)();

const t0 = performance.now();
const data = scene === 'chart' ? makeSeries(rows) : makeRows(scene === 'components' ? 6 : rows);
__bench.mark('dataMs', performance.now() - t0);

// Production build, no StrictMode: what an application ships.
createRoot(document.getElementById('root')).render(<Scene data={data} />);
