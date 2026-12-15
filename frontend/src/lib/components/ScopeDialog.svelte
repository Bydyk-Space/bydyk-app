<script lang="ts">
  import { goto } from "$app/navigation";
  import { resolve } from "$app/paths";
  import { createScope, renameScope } from "#lib/actions.ts";
  import type { Scope } from "#lib/bindings.ts";

  // Asks for a scope's name. With `scope` it renames that scope; without, it
  // creates a new one and goes to it. Open it by setting `open`.
  let {
    open = $bindable(false),
    scope,
    oncreated,
  }: { open: boolean; scope?: Scope; oncreated?: () => void } = $props();

  let dialog = $state<HTMLDialogElement>();
  let name = $state("");
  let busy = $state(false);

  $effect(() => {
    if (open && dialog && !dialog.open) {
      name = scope?.name ?? "";
      dialog.showModal();
    }
    if (!open && dialog?.open) dialog.close();
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    if (scope) {
      const unchanged = name.trim() === scope.name;
      if (unchanged || (await renameScope(scope.id, name))) open = false;
    } else {
      const id = await createScope(name);
      if (id) {
        open = false;
        oncreated?.();
        await goto(resolve("/scope/[id]", { id }));
      }
    }
    busy = false;
  }
</script>

<dialog bind:this={dialog} onclose={() => (open = false)} aria-labelledby="scope-dialog-title">
  <form onsubmit={submit}>
    <h2 id="scope-dialog-title">{scope ? "Rename scope" : "New scope"}</h2>
    <label class="field">
      <span>Name</span>
      <input type="text" maxlength="80" placeholder="Work, Personal, Speaking…" bind:value={name} />
    </label>
    <div class="actions">
      <button class="button" type="button" onclick={() => (open = false)}>Cancel</button>
      <button class="button primary" type="submit" disabled={!name.trim() || busy}>
        {scope ? "Save" : "Add scope"}
      </button>
    </div>
  </form>
</dialog>

<style>
  form {
    display: grid;
    gap: 1rem;
  }

  h2 {
    font-size: 1.0625rem;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
