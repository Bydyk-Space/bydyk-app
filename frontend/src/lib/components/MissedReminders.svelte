<script lang="ts">
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Reminder } from "#lib/bindings.ts";
  import SpaceMark from "./SpaceMark.svelte";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";

  // The reminders that came due while Daybook was not running, listed once
  // it is: they were not announced, so nothing is lost by having been away.
  // Closing the list, however it is closed, counts as having seen them.
  let missed = $state<Reminder[]>([]);
  let open = $state(false);

  // Looked for when the app becomes ready and again whenever it refreshes:
  // on coming back to the window and every minute.
  $effect(() => {
    void app.revision;
    if (app.status?.state !== "ready") return;
    call(commands.missedReminders())
      .then((found) => {
        // Kept while the dialog fades out after being dismissed.
        if (found.length > 0) missed = found;
        open = found.length > 0;
      })
      .catch((error) => app.fail(error));
  });

  function close(stay: boolean) {
    if (stay) return;
    open = false;
    call(commands.dismissMissedReminders()).catch((error) => app.fail(error));
  }
</script>

<Dialog.Root {open} onOpenChange={close}>
  <Dialog.Content class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>While Daybook was closed</Dialog.Title>
      <Dialog.Description>
        {missed.length === 1 ? "This reminder" : "These reminders"} came due and could not be given.
      </Dialog.Description>
    </Dialog.Header>

    <ul class="grid gap-2">
      {#each missed as reminder, index (index)}
        <li class="flex items-baseline gap-2">
          <SpaceMark spaceId={reminder.spaceId} class="translate-y-[-1px]" />
          <span class="min-w-0">
            <span class="block font-medium wrap-anywhere">{reminder.title}</span>
            <span class="text-muted-foreground block text-sm">{reminder.summary}</span>
          </span>
        </li>
      {/each}
    </ul>

    <Dialog.Footer>
      <Button onclick={() => close(false)}>OK</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
