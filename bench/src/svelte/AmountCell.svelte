<script>
  import { money } from '../data.js';
  let { amount } = $props();
</script>

<div class="text-right">{money(amount)}</div>
