<script lang="ts">
  import "../app.css";

  import { onMount, type Snippet } from "svelte";
  import { app } from "#lib/app.svelte.ts";
  import { commands } from "#lib/bindings.ts";
  import Card from "#lib/components/Card.svelte";
  import EventEditor from "#lib/components/EventEditor.svelte";
  import RecoveryCode from "#lib/components/RecoveryCode.svelte";
  import Sidebar from "#lib/components/Sidebar.svelte";
  import TaskEditor from "#lib/components/TaskEditor.svelte";
  import Toast from "#lib/components/Toast.svelte";
  import Unlock from "#lib/components/Unlock.svelte";
  import Welcome from "#lib/components/Welcome.svelte";

  let { children }: { children: Snippet } = $props();

  // On narrow windows the sidebar is a drawer opened from the top bar.
  let drawerOpen = $state(false);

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

  onMount(() => {
    window.addEventListener("error", (event) => report(event.error ?? event.message));
    window.addEventListener("unhandledrejection", (event) => report(event.reason));
    void app.load();
    const timer = setInterval(refresh, REFRESH_MS);
    window.addEventListener("focus", refresh);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", refresh);
    };
  });
</script>

{#if app.fatal}
  <Card title="Daybook can't start">
    <p class="error" role="alert">{app.fatal}</p>
    <p class="hint">Your data has not been changed.</p>
  </Card>
{:else if app.status === null}
  <!-- Waiting for the first status; normally a few milliseconds. -->
  <div class="splash" aria-busy="true"></div>
{:else if app.status.state === "firstRun"}
  <Welcome needsPassphrase={app.status.needsPassphrase} />
{:else if app.status.state === "locked"}
  <Unlock unlock={app.status.unlock} needsPassphrase={app.status.needsPassphrase} />
{:else if app.recoveryCode !== null}
  <RecoveryCode code={app.recoveryCode} />
{:else}
  <div class="shell" class:drawer-open={drawerOpen}>
    <header class="topbar">
      <button
        class="button"
        type="button"
        aria-expanded={drawerOpen}
        aria-controls="sidebar"
        onclick={() => (drawerOpen = !drawerOpen)}
      >
        Menu
      </button>
      <span>Daybook</span>
    </header>

    <div class="sidebar" id="sidebar">
      <Sidebar onnavigate={() => (drawerOpen = false)} />
    </div>
    <button
      class="scrim"
      type="button"
      aria-label="Close menu"
      tabindex="-1"
      onclick={() => (drawerOpen = false)}
    ></button>

    <main class="content">
      {@render children()}
    </main>
  </div>
  <EventEditor />
  <TaskEditor />
  <Toast />
{/if}

<style>
  .splash {
    height: 100%;
  }

  .shell {
    height: 100%;
    display: grid;
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
  }

  .topbar,
  .scrim {
    display: none;
  }

  .sidebar {
    min-height: 0;
  }

  .content {
    min-height: 0;
    overflow-y: auto;
    padding: 1.5rem 2rem;
  }

  @media (max-width: 45rem) {
    .shell {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
    }

    .topbar {
      display: flex;
      align-items: center;
      gap: 0.75rem;
      padding: 0.5rem 0.75rem;
      border-bottom: 1px solid var(--border);
      font-weight: 650;
    }

    .sidebar {
      position: fixed;
      inset: 0 auto 0 0;
      z-index: 2;
      width: min(var(--sidebar-width), 85vw);
      transform: translateX(-100%);
      visibility: hidden;
      transition:
        transform 0.18s ease,
        visibility 0.18s;
    }

    .drawer-open .sidebar {
      transform: none;
      visibility: visible;
    }

    .drawer-open .scrim {
      display: block;
      position: fixed;
      inset: 0;
      z-index: 1;
      border: 0;
      background: rgb(0 0 0 / 0.35);
    }

    .content {
      padding: 1rem;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .sidebar {
      transition: none;
    }
  }
</style>
