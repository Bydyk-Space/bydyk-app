<script lang="ts">
  import { rescheduleTask } from "#lib/actions.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Calendar } from "#lib/bindings.ts";
  import AddMenu from "#lib/components/AddMenu.svelte";
  import IconButton from "#lib/components/IconButton.svelte";
  import {
    dayOfMonth,
    localToday,
    longDate,
    monthGrid,
    monthTitle,
    shiftMonth,
    weekdayNames,
    weekdayNumber,
  } from "#lib/dates.ts";
  import { drag } from "#lib/drag.svelte.ts";
  import { conferenceStatusLabel } from "#lib/events.ts";

  // One month as a grid of whole weeks. Rust decides what is on each day and
  // in what order; this lays the days out and opens the dialogs.
  let weekStart = $derived(weekdayNumber(app.settings.weekStart));
  let weekdays = $derived(weekdayNames(weekStart));

  /** `YYYY-MM`. */
  let month = $state(localToday().slice(0, 7));
  let calendar = $state<Calendar | null>(null);
  /** The day a dragged task is currently over. */
  let dropDay = $state<string | null>(null);

  let grid = $derived(monthGrid(month, weekStart));

  $effect(() => {
    void app.revision;
    call(commands.calendar(grid.from, grid.to))
      .then((loaded) => (calendar = loaded))
      .catch((error) => app.fail(error));
  });

  function dragOver(event: DragEvent, date: string) {
    if (drag.taskId === null) return;
    event.preventDefault();
    dropDay = date;
  }

  function dragLeave(event: DragEvent, date: string) {
    const cell = event.currentTarget as HTMLElement;
    const into = event.relatedTarget as Node | null;
    // Moving between a cell's own children also fires "leave".
    if (dropDay === date && !(into && cell.contains(into))) dropDay = null;
  }

  function drop(event: DragEvent, date: string) {
    dropDay = null;
    if (drag.taskId === null) return;
    event.preventDefault();
    void rescheduleTask(drag.taskId, date);
    drag.taskId = null;
  }

  function dragStart(event: DragEvent, taskId: string, title: string) {
    drag.taskId = taskId;
    event.dataTransfer?.setData("text/plain", title);
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
  }
</script>

<svelte:head>
  <title>Calendar · Daybook</title>
</svelte:head>

