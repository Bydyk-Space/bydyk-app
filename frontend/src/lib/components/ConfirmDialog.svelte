<script lang="ts">
  import type { Snippet } from "svelte";
  import { keepOpenForToast } from "#lib/app.svelte.ts";
  import * as AlertDialog from "./ui/alert-dialog/index.ts";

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

  function confirm() {
    open = false;
    onconfirm();
  }
</script>

<AlertDialog.Root bind:open>
  <AlertDialog.Content onInteractOutside={keepOpenForToast}>
    <AlertDialog.Header>
      <AlertDialog.Title>{title}</AlertDialog.Title>
      <AlertDialog.Description>{@render children()}</AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action variant="destructive" onclick={confirm}>
        {confirmLabel}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
