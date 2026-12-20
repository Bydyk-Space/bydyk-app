<script lang="ts">
  import { completeTask, reopenTask } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import type { Task } from "#lib/bindings.ts";
  import { shortDate } from "#lib/dates.ts";
  import { drag } from "#lib/drag.svelte.ts";
  import { openTaskMenu } from "#lib/menu.svelte.ts";
  import { tagNames } from "#lib/tags.ts";
  import ArrowDownIcon from "@lucide/svelte/icons/arrow-down";
  import ArrowUpIcon from "@lucide/svelte/icons/arrow-up";
  import TagMark from "./TagMark.svelte";
  import { Badge } from "./ui/badge/index.ts";
  import { Button } from "./ui/button/index.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";

  type Props = {
    task: Task;
    /** `YYYY-MM-DD`, for wording dates relative to now. */
    today: string;
    /** Show which space the task is in (lists that mix spaces). */
    showSpace?: boolean;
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
    showSpace = false,
    showDate = false,
    showEvent = true,
    ondropon,
    onmoveup,
    onmovedown,
  }: Props = $props();

  let spaceName = $derived(app.spaces.find((space) => space.id === task.spaceId)?.name ?? "");
  let dropTarget = $state(false);
  let accepts = $derived(ondropon !== undefined && drag.taskId !== null && drag.taskId !== task.id);

  let when = $derived.by(() => {
    const due = task.localDue;
    if (!due) return null;
    const parts = [];
    if (showDate) parts.push(shortDate(due.date, today));
    if (due.time) parts.push(clock(due.time));
    return parts.length > 0 ? parts.join(", ") : null;
  });

  // A time pinned to another zone is shown in local time; say what was entered.
  let entered = $derived(
    task.due?.zone && task.due.time
      ? `Entered as ${clock(task.due.time)} ${task.due.zone}`
      : undefined,
  );

  function toggle() {
    void (task.completed ? reopenTask(task) : completeTask(task));
  }

  function dragStart(event: DragEvent) {
    drag.taskId = task.id;
    drag.planned = false;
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
  class={[
    "group select-none hover:bg-muted/60 focus-within:bg-muted/60 flex min-h-10 flex-wrap items-center gap-x-2.5 gap-y-1 border-t-2 px-2 py-1 sm:flex-nowrap",
    dropTarget ? "border-t-primary" : "rounded-md border-t-transparent",
  ]}
  draggable={!task.completed}
  ondragstart={dragStart}
  ondragend={() => (drag.taskId = null)}
  ondragover={dragOver}
  ondragleave={() => (dropTarget = false)}
  ondrop={drop}
  oncontextmenu={(event) => openTaskMenu(event, task)}
>
  <Checkbox
    class="rounded-full"
    checked={task.completed}
    onCheckedChange={toggle}
    aria-label={task.completed ? `Mark ${task.title} as not done` : `Complete ${task.title}`}
  />

  <button
    class={[
      "min-w-0 flex-1 cursor-pointer py-1 text-left wrap-anywhere",
      task.completed && "text-muted-foreground line-through",
    ]}
    type="button"
    onclick={() => (app.taskEditor = { mode: "edit", task })}
  >
    {task.title}
  </button>

  <span
    class="text-muted-foreground flex basis-full items-center gap-2 pl-6.5 text-xs tabular-nums sm:basis-auto sm:pl-0"
  >
    <span class="flex items-center" title={tagNames(task.tags)}>
      <TagMark tags={task.tags} />
      <span class="sr-only">Tags: {tagNames(task.tags)}</span>
    </span>
    {#if task.deferred && task.startDate}
      <Badge variant="outline">from {shortDate(task.startDate, today)}</Badge>
    {/if}
    {#if when}
      <span class={[task.overdue && "text-destructive font-semibold"]} title={entered}>{when}</span>
    {/if}
    {#if showEvent && task.eventTitle}
      <Badge variant="secondary" class="max-w-40" title="Belongs to this event">
        <span class="truncate">{task.eventTitle}</span>
      </Badge>
    {/if}
    {#if showSpace && spaceName}
      <Badge variant="outline">{spaceName}</Badge>
    {/if}
  </span>

  {#if onmoveup || onmovedown}
    <span
      class="flex gap-0.5 sm:opacity-0 sm:group-focus-within:opacity-100 sm:group-hover:opacity-100"
    >
      <Button
        variant="ghost"
        size="icon-xs"
        aria-label={`Move ${task.title} up`}
        disabled={!onmoveup}
        onclick={onmoveup}
      >
        <ArrowUpIcon />
      </Button>
      <Button
        variant="ghost"
        size="icon-xs"
        aria-label={`Move ${task.title} down`}
        disabled={!onmovedown}
        onclick={onmovedown}
      >
        <ArrowDownIcon />
      </Button>
    </span>
  {/if}
</li>
