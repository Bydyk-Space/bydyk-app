<script lang="ts">
  import { app, describeError } from "#lib/app.svelte.ts";
  import type { Unlock } from "#lib/bindings.ts";
  import PassphraseFields from "./PassphraseFields.svelte";
  import Stage from "./Stage.svelte";
  import { Button } from "./ui/button/index.ts";
  import { Input } from "./ui/input/index.ts";
  import { Textarea } from "./ui/textarea/index.ts";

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

<Stage title={mode === "passphrase" ? "Unlock Daybook" : "Enter your recovery code"}>
  <form class="grid gap-4" onsubmit={submit}>
    {#if mode === "passphrase"}
      <label class="field">
        <span class="field-label">Passphrase</span>
        <Input type="password" autocomplete="current-password" bind:value={passphrase} autofocus />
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
        <span class="field-label">Recovery code</span>
        <Textarea
          class="font-mono"
          rows={3}
          autocomplete="off"
          autocapitalize="characters"
          spellcheck="false"
          bind:value={code}
        />
      </label>
      <p class="hint">Dashes, spaces and capitals don't matter.</p>
      {#if needsPassphrase}
        <PassphraseFields bind:value={newPassphrase} label="New passphrase" />
      {/if}
    {/if}

    {#if error}
      <p class="error-note" role="alert">{error}</p>
    {/if}

    <div class="flex items-center justify-end gap-2">
      {#if unlock === "passphrase"}
        <Button variant="link" onclick={switchMode}>
          {useRecoveryCode ? "Use passphrase" : "Forgot passphrase?"}
        </Button>
      {/if}
      <Button type="submit" disabled={!ready || busy}>
        {#if busy}
          Unlocking…
        {:else}
          {mode === "passphrase" ? "Unlock" : "Restore access"}
        {/if}
      </Button>
    </div>
  </form>
</Stage>
