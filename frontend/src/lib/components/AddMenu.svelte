<script lang="ts">
  import PlusIcon from "@lucide/svelte/icons/plus";
  import { app } from "#lib/app.svelte.ts";
  import { Button } from "./ui/button/index.ts";
  import * as DropdownMenu from "./ui/dropdown-menu/index.ts";

  // A plus button that opens a two-item menu; each item opens the dialog for
  // a new task or a new event on `date`.
  let {
    date,
    label = "Add task or event",
    size = "icon-sm",
    class: className,
  }: {
    /** `YYYY-MM-DD` the new item starts on, if any. */
    date: string | null;
    /** What the button does, for screen readers and the tooltip. */
    label?: string;
    size?: "icon-sm" | "icon-xs";
    class?: string;
  } = $props();
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      <Button {...props} variant="ghost" {size} class={className} aria-label={label} title={label}>
        <PlusIcon />
      </Button>
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Content align="start">
    <DropdownMenu.Item onSelect={() => (app.taskEditor = { mode: "new", scopeId: null, date })}>
      Task
    </DropdownMenu.Item>
    <DropdownMenu.Item onSelect={() => (app.eventEditor = { mode: "new", date })}>
      Event
    </DropdownMenu.Item>
  </DropdownMenu.Content>
</DropdownMenu.Root>
