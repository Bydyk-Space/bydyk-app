<script lang="ts">
  import { app, describeError } from "#lib/app.svelte.ts";
  import Card from "./Card.svelte";
  import PassphraseFields from "./PassphraseFields.svelte";

  let { needsPassphrase }: { needsPassphrase: boolean } = $props();

  let passphrase = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  let ready = $derived(!needsPassphrase || passphrase !== null);

  async function setUp(event: SubmitEvent) {
    event.preventDefault();
    if (!ready || busy) return;
    busy = true;
    error = null;
    try {
      await app.createVault(needsPassphrase ? passphrase : null);
    } catch (e) {
      error = describeError(e);
    } finally {
      busy = false;
    }
  }
</script>

<Card title="Welcome to Daybook">
  <form onsubmit={setUp}>
    <p>
      Daybook keeps everything in an encrypted file on this computer. Setting up creates the
      encryption key
      {#if needsPassphrase}
        and protects it with a passphrase you choose.
      {:else}
        and stores it in your system keychain, so you won't be asked for a password.
      {/if}
    </p>
    <p class="hint">
      Next you'll get a recovery code. It is the only way back to your data if the key is lost.
    </p>

    {#if needsPassphrase}
      <p class="hint">
        No system keychain was found on this computer, so the key is protected with a passphrase
        instead.
      </p>
      <PassphraseFields bind:value={passphrase} label="Passphrase" />
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    <div class="actions">
      <button class="button primary" type="submit" disabled={!ready || busy}>
        {busy ? "Setting up…" : "Set up Daybook"}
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
  }
</style>
