<script lang="ts">
  import type { Space } from "#lib/bindings.ts";
  import { clock } from "#lib/clock.ts";
  import { longDate } from "#lib/dates.ts";
  import { blocks, isTimed, lines, type Day } from "#lib/lines.ts";
  import CalendarDeadline from "./CalendarDeadline.svelte";
  import CalendarEvent from "./CalendarEvent.svelte";
  import CalendarExternal from "./CalendarExternal.svelte";
  import DayHeading from "./DayHeading.svelte";

  // A week of events on a time grid: each event with set times sits at its
  // hours and is as tall as it is long, side by side with those it overlaps.
  // Whatever lasts all day (events without times or of several days, and CFP
  // deadlines) is in a row above the grid. The whole scale fits the window:
  // the hours share the height that is left, so nothing has to be scrolled
  // to unless the window is too short to read them. Used when the calendar
  // shows events only; `days` holds no tasks.
  let { days, today, space }: { days: Day[]; today: string; space?: Space } = $props();

  const HOUR = 60;
  /** The height of a line of text in an event too small for a card. */
  const LINE_PX = 14;
  /** An hour is never shorter than this: half of it still holds a line. */
  const HOUR_MIN_PX = 36;
  /** An event shorter than this on screen is one line; a taller one is a card. */
  const CARD_PX = 44;

  let allDay = $derived(
    days.map((day) => ({ ...day, entries: day.entries.filter((entry) => !isTimed(entry)) })),
  );
  let above = $derived(allDay.map((_, index) => lines(allDay, index)));
  let timed = $derived(days.map((day) => blocks(day.entries)));

  // The grid always covers the working day, and stretches to whole hours
  // around whatever is earlier or later in this week.
  const USUAL_FROM = 8;
  const USUAL_TO = 18;
  let from = $derived(
    Math.min(USUAL_FROM, ...timed.flat().map((block) => Math.floor(block.start / HOUR))),
  );
  let to = $derived(
    Math.min(24, Math.max(USUAL_TO, ...timed.flat().map((block) => Math.ceil(block.end / HOUR)))),
  );
  let hours = $derived(Array.from({ length: to - from }, (_, index) => from + index));
  /** How far down the grid a time is, as a share of its height. */
  const share = (minutes: number) => `${((minutes - from * HOUR) / (hours.length * HOUR)) * 100}%`;
  /** The height the grid has been given, to tell which events have room for a card. */
  let gridHeight = $state(0);
  let hourHeight = $derived(Math.max(HOUR_MIN_PX, gridHeight / hours.length));
  const two = (value: number) => String(value).padStart(2, "0");

  // The time now, for the line across today. Looked at again every minute.
  const minuteNow = () => new Date().getHours() * HOUR + new Date().getMinutes();
  let now = $state(minuteNow());
  $effect(() => {
    const timer = setInterval(() => (now = minuteNow()), 60_000);
    return () => clearInterval(timer);
  });

  // Only for windows wide enough to put the days side by side; a narrower
  // one keeps the days as lists, one under another.
  const columns = "grid-cols-[4.5rem_repeat(7,minmax(0,1fr))]";
</script>

{#snippet hourLabels()}
  {#each hours as hour (hour)}
    <span
      class={[
        "text-muted-foreground absolute right-1.5 text-[0.6875rem] whitespace-nowrap tabular-nums",
        // Each is level with its line, but the first would be cut off there:
        // it sits just under the top.
        hour === from ? "translate-y-0.5" : "-translate-y-1/2",
      ]}
      style:top={share(hour * HOUR)}
    >
      {clock(`${two(hour)}:00`)}
    </span>
  {/each}
{/snippet}

<div class="bg-card overflow-hidden rounded-lg border">
  <div
    class={["grid min-h-[calc(100dvh-9rem)]", columns]}
    style:grid-template-rows={`auto minmax(${hours.length * HOUR_MIN_PX}px, 1fr)`}
  >
    <!-- The headings and what lasts all day. -->
    <div class="bg-muted/50 border-r border-b"></div>
    {#each days as day, index (day.date)}
      <section
        class="group/day flex min-w-0 flex-col border-r border-b last:border-r-0"
        aria-label={`${longDate(day.date)}, all day`}
      >
        <DayHeading date={day.date} {today} spaceId={space?.id} />
        {#if (above[index]?.length ?? 0) > 0}
          <ul class="flex flex-col gap-1 p-1">
            {#each above[index] ?? [] as { entry, standIn, key } (key)}
              {#if entry.kind === "event"}
                <CalendarEvent {entry} {standIn} variant="card" />
              {:else if entry.kind === "external"}
                <CalendarExternal {entry} {standIn} variant="card" />
              {:else if entry.kind === "deadline"}
                <CalendarDeadline {entry} variant="card" />
              {/if}
            {/each}
          </ul>
        {/if}
      </section>
    {/each}

    <div class="relative border-r" bind:clientHeight={gridHeight}>
      {@render hourLabels()}
    </div>
    {#each days as day, index (day.date)}
      <section class="grid min-w-0 border-r last:border-r-0" aria-label={longDate(day.date)}>
        {@render grid(index, day.date)}
      </section>
    {/each}
  </div>
</div>

<!-- One day's hours with its events in place. -->
{#snippet grid(index: number, date: string)}
  <div
    class="relative"
    style:background-image="linear-gradient(to bottom, var(--border) 1px, transparent 1px)"
    style:background-size={`100% ${100 / hours.length}%`}
  >
    {#if date === today && now >= from * HOUR && now <= to * HOUR}
      <div
        class="bg-destructive pointer-events-none absolute inset-x-0 z-10 h-px"
        style:top={share(now)}
        aria-hidden="true"
      >
        <span class="bg-destructive absolute -top-[3px] -left-px size-[7px] rounded-full"></span>
      </div>
    {/if}
    {#each timed[index] ?? [] as block (block.key)}
      {@const height = ((block.end - block.start) / HOUR) * hourHeight}
      <!-- A card needs room: a short event, or one sharing its hours with
           others, is a single line, and the narrowest drop the time too. -->
      {@const variant = height >= CARD_PX && block.columns === 1 ? "card" : "chip"}
      <ul
        class={[
          "absolute p-px [&_button]:size-full [&_button]:overflow-hidden [&_button.block]:flex [&_button.block]:flex-col [&_button.flex]:py-0 [&_button.flex]:leading-3.5 [&_.self-center]:mt-[3px] [&_.self-center]:self-start",
          // A line with room under it puts the title below its time.
          height >= 2 * LINE_PX &&
            block.columns <= 2 &&
            "[&_button.flex]:flex-wrap [&_button.flex]:content-start [&_button.flex>.truncate]:max-w-full",
          // Three or more abreast leave room for little but the title.
          block.columns > 2 &&
            "[&_.self-center]:hidden [&_.tabular-nums]:hidden! [&_.truncate]:break-all [&_.truncate]:whitespace-normal [&_button]:px-1",
        ]}
        style:top={share(block.start)}
        style:height={`${((block.end - block.start) / (hours.length * HOUR)) * 100}%`}
        style:left={`${(block.column / block.columns) * 100}%`}
        style:width={`${100 / block.columns}%`}
      >
        {#if block.entry.kind === "event"}
          <CalendarEvent entry={block.entry} {variant} />
        {:else}
          <CalendarExternal entry={block.entry} {variant} />
        {/if}
      </ul>
    {/each}
  </div>
{/snippet}
