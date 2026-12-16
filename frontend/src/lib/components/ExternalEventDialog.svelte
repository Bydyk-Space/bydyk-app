<script lang="ts">
  import { app, keepOpenForToast } from "#lib/app.svelte.ts";
  import type { ExternalEvent } from "#lib/bindings.ts";
  import { localToday } from "#lib/dates.ts";
  import { responseLabel, whenText } from "#lib/events.ts";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";

  // The details of an event from a calendar feed. There is nothing to edit:
  // the event belongs to the calendar it comes from. It is open whenever
  // `app.externalEvent` is set.
  //
  // The last event shown is kept while the dialog fades out after closing.
  let event = $state<ExternalEvent | null>(null);

  $effect(() => {
    if (app.externalEvent) event = app.externalEvent;
  });

  let spaceName = $derived(app.spaces.find((space) => space.id === event?.spaceId)?.name ?? "");

  function close() {
    app.externalEvent = null;
  }

  /** Calendars are managed in the settings of the space they belong to. */
  function manage() {
    const spaceId = event?.spaceId ?? null;
    close();
    app.spaceSettings = spaceId;
  }
</script>

<Dialog.Root
  open={app.externalEvent !== null}
  onOpenChange={(open) => {
    if (!open) close();
  }}
>
  <Dialog.Content
    class="max-h-[calc(100dvh-2rem)] overflow-y-auto"
    onInteractOutside={keepOpenForToast}
  >
    {#if event}
      <Dialog.Header>
        <Dialog.Title class="pr-8 wrap-anywhere">{event.title}</Dialog.Title>
        <Dialog.Description>{whenText(event.local, localToday())}</Dialog.Description>
      </Dialog.Header>

      <dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2">
        {#if event.location}
          <dt class="text-muted-foreground">Where</dt>
          <dd class="wrap-anywhere">{event.location}</dd>
        {/if}
        <dt class="text-muted-foreground">Calendar</dt>
        <dd class="wrap-anywhere">
          {event.feedName}{spaceName ? ` · ${spaceName}` : ""}
        </dd>
        {#if event.response}
          <dt class="text-muted-foreground">Your answer</dt>
          <dd>{responseLabel(event.response)}</dd>
        {/if}
      </dl>

      {#if event.notes}
        <p
          class="bg-muted max-h-60 overflow-y-auto rounded-md p-3 whitespace-pre-wrap wrap-anywhere"
        >
          {event.notes}
        </p>
      {/if}

      <p class="hint">
        This event comes from a linked calendar and can't be changed here. Change it in the calendar
        it belongs to; Daybook picks the change up when it next fetches it.
      </p>

      <Dialog.Footer>
        <Button variant="outline" onclick={manage}>Manage calendar</Button>
        <Button onclick={close}>Close</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
