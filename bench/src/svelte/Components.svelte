<!-- One of each shadcn-svelte component the scenes use, in the order and with the labels of the
     CPUI components scene (bench/cpui/src/scenes.rs, `Bench::components`). -->
<script>
  import { onMount } from 'svelte';
  import { Badge } from '$lib/components/ui/badge/index.js';
  import { Button } from '$lib/components/ui/button/index.js';
  import { Input } from '$lib/components/ui/input/index.js';
  import { Progress } from '$lib/components/ui/progress/index.js';
  import { Switch } from '$lib/components/ui/switch/index.js';
  import * as Table from '$lib/components/ui/table/index.js';
  import { STATUS, money } from '../data.js';
  import Shell from './Shell.svelte';
  import Project from './Project.svelte';
  import StatusBadge from './StatusBadge.svelte';
  import { statusVariant } from './common.js';

  let { data: rows } = $props();
  let on = $state(true);
  let off = $state(false);
  let email = $state('');
  let name = $state('Ada Lovelace');
  onMount(() => __bench.ready());
</script>

{#snippet section(label, content)}
  <div class="flex items-center gap-4">
    <span class="text-muted-foreground w-[120px] shrink-0 text-sm">{label}</span>
    <div class="flex flex-1 flex-wrap items-center gap-3">{@render content()}</div>
  </div>
{/snippet}

{#snippet buttons()}
  <Button>Primary</Button>
  <Button variant="secondary">Secondary</Button>
  <Button variant="outline">Outline</Button>
  <Button variant="ghost">Ghost</Button>
  <Button variant="destructive">Danger</Button>
  <Button size="sm">Small</Button>
{/snippet}
{#snippet badges()}
  {#each STATUS as s, i (s)}<Badge variant={statusVariant[i]}>{s}</Badge>{/each}
{/snippet}
{#snippet switches()}
  <label class="flex items-center gap-2 text-sm"><Switch bind:checked={on} /> Enabled</label>
  <label class="flex items-center gap-2 text-sm"><Switch bind:checked={off} /> Disabled</label>
{/snippet}
{#snippet progress()}
  {#each [25, 60, 90] as v (v)}<Progress value={v} class="w-40" />{/each}
{/snippet}
{#snippet inputs()}
  <Input class="w-60" placeholder="Email" bind:value={email} />
  <Input class="w-60" bind:value={name} />
{/snippet}
{#snippet card()}
  <Project row={rows[0]} class="w-[400px]" />
{/snippet}
{#snippet table()}
  <div class="w-[720px] rounded-md border">
    <Table.Root class="table-fixed">
      <colgroup><col style="width:60px" /><col style="width:140px" /><col /><col style="width:100px" /><col style="width:100px" /></colgroup>
      <Table.Header>
        <Table.Row>
          <Table.Head>ID</Table.Head><Table.Head>Name</Table.Head><Table.Head>Email</Table.Head><Table.Head>Status</Table.Head><Table.Head class="text-right">Amount</Table.Head>
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each rows as row (row.id)}
          <Table.Row class="h-8">
            <Table.Cell class="py-0">{row.id}</Table.Cell>
            <Table.Cell class="truncate py-0">{row.name}</Table.Cell>
            <Table.Cell class="truncate py-0">{row.email}</Table.Cell>
            <Table.Cell class="py-0"><StatusBadge {row} /></Table.Cell>
            <Table.Cell class="py-0 text-right">{money(row.amount)}</Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
  </div>
{/snippet}

<Shell title="Components" detail="shadcn-svelte components">
  <div class="flex min-h-0 flex-1 flex-col gap-6 overflow-auto px-4 py-2">
    {@render section('Button', buttons)}
    {@render section('Badge', badges)}
    {@render section('Switch', switches)}
    {@render section('Progress', progress)}
    {@render section('Input', inputs)}
    {@render section('Card', card)}
    {@render section('Table', table)}
  </div>
</Shell>
