<script lang="ts">
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { app } from "#lib/app.svelte.ts";
  import CalendarBoard from "#lib/components/CalendarBoard.svelte";
  import UndatedTasks from "#lib/components/UndatedTasks.svelte";

  // A space's own view: the calendar with only its tasks and events, then
  // its tasks that have no date and so no day to sit on.
  let id = $derived(page.params.id ?? "");
  let space = $derived(app.spaces.find((candidate) => candidate.id === id));
</script>

{#if space}
  {#key space.id}
    <CalendarBoard {space} />
    <UndatedTasks {space} />
  {/key}
{:else}
  <div class="page">
    <h1 class="text-xl font-semibold tracking-tight">This space no longer exists</h1>
    <p><a class="underline underline-offset-4" href={resolve("/")}>Back to the calendar</a></p>
  </div>
{/if}
