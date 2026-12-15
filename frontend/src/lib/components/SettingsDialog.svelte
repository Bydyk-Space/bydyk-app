<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import type { Theme } from "#lib/bindings.ts";
  import { systemZone } from "#lib/dates.ts";
  import ZoneField from "./ZoneField.svelte";

  // App settings. Open it by setting `open`.
  let { open = $bindable(false) }: { open: boolean } = $props();

  const themes: { value: Theme; label: string }[] = [
    { value: "system", label: "Auto" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];

  let dialog = $state<HTMLDialogElement>();
  let zone = $state("");
  let zoneProblem = $state<string | null>(null);

  $effect(() => {
    if (open && dialog && !dialog.open) {
      zone = app.settings.defaultZone ?? "";
      dialog.showModal();
    }
    if (!open && dialog?.open) dialog.close();
  });

  /** Saves the default zone; "" clears it. */
  function saveZone(value: string) {
    zone = value;
    app.setDefaultZone(value === "" ? null : value).catch((error) => app.fail(error));
  }

  // Closing with a valid zone typed but not yet committed still saves it.
  function done() {
    const saved = app.settings.defaultZone ?? "";
    if (zoneProblem === null && zone !== saved) saveZone(zone);
    open = false;
  }

  function chooseTheme(theme: Theme) {
    app.setTheme(theme).catch((error) => app.fail(error));
  }
</script>

<dialog bind:this={dialog} onclose={() => (open = false)} aria-labelledby="settings-title">
  <h2 id="settings-title">Settings</h2>

  <fieldset>
    <legend>Theme</legend>
    <div class="segments">
      {#each themes as theme (theme.value)}
        <label class:selected={app.settings.theme === theme.value}>
          <input
            class="visually-hidden"
            type="radio"
            name="theme"
            value={theme.value}
            checked={app.settings.theme === theme.value}
            onchange={() => chooseTheme(theme.value)}
          />
          {theme.label}
        </label>
      {/each}
    </div>
    <p class="hint">Auto follows your system's light or dark setting.</p>
  </fieldset>

  <fieldset>
    <legend>Default time zone</legend>
    <ZoneField
      bind:value={zone}
      bind:problem={zoneProblem}
      label="Zone for new task times"
      placeholder="None: times follow me"
      onchange={saveZone}
    />
    <p class="hint" aria-live="polite">
      {#if zoneProblem}
        {zoneProblem}
      {:else if zone}
        When you give a task a time, it starts pinned to {zone}. You can change or clear the zone on
        each task.
      {:else}
        With no default, a task's time means that time wherever you are.
      {/if}
    </p>
    <div class="presets">
      <button class="button" type="button" onclick={() => saveZone(systemZone)}>
        Use {systemZone}
      </button>
      {#if zone}
        <button class="button plain" type="button" onclick={() => saveZone("")}>None</button>
      {/if}
    </div>
  </fieldset>

  <div class="actions">
    <button class="button primary" type="button" onclick={done}>Done</button>
  </div>
</dialog>

<style>
  h2 {
    font-size: 1.0625rem;
  }

  fieldset {
    margin: 1rem 0;
    padding: 0;
    border: 0;
    display: grid;
    gap: 0.5rem;
  }

  legend {
    padding: 0;
    margin-bottom: 0.375rem;
    font-weight: 550;
  }

  .segments {
    padding: 0.1875rem;
    border: 1px solid var(--border);
    border-radius: var(--radius-small);
    background: var(--sunken);
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 0.125rem;
  }

  label {
    padding: 0.375rem 0;
    border-radius: 3px;
    text-align: center;
    color: var(--text-muted);
    cursor: pointer;
  }

  label.selected {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
  }

  label:has(:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
