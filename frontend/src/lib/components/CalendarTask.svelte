<script lang="ts">
  import { completeTask, reopenTask } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import { spaceTone } from "#lib/spaces.ts";
  import type { Task } from "#lib/bindings.ts";
  import { drag } from "#lib/drag.svelte.ts";
  import { Checkbox } from "./ui/checkbox/index.ts";

  // A task on its due day in the calendar. As a card (week view) it can be
  // ticked off in place; as a chip (month view) it is one short line. Either
  // can be dragged to another day.
  let {
    task,
    variant,
    faded = false,
  }: {
    task: Task;
    variant: "card" | "chip";
    /** Drawn lighter: a day outside the month on screen. */
    faded?: boolean;
  } = $props();

  let spaceName = $derived(app.spaces.find((space) => space.id === task.spaceId)?.name ?? "");
  let time = $derived(task.localDue?.time ? clock(task.localDue.time) : null);
  // What a card says under the title: the time, and the event it belongs to.
  let detail = $derived([time, task.eventTitle].filter((part) => part).join(" · "));
  let tooltip = $derived(spaceName ? `${task.title} · ${spaceName}` : task.title);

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
    class={["hover:bg-muted flex items-start gap-1.5 rounded-md px-1 py-1", faded && "opacity-60"]}
    draggable={!task.completed}
    ondragstart={dragStart}
    ondragend={() => (drag.taskId = null)}
  >
    <Checkbox
      class="mt-0.5 rounded-full border-[1.5px]"
      style={task.completed ? undefined : `border-color: ${spaceTone(task.spaceId)}`}
      checked={task.completed}
      onCheckedChange={toggle}
      aria-label={task.completed ? `Mark ${task.title} as not done` : `Complete ${task.title}`}
    />
    <button
      class="min-w-0 flex-1 cursor-pointer text-left"
      type="button"
      title={tooltip}
      onclick={edit}
    >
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
      {#if detail}
        <span class="text-muted-foreground block truncate text-xs tabular-nums">{detail}</span>
      {/if}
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
      draggable={!task.completed}
      ondragstart={dragStart}
      ondragend={() => (drag.taskId = null)}
      onclick={edit}
    >
      <span
        class={[
          "size-2 shrink-0 self-center rounded-full border-[1.5px]",
          task.completed && "border-primary bg-primary",
        ]}
        style:border-color={task.completed ? undefined : spaceTone(task.spaceId)}
        aria-hidden="true"
      ></span>
      {#if time}
        <span class="text-muted-foreground hidden tabular-nums md:inline">{time}</span>
      {/if}
      <span class="sr-only">{task.completed ? "Completed task:" : "Task:"}</span>
      <span class="truncate">{task.title}</span>
    </button>
  </li>
{/if}
