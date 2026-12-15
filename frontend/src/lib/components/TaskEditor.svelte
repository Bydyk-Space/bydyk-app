<script lang="ts">
  import { addTask, deleteTask, saveTask } from "#lib/actions.ts";
  import { app, call, type TaskEditorState } from "#lib/app.svelte.ts";
  import { commands, type Event } from "#lib/bindings.ts";
  import { localToday } from "#lib/dates.ts";
  import { eventDates } from "#lib/events.ts";
  import DateField from "./DateField.svelte";
  import TimeField from "./TimeField.svelte";
  import Toast from "./Toast.svelte";
  import ZoneChoice from "./ZoneChoice.svelte";

  // One modal dialog for the whole app, used both to add a task and to change
  // one. It opens whenever `app.taskEditor` is set and works on its own copy
  // of the fields, so Cancel changes nothing.
  let dialog = $state<HTMLDialogElement>();
  let busy = $state(false);

  let title = $state("");
  let notes = $state("");
  let scopeId = $state("");
  let date = $state("");
  let time = $state("");
  let zone = $state("");
  let startDate = $state("");
  /** The event the task belongs to; "" for none. */
  let eventId = $state("");
  /** The events a task can be linked to, loaded each time the dialog opens. */
  let events = $state<Event[]>([]);

  let zoneProblem = $state<string | null>(null);
  let defaultZone = $derived(app.settings.defaultZone ?? "");

  let adding = $derived(app.taskEditor?.mode === "new");

  $effect(() => {
    const state = app.taskEditor;
    if (state && dialog && !dialog.open) {
      fill(state);
      dialog.showModal();
    }
    if (!state && dialog?.open) dialog.close();
  });

  function fill(state: TaskEditorState) {
    zoneProblem = null;
    call(commands.listEvents())
      .then((loaded) => (events = loaded))
      .catch((error) => app.fail(error));
    if (state.mode === "edit") {
      const task = state.task;
      title = task.title;
      notes = task.notes;
      scopeId = task.scopeId;
      date = task.due?.date ?? "";
      time = task.due?.time ?? "";
      zone = task.due?.zone ?? "";
      startDate = task.startDate ?? "";
      eventId = task.eventId ?? "";
    } else {
      title = "";
      notes = "";
      scopeId = state.scopeId ?? app.scopes.find((scope) => scope.isInbox)?.id ?? "";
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

  let valid = $derived(title.trim() !== "" && zoneProblem === null);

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
            scopeId,
            due,
            startDate: startDate || null,
            eventId: eventId || null,
          })
        : await addTask({
            title,
            scopeId,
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

<dialog bind:this={dialog} onclose={() => (app.taskEditor = null)} aria-labelledby="editor-title">
  <form onsubmit={save}>
    <h2 id="editor-title">{adding ? "New task" : "Edit task"}</h2>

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
      <legend>Due</legend>
      <div class="when">
        <DateField bind:value={() => date, setDate} label="Due date" />
        <TimeField bind:value={() => time, setTime} label="Due time" />
      </div>

      {#if date && time}
        <ZoneChoice
          bind:value={zone}
          bind:problem={zoneProblem}
          pinned={`Due at ${time} in ${zone}`}
        />
      {/if}
    </fieldset>

    <fieldset>
      <legend>Hide until</legend>
      <DateField bind:value={startDate} label="Hide until" addLabel="Add start date" />
      <p class="hint">Optional. The task stays out of Upcoming before this day.</p>
    </fieldset>

    {#if events.length > 0}
      <label class="field">
        <span>Event</span>
        <select bind:value={eventId}>
          <option value="">None</option>
          {#each events as event (event.id)}
            <option value={event.id}>
              {event.title} · {eventDates(event, localToday())}
            </option>
          {/each}
        </select>
        <span class="hint">A task that belongs to an event is deleted along with it.</span>
      </label>
    {/if}

    <label class="field">
      <span>Notes</span>
      <textarea class="notes" rows="6" bind:value={notes}></textarea>
    </label>

    <div class="actions">
      {#if !adding}
        <button class="button danger" type="button" onclick={remove}>Delete</button>
      {/if}
      <span class="spacer"></span>
      <button class="button" type="button" onclick={() => (app.taskEditor = null)}>Cancel</button>
      <button class="button primary" type="submit" disabled={!valid || busy}>
        {adding ? "Add task" : "Save"}
      </button>
    </div>
  </form>
  <Toast layer="task" />
</dialog>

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

  .when {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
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
