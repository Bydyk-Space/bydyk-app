<script lang="ts">
  import { completeTask, reopenTask } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import { daysBetween, shortDate } from "#lib/dates.ts";
  import { spaceTone } from "#lib/spaces.ts";
  import type { Task } from "#lib/bindings.ts";
  import { drag } from "#lib/drag.svelte.ts";
  import { openTaskMenu } from "#lib/menu.svelte.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";

  // A task in the calendar: on its due day, where it can be dragged to
  // another day, or (`working`) carried on today while it is being worked on
  // or overdue, where it says when it is due. A dot in the space's color
  // marks it, hollow while open and filled once done, when the title is
  // crossed out too. As a card (week view) the dot ticks it off in place and
  // the time or deadline sits above the title; as a chip (month view) it is
  // one short line.
  let {
    task,
    variant,
    working = false,
    today = "",
    faded = false,
  }: {
    task: Task;
    variant: "card" | "chip";
    /** On today as work in hand; its deadline is another day. */
    working?: boolean;
    /** `YYYY-MM-DD`, to word the deadline of a task carried on today. */
    today?: string;
    /** Drawn lighter: a day outside the month on screen. */
    faded?: boolean;
  } = $props();

  let spaceName = $derived(app.spaces.find((space) => space.id === task.spaceId)?.name ?? "");
  let time = $derived(task.localDue?.time ? clock(task.localDue.time) : null);
  /** "Due: Fri, Dec 18" or "Overdue: 3 days", for a task carried on today. */
  let deadline = $derived.by(() => {
    const due = task.localDue?.date;
    if (!working || !due || !today) return null;
    const late = daysBetween(due, today);
    if (late > 0 && !task.completed) return `Overdue: ${late} ${late === 1 ? "day" : "days"}`;
    return `Due: ${shortDate(due, today)}`;
  });
  // What a card says above the title: the time or the deadline, and the
  // event it belongs to.
  let detail = $derived([deadline ?? time, task.eventTitle].filter((part) => part).join(" · "));
  let tooltip = $derived([task.title, deadline, spaceName].filter((part) => part).join(" · "));
  let late = $derived(deadline?.startsWith("Overdue") ?? false);
  let color = $derived(spaceTone(task.spaceId));
  let draggable = $derived(!task.completed && !working);

  function toggle() {
    void (task.completed ? reopenTask(task) : completeTask(task));
  }

  function edit() {
    app.taskEditor = { mode: "edit", task };
  }

  function dragStart(event: DragEvent) {
    drag.taskId = task.id;
    event.dataTransfer?.setData("text/plain", task.title);
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
  }
</script>

{#if variant === "card"}
  <li
    class={["hover:bg-muted flex items-start gap-1.5 rounded-md px-2 py-1", faded && "opacity-60"]}
    {draggable}
    ondragstart={dragStart}
    ondragend={() => (drag.taskId = null)}
    oncontextmenu={(event) => openTaskMenu(event, task)}
  >
    <!-- The size of the dot on an event, with room around it to hit. Level
         with the first line, which is smaller when it is the time or deadline. -->
    <Checkbox
      class={[
        "relative size-2 rounded-full border-[1.5px] shadow-none after:absolute after:-inset-2 [&_svg]:hidden",
        detail ? "mt-1" : "mt-1.5",
      ]}
      style={`border-color: ${color}; background-color: ${task.completed ? color : "transparent"}`}
      checked={task.completed}
      onCheckedChange={toggle}
      aria-label={task.completed ? `Mark ${task.title} as not done` : `Complete ${task.title}`}
      title={task.completed ? "Mark as not done" : "Mark as done"}
    />
    <button
      class="min-w-0 flex-1 cursor-pointer text-left"
      type="button"
      title={tooltip}
      onclick={edit}
    >
      {#if detail}
        <span
          class={[
            "block truncate text-xs tabular-nums",
            task.completed && "line-through",
            late ? "text-destructive" : "text-muted-foreground",
          ]}
        >
          {detail}
        </span>
      {/if}
      <span
        class={[
          "block leading-5 wrap-anywhere",
          task.completed && "text-muted-foreground line-through",
          task.overdue && "text-destructive",
        ]}
      >
        <span class="sr-only">{task.completed ? "Completed task:" : "Task:"}</span>
        {task.title}
      </span>
    </button>
  </li>
{:else}
  <li class="contents">
    <button
      class={[
        "hover:bg-muted flex cursor-pointer items-baseline gap-1 overflow-hidden rounded px-1.5 py-px text-left text-xs leading-5",
        task.completed && "text-muted-foreground line-through",
        task.overdue && "text-destructive",
        faded && "opacity-60",
      ]}
      type="button"
      title={tooltip}
      {draggable}
      ondragstart={dragStart}
      ondragend={() => (drag.taskId = null)}
      onclick={edit}
      oncontextmenu={(event) => openTaskMenu(event, task)}
    >
      <span
        class="size-2 shrink-0 self-center rounded-full border-[1.5px]"
        style:border-color={color}
        style:background-color={task.completed ? color : "transparent"}
        aria-hidden="true"
      ></span>
      {#if time && !working}
        <span class="text-muted-foreground hidden tabular-nums md:inline">{time}</span>
      {/if}
      <span class="sr-only">{task.completed ? "Completed task:" : "Task:"}</span>
      <span class="truncate">{task.title}</span>
    </button>
  </li>
{/if}
