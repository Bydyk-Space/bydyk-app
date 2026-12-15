<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import { ANYWHERE_ON_EARTH, systemZone } from "#lib/dates.ts";
  import { Button } from "./ui/button/index.ts";
  import ZoneField from "./ZoneField.svelte";

  // The time zone a time is pinned to, with the usual choices one click away.
  // Empty means the time follows the user.
  let {
    value = $bindable(""),
    pinned,
  }: {
    value: string;
    /** What to say once a zone is chosen, such as "Due at 23:59 in Etc/GMT+12". */
    pinned: string;
  } = $props();

  let defaultZone = $derived(app.settings.defaultZone ?? "");
</script>

<ZoneField bind:value label="Time zone" placeholder={`Wherever I am (now ${systemZone})`} />
<p class="hint" aria-live="polite">
  {#if value}
    {pinned}; shown in your local time.
  {:else}
    Leave empty for a time that follows you. Set a zone for a time fixed somewhere else.
  {/if}
</p>
<div class="flex flex-wrap items-center gap-2">
  {#if defaultZone && defaultZone !== systemZone}
    <Button variant="outline" size="sm" onclick={() => (value = defaultZone)}>
      {defaultZone}
    </Button>
  {/if}
  <Button variant="outline" size="sm" onclick={() => (value = systemZone)}>
    {systemZone}
  </Button>
  <Button variant="outline" size="sm" onclick={() => (value = ANYWHERE_ON_EARTH)}>
    Anywhere on Earth
  </Button>
  {#if value}
    <Button variant="link" size="sm" onclick={() => (value = "")}>Clear</Button>
  {/if}
</div>
