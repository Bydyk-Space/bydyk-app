<script lang="ts">
  import type { Snippet } from "svelte";

  // A modal question with one destructive answer. Open it by setting `open`.
  let {
    open = $bindable(false),
    title,
    confirmLabel,
    onconfirm,
    children,
  }: {
    open: boolean;
    title: string;
    confirmLabel: string;
    onconfirm: () => void;
    children: Snippet;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  // Several of these can be on the page at once, so the title's id must be unique.
  const titleId = $props.id();

  $effect(() => {
    if (open && dialog && !dialog.open) dialog.showModal();
    if (!open && dialog?.open) dialog.close();
  });

  function confirm() {
    open = false;
    onconfirm();
  }
</script>

<dialog bind:this={dialog} onclose={() => (open = false)} aria-labelledby={titleId}>
  <h2 id={titleId}>{title}</h2>
  <div class="body">{@render children()}</div>
  <div class="actions">
    <button class="button" type="button" onclick={() => (open = false)}>Cancel</button>
    <button class="button danger" type="button" onclick={confirm}>{confirmLabel}</button>
  </div>
</dialog>

<style>
  h2 {
    font-size: 1.0625rem;
  }

  .body {
    margin: 0.5rem 0 1.25rem;
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
