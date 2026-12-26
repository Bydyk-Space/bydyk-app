<script lang="ts">
  import { completeTask, reopenTask } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import { daysBetween, shortDate } from "#lib/dates.ts";
  import { dotStyle, tagNamesBeside } from "#lib/tags.ts";
  import type { Task } from "#lib/bindings.ts";
  import { drag } from "#lib/drag.svelte.ts";
  import { openTaskMenu } from "#lib/menu.svelte.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";

  // A task in the calendar: on its due day or (`planned`) on the day set to
  // work on it, where it can be dragged to another day, or (`working`)
  // on each of its days if it repeats (`occurrence`), where the dot ticks
  // off that day alone, or carried on today while it is being worked on
  // or overdue, where it says when it is due. A dot in the colors of its tags
  // marks it, hollow while open and filled once done, when the title is
  // crossed out too. As a card (week view) the dot ticks it off in place and
  // the time or deadline sits above the title; as a chip (month view) it is
  // one short line.
  let {
    task,
    variant,
    planned = false,
    occurrence = null,
    working = false,
    today = "",
    faded = false,
  }: {
    task: Task;
    variant: "card" | "chip";
    /** On the day set to work on it, at that time; its deadline may be another day. */
    planned?: boolean;
    /** `YYYY-MM-DD`: the day of a repeating task this is; done and missed are about it. */
    occurrence?: string | null;
    /** On today as work in hand; its deadline is another day. */
    working?: boolean;
    /** `YYYY-MM-DD`, to word the deadline of a task carried on today. */
    today?: string;
    /** Drawn lighter: a day outside the month on screen. */
    faded?: boolean;
  } = $props();

  let spaceName = $derived(app.spaces.find((space) => space.id === task.spaceId)?.name ?? "");
  // On the day set to work on it, the time is the one to work at.
  let at = $derived(planned ? task.localWork?.time : task.localDue?.time);
  let time = $derived(at ? clock(at) : null);
  /** "Due: Fri, Dec 18", said where the task sits at the time to work on it. */
  let dueNote = $derived.by(() => {
    const due = task.localDue;
    // The due date of a repeating task is only its last day.
    if (!planned || !due || occurrence) return null;
    const day = due.date === task.localWork?.date ? null : shortDate(due.date, today);
    const parts = [day, due.time ? clock(due.time) : null].filter((part) => part);
    return parts.length > 0 ? `Due: ${parts.join(", ")}` : null;
  });
  /** Days from today to the due date of a task carried on today; negative once overdue. */
  let daysLeft = $derived.by(() => {
    const due = task.localDue?.date;
    return working && due && today ? daysBetween(today, due) : null;
  });
  const days = (count: number) => `${count} ${count === 1 ? "day" : "days"}`;
  /** "Due: 3 days" or "Overdue: 3 days", for a task carried on today. */
  let deadline = $derived.by(() => {
    const due = task.localDue?.date;
    if (daysLeft === null || !due) return null;
    // Done, there is no time left to count: say when it was due.
    if (task.completed) return `Due: ${shortDate(due, today)}`;
    if (daysLeft < 0) return `Overdue: ${days(-daysLeft)}`;
    // Only a task due at a CFP deadline is carried on the day it is due:
    // that day has the deadline's marker, not the task.
    if (daysLeft === 0)
      return task.localDue?.time ? `Due: today, ${clock(task.localDue.time)}` : "Due: today";
    return `Due: ${days(daysLeft)}`;
  });
  /** Done, a task sits on the day it was done: the time it was due at may be another day's, so the due day is said in full. */
  let doneBefore = $derived(
    task.completed && !occurrence && task.localDue
      ? `Due: ${shortDate(task.localDue.date, today)}`
      : null,
  );
  // The nearer the deadline, the warmer the line: red with a day to go or
  // overdue, orange within three days, yellow within five, gray beyond.
  let urgency = $derived.by(() => {
    if (daysLeft === null || task.completed || daysLeft > 5) return "text-muted-foreground";
    if (daysLeft <= 1) return "text-destructive";
    if (daysLeft <= 3) return "text-orange-600 dark:text-orange-400";
    return "text-yellow-600 dark:text-yellow-400";
  });
  // What a card says above the title: the time or the deadline, and the
  // event it belongs to.
  let detail = $derived(
    [deadline ?? doneBefore ?? time, dueNote, task.eventTitle].filter((part) => part).join(" · "),
  );
  let repeats = $derived(
    task.repeat
      ? { daily: "Every day", weekdays: "Weekdays", weekly: "Every week" }[task.repeat]
      : null,
  );
  let tooltip = $derived(
    [task.title, repeats, deadline, dueNote, spaceName, tagNamesBeside(spaceName, task.tags)]
      .filter((part) => part)
      .join(" · "),
  );
  // The dot wears the tags' colors: an outline while open, filled once done.
  let dot = $derived(dotStyle(task.tags, task.completed));
  // Due at a conference's CFP deadline, it is the deadline that is moved, not the task.
  // The day to work on it is the task's own and can always be moved.
  // A repeating task has no one day to move.
  let draggable = $derived(
    !task.completed && !working && !occurrence && (planned || !task.dueAtCfp),
  );

  function toggle() {
    void (task.completed ? reopenTask(task, occurrence) : completeTask(task, occurrence));
  }

  function edit() {
    app.taskEditor = { mode: "edit", task };
  }

  function dragStart(event: DragEvent) {
    drag.taskId = task.id;
    drag.planned = planned;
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
    oncontextmenu={(event) => openTaskMenu(event, task, occurrence)}
  >
    <!-- The size of the dot on an event, with room around it to hit. Level
         with the first line, which is smaller when it is the time or deadline. -->
    <Checkbox
      class={[
        "relative size-2 rounded-full border-[1.5px] shadow-none after:absolute after:-inset-2 [&_svg]:hidden",
        detail ? "mt-1" : "mt-1.5",
      ]}
      style={dot}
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
          class={["block truncate text-xs tabular-nums", task.completed && "line-through", urgency]}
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
      oncontextmenu={(event) => openTaskMenu(event, task, occurrence)}
    >
      <span
        class="size-2 shrink-0 self-center rounded-full border-[1.5px]"
        style={dot}
        aria-hidden="true"
      ></span>
      {#if time && !working && !doneBefore}
        <span
          class="text-muted-foreground hidden shrink-0 whitespace-nowrap tabular-nums md:inline"
        >
          {time}
        </span>
      {/if}
      <span class="sr-only">{task.completed ? "Completed task:" : "Task:"}</span>
      <span class="truncate">{task.title}</span>
    </button>
  </li>
{/if}
