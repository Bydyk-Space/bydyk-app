<script lang="ts">
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { moveSpace, setSpaceVisible } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import { events, type Space } from "#lib/bindings.ts";
  import { drag } from "#lib/drag.svelte.ts";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import SpaceDialog from "./SpaceDialog.svelte";
  import SpaceIcon from "./SpaceIcon.svelte";
  import SettingsDialog from "./SettingsDialog.svelte";
  import UpdateNotice from "./UpdateNotice.svelte";
  import { Button } from "./ui/button/index.ts";

  let { onnavigate }: { onnavigate?: () => void } = $props();

  let addingSpace = $state(false);
  let showingSettings = $state(false);
  let settingsTab = $state("general");

  // "Check for Updates…" in the macOS app menu opens Settings on its Updates
  // tab and looks for a new version at once.
  $effect(() => {
    const listening = events.showUpdates.listen(() => {
      settingsTab = "updates";
      showingSettings = true;
      app.checkForUpdate().catch((error) => app.fail(error));
    });
    return () => {
      listening.then((stop) => stop()).catch((error) => app.fail(error));
    };
  });

  // Spaces are put in order by dragging them. Home stays first and does
  // not move; the space settings have buttons for the same thing by keyboard.
  let movable = $derived(app.spaces.filter((space) => !space.isHome));

  /** The space a dragged one would land just above, or "end" for after the last. */
  let landing = $state<string | null>(null);

  function dragStart(event: DragEvent, space: Space) {
    drag.spaceId = space.id;
    event.dataTransfer?.setData("text/plain", space.name);
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
  }

  function dragEnd() {
    drag.spaceId = null;
    landing = null;
  }

  /** The upper half of a row means above it, the lower half below it. */
  function dragOver(event: DragEvent, space: Space) {
    if (drag.spaceId === null) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
    const row = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const above = !space.isHome && event.clientY < row.top + row.height / 2;
    const place = movable.findIndex((candidate) => candidate.id === space.id);
    const target = above ? space : movable[place + 1];
    landing = moves(target?.id ?? "end") ? (target?.id ?? "end") : null;
  }

  function dragOverTrash(event: DragEvent) {
    if (drag.spaceId === null) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
    landing = moves("end") ? "end" : null;
  }

  /** Whether landing there would change the order at all. */
  function moves(before: string) {
    const place = movable.findIndex((candidate) => candidate.id === drag.spaceId);
    const next = movable[place + 1]?.id ?? "end";
    return before !== drag.spaceId && before !== next;
  }

  function dragLeave(event: DragEvent) {
    const into = event.relatedTarget as Node | null;
    if (!(into && (event.currentTarget as HTMLElement).contains(into))) landing = null;
  }

  function drop(event: DragEvent) {
    const id = drag.spaceId;
    const before = landing;
    dragEnd();
    if (id === null) return;
    event.preventDefault();
    if (before !== null) void moveSpace(id, before === "end" ? null : before);
  }

  // The calendar with everything in it is where the app rests and has no
  // menu entry. A space or the Trash is a way of looking that is switched on
  // by its entry and off again by the same one.
  const current = (path: string) => (page.url.pathname === path ? "page" : undefined);

  const link =
    "hover:bg-sidebar-accent aria-[current=page]:bg-sidebar-accent flex items-center gap-2 rounded-md px-2 py-1.5 aria-[current=page]:font-medium";
</script>

<nav
  class="bg-sidebar text-sidebar-foreground flex h-full flex-col gap-1 overflow-y-auto border-r p-3 select-none"
  aria-label="Main"
