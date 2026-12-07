// A virtual list, as shadcn/ui users build one: TanStack Virtual with shadcn styling.

import { useEffect, useRef } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { Badge } from '@/components/ui';
import { money } from '../data.js';
import { Shell, overscan, statusVariant } from './shell.jsx';

export default function ListScene({ data }) {
  const parent = useRef(null);
  const virtualizer = useVirtualizer({
    count: data.length,
    getScrollElement: () => parent.current,
    estimateSize: () => 32,
    overscan: overscan(),
  });
  const items = virtualizer.getVirtualItems();
  const shown = items.length > 0;
  useEffect(() => {
    if (shown) __bench.ready();
  }, [shown]);

  return (
    <Shell title="Virtual list" detail={`${data.length} rows`}>
      <div ref={parent} className="min-h-0 flex-1 overflow-auto">
        <div style={{ height: virtualizer.getTotalSize(), position: 'relative' }}>
          {items.map((item) => {
            const r = data[item.index];
            return (
              <div
                key={item.key}
                className="absolute inset-x-0 top-0 flex h-8 items-center gap-4 px-4 text-sm"
                style={{ transform: `translateY(${item.start}px)` }}
              >
                <span className="text-muted-foreground w-16 shrink-0">{r.id}</span>
                <span className="w-40 shrink-0 truncate">{r.name}</span>
                <span className="min-w-0 flex-1 truncate">{r.email}</span>
                <Badge variant={statusVariant[r.statusIndex]}>{r.status}</Badge>
                <span className="w-24 shrink-0 text-right">{money(r.amount)}</span>
              </div>
            );
          })}
        </div>
      </div>
    </Shell>
  );
}
