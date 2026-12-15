<script lang="ts">
  import { untrack } from "svelte";
  import { goto } from "$app/navigation";
  import { resolve } from "$app/paths";
  import { createScope, renameScope } from "#lib/actions.ts";
  import { keepOpenForToast } from "#lib/app.svelte.ts";
  import type { Scope } from "#lib/bindings.ts";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import { Input } from "./ui/input/index.ts";

  // Asks for a scope's name. With `scope` it renames that scope; without, it
  // creates a new one and goes to it. Open it by setting `open`.
  let {
    open = $bindable(false),
    scope,
    oncreated,
  }: { open: boolean; scope?: Scope; oncreated?: () => void } = $props();

  let name = $state("");
  let busy = $state(false);

  // Start from the current name each time the dialog opens.
  $effect(() => {
    if (open) name = untrack(() => scope?.name ?? "");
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

<Dialog.Root bind:open>
  <Dialog.Content onInteractOutside={keepOpenForToast}>
    <form class="grid gap-4" onsubmit={submit}>
      <Dialog.Header>
        <Dialog.Title>{scope ? "Rename scope" : "New scope"}</Dialog.Title>
      </Dialog.Header>
      <label class="field">
        <span class="field-label">Name</span>
        <Input
          type="text"
          maxlength={80}
          placeholder="Work, Personal, Speaking…"
          bind:value={name}
        />
      </label>
      <Dialog.Footer>
        <Button variant="outline" onclick={() => (open = false)}>Cancel</Button>
        <Button type="submit" disabled={!name.trim() || busy}>
          {scope ? "Save" : "Add scope"}
        </Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
