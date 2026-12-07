<!-- The page frame every scene shares: a 48 px header, as in the CPUI scenes. -->
<script>
  let { title, detail, children } = $props();
</script>

<div class="flex h-full flex-col">
  <header class="flex h-12 shrink-0 items-center gap-3 px-4">
    <h1 class="text-lg font-semibold">{title}</h1>
    <span class="text-muted-foreground text-sm">{detail}</span>
  </header>
  <div class="flex min-h-0 flex-1 flex-col">{@render children()}</div>
</div>
