<script lang="ts">
  import { untrack } from "svelte";
  import { addTask, deleteTask, saveTask } from "#lib/actions.ts";
  import { app, call, keepOpenForToast, type TaskEditorState } from "#lib/app.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import { commands, type Event, type Repeat } from "#lib/bindings.ts";
  import { localToday, shortDate, weekdayName } from "#lib/dates.ts";
  import { eventDates } from "#lib/events.ts";
  import { startingTags } from "#lib/tags.ts";
  import DateField from "./DateField.svelte";
  import RemindersField from "./RemindersField.svelte";
  import TagsField from "./TagsField.svelte";
  import TimeField from "./TimeField.svelte";
  import { Button } from "./ui/button/index.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import { Input } from "./ui/input/index.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";
  import * as Tabs from "./ui/tabs/index.ts";
  import { Textarea } from "./ui/textarea/index.ts";
  import ZoneChoice from "./ZoneChoice.svelte";

  // One modal dialog for the whole app, used both to add a task and to change
  // one. It is open whenever `app.taskEditor` is set and works on its own copy
  // of the fields, so Cancel changes nothing. The title is always in view;
  // the rest is in tabs: what the task is (tags, event, notes), its dates,
  // and its reminders. Save keeps all of them, whichever tab is open.
  let busy = $state(false);
  let tab = $state("details");

  let title = $state("");
  let notes = $state("");
  let spaceId = $state("");
  let tags = $state<string[]>([]);
  let date = $state("");
  let time = $state("");
  let zone = $state("");
  let startDate = $state("");
  // When to work on it: a day, with or without a time, apart from the due date.
  let workDate = $state("");
  let workTime = $state("");
  let workZone = $state("");
  /** Worked on anew on each of its days from the day to work on it; "" for a task that does not repeat. */
  let repeat = $state<Repeat | "">("");
  /** Minutes before the time to work on it, or else before it is due, that a reminder is given. */
  let reminders = $state<number[]>([]);
  /** The event the task belongs to; "" for none. */
  let eventId = $state("");
  /** The events a task can be linked to, loaded each time the dialog opens. */
  let events = $state<Event[]>([]);
  /** Due at the CFP deadline of the conference it belongs to, not on a date of its own. */
  let dueAtCfp = $state(false);
  // The deadline it can be due at: that of the event picked, if it has one.
  let cfp = $derived(events.find((event) => event.id === eventId)?.cfp ?? null);
  let followsCfp = $derived(dueAtCfp && cfp !== null);
  let cfpText = $derived(
    cfp
      ? [
          shortDate(cfp.date, localToday()),
          cfp.time ? `at ${clock(cfp.time)}` : null,
          cfp.time && cfp.zone ? `(${cfp.zone})` : null,
        ]
          .filter((part) => part)
          .join(" ")
      : "",
  );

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
    tab = "details";
    call(commands.listEvents())
      .then((loaded) => (events = loaded))
      .catch((error) => app.fail(error));
    if (state.mode === "edit") {
      const task = state.task;
      title = task.title;
      notes = task.notes;
      spaceId = task.spaceId;
      tags = [...task.tags];
      date = task.due?.date ?? "";
      time = task.due?.time ?? "";
      zone = task.due?.zone ?? "";
      startDate = task.startDate ?? "";
      workDate = task.work?.date ?? "";
      workTime = task.work?.time ?? "";
      workZone = task.work?.zone ?? "";
      repeat = task.repeat ?? "";
      reminders = [...task.reminders];
      eventId = task.eventId ?? "";
      dueAtCfp = task.dueAtCfp;
    } else {
      title = "";
      notes = "";
      spaceId = state.spaceId ?? app.spaces.find((space) => space.isInbox)?.id ?? "";
      tags = state.tags ?? startingTags(spaceId);
      date = state.date ?? "";
      time = "";
      zone = "";
      startDate = "";
      workDate = "";
      workTime = "";
      workZone = "";
      repeat = "";
      reminders = [];
      eventId = state.eventId ?? "";
      dueAtCfp = false;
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

  // The same holds for the time to work on it.
  function setWorkDate(value: string) {
    workDate = value;
    if (value === "") {
      setWorkTime("");
      // Repeating starts from this day.
      repeat = "";
    }
  }

  function setWorkTime(value: string) {
    const first = workTime === "" && value !== "";
    workTime = value;
    if (value === "") workZone = "";
    else if (workDate === "") workDate = localToday();
    if (first && workZone === "") workZone = defaultZone;
  }

  // Reminders count back from the time to work on it when there is one,
  // and from the due date otherwise.
  let remindedOf = $derived(workDate !== "" ? "work" : "due");
  let reminderTimed = $derived.by(() => {
    if (workDate !== "") return workTime !== "";
    return followsCfp ? Boolean(cfp?.time) : time !== "";
  });

  let valid = $derived(title.trim() !== "");

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const state = app.taskEditor;
    if (!state || !valid || busy) return;
    const repeats = repeat !== "" && workDate !== "";
    // A time needs a date, and a zone needs a time. The due date of a task
    // that repeats is its last day, with no time of its own.
    const dueTime = repeats ? "" : time;
    const due = date ? { date, time: dueTime || null, zone: dueTime && zone ? zone : null } : null;
    const atCfp = followsCfp && !repeats;
    const work = workDate
      ? { date: workDate, time: workTime || null, zone: workTime && workZone ? workZone : null }
      : null;
    // Without any date there is nothing for a reminder to count back from.
    const kept = due || atCfp || work ? reminders : [];
    const start = repeats ? null : startDate || null;
    busy = true;
    const saved =
      state.mode === "edit"
        ? await saveTask(state.task.id, {
            title,
            notes,
            tags,
            due,
            startDate: start,
            work,
            repeat: repeats ? repeat || null : null,
            eventId: eventId || null,
            reminders: kept,
            dueAtCfp: atCfp,
          })
        : await addTask({
            title,
            spaceId,
            tags,
            due,
            startDate: start,
            work,
            repeat: repeats ? repeat || null : null,
            notes: notes || null,
            eventId: eventId || null,
            reminders: kept,
            dueAtCfp: atCfp,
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

      <Tabs.Root bind:value={tab} class="min-h-[24rem] min-w-0 gap-4">
        <Tabs.List class="w-full" aria-label="Task sections">
          <Tabs.Trigger value="details">Details</Tabs.Trigger>
          <Tabs.Trigger value="dates">Dates</Tabs.Trigger>
          <Tabs.Trigger value="reminders">
            Reminders{#if reminders.length > 0}<span class="text-muted-foreground tabular-nums">
                {reminders.length}
              </span>{/if}
          </Tabs.Trigger>
        </Tabs.List>

        <Tabs.Content class="grid min-w-0 content-start gap-4" value="details">
          <TagsField bind:spaceId bind:tags fixed={!adding} />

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
        </Tabs.Content>

        <!-- Everything about when: the deadline, the time to work on it and
             the day work starts, each optional. -->
        <Tabs.Content class="grid min-w-0 content-start gap-4" value="dates">
          <div class="grid gap-2">
            <span class="field-label">{repeat ? "Last day" : "Due"}</span>
            {#if cfp && !repeat}
              <label class="flex items-start gap-2 text-sm">
                <Checkbox
                  class="mt-0.5"
                  checked={dueAtCfp}
                  onCheckedChange={(checked) => (dueAtCfp = checked)}
                />
                <span>
                  At the CFP deadline
                  <span class="hint block">
                    {cfpText}. The task moves with the deadline if it changes.
                  </span>
                </span>
              </label>
            {/if}
            {#if repeat}
              <DateField
                bind:value={() => date, setDate}
                label="Last day"
                emptyLabel="No last day"
              />
              <p class="hint">Left empty, the task repeats until you delete it.</p>
            {:else if !followsCfp}
              <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                <DateField bind:value={() => date, setDate} label="Due date" />
                <TimeField bind:value={() => time, setTime} label="Due time" />
              </div>
              {#if date && time}
                <ZoneChoice bind:value={zone} pinned={`Due at ${clock(time)} in ${zone}`} />
              {/if}
            {/if}
          </div>

          <div class="grid gap-2 border-t pt-3">
            <span class="field-label">Work on it</span>
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
              <DateField
                bind:value={() => workDate, setWorkDate}
                label="Day to work on it"
                emptyLabel="Add a day"
              />
              <TimeField bind:value={() => workTime, setWorkTime} label="Time to work on it" />
            </div>
            {#if workDate}
              <NativeSelect.Root class="w-full" aria-label="Repeat" bind:value={repeat}>
                <NativeSelect.Option value="">Does not repeat</NativeSelect.Option>
                <NativeSelect.Option value="daily">Every day</NativeSelect.Option>
                <NativeSelect.Option value="weekdays">Weekdays (Mon–Fri)</NativeSelect.Option>
                <NativeSelect.Option value="weekly">
                  Every week on {weekdayName(workDate)}
                </NativeSelect.Option>
              </NativeSelect.Root>
            {/if}
            {#if workDate && workTime}
              <ZoneChoice bind:value={workZone} pinned={`At ${clock(workTime)} in ${workZone}`} />
            {/if}
            <p class="hint">
              {#if repeat}
                The task shows on each of its days from this one, at this time if you set one, and
                is ticked off day by day. A day that passes without it shows as missed.
              {:else}
                The task shows on this day in the calendar, at this time if you set one, as well as
                on its due day. With a day set, it can repeat.
              {/if}
            </p>
          </div>

          {#if !repeat}
            <div class="grid gap-2 border-t pt-3">
              <span class="field-label">Start working</span>
              <DateField bind:value={startDate} label="Start working" emptyLabel="Add start date" />
              <p class="hint">
                From this day until it is done, the task shows on today in the calendar as well as
                on its due day. Left empty, that is
                {app.settings.leadDays === 0
                  ? "the due day itself"
                  : `${app.settings.leadDays} ${app.settings.leadDays === 1 ? "day" : "days"} before it is due`}.
              </p>
            </div>
          {/if}
        </Tabs.Content>

        <Tabs.Content class="grid min-w-0 content-start gap-4" value="reminders">
          <div class="field">
            <span class="field-label">Remind me</span>
            <RemindersField
              bind:value={reminders}
              timed={reminderTimed}
              dated={followsCfp || date !== "" || workDate !== ""}
            />
            {#if reminders.length > 0 && remindedOf === "work" && (date !== "" || followsCfp)}
              <p class="hint">Counted back from the time to work on it, not from when it is due.</p>
            {/if}
          </div>
        </Tabs.Content>
      </Tabs.Root>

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
