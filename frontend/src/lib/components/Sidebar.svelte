<script lang="ts">
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { setSpaceVisible } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import { tone } from "#lib/spaces.ts";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import SpaceDialog from "./SpaceDialog.svelte";
  import SettingsDialog from "./SettingsDialog.svelte";
  import { Button } from "./ui/button/index.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";

  let { onnavigate }: { onnavigate?: () => void } = $props();

  let addingSpace = $state(false);
  let showingSettings = $state(false);

  const current = (path: string) => (page.url.pathname === path ? "page" : undefined);

  const link =
    "hover:bg-sidebar-accent aria-[current=page]:bg-sidebar-accent flex items-center gap-2 rounded-md px-2 py-1.5 aria-[current=page]:font-medium";
</script>

<nav
  class="bg-sidebar text-sidebar-foreground flex h-full flex-col gap-1 overflow-y-auto border-r p-3 select-none"
  aria-label="Main"
>
  <!-- The calendar is home and has no menu entry of its own: the name leads
       back to it. Settings appear beside it when the row is pointed at or
       reached by keyboard, and always where there is no pointer to hover with. -->
  <div class="group/home mb-2 flex items-center gap-1">
    <a
      class="hover:bg-sidebar-accent min-w-0 flex-1 rounded-md px-2 py-1 text-base font-semibold"
      href={resolve("/")}
      aria-current={current(resolve("/"))}
      title="Calendar"
      onclick={onnavigate}
    >
      Daybook
    </a>
    <Button
      class="text-muted-foreground opacity-0 group-focus-within/home:opacity-100 group-hover/home:opacity-100 [@media(hover:none)]:opacity-100"
      variant="ghost"
      size="icon-sm"
      aria-label="Settings"
      title="Settings"
      onclick={() => (showingSettings = true)}
    >
      <SettingsIcon />
    </Button>
  </div>

  <div class="flex items-center justify-between pr-0.5 pl-2">
    <h2 class="text-muted-foreground text-xs font-medium">Spaces</h2>
    <Button
      variant="ghost"
      size="icon-xs"
      aria-label="Add space"
      title="Add space"
      onclick={() => (addingSpace = true)}
    >
      <PlusIcon />
    </Button>
  </div>
  <ul class="grid gap-px">
    {#each app.spaces as space (space.id)}
      {@const href = resolve("/space/[id]", { id: space.id })}
      <li class="group/space flex items-center gap-1 pl-1.5">
        <!-- The switch and the space's color in one: a dot filled with the
             color while the space is shown, a hollow grey ring while it is
             switched off. Still a checkbox to the keyboard and screen readers. -->
        <Checkbox
          class="mx-0.5 size-3 rounded-full border-[1.5px] shadow-none [&_svg]:hidden"
          style={space.visible
            ? `background-color: ${tone(space.color)}; border-color: ${tone(space.color)}`
            : "background-color: transparent; border-color: var(--space-off)"}
          checked={space.visible}
          onCheckedChange={(visible) => setSpaceVisible(space.id, visible)}
          aria-label={`Show ${space.name} in the calendar`}
          title="Show in the calendar"
        />
        <a
          class={[link, "min-w-0 flex-1"]}
          {href}
          aria-current={current(href)}
          onclick={onnavigate}
        >
          <span class="min-w-0 flex-1 truncate">{space.name}</span>
          {#if space.openTasks > 0}
            <span
              class="text-muted-foreground text-xs tabular-nums"
              aria-label={`${space.openTasks} open tasks`}
            >
              {space.openTasks}
            </span>
          {/if}
        </a>
        <!-- Takes no room until the row is pointed at or reached by keyboard. -->
        <Button
          class="text-muted-foreground w-0 overflow-hidden opacity-0 group-focus-within/space:w-6 group-focus-within/space:opacity-100 group-hover/space:w-6 group-hover/space:opacity-100"
          variant="ghost"
          size="icon-xs"
          aria-label={`Edit ${space.name}`}
          title="Space settings"
          onclick={() => (app.spaceSettings = space.id)}
        >
          <PencilIcon />
        </Button>
      </li>
    {/each}
  </ul>

  <a
    class={[link, "mt-auto"]}
    href={resolve("/trash")}
    aria-current={current(resolve("/trash"))}
    onclick={onnavigate}
  >
    <Trash2Icon class="text-muted-foreground size-4" aria-hidden="true" />
    Trash
  </a>
</nav>

<SpaceDialog bind:open={addingSpace} oncreated={onnavigate} />
<SettingsDialog bind:open={showingSettings} />
