<script lang="ts">
  import { goto } from "$app/navigation";
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { deleteScope, moveScope, moveTask } from "#lib/actions.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Task } from "#lib/bindings.ts";
  import ConfirmDialog from "#lib/components/ConfirmDialog.svelte";
  import ScopeDialog from "#lib/components/ScopeDialog.svelte";
  import TaskRow from "#lib/components/TaskRow.svelte";
  import { localToday } from "#lib/dates.ts";
  import { Button } from "#lib/components/ui/button/index.ts";
  import { Checkbox } from "#lib/components/ui/checkbox/index.ts";
  import ArrowDownIcon from "@lucide/svelte/icons/arrow-down";
  import ArrowUpIcon from "@lucide/svelte/icons/arrow-up";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  let id = $derived(page.params.id ?? "");
  let scope = $derived(app.scopes.find((candidate) => candidate.id === id));
  // The Inbox always comes first; the others can be reordered among themselves.
  let movable = $derived(app.scopes.filter((candidate) => !candidate.isInbox));
  let place = $derived(movable.findIndex((candidate) => candidate.id === id));

  let tasks = $state<Task[]>([]);
  // Only for wording dates ("Mon 14 Dec" or with the year).
  const today = localToday();
  let showCompleted = $state(false);
  let renaming = $state(false);
  let confirmingDelete = $state(false);

  let open = $derived(tasks.filter((task) => !task.completed));
  let completed = $derived(tasks.filter((task) => task.completed));

  $effect(() => {
    void app.revision;
    if (!scope) return;
    call(commands.scopeTasks(scope.id, showCompleted))
      .then((loaded) => (tasks = loaded))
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
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={`Add task to ${scope.name}`}
        title="Add task"
        onclick={() => (app.taskEditor = { mode: "new", scopeId: scope.id, date: null })}
      >
        <PlusIcon />
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={`Rename ${scope.name}`}
        title="Rename scope"
        onclick={() => (renaming = true)}
      >
        <PencilIcon />
      </Button>
      <span class="flex-1"></span>
      {#if !scope.isInbox}
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Move scope up"
          title="Move scope up"
          disabled={place <= 0}
          onclick={() => shift(-1)}
        >
          <ArrowUpIcon />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Move scope down"
          title="Move scope down"
          disabled={place >= movable.length - 1}
          onclick={() => shift(1)}
        >
          <ArrowDownIcon />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          class="text-destructive hover:text-destructive"
          aria-label={`Delete ${scope.name}`}
          title="Delete scope"
          onclick={() => (confirmingDelete = true)}
        >
          <Trash2Icon />
        </Button>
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

    <label class="text-muted-foreground flex cursor-pointer items-center gap-2 px-2">
      <Checkbox bind:checked={showCompleted} />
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
    <h1 class="text-xl font-semibold tracking-tight">This scope no longer exists</h1>
    <p><a class="underline underline-offset-4" href={resolve("/")}>Back to the calendar</a></p>
  </div>
{/if}
