<script lang="ts">
  import { parseDate } from "@internationalized/date";
  import CalendarDaysIcon from "@lucide/svelte/icons/calendar-days";
  import ChevronLeftIcon from "@lucide/svelte/icons/chevron-left";
  import ChevronRightIcon from "@lucide/svelte/icons/chevron-right";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import { replanTask, rescheduleTask } from "#lib/actions.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import {
    commands,
    type Calendar as CalendarDays,
    type Entry,
    type Space,
  } from "#lib/bindings.ts";
  import { calendar as shown, type CalendarView } from "#lib/calendar.svelte.ts";
  import AddMenu from "./AddMenu.svelte";
  import CalendarEvent from "./CalendarEvent.svelte";
  import CalendarExternal from "./CalendarExternal.svelte";
  import CalendarTask from "./CalendarTask.svelte";
  import Segments from "./Segments.svelte";
  import SpaceMark from "./SpaceMark.svelte";
  import { Button } from "./ui/button/index.ts";
  import { Calendar } from "./ui/calendar/index.ts";
  import * as Popover from "./ui/popover/index.ts";
  import {
    addDays,
    dayOfMonth,
    localToday,
    longDate,
    monthGrid,
    monthTitle,
    periodTitle,
    shiftMonth,
    weekdayName,
    weekdayNames,
    weekdayNumber,
    weekRange,
  } from "#lib/dates.ts";
  import { drag } from "#lib/drag.svelte.ts";

  // The calendar: one week as seven day columns, or one month as a grid of
  // whole weeks. Rust decides what is on each day and in what order; this
  // lays the days out, moves between weeks and months, and opens the dialogs.
  // With `space` it is that space's own calendar: only its tasks and events,
  // whether or not the space is switched on in the shared one.
  let { space }: { space?: Space } = $props();

  const views: { value: CalendarView; label: string }[] = [
    { value: "week", label: "Week" },
    { value: "month", label: "Month" },
  ];

  let weekStart = $derived(weekdayNumber(app.settings.weekStart));
  let month = $derived(shown.date.slice(0, 7));
  let range = $derived(
    shown.view === "week" ? weekRange(shown.date, weekStart) : monthGrid(month, weekStart),
  );
  let title = $derived(
    shown.view === "week" ? periodTitle(range.from, range.to) : monthTitle(month),
  );

  let days = $state<CalendarDays | null>(null);
  /** Today as the backend sees it; this computer's date until the first answer. */
  let today = $derived(days?.today ?? localToday());
  /** The day a dragged task is currently over. */
  let dropDay = $state<string | null>(null);
  let picking = $state(false);

  $effect(() => {
    void app.revision;
    call(commands.calendar(range.from, range.to, space?.id ?? null))
      .then((loaded) => (days = loaded))
      .catch((error) => app.fail(error));
  });

  // An event of several days keeps one lane, a place from the top, on each
  // of its days in a week, so its days line up across the columns. Where a
  // day has an entry in a lane but nothing in a lane above it, that place is
  // held open by an unseen copy of whatever fills the lane on the nearest
  // day, which gives it the right height.
  type Line = { entry: Entry; standIn: boolean; key: string };
  const WEEK = 7;
  const laneOf = (entry: Entry) => (entry.kind === "task" ? null : (entry.lane ?? null));
  const keyOf = (entry: Entry) => (entry.kind === "task" ? entry.task.id : entry.event.id);

  function lines(all: CalendarDays["days"], index: number): Line[] {
    const start = index - (index % WEEK);
    const week = all.slice(start, start + WEEK);
    const nearest = (lane: number) =>
      week
        .map((day, at) => ({
          entry: day.entries.find((entry) => laneOf(entry) === lane),
          away: Math.abs(start + at - index),
        }))
        .filter((found) => found.entry !== undefined)
        .sort((a, b) => a.away - b.away)[0]?.entry;

    const out: Line[] = [];
    let next = 0;
    for (const entry of all[index]?.entries ?? []) {
      const lane = laneOf(entry);
      for (; lane !== null && next < lane; next += 1) {
        const filler = nearest(next);
        if (filler) out.push({ entry: filler, standIn: true, key: `lane-${next}` });
      }
      if (lane !== null) next = lane + 1;
      out.push({ entry, standIn: false, key: keyOf(entry) });
    }
    return out;
  }

  let laid = $derived(days ? days.days.map((_, index) => lines(days!.days, index)) : []);

  /** Moves one week or one month back or forward. */
  function step(by: -1 | 1) {
    shown.date =
      shown.view === "week" ? addDays(shown.date, 7 * by) : `${shiftMonth(month, by)}-01`;
  }

  /** Shows the week or month that contains the picked day. */
  function goTo(day: { toString(): string } | undefined) {
    if (day) shown.date = day.toString();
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
  <title>{space ? `${space.name} · ${title}` : title} · Daybook</title>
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
                shown.date = today;
              }}
            >
              <CalendarDaysIcon />
            </Button>
          {/snippet}
        </Popover.Trigger>
        <Popover.Content class="w-auto p-0" align="start">
          <Calendar
            type="single"
            value={parseDate(shown.date)}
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

    {#if space}
      <h1 class="flex items-center gap-2.5">
        <SpaceMark spaceId={space.id} class="size-3" />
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

  {#if days && shown.view === "week"}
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
          <h2 class="bg-muted/50 flex items-center gap-1.5 border-b py-1 pr-1 pl-2">
            <span class="text-muted-foreground text-xs font-medium">{weekdayName(day.date)}</span>
            <span
              class={[
                "grid h-6 min-w-6 place-items-center rounded-full px-1 text-sm tabular-nums",
                day.date === today && "bg-primary text-primary-foreground font-semibold",
              ]}
            >
              {dayOfMonth(day.date)}
            </span>
            <span class="flex-1"></span>
            <!-- Out of the way until the day is pointed at or reached by
                 keyboard; always there where there is no pointer to hover with. -->
            <AddMenu
              date={day.date}
              spaceId={space?.id}
              size="icon-xs"
              class="opacity-0 group-hover/day:opacity-100 focus-visible:opacity-100 aria-expanded:opacity-100 [@media(hover:none)]:opacity-100"
              label={`Add task or event on ${longDate(day.date)}`}
            />
          </h2>
          <ul class="flex min-h-12 flex-1 flex-col gap-1 p-1">
            {#each laid[index] ?? [] as { entry, standIn, key } (key)}
              {#if entry.kind === "event"}
                <CalendarEvent {entry} {standIn} variant="card" />
              {:else if entry.kind === "external"}
                <CalendarExternal {entry} {standIn} variant="card" />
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
          {@const outside = day.date.slice(0, 7) !== month}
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
