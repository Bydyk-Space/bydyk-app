<script lang="ts">
  import "../app.css";

  import { onMount, type Snippet } from "svelte";
  import { resolve } from "$app/paths";
  import { app } from "#lib/app.svelte.ts";
  import { commands, events, type Space } from "#lib/bindings.ts";
  import ContextMenu from "#lib/components/ContextMenu.svelte";
  import EventEditor from "#lib/components/EventEditor.svelte";
  import MissedReminders from "#lib/components/MissedReminders.svelte";
  import ExternalEventDialog from "#lib/components/ExternalEventDialog.svelte";
  import RecoveryCode from "#lib/components/RecoveryCode.svelte";
  import Sidebar from "#lib/components/Sidebar.svelte";
  import SpaceDialog from "#lib/components/SpaceDialog.svelte";
  import Stage from "#lib/components/Stage.svelte";
  import TaskEditor from "#lib/components/TaskEditor.svelte";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Toaster } from "#lib/components/ui/sonner/index.ts";
  import Unlock from "#lib/components/Unlock.svelte";
  import Welcome from "#lib/components/Welcome.svelte";
  import { ModeWatcher } from "mode-watcher";

  let { children }: { children: Snippet } = $props();

  // On narrow windows the sidebar is a drawer opened from the top bar.
  let drawerOpen = $state(false);

  // The text size setting; app.css turns it into the size everything is measured in.
  $effect(() => {
    document.documentElement.dataset.textSize = app.settings.textSize;
  });

  // The space whose settings are open, kept while the dialog fades out.
  let settingsSpace = $state<Space | undefined>(undefined);
  $effect(() => {
    const space = app.spaces.find((candidate) => candidate.id === app.spaceSettings);
    if (space) settingsSpace = space;
  });

  // "Today" moves on and deadlines pass while the window sits open.
  const REFRESH_MS = 60_000;

  function refresh() {
    app.refresh().catch((error) => app.fail(error));
  }

  /** Sends an uncaught error to the log file; the webview console is not kept. */
  function report(error: unknown) {
    const text = error instanceof Error ? (error.stack ?? error.message) : String(error);
    commands.reportFrontendError(text).catch(() => {});
  }

  /**
   * Keeps the webview's own right-click menu (Reload, Back and the like) away:
   * tasks and events open Bydyk's menu, and nothing else has one. Text
   * being typed keeps the system menu for cut, copy, paste and spelling.
   */
  function noMenu(event: MouseEvent) {
    const typing = event.target instanceof Element && event.target.closest("input, textarea");
    if (!typing) event.preventDefault();
  }

  onMount(() => {
    window.addEventListener("contextmenu", noMenu);
    window.addEventListener("error", (event) => report(event.error ?? event.message));
    window.addEventListener("unhandledrejection", (event) => report(event.reason));
    void app.load();
    const timer = setInterval(refresh, REFRESH_MS);
    window.addEventListener("focus", refresh);
    // An assistant changed something: show it.
    const listening = events.dataChanged.listen(refresh);
    return () => {
      listening.then((stop) => stop()).catch(report);
      clearInterval(timer);
      window.removeEventListener("contextmenu", noMenu);
      window.removeEventListener("focus", refresh);
    };
  });
</script>

<!-- Keeps the light or dark class on the page in step with the theme setting. -->
<ModeWatcher />

{#if app.fatal}
  <Stage title="Bydyk can't start">
    <p class="error-note" role="alert">{app.fatal}</p>
    <p class="hint">Your data has not been changed.</p>
  </Stage>
{:else if app.status === null}
  <!-- Waiting for the first status; normally a few milliseconds. -->
  <div class="h-full" aria-busy="true"></div>
{:else if app.status.state === "firstRun"}
  <Welcome needsPassphrase={app.status.needsPassphrase} />
{:else if app.status.state === "locked"}
  <Unlock unlock={app.status.unlock} needsPassphrase={app.status.needsPassphrase} />
{:else if app.recoveryCode !== null}
  <RecoveryCode code={app.recoveryCode} />
{:else}
  <div
    class="grid h-full grid-cols-1 grid-rows-[auto_minmax(0,1fr)] md:grid-cols-[15rem_minmax(0,1fr)] md:grid-rows-1"
  >
    <!-- On narrow windows the sidebar is a drawer opened from this bar. -->
    <header class="flex items-center gap-3 border-b px-3 py-2 font-semibold md:hidden">
      <Button
        variant="outline"
        size="sm"
        aria-expanded={drawerOpen}
        aria-controls="sidebar"
        onclick={() => (drawerOpen = !drawerOpen)}
      >
        Menu
      </Button>
      <a href={resolve("/")} title="Calendar">Bydyk</a>
    </header>

    <div
      id="sidebar"
      class={[
        "fixed inset-y-0 left-0 z-40 min-h-0 w-60 max-w-[85vw] transition-transform md:static md:z-auto md:w-auto md:max-w-none md:translate-x-0 motion-reduce:transition-none",
        drawerOpen ? "translate-x-0" : "invisible -translate-x-full md:visible",
      ]}
    >
      <Sidebar onnavigate={() => (drawerOpen = false)} />
    </div>
    {#if drawerOpen}
      <button
        class="fixed inset-0 z-30 bg-black/40 md:hidden"
        type="button"
        aria-label="Close menu"
        tabindex="-1"
        onclick={() => (drawerOpen = false)}
      ></button>
    {/if}

    <main class="min-h-0 overflow-y-auto p-4 md:px-8 md:py-6">
      {@render children()}
    </main>
  </div>
  <EventEditor />
  <ExternalEventDialog />
  {#if settingsSpace}
    <SpaceDialog
      bind:open={
        () => app.spaceSettings !== null,
        (open) => {
          if (!open) app.spaceSettings = null;
        }
      }
      space={settingsSpace}
    />
  {/if}
  <TaskEditor />
  <ContextMenu />
  <MissedReminders />
{/if}

<Toaster position="bottom-center" />
