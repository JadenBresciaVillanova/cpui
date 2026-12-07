// shadcn/ui's chart: its ChartContainer around a Recharts line chart, without dots, animation or
// tooltip, as in the CPUI and ECharts scenes.

import { useEffect, useRef, useState } from 'react';
import { CartesianGrid, Line, LineChart, XAxis, YAxis } from 'recharts';
import { ChartContainer } from '@/components/ui/chart';
import { Shell } from './shell.jsx';

const config = { y: { label: 'Value', color: 'var(--chart-1)' } };

export default function ChartScene({ data: series }) {
  const build = () => {
    const n = series.ys.length;
    const points = new Array(n);
    for (let i = 0; i < n; i++) points[i] = { x: series.first + i, y: series.ys[i] };
    return points;
  };
  const [points, setPoints] = useState(build);

  // `stream:on`: advance and redraw each frame, once the previous update has been committed.
  const streaming = useRef(false);
  const pending = useRef(false);
  useEffect(() => {
    const loop = () => {
      if (!streaming.current) return;
      if (!pending.current) {
        series.advance();
        pending.current = true;
        setPoints(build());
      }
      requestAnimationFrame(loop);
    };
    __bench.onAction = (name) => {
      if (name === 'stream:on' && !streaming.current) {
        streaming.current = true;
        requestAnimationFrame(loop);
      } else if (name === 'stream:off') {
        streaming.current = false;
      }
    };
    // ResponsiveContainer draws once it has measured itself: ready when the line exists.
    const wait = () => {
      if (document.querySelector('.recharts-line-curve')) __bench.ready();
      else requestAnimationFrame(wait);
    };
    wait();
  }, []);
  useEffect(() => {
    if (pending.current) {
      pending.current = false;
      __bench.appFrame();
    }
  }, [points]);

  return (
    <Shell title="Line chart" detail={`${series.ys.length} points`}>
      <div className="min-h-0 flex-1 p-4">
        <ChartContainer config={config} className="aspect-auto h-full w-full">
          <LineChart data={points} margin={{ top: 16, right: 24, bottom: 8, left: 8 }}>
            <CartesianGrid vertical={false} />
            <XAxis dataKey="x" type="number" domain={['dataMin', 'dataMax']} tickLine={false} axisLine={false} />
            <YAxis tickLine={false} axisLine={false} domain={['auto', 'auto']} width={48} />
            <Line dataKey="y" type="linear" stroke="var(--color-y)" strokeWidth={1.5} dot={false} isAnimationActive={false} />
          </LineChart>
        </ChartContainer>
      </div>
    </Shell>
  );
}