<div class="page wide">
  <div class="page-header">
    <h1>{monthTitle(month)}</h1>
    <AddMenu date={calendar?.today ?? null} />
    <span class="spacer"></span>
    <IconButton
      icon="left"
      label="Previous month"
      onclick={() => (month = shiftMonth(month, -1))}
    />
    <button class="button" type="button" onclick={() => (month = localToday().slice(0, 7))}>
      Today
    </button>
    <IconButton icon="right" label="Next month" onclick={() => (month = shiftMonth(month, 1))} />
  </div>

  <div class="month">
    <div class="weekdays" aria-hidden="true">
      {#each weekdays as name (name)}
        <span>{name}</span>
      {/each}
    </div>

    {#if calendar}
      {@const today = calendar.today}
      <ul class="days">
        {#each calendar.days as day (day.date)}
          <li
            class="day"
            class:outside={day.date.slice(0, 7) !== month}
            class:today={day.date === today}
            class:drop-target={dropDay === day.date}
            ondragover={(event) => dragOver(event, day.date)}
            ondragleave={(event) => dragLeave(event, day.date)}
            ondrop={(event) => drop(event, day.date)}
          >
            <button
              class="number"
              type="button"
              aria-label={`${longDate(day.date)}: add an event`}
              title="Add an event on this day"
              onclick={() => (app.eventEditor = { mode: "new", date: day.date })}
            >
              {dayOfMonth(day.date)}
            </button>

            {#each day.entries as entry (entry.kind === "task" ? entry.task.id : entry.event.id)}
              {#if entry.kind === "event"}
                {@const event = entry.event}
                <button
                  class="chip event"
                  class:past={event.past}
                  class:continues={entry.day < entry.days}
                  class:continued={entry.day > 1}
                  type="button"
                  title={event.conference
                    ? `${event.title} · ${conferenceStatusLabel(event.conferenceStatus)}`
                    : event.title}
                  onclick={() => (app.eventEditor = { mode: "edit", event })}
                >
                  {#if entry.starts}
                    <span class="time">{entry.starts}</span>
                  {/if}
                  <span class="visually-hidden">Event:</span>
                  {event.title}
                </button>
              {:else}
                {@const task = entry.task}
                <button
                  class="chip task"
                  class:done={task.completed}
                  class:overdue={task.overdue}
                  type="button"
                  title={task.title}
                  draggable={!task.completed}
                  ondragstart={(event) => dragStart(event, task.id, task.title)}
                  ondragend={() => (drag.taskId = null)}
                  onclick={() => (app.taskEditor = { mode: "edit", task })}
                >
                  <span class="dot" aria-hidden="true"></span>
                  {#if task.localDue?.time}
                    <span class="time">{task.localDue.time}</span>
                  {/if}
                  <span class="visually-hidden">
                    {task.completed ? "Completed task:" : "Task:"}
                  </span>
                  {task.title}
                </button>
              {/if}
            {/each}
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <p class="hint">
    Click a day's number to add an event there. Drag a task onto another day to reschedule it.
  </p>
</div>

<style>
  .month {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }

  .weekdays,
  .days {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
  }

  .weekdays {
    border-bottom: 1px solid var(--border);
    background: var(--sunken);
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }

  .weekdays span {
    padding: 0.25rem 0.5rem;
  }

  .days {
    grid-auto-rows: minmax(6.5rem, auto);
  }

  .day {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0.25rem;
    border-right: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }

  .day:nth-child(7n) {
    border-right: 0;
  }

  .day:nth-last-child(-n + 7) {
    border-bottom: 0;
  }

  .day.outside {
    background: var(--bg);
  }

  .day.outside .number,
  .day.outside .chip {
    opacity: 0.55;
  }

  .day.drop-target {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 2px var(--accent);
  }

  .number {
    align-self: flex-start;
    min-width: 1.5rem;
    height: 1.5rem;
    padding: 0 0.25rem;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }

  .number:hover {
    background: var(--sunken);
    color: var(--accent);
  }

  .today .number {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 650;
  }

  .chip {
    display: flex;
    align-items: baseline;
    gap: 0.25rem;
    width: 100%;
    padding: 0.0625rem 0.375rem;
    border: 0;
    border-radius: 4px;
    background: none;
    font-size: 0.8125rem;
    line-height: 1.4;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }

  .chip .time {
    flex: none;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }

  .chip.event {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 550;
  }

  .chip.event .time {
    color: inherit;
    font-weight: 400;
  }

  /* An event that runs on into the next day, or came from the previous one,
     reaches the edge of its cell on that side. */
  .chip.event.continues {
    margin-right: -0.25rem;
    width: calc(100% + 0.25rem);
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }

  .chip.event.continued {
    margin-left: -0.25rem;
    width: calc(100% + 0.25rem);
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
  }

  .chip.event.continues.continued {
    width: calc(100% + 0.5rem);
  }

  .chip.event.past {
    opacity: 0.6;
  }

  .chip.task:hover {
    background: var(--sunken);
  }

  .dot {
    flex: none;
    align-self: center;
    width: 0.5rem;
    height: 0.5rem;
    border: 1.5px solid var(--border-strong);
    border-radius: 50%;
  }

  .chip.task.done {
    color: var(--text-muted);
    text-decoration: line-through;
  }

  .chip.task.done .dot {
    border-color: var(--accent);
    background: var(--accent);
  }

  .chip.task.overdue {
    color: var(--danger);
  }

  @media (max-width: 45rem) {
    .days {
      grid-auto-rows: minmax(4.5rem, auto);
    }

    .chip .time {
      display: none;
    }
  }
</style>
