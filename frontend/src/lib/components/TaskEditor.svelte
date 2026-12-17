<script lang="ts">
  import { untrack } from "svelte";
  import { addTask, deleteTask, saveTask } from "#lib/actions.ts";
  import { app, call, keepOpenForToast, type TaskEditorState } from "#lib/app.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import { commands, type Event } from "#lib/bindings.ts";
  import { localToday } from "#lib/dates.ts";
  import { eventDates } from "#lib/events.ts";
  import DateField from "./DateField.svelte";
  import TimeField from "./TimeField.svelte";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import { Input } from "./ui/input/index.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";
  import { Textarea } from "./ui/textarea/index.ts";
  import ZoneChoice from "./ZoneChoice.svelte";

  // One modal dialog for the whole app, used both to add a task and to change
  // one. It is open whenever `app.taskEditor` is set and works on its own copy
  // of the fields, so Cancel changes nothing.
  let busy = $state(false);

  let title = $state("");
  let notes = $state("");
  let spaceId = $state("");
  let date = $state("");
  let time = $state("");
  let zone = $state("");
  let startDate = $state("");
  /** The event the task belongs to; "" for none. */
  let eventId = $state("");
  /** The events a task can be linked to, loaded each time the dialog opens. */
  let events = $state<Event[]>([]);

  let defaultZone = $derived(app.settings.defaultZone ?? "");
  // Set when the dialog opens and kept while it fades out after closing, so
  // its heading and buttons do not change on the way out.
  let adding = $state(true);

  // Copy the task into the form each time the dialog opens.
  $effect(() => {
    const state = app.taskEditor;
    if (state) untrack(() => fill(state));
  });

  function fill(state: TaskEditorState) {
    adding = state.mode === "new";
    call(commands.listEvents())
      .then((loaded) => (events = loaded))
      .catch((error) => app.fail(error));
    if (state.mode === "edit") {
      const task = state.task;
      title = task.title;
      notes = task.notes;
      spaceId = task.spaceId;
      date = task.due?.date ?? "";
      time = task.due?.time ?? "";
      zone = task.due?.zone ?? "";
      startDate = task.startDate ?? "";
      eventId = task.eventId ?? "";
    } else {
      title = "";
      notes = "";
      spaceId = state.spaceId ?? app.spaces.find((space) => space.isInbox)?.id ?? "";
      date = state.date ?? "";
      time = "";
      zone = "";
      startDate = "";
      eventId = state.eventId ?? "";
    }
  }

  // The due parts depend on each other: a time needs a date, a zone needs a time.
  function setDate(value: string) {
    date = value;
    if (value === "") setTime("");
  }

  function setTime(value: string) {
    const first = time === "" && value !== "";
    time = value;
    if (value === "") zone = "";
    // Picking a time before a date means today.
    else if (date === "") date = localToday();
    // A time being set for the first time starts in the default zone from
    // Settings, if there is one. It can still be cleared for this task.
    if (first && zone === "") zone = defaultZone;
  }

  let valid = $derived(title.trim() !== "");

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const state = app.taskEditor;
    if (!state || !valid || busy) return;
    // A time needs a date, and a zone needs a time.
    const due = date ? { date, time: time || null, zone: time && zone ? zone : null } : null;
    busy = true;
    const saved =
      state.mode === "edit"
        ? await saveTask(state.task.id, {
            title,
            notes,
            spaceId,
            due,
            startDate: startDate || null,
            eventId: eventId || null,
          })
        : await addTask({
            title,
            spaceId,
            due,
            startDate: startDate || null,
            notes: notes || null,
            eventId: eventId || null,
          });
    busy = false;
    if (saved) app.taskEditor = null;
  }

  async function remove() {
    const state = app.taskEditor;
    if (state?.mode !== "edit" || busy) return;
    app.taskEditor = null;
    await deleteTask(state.task);
  }
</script>

<Dialog.Root
  open={app.taskEditor !== null}
  onOpenChange={(open) => {
    if (!open) app.taskEditor = null;
  }}
>
  <Dialog.Content
    class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-lg"
    onInteractOutside={keepOpenForToast}
  >
    <form class="grid gap-4" onsubmit={save}>
      <Dialog.Header>
        <Dialog.Title>{adding ? "New task" : "Edit task"}</Dialog.Title>
      </Dialog.Header>

      <label class="field">
        <span class="field-label">Title</span>
        <Input type="text" maxlength={500} required bind:value={title} />
      </label>

      <label class="field">
        <span class="field-label">Space</span>
        <NativeSelect.Root class="w-full" bind:value={spaceId}>
          {#each app.spaces as space (space.id)}
            <NativeSelect.Option value={space.id}>{space.name}</NativeSelect.Option>
          {/each}
        </NativeSelect.Root>
      </label>

      <div class="group-box">
        <span class="field-label">Due</span>
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <DateField bind:value={() => date, setDate} label="Due date" />
          <TimeField bind:value={() => time, setTime} label="Due time" />
        </div>
        {#if date && time}
          <ZoneChoice bind:value={zone} pinned={`Due at ${clock(time)} in ${zone}`} />
        {/if}
      </div>

      <div class="group-box">
        <span class="field-label">Start working</span>
        <DateField bind:value={startDate} label="Start working" emptyLabel="Add start date" />
        <p class="hint">
          From this day until it is done, the task shows on today in the calendar as well as on its
          due day. Left empty, that is
          {app.settings.leadDays === 0
            ? "the due day itself"
            : `${app.settings.leadDays} ${app.settings.leadDays === 1 ? "day" : "days"} before it is due`}.
        </p>
      </div>

      {#if events.length > 0}
        <label class="field">
          <span class="field-label">Event</span>
          <NativeSelect.Root class="w-full" bind:value={eventId}>
            <NativeSelect.Option value="">None</NativeSelect.Option>
            {#each events as event (event.id)}
              <NativeSelect.Option value={event.id}>
                {event.title} · {eventDates(event, localToday())}
              </NativeSelect.Option>
            {/each}
          </NativeSelect.Root>
          <span class="hint">A task that belongs to an event is deleted along with it.</span>
        </label>
      {/if}

      <label class="field">
        <span class="field-label">Notes</span>
        <Textarea rows={5} bind:value={notes} />
      </label>

      <Dialog.Footer class="sm:justify-between">
        {#if adding}
          <span></span>
        {:else}
          <Button variant="destructive" onclick={remove}>Delete</Button>
        {/if}
        <span class="flex flex-col-reverse gap-2 sm:flex-row">
          <Button variant="outline" onclick={() => (app.taskEditor = null)}>Cancel</Button>
          <Button type="submit" disabled={!valid || busy}>
            {adding ? "Add task" : "Save"}
          </Button>
        </span>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
