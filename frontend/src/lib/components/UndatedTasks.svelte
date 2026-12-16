<script lang="ts">
  import { moveTask } from "#lib/actions.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Space, type Task } from "#lib/bindings.ts";
  import { localToday } from "#lib/dates.ts";
  import TaskRow from "./TaskRow.svelte";

  // A space's open tasks that have no due date, in their manual order. They
  // have no day in the calendar, so this list under it is where they live.
  // Nothing is shown when there are none.
  let { space }: { space: Space } = $props();

  let tasks = $state<Task[]>([]);
  const today = localToday();

  $effect(() => {
    void app.revision;
    call(commands.spaceTasks(space.id, false))
      .then((loaded) => (tasks = loaded.filter((task) => !task.due)))
      .catch((error) => app.fail(error));
  });

  /** Moves the task at `index` one place up or down among these. */
  function shift(index: number, by: -1 | 1) {
    const task = tasks[index];
    if (!task) return;
    const before = by === -1 ? tasks[index - 1] : tasks[index + 2];
    void moveTask(task.id, before?.id ?? null);
  }
</script>

{#if tasks.length > 0}
  <section class="page mt-6" aria-labelledby="undated-title">
    <h2 class="section-title" id="undated-title"><strong>No date</strong></h2>
    <ul>
      {#each tasks as task, index (task.id)}
        <TaskRow
          {task}
          {today}
          ondropon={(dragged) => moveTask(dragged, task.id)}
          onmoveup={index > 0 ? () => shift(index, -1) : undefined}
          onmovedown={index < tasks.length - 1 ? () => shift(index, 1) : undefined}
        />
      {/each}
    </ul>
  </section>
{/if}
