import * as React from 'react';
import { ResponsiveContainer } from 'recharts';
import { cn } from '@/lib/utils';

// --- Chart (the container of shadcn's chart component, around Recharts) ---

export function ChartContainer({ id, className, children, config, ...props }) {
  const uniqueId = React.useId();
  const chartId = `chart-${id || uniqueId.replace(/:/g, '')}`;
  const colors = Object.entries(config)
    .map(([key, item]) => (item.color ? `  --color-${key}: ${item.color};` : null))
    .filter(Boolean)
    .join('\n');
  return (
    <div
      data-slot="chart"
      data-chart={chartId}
      className={cn(
        "[&_.recharts-cartesian-axis-tick_text]:fill-muted-foreground [&_.recharts-cartesian-grid_line[stroke='#ccc']]:stroke-border/50 [&_.recharts-curve.recharts-tooltip-cursor]:stroke-border flex aspect-video justify-center text-xs [&_.recharts-layer]:outline-hidden [&_.recharts-surface]:outline-hidden",
        className,
      )}
      {...props}
    >
      <style dangerouslySetInnerHTML={{ __html: `[data-chart=${chartId}] {\n${colors}\n}` }} />
      <ResponsiveContainer>{children}</ResponsiveContainer>
    </div>
  );
}
