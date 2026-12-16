<script lang="ts">
  import { spaceTone } from "#lib/spaces.ts";

  // The small dot that says which space something belongs to, in the
  // space's color. Decoration only: the space is named wherever it matters.
  let { spaceId, class: extra = "" }: { spaceId: string; class?: string } = $props();
</script>

<span
  class={["inline-block size-2 shrink-0 rounded-full", extra]}
  style:background-color={spaceTone(spaceId)}
  aria-hidden="true"
></span>
