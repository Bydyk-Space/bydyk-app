<script lang="ts">
  import { completeTask, reopenTask } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import type { Task } from "#lib/bindings.ts";
  import { shortDate } from "#lib/dates.ts";
  import { drag } from "#lib/drag.svelte.ts";

  type Props = {
    task: Task;
    /** `YYYY-MM-DD`, for wording dates relative to now. */
    today: string;
    /** Show which scope the task is in (lists that mix scopes). */
    showScope?: boolean;
    /** Show the due date as well as the time (lists not grouped by day). */
    showDate?: boolean;
    /** Show the event the task belongs to (everywhere but the event's own list). */
    showEvent?: boolean;
    /** Called with a dragged task's id when it is dropped on this row. */
    ondropon?: (taskId: string) => void;
    onmoveup?: () => void;
    onmovedown?: () => void;
  };

  let {
    task,
    today,
    showScope = false,
    showDate = false,
    showEvent = true,
    ondropon,
    onmoveup,
    onmovedown,
  }: Props = $props();

  let scopeName = $derived(app.scopes.find((scope) => scope.id === task.scopeId)?.name ?? "");
  let dropTarget = $state(false);
  let accepts = $derived(ondropon !== undefined && drag.taskId !== null && drag.taskId !== task.id);

  let when = $derived.by(() => {
    const due = task.localDue;
    if (!due) return null;
    const parts = [];
    if (showDate) parts.push(shortDate(due.date, today));
    if (due.time) parts.push(due.time);
    return parts.length > 0 ? parts.join(", ") : null;
  });

  // A time pinned to another zone is shown in local time; say what was entered.
  let entered = $derived(
    task.due?.zone ? `Entered as ${task.due.time} ${task.due.zone}` : undefined,
  );

  function toggle() {
    void (task.completed ? reopenTask(task) : completeTask(task));
  }

  function dragStart(event: DragEvent) {
    drag.taskId = task.id;
    event.dataTransfer?.setData("text/plain", task.title);
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
  }

  function dragOver(event: DragEvent) {
    if (!accepts) return;
    event.preventDefault();
    dropTarget = true;
  }

  function drop(event: DragEvent) {
    dropTarget = false;
    if (!accepts || drag.taskId === null) return;
    event.preventDefault();
    event.stopPropagation();
    ondropon?.(drag.taskId);
  }
</script>

<li
  class="row"
  class:done={task.completed}
  class:drop-target={dropTarget}
  draggable={!task.completed}
  ondragstart={dragStart}
  ondragend={() => (drag.taskId = null)}
  ondragover={dragOver}
  ondragleave={() => (dropTarget = false)}
  ondrop={drop}
>
  <button
    class="check"
    type="button"
    role="checkbox"
    aria-checked={task.completed}
    aria-label={task.completed ? `Mark ${task.title} as not done` : `Complete ${task.title}`}
    onclick={toggle}
  ></button>

  <button class="title" type="button" onclick={() => (app.taskEditor = { mode: "edit", task })}>
    {task.title}
  </button>

  <span class="meta">
    {#if task.deferred && task.startDate}
      <span class="tag">from {shortDate(task.startDate, today)}</span>
    {/if}
    {#if when}
      <span class="when" class:overdue={task.overdue} title={entered}>{when}</span>
    {/if}
    {#if showEvent && task.eventTitle}
      <span class="tag event" title="Belongs to this event">{task.eventTitle}</span>
    {/if}
    {#if showScope && scopeName}
      <span class="tag">{scopeName}</span>
    {/if}
  </span>

  {#if onmoveup || onmovedown}
    <span class="moves">
      <button
        type="button"
        aria-label={`Move ${task.title} up`}
        disabled={!onmoveup}
        onclick={onmoveup}
      >
        ↑
      </button>
      <button
        type="button"
        aria-label={`Move ${task.title} down`}
        disabled={!onmovedown}
        onclick={onmovedown}
      >
        ↓
      </button>
    </span>
  {/if}
</li>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    min-height: 2.5rem;
    padding: 0.25rem 0.5rem;
    border-top: 2px solid transparent;
    border-radius: var(--radius-small);
  }

  .row:hover,
  .row:focus-within {
    background: var(--sunken);
  }

  .row.drop-target {
    border-top-color: var(--accent);
    border-radius: 0;
  }

  .check {
    flex: none;
    width: 1.125rem;
    height: 1.125rem;
    padding: 0;
    border: 1.5px solid var(--border-strong);
    border-radius: 50%;
    background: var(--surface);
    cursor: pointer;
  }

  .check:hover {
    border-color: var(--accent);
  }

  .check[aria-checked="true"] {
    border-color: var(--accent);
    background: var(--accent);
    box-shadow: inset 0 0 0 2.5px var(--surface);
  }

  .title {
    flex: 1;
    min-width: 0;
    padding: 0.25rem 0;
    border: 0;
    background: none;
    text-align: left;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .done .title {
    color: var(--text-muted);
    text-decoration: line-through;
  }

  .meta {
    flex: none;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }

  .when.overdue {
    color: var(--danger);
    font-weight: 600;
  }

  .tag {
    padding: 0.0625rem 0.4375rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    white-space: nowrap;
  }

  .tag.event {
    max-width: 10rem;
    overflow: hidden;
    text-overflow: ellipsis;
    border-color: transparent;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .moves {
    flex: none;
    display: flex;
    gap: 0.125rem;
    opacity: 0;
  }

  .row:hover .moves,
  .row:focus-within .moves {
    opacity: 1;
  }

  .moves button {
    width: 1.625rem;
    height: 1.625rem;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-small);
    background: var(--surface);
    color: var(--text-muted);
    cursor: pointer;
  }

  .moves button:disabled {
    opacity: 0.35;
    cursor: default;
  }

  @media (max-width: 30rem) {
    .row {
      flex-wrap: wrap;
    }

    .meta {
      flex-basis: 100%;
      padding-left: 1.75rem;
    }

    .moves {
      opacity: 1;
    }
  }
</style>
