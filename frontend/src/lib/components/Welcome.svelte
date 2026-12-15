<script lang="ts">
  import { app, describeError } from "#lib/app.svelte.ts";
  import PassphraseFields from "./PassphraseFields.svelte";
  import Stage from "./Stage.svelte";
  import { Button } from "./ui/button/index.ts";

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

<Stage title="Welcome to Daybook">
  <form class="grid gap-4" onsubmit={setUp}>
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
      <p class="error-note" role="alert">{error}</p>
    {/if}

    <div class="flex justify-end">
      <Button type="submit" disabled={!ready || busy}>
        {busy ? "Setting up…" : "Set up Daybook"}
      </Button>
    </div>
  </form>
</Stage>
