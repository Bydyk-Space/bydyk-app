<script lang="ts">
  import { app, describeError } from "#lib/app.svelte.ts";
  import type { Unlock } from "#lib/bindings.ts";
  import Card from "./Card.svelte";
  import PassphraseFields from "./PassphraseFields.svelte";

  let { unlock, needsPassphrase }: { unlock: Unlock; needsPassphrase: boolean } = $props();

  // A passphrase user who forgot it can switch to the recovery code.
  let useRecoveryCode = $state(false);
  let mode = $derived<Unlock>(useRecoveryCode ? "recoveryCode" : unlock);

  let passphrase = $state("");
  let code = $state("");
  let newPassphrase = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  let ready = $derived(
    mode === "passphrase"
      ? passphrase.length > 0
      : code.trim().length > 0 && (!needsPassphrase || newPassphrase !== null),
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!ready || busy) return;
    busy = true;
    error = null;
    try {
      if (mode === "passphrase") {
        await app.unlockWithPassphrase(passphrase);
      } else {
        await app.unlockWithRecoveryCode(code, needsPassphrase ? newPassphrase : null);
      }
    } catch (e) {
      error = describeError(e);
    } finally {
      busy = false;
    }
  }

  function switchMode() {
    useRecoveryCode = !useRecoveryCode;
    error = null;
  }
</script>

<Card title={mode === "passphrase" ? "Unlock Daybook" : "Enter your recovery code"}>
  <form onsubmit={submit}>
    {#if mode === "passphrase"}
      <label class="field">
        <span>Passphrase</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input type="password" autocomplete="current-password" bind:value={passphrase} autofocus />
      </label>
    {:else}
      <p>
        {#if unlock === "passphrase"}
          The recovery code unlocks your data and lets you choose a new passphrase.
        {:else}
          Daybook's key isn't in this computer's keychain. Your data is still here; the recovery
          code you saved during setup unlocks it.
        {/if}
      </p>
      <label class="field">
        <span>Recovery code</span>
        <textarea
          rows="3"
          autocomplete="off"
          autocapitalize="characters"
          spellcheck="false"
          bind:value={code}></textarea>
      </label>
      <p class="hint">Dashes, spaces and capitals don't matter.</p>
      {#if needsPassphrase}
        <PassphraseFields bind:value={newPassphrase} label="New passphrase" />
      {/if}
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    <div class="actions">
      {#if unlock === "passphrase"}
        <button class="button plain" type="button" onclick={switchMode}>
          {useRecoveryCode ? "Use passphrase" : "Forgot passphrase?"}
        </button>
      {/if}
      <button class="button primary" type="submit" disabled={!ready || busy}>
        {#if busy}
          Unlocking…
        {:else}
          {mode === "passphrase" ? "Unlock" : "Restore access"}
        {/if}
      </button>
    </div>
  </form>
</Card>

<style>
  form {
    display: grid;
    gap: 1rem;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 0.75rem;
  }

  .actions .plain {
    margin-right: auto;
  }
</style>
