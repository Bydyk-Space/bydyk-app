<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import type { Theme, WeekStart } from "#lib/bindings.ts";
  import { systemZone } from "#lib/dates.ts";
  import ZoneField from "./ZoneField.svelte";

  // App settings. Open it by setting `open`.
  let { open = $bindable(false) }: { open: boolean } = $props();

  const themes: { value: Theme; label: string }[] = [
    { value: "system", label: "Auto" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];

  const weekStarts: { value: WeekStart; label: string }[] = [
    { value: "monday", label: "Monday" },
    { value: "sunday", label: "Sunday" },
    { value: "saturday", label: "Saturday" },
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

  function chooseWeekStart(weekStart: WeekStart) {
    app.setWeekStart(weekStart).catch((error) => app.fail(error));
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
    <legend>Week starts on</legend>
    <div class="segments">
      {#each weekStarts as day (day.value)}
        <label class:selected={app.settings.weekStart === day.value}>
          <input
            class="visually-hidden"
            type="radio"
            name="week-start"
            value={day.value}
            checked={app.settings.weekStart === day.value}
            onchange={() => chooseWeekStart(day.value)}
          />
          {day.label}
        </label>
      {/each}
    </div>
    <p class="hint">The first column of the calendar.</p>
  </fieldset>

  <fieldset>
    <legend>Default time zone</legend>
    <ZoneField
      bind:value={zone}
      bind:problem={zoneProblem}
      label="Zone for new times"
      placeholder="None: times follow me"
      onchange={saveZone}
    />
    <p class="hint" aria-live="polite">
      {#if zoneProblem}
        {zoneProblem}
      {:else if zone}
        When you give a task or an event a time, it starts pinned to {zone}. You can change or clear
        the zone each time.
      {:else}
        With no default, a time means that time wherever you are.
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
