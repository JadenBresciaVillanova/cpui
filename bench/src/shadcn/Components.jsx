// One of each shadcn/ui component the scenes use, in the order and with the labels of the CPUI
// components scene (bench/cpui/src/lib.rs, `Bench::components`).

import { useEffect, useState } from 'react';
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Input,
  Progress,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui';
import { STATUS, money } from '../data.js';
import { Shell, statusVariant } from './shell.jsx';

function Section({ label, children }) {
  return (
    <div className="flex items-center gap-4">
      <span className="text-muted-foreground w-[120px] shrink-0 text-sm">{label}</span>
      <div className="flex flex-1 flex-wrap items-center gap-3">{children}</div>
    </div>
  );
}

export default function ComponentsScene({ data: rows }) {
  const [on, setOn] = useState(true);
  const [off, setOff] = useState(false);
  const [email, setEmail] = useState('');
  const [name, setName] = useState('Ada Lovelace');
  const [cardOn, setCardOn] = useState(rows[0].enabled);
  useEffect(() => {
    __bench.ready();
  }, []);
  const r = rows[0];

  return (
    <Shell title="Components" detail="shadcn/ui components">
      <div className="flex min-h-0 flex-1 flex-col gap-6 overflow-auto px-4 py-2">
        <Section label="Button">
          <Button>Primary</Button>
          <Button variant="secondary">Secondary</Button>
          <Button variant="outline">Outline</Button>
          <Button variant="ghost">Ghost</Button>
          <Button variant="destructive">Danger</Button>
          <Button size="sm">Small</Button>
        </Section>
        <Section label="Badge">
          {STATUS.map((s, i) => (
            <Badge key={s} variant={statusVariant[i]}>
              {s}
            </Badge>
          ))}
        </Section>
        <Section label="Switch">
          <label className="flex items-center gap-2 text-sm">
            <Switch checked={on} onCheckedChange={setOn} /> Enabled
          </label>
          <label className="flex items-center gap-2 text-sm">
            <Switch checked={off} onCheckedChange={setOff} /> Disabled
          </label>
        </Section>
        <Section label="Progress">
          {[25, 60, 90].map((v) => (
            <Progress key={v} value={v} className="w-40" />
          ))}
        </Section>
        <Section label="Input">
          <Input className="w-60" placeholder="Email" value={email} onChange={(e) => setEmail(e.target.value)} />
          <Input className="w-60" value={name} onChange={(e) => setName(e.target.value)} />
        </Section>
        <Section label="Card">
          <Card className="w-[400px] gap-3 py-4">
            <CardHeader className="gap-1.5 px-4">
              <div className="flex items-center gap-2">
                <CardTitle className="text-lg">Project {r.id}</CardTitle>
                <Badge className="ml-auto" variant={statusVariant[r.statusIndex]}>
                  {r.status}
                </Badge>
              </div>
              <CardDescription className="truncate">
                {r.name} · {r.email}
              </CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-3 px-4">
              <Progress value={r.progress} />
              <div className="flex items-center gap-2">
                <Switch checked={cardOn} onCheckedChange={setCardOn} />
                <span className="text-sm">Enabled</span>
                <Button size="sm" className="ml-auto">
                  Open
                </Button>
              </div>
            </CardContent>
          </Card>
        </Section>
        <Section label="Table">
          <div className="w-[720px] rounded-md border">
            <Table className="table-fixed">
              <colgroup>
                <col style={{ width: 60 }} />
                <col style={{ width: 140 }} />
                <col />
                <col style={{ width: 100 }} />
                <col style={{ width: 100 }} />
              </colgroup>
              <TableHeader>
                <TableRow>
                  <TableHead>ID</TableHead>
                  <TableHead>Name</TableHead>
                  <TableHead>Email</TableHead>
                  <TableHead>Status</TableHead>
                  <TableHead className="text-right">Amount</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {rows.map((row) => (
                  <TableRow key={row.id} className="h-8">
                    <TableCell className="py-0">{row.id}</TableCell>
                    <TableCell className="truncate py-0">{row.name}</TableCell>
                    <TableCell className="truncate py-0">{row.email}</TableCell>
                    <TableCell className="py-0">
                      <Badge variant={statusVariant[row.statusIndex]}>{row.status}</Badge>
                    </TableCell>
                    <TableCell className="py-0 text-right">{money(row.amount)}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        </Section>
      </div>
    </Shell>
  );
}
