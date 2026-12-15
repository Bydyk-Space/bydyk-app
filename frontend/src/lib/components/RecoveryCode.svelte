<script lang="ts">
  import { app, describeError } from "#lib/app.svelte.ts";
  import Stage from "./Stage.svelte";
  import { Button } from "./ui/button/index.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";

  let { code }: { code: string } = $props();

  let groups = $derived(code.split("-"));
  let saved = $state(false);
  let copied = $state(false);
  let savedTo = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      error = "Couldn't copy. Select the code and copy it by hand.";
    }
  }

  async function saveToFile() {
    error = null;
    try {
      savedTo = await app.saveRecoveryCode();
    } catch (e) {
      error = describeError(e);
    }
  }

  async function finish() {
    if (!saved || busy) return;
    busy = true;
    error = null;
    try {
      await app.acknowledgeRecoveryCode();
    } catch (e) {
      error = describeError(e);
      busy = false;
    }
  }
</script>

<Stage title="Save your recovery code">
  <p>
    Write this code down or put it in a password manager. You'll need it if this computer's key is
    ever lost, and once on each new device.
  </p>

  <div
    class="bg-muted grid grid-cols-4 gap-x-4 gap-y-2 rounded-lg p-4 text-center font-mono text-base tracking-wider select-all sm:grid-cols-7"
    aria-label="Recovery code"
  >
    {#each groups as group, index (index)}
      <span>{group}</span>
    {/each}
  </div>

  <div class="flex flex-wrap gap-2">
    <Button variant="outline" onclick={copy}>
      {copied ? "Copied" : "Copy code"}
    </Button>
    <Button variant="outline" onclick={saveToFile}>Save to file…</Button>
  </div>
  <p class="hint" aria-live="polite">
    {#if savedTo}
      Saved to {savedTo}. Anyone with that file can unlock your data, so keep it somewhere private.
    {:else}
      Daybook can't recover this code for you.
    {/if}
  </p>

  <label class="flex cursor-pointer items-center gap-2">
    <Checkbox bind:checked={saved} />
    <span>I've saved the recovery code somewhere safe.</span>
  </label>

  {#if error}
    <p class="error-note" role="alert">{error}</p>
  {/if}

  <div class="flex justify-end">
    <Button onclick={finish} disabled={!saved || busy}>Continue</Button>
  </div>
</Stage>
