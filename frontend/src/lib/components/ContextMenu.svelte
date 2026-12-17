<script lang="ts">
  import { menu } from "#lib/menu.svelte.ts";
  import * as DropdownMenu from "./ui/dropdown-menu/index.ts";

  // Draws the right-click menu at the point it was asked for. Kept on screen
  // with its last items while it fades out.
  let shown = $state(menu.open);
  $effect(() => {
    if (menu.open) shown = menu.open;
  });

  let anchor = $derived({
    getBoundingClientRect: () => new DOMRect(shown?.x ?? 0, shown?.y ?? 0, 0, 0),
  });
</script>

<DropdownMenu.Root
  open={menu.open !== null}
  onOpenChange={(open) => {
    if (!open) menu.open = null;
  }}
>
  <!-- The menu itself holds the focus while open; it must not show a focus
       outline for that, only the item under the pointer or the arrow keys. -->
  <DropdownMenu.Content class="w-auto min-w-40 outline-hidden" customAnchor={anchor} sideOffset={2}>
    {#each shown?.items ?? [] as item (item.label)}
      {#if item.separated}
        <DropdownMenu.Separator />
      {/if}
      <DropdownMenu.Item
        class="cursor-pointer"
        variant={item.destructive ? "destructive" : "default"}
        onSelect={item.run}
      >
        {item.label}
      </DropdownMenu.Item>
    {/each}
  </DropdownMenu.Content>
</DropdownMenu.Root>
