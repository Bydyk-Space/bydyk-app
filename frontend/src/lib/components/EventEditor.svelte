<script lang="ts">
  import { untrack } from "svelte";
  import { addEvent, deleteEvent, saveEvent } from "#lib/actions.ts";
  import { app, call, keepOpenForToast, type EventEditorState } from "#lib/app.svelte.ts";
  import { clock, clockRange } from "#lib/clock.ts";
  import { commands, type ConferenceStatus, type EventType, type Task } from "#lib/bindings.ts";
  import { addDays, addMinutes, daysBetween, localToday, minutesOf } from "#lib/dates.ts";
  import { conferenceStatuses, eventTypes } from "#lib/events.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import DateField from "./DateField.svelte";
  import RemindersField from "./RemindersField.svelte";
  import Segments from "./Segments.svelte";
  import TaskRow from "./TaskRow.svelte";
  import TimeField from "./TimeField.svelte";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import { Input } from "./ui/input/index.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";
  import { Textarea } from "./ui/textarea/index.ts";
  import ZoneChoice from "./ZoneChoice.svelte";

  // One modal dialog for the whole app, used both to add an event and to
  // change one. It is open whenever `app.eventEditor` is set and works on its
  // own copy of the fields, so Cancel changes nothing. The tasks linked to
  // the event are the exception: they are real tasks, changed as you go.
  let busy = $state(false);
  let confirmingDelete = $state(false);

  let title = $state("");
  let spaceId = $state("");
  let eventType = $state<EventType>("other");
  let startDate = $state("");
  let endDate = $state("");
  let startTime = $state("");
  let endTime = $state("");
  let zone = $state("");
  let location = $state("");
  let notes = $state("");
  let conferenceStatus = $state<ConferenceStatus>("attending");
  /** Minutes before it starts that a reminder is given. */
  let reminders = $state<number[]>([]);
  // A conference's CFP deadline: a date, optionally a time pinned to a zone.
  let cfpDate = $state("");
  let cfpTime = $state("");
  let cfpZone = $state("");

  let tasks = $state<Task[]>([]);

  // Start and end either both have a time or neither does; without times the
  // event lasts all day.
  let allDay = $derived(startTime === "" && endTime === "");

  // Set when the dialog opens and kept while it fades out after closing, so
  // its heading, buttons and task list do not change on the way out.
  let adding = $state(true);
  let eventId = $state<string | null>(null);

  // Copy the event into the form each time the dialog opens.
  $effect(() => {
    const state = app.eventEditor;
    if (state) untrack(() => fill(state));
  });

  // The linked tasks, reloaded whenever anything changes (one may have been
  // added, completed or edited from this dialog).
  $effect(() => {
    void app.revision;
    if (app.eventEditor === null) return;
    if (eventId === null) {
      tasks = [];
      return;
    }
    call(commands.eventTasks(eventId))
      .then((loaded) => (tasks = loaded))
      .catch(() => (tasks = []));
  });

  function fill(state: EventEditorState) {
    adding = state.mode === "new";
    eventId = state.mode === "edit" ? state.event.id : null;
    if (state.mode === "edit") {
      const event = state.event;
      title = event.title;
      spaceId = event.spaceId;
      eventType = event.eventType;
      startDate = event.when.startDate;
      endDate = event.when.endDate;
      startTime = event.when.startTime ?? "";
      endTime = event.when.endTime ?? "";
      zone = event.when.zone ?? "";
      location = event.location;
      notes = event.notes;
      conferenceStatus = event.conferenceStatus;
      reminders = [...event.reminders];
      cfpDate = event.cfp?.date ?? "";
      cfpTime = event.cfp?.time ?? "";
      cfpZone = event.cfp?.zone ?? "";
    } else {
      title = "";
      spaceId = state.spaceId ?? app.spaces.find((space) => space.isInbox)?.id ?? "";
      eventType = "other";
      startDate = state.date ?? localToday();
      endDate = startDate;
      startTime = "";
      endTime = "";
      zone = "";
      location = "";
      notes = "";
      conferenceStatus = "attending";
      reminders = [];
      cfpDate = "";
      cfpTime = "";
      cfpZone = "";
    }
  }

  // The deadline's parts depend on each other: a time needs a date, a zone a time.
  function setCfpDate(value: string) {
    cfpDate = value;
    if (value === "") setCfpTime("");
  }

  function setCfpTime(value: string) {
    cfpTime = value;
    if (value === "") cfpZone = "";
  }

  // Moving the start moves the end with it, so the event keeps its length.
  function setStartDate(value: string) {
    const length = startDate && endDate ? Math.max(daysBetween(startDate, endDate), 0) : 0;
    startDate = value;
    if (value !== "") endDate = addDays(value, length);
  }

  function setStartTime(value: string) {
    if (value === "") return clearTimes();
    const first = startTime === "";
    const sameDay = startDate === endDate;
    const length =
      sameDay && startTime && endTime ? Math.max(minutesOf(endTime) - minutesOf(startTime), 0) : 60;
    startTime = value;
    // On one day the end keeps its distance from the start (an hour to begin
    // with); across days an end time already chosen is left alone.
    if (sameDay) endTime = addMinutes(value, length);
    else if (endTime === "") endTime = value;
    if (first) startInDefaultZone();
  }

  function setEndTime(value: string) {
    if (value === "") return clearTimes();
    endTime = value;
    if (startTime === "") {
      startTime = startDate === endDate ? addMinutes(value, -60) : value;
      startInDefaultZone();
    }
  }

  /** Back to an all-day event. A zone only means something with times. */
  function clearTimes() {
    startTime = "";
    endTime = "";
    zone = "";
  }

  /** Times being set for the first time start in the default zone from Settings, if there is one. */
  function startInDefaultZone() {
    if (zone === "") zone = app.settings.defaultZone ?? "";
  }

  let orderProblem = $derived.by(() => {
    if (!startDate || !endDate) return null;
    const backwards =
      endDate < startDate || (!allDay && endDate === startDate && endTime < startTime);
    return backwards ? "The end is before the start." : null;
  });

  let valid = $derived(
    title.trim() !== "" &&
      startDate !== "" &&
      endDate !== "" &&
      (allDay || (startTime !== "" && endTime !== "")) &&
      orderProblem === null,
  );

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const state = app.eventEditor;
    if (!state || !valid || busy) return;
    const when = {
      startDate,
      endDate,
      startTime: allDay ? null : startTime,
      endTime: allDay ? null : endTime,
      zone: !allDay && zone ? zone : null,
    };
    // Only a conference has a call for proposals.
    const cfp =
      eventType === "conference" && cfpDate
        ? { date: cfpDate, time: cfpTime || null, zone: cfpTime && cfpZone ? cfpZone : null }
        : null;
    busy = true;
    const saved =
      state.mode === "edit"
        ? await saveEvent(state.event.id, {
            title,
            notes,
            location,
            spaceId,
            when,
            eventType,
            conferenceStatus,
            reminders,
            cfp,
          })
        : await addEvent({
            title,
            spaceId,
            when,
            location: location || null,
            notes: notes || null,
            eventType,
            reminders,
            cfp,
          });
    busy = false;
    if (saved) app.eventEditor = null;
  }

  /** Deleting takes the linked tasks too, so it asks first when there are any. */
  function askRemove() {
    if (tasks.length > 0) confirmingDelete = true;
    else void remove();
  }

  async function remove() {
    const state = app.eventEditor;
    if (state?.mode !== "edit" || busy) return;
    app.eventEditor = null;
    await deleteEvent(state.event);
  }

  function newTask() {
    if (eventId === null) return;
    app.taskEditor = { mode: "new", spaceId, date: null, eventId };
  }
