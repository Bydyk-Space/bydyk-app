<script lang="ts">
  import type { Icon } from "#lib/bindings.ts";
  import { glyphOf } from "#lib/icons.ts";

  // A space's icon. Decoration only: the space is named beside it.
  let { icon, class: extra = "" }: { icon: Icon; class?: string } = $props();

  let Glyph = $derived(glyphOf(icon));
</script>

<Glyph class={["size-4 shrink-0", extra]} aria-hidden="true" />
