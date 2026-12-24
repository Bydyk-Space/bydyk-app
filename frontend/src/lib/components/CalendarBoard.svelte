<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import { parseDate } from "@internationalized/date";
  import CalendarDaysIcon from "@lucide/svelte/icons/calendar-days";
  import ChevronLeftIcon from "@lucide/svelte/icons/chevron-left";
  import ChevronRightIcon from "@lucide/svelte/icons/chevron-right";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import { replanTask, rescheduleTask } from "#lib/actions.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Calendar as CalendarDays, type Space } from "#lib/bindings.ts";
  import { calendar as shown, clock, type CalendarView } from "#lib/calendar.svelte.ts";
  import AddMenu from "./AddMenu.svelte";
  import { lines } from "#lib/lines.ts";
  import CalendarDeadline from "./CalendarDeadline.svelte";
  import DayHeading from "./DayHeading.svelte";
  import WeekSchedule from "./WeekSchedule.svelte";
  import { Checkbox } from "./ui/checkbox/index.ts";
  import { Label } from "./ui/label/index.ts";
  import CalendarEvent from "./CalendarEvent.svelte";
  import CalendarExternal from "./CalendarExternal.svelte";
  import CalendarTask from "./CalendarTask.svelte";
  import Segments from "./Segments.svelte";
  import SpaceIcon from "./SpaceIcon.svelte";
  import { Button } from "./ui/button/index.ts";
  import { Calendar } from "./ui/calendar/index.ts";
  import * as Popover from "./ui/popover/index.ts";
  import {
    addDays,
    dayOfMonth,
    longDate,
    monthGrid,
    monthTitle,
    periodTitle,
    shiftMonth,
    weekdayNames,
    weekdayNumber,
    weekRange,
  } from "#lib/dates.ts";
  import { drag } from "#lib/drag.svelte.ts";

  // The calendar: one week as seven day columns, or one month as a grid of
  // whole weeks. While it shows the current week or month it follows the
  // date: when a new one begins, it has moved on by itself. Rust decides what is on each day and in what order; this
  // lays the days out, moves between weeks and months, and opens the dialogs.
  // With `space` it is that space's own calendar: only its tasks and events,
  // whether or not the space is switched on in the shared one.
  let { space }: { space?: Space } = $props();

  const WEEK = 7;

  const views: { value: CalendarView; label: string }[] = [
    { value: "week", label: "Week" },
    { value: "month", label: "Month" },
  ];

  let weekStart = $derived(weekdayNumber(app.settings.weekStart));
  /** A day of the week or month on screen. */
  let date = $derived(shown.date ?? clock.today);
  let month = $derived(date.slice(0, 7));
  let range = $derived(
    shown.view === "week" ? weekRange(date, weekStart) : monthGrid(month, weekStart),
  );
  let title = $derived(
    shown.view === "week" ? periodTitle(range.from, range.to) : monthTitle(month),
  );

  let days = $state<CalendarDays | null>(null);
  let today = $derived(clock.today);
  /** The day a dragged task is currently over. */
  let dropDay = $state<string | null>(null);
  let picking = $state(false);

  $effect(() => {
    void app.revision;
    // A new day changes what is overdue and what is carried on today, on
    // whichever days are on screen.
    void clock.today;
    call(commands.calendar(range.from, range.to, space?.id ?? null))
      .then((loaded) => (days = loaded))
      .catch((error) => app.fail(error));
  });

  // Tasks and events can each be left out as a whole, with the boxes beside
  // the dates. Everything that is not a task counts as an event.
  let kept = $derived(
    days
      ? days.days.map((day) => ({
          ...day,
          entries: day.entries.filter((entry) =>
            entry.kind === "task" ? shown.tasks : shown.events,
          ),
        }))
      : [],
  );
  let laid = $derived(kept.map((_, index) => lines(kept, index)));
  // With events alone, a week is drawn on a time grid, where each sits at
  // its hours; with tasks in it, a day is a list.
  // The grid needs the days side by side; a narrow window keeps the lists.
  const wide = new MediaQuery("min-width: 48rem");
  let schedule = $derived(shown.view === "week" && shown.events && !shown.tasks && wide.current);

  /** Whether `day` is in the week or month that is now. */
  function current(day: string): boolean {
    if (shown.view === "month") return day.slice(0, 7) === clock.today.slice(0, 7);
    const week = weekRange(clock.today, weekStart);
    return week.from <= day && day <= week.to;
  }

  /** Moves one week or one month back or forward. The current one is followed, not pinned. */
  function step(by: -1 | 1) {
    const day = shown.view === "week" ? addDays(date, WEEK * by) : `${shiftMonth(month, by)}-01`;
    shown.date = current(day) ? null : day;
  }

  /** Shows the week or month that contains the picked day. */
  function goTo(day: { toString(): string } | undefined) {
    if (day) shown.date = day.toString() === clock.today ? null : day.toString();
    picking = false;
  }

  function dragOver(event: DragEvent, date: string) {
    if (drag.taskId === null) return;
    event.preventDefault();
    dropDay = date;
  }

  function dragLeave(event: DragEvent, date: string) {
    const day = event.currentTarget as HTMLElement;
    const into = event.relatedTarget as Node | null;
    // Moving between a day's own children also fires "leave".
    if (dropDay === date && !(into && day.contains(into))) dropDay = null;
  }

  function drop(event: DragEvent, date: string) {
    dropDay = null;
    if (drag.taskId === null) return;
    event.preventDefault();
    // Dragged from the day set to work on it, that day moves; the due date stays.
    void (drag.planned ? replanTask(drag.taskId, date) : rescheduleTask(drag.taskId, date));
    drag.taskId = null;
  }
