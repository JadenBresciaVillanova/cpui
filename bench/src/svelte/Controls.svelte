<!-- The shadcn-svelte components the components page leaves out, in the order and with the labels
     of the CPUI controls scene (bench/cpui/src/scenes.rs, `Bench::controls`). Nothing animates,
     so that the screenshot is the same each time. -->
<script>
  import { onMount } from 'svelte';
  import InfoIcon from '@lucide/svelte/icons/info';
  import * as Accordion from '$lib/components/ui/accordion/index.js';
  import * as Alert from '$lib/components/ui/alert/index.js';
  import * as Avatar from '$lib/components/ui/avatar/index.js';
  import { Checkbox } from '$lib/components/ui/checkbox/index.js';
  import { Kbd } from '$lib/components/ui/kbd/index.js';
  import * as RadioGroup from '$lib/components/ui/radio-group/index.js';
  import * as Select from '$lib/components/ui/select/index.js';
  import { Separator } from '$lib/components/ui/separator/index.js';
  import { Skeleton } from '$lib/components/ui/skeleton/index.js';
  import { Slider } from '$lib/components/ui/slider/index.js';
  import * as Tabs from '$lib/components/ui/tabs/index.js';
  import { Textarea } from '$lib/components/ui/textarea/index.js';
  import { Toggle } from '$lib/components/ui/toggle/index.js';
  import * as ToggleGroup from '$lib/components/ui/toggle-group/index.js';
  import Shell from './Shell.svelte';

  let terms = $state(true);
  let news = $state(false);
  let density = $state('comfortable');
  let volume = $state(40);
  let tab = $state('account');
  let bold = $state(true);
  let italic = $state(false);
  let align = $state('left');
  let fruit = $state('apple');
  let message = $state('');
  const fruits = [
    { value: 'apple', label: 'Apple' },
    { value: 'banana', label: 'Banana' },
    { value: 'cherry', label: 'Cherry' },
  ];
  onMount(() => __bench.ready());
</script>

{#snippet section(label, content)}
  <div class="flex items-center gap-4">
    <span class="text-muted-foreground w-[120px] shrink-0 text-sm">{label}</span>
    <div class="flex flex-1 flex-wrap items-center gap-3">{@render content()}</div>
  </div>
{/snippet}

{#snippet checkboxes()}
  <label class="flex items-center gap-2 text-sm"><Checkbox bind:checked={terms} /> Accept terms</label>
  <label class="flex items-center gap-2 text-sm"><Checkbox bind:checked={news} /> Subscribe</label>
{/snippet}
{#snippet radios()}
  <RadioGroup.Root bind:value={density} class="flex w-fit items-center gap-3">
    {#each ['Default', 'Comfortable', 'Compact'] as option (option)}
      <label class="flex items-center gap-2 text-sm"><RadioGroup.Item value={option.toLowerCase()} /> {option}</label>
    {/each}
  </RadioGroup.Root>
{/snippet}
{#snippet slider()}
  <Slider type="single" bind:value={volume} max={100} step={1} class="w-60" />
{/snippet}
{#snippet tabs()}
  <Tabs.Root bind:value={tab}>
    <Tabs.List>
      <Tabs.Trigger value="account">Account</Tabs.Trigger>
      <Tabs.Trigger value="password">Password</Tabs.Trigger>
      <Tabs.Trigger value="settings">Settings</Tabs.Trigger>
    </Tabs.List>
  </Tabs.Root>
{/snippet}
{#snippet toggles()}
  <Toggle bind:pressed={bold}>Bold</Toggle>
  <Toggle variant="outline" bind:pressed={italic}>Italic</Toggle>
  <ToggleGroup.Root type="single" variant="outline" bind:value={align}>
    <ToggleGroup.Item value="left">Left</ToggleGroup.Item>
    <ToggleGroup.Item value="center">Center</ToggleGroup.Item>
    <ToggleGroup.Item value="right">Right</ToggleGroup.Item>
  </ToggleGroup.Root>
{/snippet}
{#snippet select()}
  <Select.Root type="single" bind:value={fruit}>
    <Select.Trigger class="w-48">{fruits.find((f) => f.value === fruit)?.label}</Select.Trigger>
    <Select.Content>
      {#each fruits as f (f.value)}<Select.Item value={f.value} label={f.label}>{f.label}</Select.Item>{/each}
    </Select.Content>
  </Select.Root>
{/snippet}
{#snippet textarea()}
  <Textarea class="w-80" placeholder="Type your message here." bind:value={message} />
{/snippet}
{#snippet alert()}
  <Alert.Root class="w-[400px]">
    <InfoIcon />
    <Alert.Title>Heads up!</Alert.Title>
    <Alert.Description>You can add components to your app with the CLI.</Alert.Description>
  </Alert.Root>
{/snippet}
{#snippet avatars()}
  <Avatar.Root size="sm"><Avatar.Fallback>GH</Avatar.Fallback></Avatar.Root>
  <Avatar.Root><Avatar.Fallback>AL</Avatar.Fallback></Avatar.Root>
  <Avatar.Root size="lg"><Avatar.Fallback>KJ</Avatar.Fallback></Avatar.Root>
{/snippet}
{#snippet keys()}
  <Kbd>Ctrl</Kbd>
  <Kbd>Shift</Kbd>
  <Kbd>K</Kbd>
{/snippet}
{#snippet skeleton()}
  <Skeleton class="h-4 w-[250px] animate-none" />
  <Skeleton class="size-8 animate-none rounded-full" />
{/snippet}
{#snippet separator()}
  <div class="w-60"><Separator /></div>
{/snippet}
{#snippet accordion()}
  <Accordion.Root type="single" value="shipping" class="w-[400px]">
    <Accordion.Item value="shipping">
      <Accordion.Trigger>Shipping</Accordion.Trigger>
      <Accordion.Content>Three to five working days.</Accordion.Content>
    </Accordion.Item>
    <Accordion.Item value="returns">
      <Accordion.Trigger>Returns</Accordion.Trigger>
      <Accordion.Content>Within 30 days.</Accordion.Content>
    </Accordion.Item>
  </Accordion.Root>
{/snippet}

<Shell title="Controls" detail="shadcn-svelte components">
  <div class="flex min-h-0 flex-1 flex-col gap-6 overflow-auto px-4 py-2">
    {@render section('Checkbox', checkboxes)}
    {@render section('Radio group', radios)}
    {@render section('Slider', slider)}
    {@render section('Tabs', tabs)}
    {@render section('Toggle', toggles)}
    {@render section('Select', select)}
    {@render section('Textarea', textarea)}
    {@render section('Alert', alert)}
    {@render section('Avatar', avatars)}
    {@render section('Kbd', keys)}
    {@render section('Skeleton', skeleton)}
    {@render section('Separator', separator)}
    {@render section('Accordion', accordion)}
  </div>
</Shell>
