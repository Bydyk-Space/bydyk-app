<script lang="ts">
  import { stripe } from "#lib/tags.ts";

  // The small dot that shows the tags something carries: one color for one
  // tag, split in equal parts for several. Decoration only: the tags are
  // named wherever it matters.
  let { tags, class: extra = "" }: { tags: string[]; class?: string } = $props();
</script>

<span
  class={["inline-block size-2 shrink-0 rounded-full", extra]}
  style:background={stripe(tags)}
  aria-hidden="true"
></span>
