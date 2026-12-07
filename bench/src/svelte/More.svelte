<!-- More shadcn-svelte components, in the order and with the labels of the CPUI "more" scene
     (bench/cpui/src/scenes.rs, `Bench::more`). Nothing animates, so that the screenshot is the
     same each time. -->
<script>
  import { onMount } from 'svelte';
  import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
  import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
  import * as Breadcrumb from '$lib/components/ui/breadcrumb/index.js';
  import { Button } from '$lib/components/ui/button/index.js';
  import * as ButtonGroup from '$lib/components/ui/button-group/index.js';
  import * as Item from '$lib/components/ui/item/index.js';
  import * as Pagination from '$lib/components/ui/pagination/index.js';
  import Shell from './Shell.svelte';

  let page = $state(5);
  onMount(() => __bench.ready());
</script>

{#snippet section(label, content)}
  <div class="flex items-center gap-4">
    <span class="text-muted-foreground w-[120px] shrink-0 text-sm">{label}</span>
    <div class="flex flex-1 flex-wrap items-center gap-3">{@render content()}</div>
  </div>
{/snippet}

{#snippet breadcrumb()}
  <Breadcrumb.Root>
    <Breadcrumb.List>
      <Breadcrumb.Item><Breadcrumb.Link href="#/">Home</Breadcrumb.Link></Breadcrumb.Item>
      <Breadcrumb.Separator />
      <Breadcrumb.Item><Breadcrumb.Ellipsis /></Breadcrumb.Item>
      <Breadcrumb.Separator />
      <Breadcrumb.Item><Breadcrumb.Link href="#/">Components</Breadcrumb.Link></Breadcrumb.Item>
      <Breadcrumb.Separator />
      <Breadcrumb.Item><Breadcrumb.Page>Breadcrumb</Breadcrumb.Page></Breadcrumb.Item>
    </Breadcrumb.List>
  </Breadcrumb.Root>
{/snippet}
{#snippet pagination()}
  <!-- Placed at the start, as the other sections' widgets, rather than centered. -->
  <Pagination.Root count={100} perPage={10} bind:page class="mx-0 w-auto justify-start">
    {#snippet children({ pages, currentPage })}
      <Pagination.Content>
        <Pagination.Item><Pagination.PrevButton /></Pagination.Item>
        {#each pages as p (p.key)}
          {#if p.type === 'ellipsis'}
            <Pagination.Item><Pagination.Ellipsis /></Pagination.Item>
          {:else}
            <Pagination.Item>
              <Pagination.Link page={p} isActive={currentPage === p.value}>{p.value}</Pagination.Link>
            </Pagination.Item>
          {/if}
        {/each}
        <Pagination.Item><Pagination.NextButton /></Pagination.Item>
      </Pagination.Content>
    {/snippet}
  </Pagination.Root>
{/snippet}
{#snippet buttonGroups()}
  <ButtonGroup.Root>
    <Button variant="outline">Archive</Button>
    <Button variant="outline">Report</Button>
    <Button variant="outline">Snooze</Button>
  </ButtonGroup.Root>
  <ButtonGroup.Root>
    <Button variant="secondary">Copy</Button>
    <ButtonGroup.Separator />
    <Button variant="secondary">Paste</Button>
  </ButtonGroup.Root>
{/snippet}
{#snippet items()}
  <div class="flex w-[400px] flex-col gap-4">
    <Item.Root variant="outline">
      <Item.Content>
        <Item.Title>Basic Item</Item.Title>
        <Item.Description>A simple item with title and description.</Item.Description>
      </Item.Content>
      <Item.Actions><Button variant="outline" size="sm">Action</Button></Item.Actions>
    </Item.Root>
    <Item.Root variant="outline" size="sm">
      <Item.Media><CircleCheckIcon class="size-4" /></Item.Media>
      <Item.Content><Item.Title>Your profile has been verified.</Item.Title></Item.Content>
      <Item.Actions><ChevronRightIcon class="size-4" /></Item.Actions>
    </Item.Root>
    <Item.Root variant="muted">
      <Item.Content>
        <Item.Title>Muted Item</Item.Title>
        <Item.Description>Half the muted color behind it.</Item.Description>
      </Item.Content>
    </Item.Root>
  </div>
{/snippet}

<Shell title="More" detail="shadcn-svelte components">
  <div class="flex min-h-0 flex-1 flex-col gap-6 overflow-auto px-4 py-2">
    {@render section('Breadcrumb', breadcrumb)}
    {@render section('Pagination', pagination)}
    {@render section('Button group', buttonGroups)}
    {@render section('Item', items)}
  </div>
</Shell>
