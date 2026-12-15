<script lang="ts">
  import { goto } from "$app/navigation";
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { deleteScope, moveScope, moveTask } from "#lib/actions.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Task } from "#lib/bindings.ts";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import IconButton from "#lib/components/IconButton.svelte";
  import ScopeDialog from "#lib/components/ScopeDialog.svelte";
  import TaskRow from "#lib/components/TaskRow.svelte";

  let id = $derived(page.params.id ?? "");
  let scope = $derived(app.scopes.find((candidate) => candidate.id === id));
  // The Inbox always comes first; the others can be reordered among themselves.
  let movable = $derived(app.scopes.filter((candidate) => !candidate.isInbox));
  let place = $derived(movable.findIndex((candidate) => candidate.id === id));

  let tasks = $state<Task[]>([]);
  let today = $state("");
  let showCompleted = $state(false);
  let renaming = $state(false);
  let confirmingDelete = $state(false);

  let open = $derived(tasks.filter((task) => !task.completed));
  let completed = $derived(tasks.filter((task) => task.completed));

  $effect(() => {
    void app.revision;
    if (!scope) return;
    Promise.all([call(commands.scopeTasks(scope.id, showCompleted)), call(commands.upcoming())])
      .then(([loaded, upcoming]) => {
        tasks = loaded;
        today = upcoming.today;
      })
      .catch((error) => app.fail(error));
  });

  /** Moves the scope one place up or down among the reorderable scopes. */
  function shift(by: -1 | 1) {
    if (!scope) return;
    const before = by === -1 ? movable[place - 1] : movable[place + 2];
    void moveScope(scope.id, before?.id ?? null);
  }

  async function remove() {
    if (!scope) return;
    if (await deleteScope(scope)) await goto(resolve("/"));
  }

  /** Moves the open task at `index` one place up or down. */
  function shiftTask(index: number, by: -1 | 1) {
    const task = open[index];
    if (!task) return;
    const before = by === -1 ? open[index - 1] : open[index + 2];
    void moveTask(task.id, before?.id ?? null);
  }
</script>

<svelte:head>
  <title>{scope?.name ?? "Scope"} · Daybook</title>
</svelte:head>

{#if scope}
  <div class="page">
    <div class="page-header">
      <h1>{scope.name}</h1>
      <IconButton
        icon="plus"
        label={`Add task to ${scope.name}`}
        onclick={() => (app.taskEditor = { mode: "new", scopeId: scope.id, date: null })}
      />
      <IconButton icon="pencil" label={`Rename ${scope.name}`} onclick={() => (renaming = true)} />
      <span class="spacer"></span>
      {#if !scope.isInbox}
        <button
          class="button"
          type="button"
          aria-label="Move scope up"
          disabled={place <= 0}
          onclick={() => shift(-1)}
        >
          ↑
        </button>
        <button
          class="button"
          type="button"
          aria-label="Move scope down"
          disabled={place >= movable.length - 1}
          onclick={() => shift(1)}
        >
          ↓
        </button>
        <button class="button danger" type="button" onclick={() => (confirmingDelete = true)}>
          Delete
        </button>
      {/if}
    </div>

    {#if open.length > 0}
      <ul>
        {#each open as task, index (task.id)}
          <TaskRow
            {task}
            {today}
            showDate
            ondropon={(dragged) => moveTask(dragged, task.id)}
            onmoveup={index > 0 ? () => shiftTask(index, -1) : undefined}
            onmovedown={index < open.length - 1 ? () => shiftTask(index, 1) : undefined}
          />
        {/each}
      </ul>
    {:else}
      <p class="empty">No open tasks.</p>
    {/if}

    <label class="toggle">
      <input type="checkbox" bind:checked={showCompleted} />
      Show completed
    </label>

    {#if showCompleted && completed.length > 0}
      <ul>
        {#each completed as task (task.id)}
          <TaskRow {task} {today} showDate />
        {/each}
      </ul>
    {:else if showCompleted}
      <p class="empty">Nothing completed yet.</p>
    {/if}
  </div>

  <ScopeDialog bind:open={renaming} {scope} />

  <ConfirmDialog
    bind:open={confirmingDelete}
    title={`Delete ${scope.name}?`}
    confirmLabel="Delete scope"
    onconfirm={remove}
  >
    {#if scope.openTasks === 0}
      The scope and any completed tasks in it move to the Trash.
    {:else}
      The scope and its {scope.openTasks} open {scope.openTasks === 1 ? "task" : "tasks"} move to the
      Trash, along with any completed ones.
    {/if}
    {#if scope.events === 1}
      Its 1 event goes too, with the tasks that belong to it.
    {:else if scope.events > 1}
      Its {scope.events} events go too, with the tasks that belong to them.
    {/if}
    You can restore them for 30 days.
  </ConfirmDialog>
{:else}
  <div class="page">
    <h1>This scope no longer exists</h1>
    <p><a href={resolve("/")}>Back to Upcoming</a></p>
  </div>
{/if}

<style>
  .toggle {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0 0.5rem;
    color: var(--text-muted);
    cursor: pointer;
  }

  .toggle input {
    margin: 0;
    accent-color: var(--accent);
  }
</style>