>
  <!-- Adding a space and the settings sit beside the heading, out of the way
       until the row is pointed at or reached by keyboard, and always there
       where there is no pointer to hover with. -->
  <div class="group/head flex items-center gap-0.5 pr-0.5 pl-2">
    <h2 class="text-muted-foreground flex-1 text-xs font-medium">Spaces</h2>
    <Button
      class="text-muted-foreground opacity-0 group-focus-within/head:opacity-100 group-hover/head:opacity-100 [@media(hover:none)]:opacity-100"
      variant="ghost"
      size="icon-xs"
      aria-label="Add space"
      title="Add space"
      onclick={() => (addingSpace = true)}
    >
      <PlusIcon />
    </Button>
    <Button
      class="text-muted-foreground opacity-0 group-focus-within/head:opacity-100 group-hover/head:opacity-100 [@media(hover:none)]:opacity-100"
      variant="ghost"
      size="icon-xs"
      aria-label="Settings"
      title="Settings"
      onclick={() => {
        settingsTab = "general";
        showingSettings = true;
      }}
    >
      <SettingsIcon />
    </Button>
  </div>
  <ul class="grid gap-px" ondragleave={dragLeave} ondrop={drop}>
    {#each app.spaces as space, index (space.id)}
      {const href = $derived(resolve("/space/[id]", { id: space.id }))}
      <li
        class={[
          "group/space relative flex items-center gap-1 pl-1.5",
          drag.spaceId === space.id && "opacity-50",
        ]}
        draggable={!space.isHome}
        ondragstart={(event) => dragStart(event, space)}
        ondragend={dragEnd}
        ondragover={(event) => dragOver(event, space)}
      >
        <!-- The line a dragged space would land on. -->
        {#if landing === space.id}
          <span class="bg-ring pointer-events-none absolute inset-x-1 -top-px h-0.5 rounded-full"
          ></span>
        {:else if landing === "end" && index === app.spaces.length - 1}
          <span class="bg-ring pointer-events-none absolute inset-x-1 -bottom-px h-0.5 rounded-full"
          ></span>
        {/if}
        <!-- The space's icon is also its switch in the calendar's filter:
             drawn in full while the space is shown, faint while it is
             switched off. A switch to the keyboard and screen readers. -->
        <button
          class={[
            "focus-visible:ring-ring/50 flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-md outline-none focus-visible:ring-[3px]",
            space.visible
              ? "text-foreground hover:bg-muted"
              : "text-muted-foreground hover:text-foreground opacity-35 hover:opacity-70",
          ]}
          type="button"
          role="switch"
          aria-checked={space.visible}
          aria-label={`Show ${space.name} in the calendar`}
          title={space.visible
            ? "Shown in the calendar: click to hide"
            : "Hidden from the calendar: click to show"}
          onclick={() => setSpaceVisible(space.id, !space.visible)}
        >
          <SpaceIcon icon={space.icon} />
        </button>
        <a
          class={[link, "min-w-0 flex-1"]}
          href={current(href) ? resolve("/") : resolve("/space/[id]", { id: space.id })}
          draggable="false"
          aria-current={current(href)}
          title={current(href) ? "Show every space" : `Show only ${space.name}`}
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
    <!-- Last in the list and fixed there: a space dragged onto it lands
         after the last space. The bin sits in a box the size of a space's icon switch, so it lines up with them. -->
    <li ondragover={dragOverTrash}>
      <a
        class="hover:bg-sidebar-accent aria-[current=page]:bg-sidebar-accent flex items-center gap-1 rounded-md pl-1.5 aria-[current=page]:font-medium"
        href={current(resolve("/trash")) ? resolve("/") : resolve("/trash")}
        draggable="false"
        aria-current={current(resolve("/trash"))}
        title={current(resolve("/trash")) ? "Back to the calendar" : undefined}
        onclick={onnavigate}
      >
        <span class="flex size-6 shrink-0 items-center justify-center">
          <Trash2Icon class="text-muted-foreground size-4" aria-hidden="true" />
        </span>
        <span class="px-2 py-1.5">Trash</span>
      </a>
    </li>
  </ul>
  <UpdateNotice />
</nav>

<SpaceDialog bind:open={addingSpace} oncreated={onnavigate} />
<SettingsDialog bind:open={showingSettings} startTab={settingsTab} />
