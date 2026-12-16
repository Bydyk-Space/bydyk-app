<script lang="ts">
  import PlusIcon from "@lucide/svelte/icons/plus";
  import { app } from "#lib/app.svelte.ts";
  import { Button } from "./ui/button/index.ts";
  import * as DropdownMenu from "./ui/dropdown-menu/index.ts";

  // A plus button that opens a two-item menu; each item opens the dialog for
  // a new task or a new event on `date`, in the space `spaceId` if given.
  let {
    date,
    spaceId = null,
    label = "Add task or event",
    size = "icon-sm",
    class: className,
  }: {
    /** `YYYY-MM-DD` the new item starts on, if any. */
    date: string | null;
    spaceId?: string | null;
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
    <DropdownMenu.Item onSelect={() => (app.taskEditor = { mode: "new", spaceId, date })}>
      Task
    </DropdownMenu.Item>
    <DropdownMenu.Item onSelect={() => (app.eventEditor = { mode: "new", date, spaceId })}>
      Event
    </DropdownMenu.Item>
  </DropdownMenu.Content>
</DropdownMenu.Root>