</script>

<Dialog.Root
  open={app.eventEditor !== null}
  onOpenChange={(open) => {
    if (!open) app.eventEditor = null;
  }}
>
  <Dialog.Content
    class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-lg"
    onInteractOutside={keepOpenForToast}
  >
    <form class="grid gap-4" onsubmit={save}>
      <Dialog.Header>
        <Dialog.Title>{adding ? "New event" : "Edit event"}</Dialog.Title>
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

      <label class="field">
        <span class="field-label">Type</span>
        <NativeSelect.Root class="w-full" bind:value={eventType}>
          {#each eventTypes as option (option.value)}
            <NativeSelect.Option value={option.value}>{option.label}</NativeSelect.Option>
          {/each}
        </NativeSelect.Root>
      </label>

      {#if eventType === "conference"}
        <div class="field">
          <span class="field-label">Conference status</span>
          <Segments
            value={conferenceStatus}
            options={conferenceStatuses}
            label="Conference status"
            onchange={(status) => (conferenceStatus = status)}
          />
          <p class="hint">
            Attending until you send a talk proposal; Speaking once it is accepted. You change it by
            hand.
          </p>
        </div>

        <div class="group-box">
          <span class="field-label">CFP deadline</span>
          <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
            <DateField
              bind:value={() => cfpDate, setCfpDate}
              label="CFP deadline date"
              emptyLabel="Add deadline"
            />
            {#if cfpDate}
              <TimeField bind:value={() => cfpTime, setCfpTime} label="CFP deadline time" />
            {/if}
          </div>
          {#if cfpDate && cfpTime}
            <ZoneChoice bind:value={cfpZone} pinned={`Closes at ${clock(cfpTime)} in ${cfpZone}`} />
          {/if}
          <p class="hint">
            When the call for proposals closes. A task of this conference can be due at the
            deadline, and moves with it if the deadline changes.
          </p>
        </div>
      {/if}

      <div class="group-box">
        <span class="field-label">When</span>
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <span class="text-muted-foreground w-10">Starts</span>
          <DateField bind:value={() => startDate, setStartDate} label="Start date" required />
          <TimeField bind:value={() => startTime, setStartTime} label="Start time" />
        </div>
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <span class="text-muted-foreground w-10">Ends</span>
          <DateField bind:value={endDate} label="End date" required />
          <TimeField bind:value={() => endTime, setEndTime} label="End time" />
        </div>
        {#if orderProblem}
          <p class="text-destructive text-sm" role="alert">{orderProblem}</p>
        {:else if allDay}
          <p class="hint">Without times the event lasts all day.</p>
        {/if}

        {#if !allDay}
          <ZoneChoice bind:value={zone} pinned={`${clockRange(startTime, endTime)} in ${zone}`} />
        {/if}
      </div>

      <div class="field">
        <span class="field-label">Remind me</span>
        <RemindersField bind:value={reminders} timed={!allDay} />
      </div>

      <label class="field">
        <span class="field-label">Location</span>
        <Input type="text" maxlength={500} bind:value={location} />
      </label>

      <div class="group-box">
        <span class="field-label">Tasks</span>
        {#if adding}
          <p class="hint">Tasks can be added once the event is saved.</p>
        {:else}
          {#if tasks.length > 0}
            <ul>
              {#each tasks as task (task.id)}
                <TaskRow {task} today={localToday()} showDate showEvent={false} />
              {/each}
            </ul>
          {:else}
            <p class="hint">No tasks for this event yet.</p>
          {/if}
          <Button class="justify-self-start" variant="outline" size="sm" onclick={newTask}>
            Add task
          </Button>
        {/if}
      </div>

      <label class="field">
        <span class="field-label">Notes</span>
        <Textarea rows={4} bind:value={notes} />
      </label>

      <Dialog.Footer class="sm:justify-between">
        {#if adding}
          <span></span>
        {:else}
          <Button variant="destructive" onclick={askRemove}>Delete</Button>
        {/if}
        <span class="flex flex-col-reverse gap-2 sm:flex-row">
          <Button variant="outline" onclick={() => (app.eventEditor = null)}>Cancel</Button>
          <Button type="submit" disabled={!valid || busy}>
            {adding ? "Add event" : "Save"}
          </Button>
        </span>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<ConfirmDialog
  bind:open={confirmingDelete}
  title={`Delete ${title}?`}
  confirmLabel={tasks.length === 1 ? "Delete event and task" : "Delete event and tasks"}
  onconfirm={remove}
>
  {#if tasks.length === 1}
    Its 1 task is deleted with it.
  {:else}
    Its {tasks.length} tasks are deleted with it.
  {/if}
  You can restore them from the Trash for 30 days.
</ConfirmDialog>
