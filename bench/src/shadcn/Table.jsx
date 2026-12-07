// shadcn/ui's data table: TanStack Table with the shadcn Table components, virtualized with
// TanStack Virtual so that large row counts can render at all.

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { flexRender, getCoreRowModel, getSortedRowModel, useReactTable } from '@tanstack/react-table';
import { useVirtualizer } from '@tanstack/react-virtual';
import { Badge, Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui';
import { money } from '../data.js';
import { Shell, overscan, statusVariant } from './shell.jsx';

const columns = [
  { accessorKey: 'id', header: 'ID', size: 80 },
  { accessorKey: 'name', header: 'Name', size: 180 },
  { accessorKey: 'email', header: 'Email' },
  {
    accessorKey: 'status',
    header: 'Status',
    size: 110,
    cell: ({ row }) => <Badge variant={statusVariant[row.original.statusIndex]}>{row.original.status}</Badge>,
  },
  {
    accessorKey: 'amount',
    header: 'Amount',
    size: 120,
    cell: ({ row }) => <div className="text-right">{money(row.original.amount)}</div>,
  },
];

const arrows = { asc: ' ▲', desc: ' ▼' };

export default function TableScene({ data }) {
  const [sorting, setSorting] = useState([]);
  const table = useReactTable({
    data,
    columns,
    state: { sorting },
    onSortingChange: setSorting,
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });
  const rows = table.getRowModel().rows;

  const parent = useRef(null);
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parent.current,
    estimateSize: () => 32,
    overscan: overscan(),
  });
  const items = virtualizer.getVirtualItems();
  const top = items.length ? items[0].start : 0;
  const bottom = items.length ? virtualizer.getTotalSize() - items[items.length - 1].end : 0;

  // The benchmark's sort: Amount ascending, then descending, as in the CPUI scene.
  useEffect(() => {
    __bench.onAction = (name) => {
      if (name !== 'sort') return;
      flushSync(() =>
        setSorting((s) => [{ id: 'amount', desc: s[0]?.id === 'amount' && !s[0].desc }]),
      );
    };
  }, []);
  useLayoutEffect(() => {
    if (sorting.length) __bench.applied('sort');
  }, [sorting]);
  const shown = items.length > 0;
  useEffect(() => {
    if (shown) __bench.ready();
  }, [shown]);

  return (
    <Shell title="Data table" detail={`${data.length} rows`}>
      <div ref={parent} className="min-h-0 flex-1 overflow-auto">
        <Table className="table-fixed">
          {/* The same column widths as the CPUI table: 80, 180, the rest, 110, 120. */}
          <colgroup>
            {columns.map((column) => (
              <col key={column.accessorKey} style={{ width: column.size }} />
            ))}
          </colgroup>
          <TableHeader className="bg-background sticky top-0 z-10">
            {table.getHeaderGroups().map((group) => (
              <TableRow key={group.id}>
                {group.headers.map((header) => (
                  <TableHead
                    key={header.id}
                    className={`cursor-pointer select-none ${header.column.id === 'amount' ? 'text-right' : ''}`}
                    onClick={header.column.getToggleSortingHandler()}
                  >
                    {flexRender(header.column.columnDef.header, header.getContext())}
                    {arrows[header.column.getIsSorted()] ?? null}
                  </TableHead>
                ))}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody>
            {top > 0 && <tr style={{ height: top }} />}
            {items.map((item) => {
              const row = rows[item.index];
              return (
                <TableRow key={row.id} className="h-8">
                  {row.getVisibleCells().map((cell) => (
                    <TableCell key={cell.id} className="truncate py-0">
                      {flexRender(cell.column.columnDef.cell, cell.getContext())}
                    </TableCell>
                  ))}
                </TableRow>
              );
            })}
            {bottom > 0 && <tr style={{ height: bottom }} />}
          </TableBody>
        </Table>
      </div>
    </Shell>
  );
}
