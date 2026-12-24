<script lang="ts">
  // Tells about a new version once one has been found, at the foot of the
  // sidebar where it is seen without getting in the way.
  import { app } from "#lib/app.svelte.ts";
  import { Button } from "./ui/button/index.ts";

  function update() {
    app.installUpdate().catch((error) => app.fail(error));
  }
</script>

{#if app.update?.available}
  <div class="bg-sidebar-accent mt-auto grid gap-2 rounded-md p-3 text-sm" role="status">
    <p>
      <span class="font-medium">Bydyk {app.update.available}</span> is available. You have
      {app.update.current}.
    </p>
    {#if app.update.error}
      <p class="error-note">{app.update.error}</p>
    {/if}
    <Button size="sm" disabled={app.updating} onclick={update}>
      {app.updating ? "Updating…" : "Update and restart"}
    </Button>
  </div>
{/if}
