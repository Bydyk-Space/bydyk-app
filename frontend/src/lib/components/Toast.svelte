<script lang="ts">
  import { app, type ToastLayer } from "#lib/app.svelte.ts";

  // The message at the bottom of the window, with its Undo button. There is
  // one of these on the page and one inside each editor dialog; only the one
  // on the layer currently in front shows, so Undo can always be clicked.
  let { layer = "page" }: { layer?: ToastLayer } = $props();

  // How long a message stays before it goes away by itself.
  const VISIBLE_MS = 8000;

  let busy = $state(false);
  let showing = $derived(app.toast !== null && app.toastLayer === layer);

  $effect(() => {
    const shown = app.toast;
    if (!shown || !showing) return;
    const timer = setTimeout(() => {
      if (app.toast === shown) app.toast = null;
    }, VISIBLE_MS);
    return () => clearTimeout(timer);
  });

  async function undo() {
    const action = app.toast?.undo;
    if (!action || busy) return;
    busy = true;
    app.toast = null;
    await action();
    busy = false;
  }
</script>

<div class="region" aria-live="polite">
  {#if app.toast && showing}
    <div class="toast" class:error={app.toast.kind === "error"} role="status">
      <span class="message">{app.toast.message}</span>
      {#if app.toast.undo}
        <button class="button" type="button" onclick={undo}>Undo</button>
      {/if}
      <button class="dismiss" type="button" aria-label="Dismiss" onclick={() => (app.toast = null)}>
        ×
      </button>
    </div>
  {/if}
</div>

<style>
  .region {
    position: fixed;
    inset: auto 0 1.25rem 0;
    z-index: 5;
    display: flex;
    justify-content: center;
    padding: 0 1rem;
    pointer-events: none;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    max-width: 34rem;
    padding: 0.5rem 0.5rem 0.5rem 1rem;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.18);
    pointer-events: auto;
  }

  .toast.error {
    border-color: var(--danger);
    color: var(--danger);
  }

  .message {
    overflow-wrap: anywhere;
  }

  .dismiss {
    flex: none;
    width: 1.75rem;
    height: 1.75rem;
    border: 0;
    border-radius: var(--radius-small);
    background: none;
    color: var(--text-muted);
    font-size: 1.125rem;
    line-height: 1;
    cursor: pointer;
  }

  .dismiss:hover {
    background: var(--sunken);
  }
</style>
