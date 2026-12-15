<script lang="ts">
  import { app, describeError } from "#lib/app.svelte.ts";
  import Card from "./Card.svelte";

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

<Card title="Save your recovery code">
  <p>
    Write this code down or put it in a password manager. You'll need it if this computer's key is
    ever lost, and once on each new device.
  </p>

  <div class="code" aria-label="Recovery code">
    {#each groups as group, index (index)}
      <span>{group}</span>
    {/each}
  </div>

  <div class="keep">
    <button class="button" type="button" onclick={copy}>
      {copied ? "Copied" : "Copy code"}
    </button>
    <button class="button" type="button" onclick={saveToFile}>Save to file…</button>
  </div>
  <p class="hint" aria-live="polite">
    {#if savedTo}
      Saved to {savedTo}. Anyone with that file can unlock your data, so keep it somewhere private.
    {:else}
      Daybook can't recover this code for you.
    {/if}
  </p>

  <label class="confirm">
    <input type="checkbox" bind:checked={saved} />
    <span>I've saved the recovery code somewhere safe.</span>
  </label>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="actions">
    <button class="button primary" type="button" onclick={finish} disabled={!saved || busy}>
      Continue
    </button>
  </div>
</Card>

<style>
  .code {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(4.25rem, 1fr));
    gap: 0.5rem 0.75rem;
    padding: 1rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--sunken);
    font-family: var(--font-mono);
    font-size: 1.0625rem;
    letter-spacing: 0.08em;
    text-align: center;
    user-select: all;
  }

  .keep {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .hint {
    overflow-wrap: anywhere;
  }

  .confirm {
    display: flex;
    align-items: flex-start;
    gap: 0.625rem;
    cursor: pointer;
  }

  .confirm input {
    width: 1.0625rem;
    height: 1.0625rem;
    margin: 0.2rem 0 0;
    accent-color: var(--accent);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
