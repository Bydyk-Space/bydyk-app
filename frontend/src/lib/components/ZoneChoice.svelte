<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import { ANYWHERE_ON_EARTH, systemZone } from "#lib/dates.ts";
  import ZoneField from "./ZoneField.svelte";

  // The time zone a time is pinned to, with the usual choices one click away.
  // Empty means the time follows the user. `problem` is set while what has
  // been typed is not a known zone.
  let {
    value = $bindable(""),
    problem = $bindable(null),
    pinned,
  }: {
    value: string;
    problem?: string | null;
    /** What to say once a zone is chosen, such as "Due at 23:59 in Etc/GMT+12". */
    pinned: string;
  } = $props();

  let defaultZone = $derived(app.settings.defaultZone ?? "");
</script>

<ZoneField
  bind:value
  bind:problem
  label="Time zone"
  placeholder={`Wherever I am (now ${systemZone})`}
/>
<p class="hint" aria-live="polite">
  {#if problem}
    {problem}
  {:else if value}
    {pinned}; shown in your local time.
  {:else}
    Leave empty for a time that follows you. Set a zone for a time fixed somewhere else.
  {/if}
</p>
<div class="presets">
  {#if defaultZone && defaultZone !== systemZone}
    <button class="button" type="button" onclick={() => (value = defaultZone)}>
      {defaultZone}
    </button>
  {/if}
  <button class="button" type="button" onclick={() => (value = systemZone)}>
    {systemZone}
  </button>
  <button class="button" type="button" onclick={() => (value = ANYWHERE_ON_EARTH)}>
    Anywhere on Earth
  </button>
  {#if value}
    <button class="button plain" type="button" onclick={() => (value = "")}>Clear</button>
  {/if}
</div>

<style>
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
</style>