</script>

<svelte:head>
  <title>{space ? `${space.name} · ${title}` : title} · Bydyk</title>
</svelte:head>

<!-- Nothing here is text to select: a right click opens a menu and must not
     pick the word under the pointer, as WebKit otherwise does. -->
<div class="page max-w-none! select-none">
  <div class="page-header">
    <!-- Moving about first, then what is on screen: the space, if one is
         picked, and the week or month. -->
    <Segments
      class="w-36"
      value={shown.view}
      options={views}
      label="Calendar view"
      onchange={(view) => (shown.view = view)}
    />

    <span class="flex items-center gap-1">
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={shown.view === "week" ? "Previous week" : "Previous month"}
        title={shown.view === "week" ? "Previous week" : "Previous month"}
        onclick={() => step(-1)}
      >
        <ChevronLeftIcon />
      </Button>
      <!-- A click picks a date; a double click goes back to today. -->
      <Popover.Root bind:open={picking}>
        <Popover.Trigger>
          {#snippet child({ props })}
            <Button
              {...props}
              variant="outline"
              size="icon-sm"
              aria-label="Go to date"
              title="Go to date · double-click for today"
              ondblclick={() => {
                picking = false;
                shown.date = null;
              }}
            >
              <CalendarDaysIcon />
            </Button>
          {/snippet}
        </Popover.Trigger>
        <Popover.Content class="w-auto p-0" align="start">
          <Calendar
            type="single"
            value={parseDate(date)}
            onValueChange={goTo}
            preventDeselect
            weekStartsOn={weekStart}
            locale={navigator.language}
          />
        </Popover.Content>
      </Popover.Root>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={shown.view === "week" ? "Next week" : "Next month"}
        title={shown.view === "week" ? "Next week" : "Next month"}
        onclick={() => step(1)}
      >
        <ChevronRightIcon />
      </Button>
    </span>
    <span class="flex-1"></span>

    <!-- What kinds of thing the calendar holds: each can be left out as a whole. -->
    <span class="mr-3 flex items-center gap-4" role="group" aria-label="Show in the calendar">
      <Label class="cursor-pointer font-normal">
        <Checkbox bind:checked={shown.events} />
        Events
      </Label>
      <Label class="cursor-pointer font-normal">
        <Checkbox bind:checked={shown.tasks} />
        Tasks
      </Label>
    </span>

    {#if space}
      <h1 class="flex items-center gap-2.5">
        <SpaceIcon icon={space.icon} class="size-5" />
        {space.name}
      </h1>
      <span class="text-muted-foreground">{title}</span>
    {:else}
      <h1>{title}</h1>
    {/if}
    {#if space}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={`Edit ${space.name}`}
        title="Space settings"
        onclick={() => (app.spaceSettings = space.id)}
      >
        <PencilIcon />
      </Button>
    {/if}
  </div>

  {#if days && schedule}
    <WeekSchedule days={kept} {today} {space} />
  {:else if days && shown.view === "week"}
    <!-- Seven columns on a wide window; one day under another on a narrow one. -->
    <div
      class="bg-card grid grid-cols-1 overflow-hidden rounded-lg border md:min-h-[calc(100dvh-9rem)] md:grid-cols-7"
    >
      {#each days.days as day, index (day.date)}
        <section
          class={[
            "group/day flex min-w-0 flex-col border-b last:border-b-0 md:border-r md:border-b-0 md:last:border-r-0",
            dropDay === day.date && "bg-muted ring-ring ring-2 ring-inset",
          ]}
          aria-label={longDate(day.date)}
          ondragover={(event) => dragOver(event, day.date)}
          ondragleave={(event) => dragLeave(event, day.date)}
          ondrop={(event) => drop(event, day.date)}
        >
          <DayHeading date={day.date} {today} spaceId={space?.id} />
          <ul class="flex min-h-12 flex-1 flex-col gap-1 p-1">
            {#each laid[index] ?? [] as { entry, standIn, key } (key)}
              {#if entry.kind === "event"}
                <CalendarEvent {entry} {standIn} variant="card" />
              {:else if entry.kind === "external"}
                <CalendarExternal {entry} {standIn} variant="card" />
              {:else if entry.kind === "deadline"}
                <CalendarDeadline {entry} variant="card" />
              {:else}
                <CalendarTask
                  task={entry.task}
                  planned={entry.planned}
                  occurrence={entry.occurrence ?? null}
                  working={entry.working}
                  {today}
                  variant="card"
                />
              {/if}
            {/each}
          </ul>
        </section>
      {/each}
    </div>
  {:else if days}
    <!-- As tall as the window allows, like the week: the weeks share the height. -->
    <div class="bg-card flex min-h-[calc(100dvh-9rem)] flex-col overflow-hidden rounded-lg border">
      <div
        class="bg-muted/50 text-muted-foreground grid grid-cols-7 border-b text-xs font-medium"
        aria-hidden="true"
      >
        {#each weekdayNames(weekStart) as name (name)}
          <span class="px-2 py-1">{name}</span>
        {/each}
      </div>

      <!-- The grid's own lines: no right edge on the last column, no bottom
           edge on the last row. -->
      <div
        class="grid flex-1 auto-rows-[minmax(4.5rem,1fr)] grid-cols-7 md:auto-rows-[minmax(6.5rem,1fr)]"
      >
        {#each days.days as day, index (day.date)}
          {const outside = $derived(day.date.slice(0, 7) !== month)}
          <section
            class={[
              "group/day flex min-w-0 flex-col border-r border-b nth-[7n]:border-r-0 nth-last-[-n+7]:border-b-0",
              outside && "bg-muted/40",
              dropDay === day.date && "bg-muted ring-ring ring-2 ring-inset",
            ]}
            aria-label={longDate(day.date)}
            ondragover={(event) => dragOver(event, day.date)}
            ondragleave={(event) => dragLeave(event, day.date)}
            ondrop={(event) => drop(event, day.date)}
          >
            <h2 class="flex items-center justify-between pt-1 pr-0.5 pl-1">
              <span
                class={[
                  "grid h-6 min-w-6 place-items-center rounded-full px-1 text-xs tabular-nums",
                  day.date === today
                    ? "bg-primary text-primary-foreground font-semibold"
                    : "text-muted-foreground",
                  outside && "opacity-60",
                ]}
              >
                {dayOfMonth(day.date)}
              </span>
              <AddMenu
                date={day.date}
                spaceId={space?.id}
                size="icon-xs"
                class="opacity-0 group-hover/day:opacity-100 focus-visible:opacity-100 aria-expanded:opacity-100 [@media(hover:none)]:opacity-100"
                label={`Add task or event on ${longDate(day.date)}`}
              />
            </h2>
            <ul class="flex flex-1 flex-col gap-0.5 p-1">
              {#each laid[index] ?? [] as { entry, standIn, key } (key)}
                {#if entry.kind === "event"}
                  <CalendarEvent {entry} {standIn} variant="chip" faded={outside} />
                {:else if entry.kind === "external"}
                  <CalendarExternal {entry} {standIn} variant="chip" faded={outside} />
                {:else if entry.kind === "deadline"}
                  <CalendarDeadline {entry} variant="chip" faded={outside} />
                {:else}
                  <CalendarTask
                    task={entry.task}
                    planned={entry.planned}
                    occurrence={entry.occurrence ?? null}
                    working={entry.working}
                    {today}
                    variant="chip"
                    faded={outside}
                  />
                {/if}
              {/each}
            </ul>
          </section>
        {/each}
      </div>
    </div>
  {/if}
</div>
