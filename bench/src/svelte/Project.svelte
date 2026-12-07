<!-- One project card from shadcn-svelte components. -->
<script>
  import * as Card from '$lib/components/ui/card/index.js';
  import { Badge } from '$lib/components/ui/badge/index.js';
  import { Button } from '$lib/components/ui/button/index.js';
  import { Progress } from '$lib/components/ui/progress/index.js';
  import { Switch } from '$lib/components/ui/switch/index.js';
  import { statusVariant } from './common.js';

  let { row, tick = 0, class: className = 'min-w-0 flex-1' } = $props();
  let on = $state(row.enabled);
</script>

<Card.Root class="{className} gap-3 py-4">
  <Card.Header class="gap-1.5 px-4">
    <div class="flex items-center gap-2">
      <Card.Title class="text-lg">Project {row.id}</Card.Title>
      <Badge class="ml-auto" variant={statusVariant[row.statusIndex]}>{row.status}</Badge>
    </div>
    <Card.Description class="truncate">{row.name} · {row.email}</Card.Description>
  </Card.Header>
  <Card.Content class="flex flex-col gap-3 px-4">
    <Progress value={(row.progress + tick) % 101} />
    <div class="flex items-center gap-2">
      <Switch bind:checked={on} />
      <span class="text-sm">Enabled</span>
      <Button size="sm" class="ml-auto">Open</Button>
    </div>
  </Card.Content>
</Card.Root>
