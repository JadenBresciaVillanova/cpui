<!-- shadcn-svelte's data table (createSvelteTable + FlexRender from its registry, TanStack Table
     core, the Table components), virtualized with TanStack Virtual so large row counts render. -->
<script>
  import { flushSync, onMount } from 'svelte';
  import { getCoreRowModel, getSortedRowModel } from '@tanstack/table-core';
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import { createSvelteTable, FlexRender, renderComponent } from '$lib/components/ui/data-table/index.js';
  import * as Table from '$lib/components/ui/table/index.js';
  import Shell from './Shell.svelte';
  import StatusBadge from './StatusBadge.svelte';
  import AmountCell from './AmountCell.svelte';
  import { overscan } from './common.js';

  let { data } = $props();

  const columns = [
    { accessorKey: 'id', header: 'ID', size: 80 },
    { accessorKey: 'name', header: 'Name', size: 180 },
    { accessorKey: 'email', header: 'Email' },
    { accessorKey: 'status', header: 'Status', size: 110, cell: ({ row }) => renderComponent(StatusBadge, { row: row.original }) },
    { accessorKey: 'amount', header: 'Amount', size: 120, cell: ({ row }) => renderComponent(AmountCell, { amount: row.original.amount }) },
  ];
  const arrows = { asc: ' ▲', desc: ' ▼' };

  let sorting = $state([]);
  const table = createSvelteTable({
    get data() {
      return data;
    },
    columns,
    state: {
      get sorting() {
        return sorting;
      },
    },
    onSortingChange: (updater) => {
      sorting = typeof updater === 'function' ? updater(sorting) : updater;
    },
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });
  const rows = $derived(table.getRowModel().rows);

  let parent = $state(null);
  const virtualizer = createVirtualizer({
    count: data.length,
    getScrollElement: () => parent,
    estimateSize: () => 32,
    overscan: overscan(),
  });
  const items = $derived($virtualizer.getVirtualItems());
  const top = $derived(items.length ? items[0].start : 0);
  const bottom = $derived(items.length ? $virtualizer.getTotalSize() - items[items.length - 1].end : 0);

  // The benchmark's sort: Amount ascending, then descending, as in the CPUI scene.
  onMount(() => {
    __bench.onAction = (name) => {
      if (name !== 'sort') return;
      sorting = [{ id: 'amount', desc: sorting[0]?.id === 'amount' && !sorting[0].desc }];
      flushSync();
      __bench.applied('sort');
    };
  });
  $effect(() => {
    if (items.length) __bench.ready();
  });
</script>

<Shell title="Data table" detail="{data.length} rows">
  <div bind:this={parent} class="min-h-0 flex-1 overflow-auto">
    <Table.Root class="table-fixed">
      <colgroup>
        {#each columns as column (column.accessorKey)}
          <col style:width={column.size ? `${column.size}px` : undefined} />
        {/each}
      </colgroup>
      <Table.Header class="bg-background sticky top-0 z-10">
        {#each table.getHeaderGroups() as group (group.id)}
          <Table.Row>
            {#each group.headers as header (header.id)}
              <Table.Head
                class="cursor-pointer select-none {header.column.id === 'amount' ? 'text-right' : ''}"
                onclick={header.column.getToggleSortingHandler()}
              >
                <FlexRender content={header.column.columnDef.header} context={header.getContext()} />{arrows[header.column.getIsSorted()] ?? ''}
              </Table.Head>
            {/each}
          </Table.Row>
        {/each}
      </Table.Header>
      <Table.Body>
        {#if top > 0}<tr style="height: {top}px"></tr>{/if}
        {#each items as item (rows[item.index].id)}
          {@const row = rows[item.index]}
          <Table.Row class="h-8">
            {#each row.getVisibleCells() as cell (cell.id)}
              <Table.Cell class="truncate py-0">
                <FlexRender content={cell.column.columnDef.cell} context={cell.getContext()} />
              </Table.Cell>
            {/each}
          </Table.Row>
        {/each}
        {#if bottom > 0}<tr style="height: {bottom}px"></tr>{/if}
      </Table.Body>
    </Table.Root>
  </div>
</Shell>
