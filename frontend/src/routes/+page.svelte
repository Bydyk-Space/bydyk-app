<script lang="ts">
  import { rescheduleTask } from "#lib/actions.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Upcoming } from "#lib/bindings.ts";
  import AddMenu from "#lib/components/AddMenu.svelte";
  import EventRow from "#lib/components/EventRow.svelte";
  import TaskRow from "#lib/components/TaskRow.svelte";
  import { dayName, shortDate } from "#lib/dates.ts";
  import { drag } from "#lib/drag.svelte.ts";

  let upcoming = $state<Upcoming | null>(null);
  /** The day a dragged task is currently over. */
  let dropDay = $state<string | null>(null);

  $effect(() => {
    void app.revision;
    call(commands.upcoming())
      .then((loaded) => (upcoming = loaded))
      .catch((error) => app.fail(error));
  });

  function dragOver(event: DragEvent, date: string) {
    if (drag.taskId === null) return;
    event.preventDefault();
    dropDay = date;
  }

  function dragLeave(event: DragEvent, date: string) {
    const section = event.currentTarget as HTMLElement;
    const into = event.relatedTarget as Node | null;
    // Moving between a section's own children also fires "leave".
    if (dropDay === date && !(into && section.contains(into))) dropDay = null;
  }

  function drop(event: DragEvent, date: string) {
    dropDay = null;
    if (drag.taskId === null) return;
    event.preventDefault();
    void rescheduleTask(drag.taskId, date);
    drag.taskId = null;
  }
</script>

<svelte:head>
  <title>Upcoming · Daybook</title>
</svelte:head>

<div class="page">
  <div class="page-header">
    <h1>Upcoming</h1>
    <!-- A new task or event starts on today unless changed in its dialog. -->
    <AddMenu date={upcoming?.today ?? null} />
  </div>

  {#if upcoming}
    {@const today = upcoming.today}

    {#if upcoming.overdue.length > 0}
      <section aria-labelledby="overdue-title">
        <h2 class="section-title overdue" id="overdue-title"><strong>Overdue</strong></h2>
        <ul>
          {#each upcoming.overdue as task (task.id)}
            <TaskRow {task} {today} showScope showDate />
          {/each}
        </ul>
      </section>
    {/if}

    {#each upcoming.days as day (day.date)}
      <section
        class="day"
        class:drop-target={dropDay === day.date}
        aria-label={dayName(day.date, today)}
        ondragover={(event) => dragOver(event, day.date)}
        ondragleave={(event) => dragLeave(event, day.date)}
        ondrop={(event) => drop(event, day.date)}
      >
        <h2 class="section-title">
          <strong>{dayName(day.date, today)}</strong>
          · {shortDate(day.date, today)}
        </h2>
        {#if day.entries.length > 0}
          <ul>
            {#each day.entries as entry (entry.kind === "task" ? entry.task.id : entry.event.id)}
              {#if entry.kind === "task"}
                <TaskRow task={entry.task} {today} showScope />
              {:else}
                <EventRow {entry} />
              {/if}
            {/each}
          </ul>
        {:else if day.date === today}
          <p class="empty">Nothing on today.</p>
        {/if}
      </section>
    {/each}

    <p class="hint tip">Drag a task onto another day to reschedule it.</p>
  {/if}
</div>

<style>
  .day {
    padding-bottom: 0.25rem;
    border-radius: var(--radius);
    outline: 2px solid transparent;
    outline-offset: 2px;
  }

  .day.drop-target {
    outline-color: var(--accent);
    background: var(--accent-soft);
  }

  .overdue strong {
    color: var(--danger);
  }

  .tip {
    padding: 0 0.5rem;
  }
</style>
