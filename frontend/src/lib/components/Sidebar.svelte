<script lang="ts">
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { setScopeVisible } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import ScopeDialog from "./ScopeDialog.svelte";
  import SettingsDialog from "./SettingsDialog.svelte";
  import { Button } from "./ui/button/index.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";

  let { onnavigate }: { onnavigate?: () => void } = $props();

  let addingScope = $state(false);
  let showingSettings = $state(false);

  const current = (path: string) => (page.url.pathname === path ? "page" : undefined);

  const link =
    "hover:bg-sidebar-accent aria-[current=page]:bg-sidebar-accent flex items-center gap-2 rounded-md px-2 py-1.5 aria-[current=page]:font-medium";
</script>

<nav
  class="bg-sidebar text-sidebar-foreground flex h-full flex-col gap-1 overflow-y-auto border-r p-3 select-none"
  aria-label="Main"
>
  <!-- The calendar is home and has no menu entry of its own: the name leads back to it. -->
  <a
    class="hover:bg-sidebar-accent mb-2 rounded-md px-2 py-1 text-base font-semibold"
    href={resolve("/")}
    aria-current={current(resolve("/"))}
    title="Calendar"
    onclick={onnavigate}
  >
    Daybook
  </a>

  <div class="flex items-center justify-between pr-0.5 pl-2">
    <h2 class="text-muted-foreground text-xs font-medium">Scopes</h2>
    <Button
      variant="ghost"
      size="icon-xs"
      aria-label="Add scope"
      title="Add scope"
      onclick={() => (addingScope = true)}
    >
      <PlusIcon />
    </Button>
  </div>
  <ul class="grid gap-px">
    {#each app.scopes as scope (scope.id)}
      {@const href = resolve("/scope/[id]", { id: scope.id })}
      <li class="flex items-center gap-1 pl-1.5">
        <Checkbox
          checked={scope.visible}
          onCheckedChange={(visible) => setScopeVisible(scope.id, visible)}
          aria-label={`Show ${scope.name} in the calendar`}
          title="Show in the calendar"
        />
        <a
          class={[link, "min-w-0 flex-1"]}
          {href}
          aria-current={current(href)}
          onclick={onnavigate}
        >
          <span class="min-w-0 flex-1 truncate">{scope.name}</span>
          {#if scope.openTasks > 0}
            <span
              class="text-muted-foreground text-xs tabular-nums"
              aria-label={`${scope.openTasks} open tasks`}
            >
              {scope.openTasks}
            </span>
          {/if}
        </a>
      </li>
    {/each}
  </ul>

  <div class="mt-auto flex items-center gap-1 pt-4">
    <a
      class={[link, "flex-1"]}
      href={resolve("/trash")}
      aria-current={current(resolve("/trash"))}
      onclick={onnavigate}
    >
      Trash
    </a>
    <Button
      variant="ghost"
      size="icon-sm"
      aria-label="Settings"
      title="Settings"
      onclick={() => (showingSettings = true)}
    >
      <SettingsIcon />
    </Button>
  </div>
</nav>

<ScopeDialog bind:open={addingScope} oncreated={onnavigate} />
<SettingsDialog bind:open={showingSettings} />
