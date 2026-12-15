<script lang="ts">
  import { addEvent, deleteEvent, saveEvent } from "#lib/actions.ts";
  import { app, call, type EventEditorState } from "#lib/app.svelte.ts";
  import { commands, type ConferenceStatus, type Task } from "#lib/bindings.ts";
  import { addDays, addMinutes, daysBetween, localToday, minutesOf } from "#lib/dates.ts";
  import { conferenceStatuses } from "#lib/events.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import DateField from "./DateField.svelte";
  import TaskRow from "./TaskRow.svelte";
  import TimeField from "./TimeField.svelte";
  import Toast from "./Toast.svelte";
  import ZoneChoice from "./ZoneChoice.svelte";

  // One modal dialog for the whole app, used both to add an event and to
  // change one. It opens whenever `app.eventEditor` is set and works on its
  // own copy of the fields, so Cancel changes nothing. The tasks linked to
  // the event are the exception: they are real tasks, changed as you go.
  let dialog = $state<HTMLDialogElement>();
  let busy = $state(false);
  let confirmingDelete = $state(false);

  let title = $state("");
  let scopeId = $state("");
  let allDay = $state(true);
  let startDate = $state("");
  let endDate = $state("");
  let startTime = $state("");
  let endTime = $state("");
  let zone = $state("");
  let location = $state("");
  let notes = $state("");
  let conference = $state(false);
  let conferenceStatus = $state<ConferenceStatus>("attending");

  let zoneProblem = $state<string | null>(null);
  let tasks = $state<Task[]>([]);

  let adding = $derived(app.eventEditor?.mode === "new");
  let eventId = $derived(app.eventEditor?.mode === "edit" ? app.eventEditor.event.id : null);

  $effect(() => {
    const state = app.eventEditor;
    if (state && dialog && !dialog.open) {
      fill(state);
      dialog.showModal();
    }
    if (!state && dialog?.open) dialog.close();
  });

  // The linked tasks, reloaded whenever anything changes (one may have been
  // added, completed or edited from this dialog).
  $effect(() => {
    void app.revision;
    if (eventId === null) {
      tasks = [];
      return;
    }
    call(commands.eventTasks(eventId))
      .then((loaded) => (tasks = loaded))
      .catch(() => (tasks = []));
  });

  function fill(state: EventEditorState) {
    zoneProblem = null;
    if (state.mode === "edit") {
      const event = state.event;
      title = event.title;
      scopeId = event.scopeId;
      startDate = event.when.startDate;
      endDate = event.when.endDate;
      startTime = event.when.startTime ?? "";
      endTime = event.when.endTime ?? "";
      allDay = startTime === "";
      zone = event.when.zone ?? "";
      location = event.location;
      notes = event.notes;
      conference = event.conference;
      conferenceStatus = event.conferenceStatus;
    } else {
      title = "";
      scopeId = app.scopes.find((scope) => scope.isInbox)?.id ?? "";
      startDate = state.date ?? localToday();
      endDate = startDate;
      startTime = "";
      endTime = "";
      allDay = true;
      zone = "";
      location = "";
      notes = "";
      conference = false;
      conferenceStatus = "attending";
    }
  }

  function setAllDay(value: boolean) {
    allDay = value;
    if (value) {
      startTime = "";
      endTime = "";
      zone = "";
    } else {
      startTime = "09:00";
      endTime = "10:00";
      // Times start in the default zone from Settings, if there is one.
      zone = app.settings.defaultZone ?? "";
    }
  }

  // Moving the start moves the end with it, so the event keeps its length.
  function setStartDate(value: string) {
    const length = startDate && endDate ? Math.max(daysBetween(startDate, endDate), 0) : 0;
    startDate = value;
    if (value !== "") endDate = addDays(value, length);
  }

  function setStartTime(value: string) {
    const sameDay = startDate === endDate;
    const length =
      sameDay && startTime && endTime ? Math.max(minutesOf(endTime) - minutesOf(startTime), 0) : 60;
    startTime = value;
    if (value !== "" && sameDay) endTime = addMinutes(value, length);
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
      zoneProblem === null &&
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
    busy = true;
    const saved =
      state.mode === "edit"
        ? await saveEvent(state.event.id, {
            title,
            notes,
            location,
            scopeId,
            when,
            conference,
            conferenceStatus,
          })
        : await addEvent({
            title,
            scopeId,
            when,
            location: location || null,
            notes: notes || null,
            conference,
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
    app.taskEditor = { mode: "new", scopeId, date: null, eventId };
  }
</script>

<dialog
  bind:this={dialog}
  onclose={() => (app.eventEditor = null)}
  aria-labelledby="event-editor-title"
>
  <form onsubmit={save}>
    <h2 id="event-editor-title">{adding ? "New event" : "Edit event"}</h2>

    <label class="field">
      <span>Title</span>
      <input type="text" maxlength="500" required bind:value={title} />
    </label>

    <label class="field">
      <span>Scope</span>
      <select bind:value={scopeId}>
        {#each app.scopes as scope (scope.id)}
          <option value={scope.id}>{scope.name}</option>
        {/each}
      </select>
    </label>

    <fieldset>
      <legend>When</legend>
      <label class="check">
        <input
          type="checkbox"
          checked={allDay}
          onchange={(change) => setAllDay(change.currentTarget.checked)}
        />
        All day
      </label>

      <div class="when">
        <span class="edge">Starts</span>
        <DateField bind:value={() => startDate, setStartDate} label="Start date" required />
        {#if !allDay}
          <TimeField bind:value={() => startTime, setStartTime} label="Start time" required />
        {/if}
      </div>
      <div class="when">
        <span class="edge">Ends</span>
        <DateField bind:value={endDate} label="End date" required />
        {#if !allDay}
          <TimeField bind:value={endTime} label="End time" required />
        {/if}
      </div>
      {#if orderProblem}
        <p class="hint problem" role="alert">{orderProblem}</p>
      {/if}

      {#if !allDay}
        <ZoneChoice
          bind:value={zone}
          bind:problem={zoneProblem}
          pinned={`${startTime}–${endTime} in ${zone}`}
        />
      {/if}
    </fieldset>

    <label class="field">
      <span>Location</span>
      <input type="text" maxlength="500" bind:value={location} />
    </label>

    <fieldset>
      <legend>Conference</legend>
      <label class="check">
        <input type="checkbox" bind:checked={conference} />
        This is a conference
      </label>
      {#if conference}
        <div class="segments" role="radiogroup" aria-label="Conference status">
          {#each conferenceStatuses as option (option.value)}
            <label class:selected={conferenceStatus === option.value}>
              <input
                class="visually-hidden"
                type="radio"
                name="conference-status"
                value={option.value}
                bind:group={conferenceStatus}
              />
              {option.label}
            </label>
          {/each}
        </div>
        <p class="hint">
          Attending until you send a talk proposal; Speaking once it is accepted. You change it by
          hand.
        </p>
      {/if}
    </fieldset>

    <fieldset>
      <legend>Tasks</legend>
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
        <button class="button add" type="button" onclick={newTask}>Add task</button>
      {/if}
    </fieldset>

    <label class="field">
      <span>Notes</span>
      <textarea class="notes" rows="4" bind:value={notes}></textarea>
    </label>

    <div class="actions">
      {#if !adding}
        <button class="button danger" type="button" onclick={askRemove}>Delete</button>
      {/if}
      <span class="spacer"></span>
      <button class="button" type="button" onclick={() => (app.eventEditor = null)}>Cancel</button>
      <button class="button primary" type="submit" disabled={!valid || busy}>
        {adding ? "Add event" : "Save"}
      </button>
    </div>
  </form>
  <Toast layer="event" />
</dialog>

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

<style>
  form {
    display: grid;
    gap: 0.875rem;
  }

  fieldset {
    margin: 0;
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    display: grid;
    gap: 0.75rem;
  }

  legend {
    padding: 0 0.375rem;
    font-weight: 550;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    cursor: pointer;
  }

  .check input {
    margin: 0;
    accent-color: var(--accent);
  }

  .when {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
  }

  .edge {
    min-width: 3rem;
    color: var(--text-muted);
  }

  .problem {
    color: var(--danger);
  }

  .add {
    justify-self: start;
  }

  .notes {
    font-family: var(--font);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 0.25rem;
  }

  .spacer {
    flex: 1;
  }

  h2 {
    font-size: 1.0625rem;
  }
</style>
