<script>
  import { Badge } from '$lib/components/ui/badge/index.js';
  import { statusVariant } from './common.js';
  let { row } = $props();
</script>

<Badge variant={statusVariant[row.statusIndex]}>{row.status}</Badge>
