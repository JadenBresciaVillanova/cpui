// A dashboard of project cards built from shadcn/ui components, three to a row, not virtualized
// (as in the CPUI scene). A filter input filters them; `update:on` changes every card's
// progress on every frame.

import { memo, useEffect, useMemo, useRef, useState } from 'react';
import { Badge, Button, Card, CardContent, CardDescription, CardHeader, CardTitle, Input, Progress, Switch } from '@/components/ui';
import { Shell, statusVariant } from './shell.jsx';

const Project = memo(function Project({ row, tick }) {
  const [on, setOn] = useState(row.enabled);
  return (
    <Card className="min-w-0 flex-1 gap-3 py-4">
      <CardHeader className="gap-1.5 px-4">
        <div className="flex items-center gap-2">
          <CardTitle className="text-lg">Project {row.id}</CardTitle>
          <Badge className="ml-auto" variant={statusVariant[row.statusIndex]}>
            {row.status}
          </Badge>
        </div>
        <CardDescription className="truncate">
          {row.name} · {row.email}
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 px-4">
        <Progress value={(row.progress + tick) % 101} />
        <div className="flex items-center gap-2">
          <Switch checked={on} onCheckedChange={setOn} />
          <span className="text-sm">Enabled</span>
          <Button size="sm" className="ml-auto">
            Open
          </Button>
        </div>
      </CardContent>
    </Card>
  );
});

export default function CardsScene({ data }) {
  const [filter, setFilter] = useState('');
  const [tick, setTick] = useState(0);

  const shown = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return data;
    return data.filter((r) => `project ${r.id}`.includes(q) || r.name.toLowerCase().includes(q));
  }, [data, filter]);
  const lines = useMemo(() => {
    const out = [];
    for (let i = 0; i < shown.length; i += 3) out.push(shown.slice(i, i + 3));
    return out;
  }, [shown]);

  // `update:on`: a new tick each frame, once the previous one has been committed.
  const updating = useRef(false);
  const pending = useRef(false);
  useEffect(() => {
    const loop = () => {
      if (!updating.current) return;
      if (!pending.current) {
        pending.current = true;
        setTick((t) => t + 1);
      }
      requestAnimationFrame(loop);
    };
    __bench.onAction = (name) => {
      if (name === 'update:on' && !updating.current) {
        updating.current = true;
        requestAnimationFrame(loop);
      } else if (name === 'update:off') {
        updating.current = false;
      }
    };
    __bench.ready();
  }, []);
  useEffect(() => {
    if (pending.current) {
      pending.current = false;
      __bench.appFrame();
    }
  }, [tick]);

  return (
    <Shell title="Projects" detail={`${data.length} cards`}>
      <div className="flex items-center gap-3 px-4 py-2">
        <Input
          autoFocus
          className="w-80"
          placeholder="Filter projects…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <span className="text-muted-foreground text-sm">{shown.length} shown</span>
      </div>
      <div className="min-h-0 flex-1 overflow-auto p-4">
        <div className="flex flex-col gap-4">
          {lines.map((line, i) => (
            <div key={i} className="flex gap-4">
              {line.map((row) => (
                <Project key={row.id} row={row} tick={tick} />
              ))}
              {Array.from({ length: 3 - line.length }, (_, k) => (
                <div key={`gap${k}`} className="flex-1" />
              ))}
            </div>
          ))}
        </div>
      </div>
    </Shell>
  );
}
