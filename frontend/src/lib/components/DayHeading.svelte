<script lang="ts">
  import { dayOfMonth, longDate, weekdayName } from "#lib/dates.ts";
  import AddMenu from "./AddMenu.svelte";

  // The top of a day's column in the week view: the weekday, the day of the
  // month (marked when it is today) and the button that adds something there.
  let { date, today, spaceId }: { date: string; today: string; spaceId?: string | undefined } =
    $props();
</script>

<h2 class="bg-muted/50 flex items-center gap-1.5 border-b py-1 pr-1 pl-2">
  <span class="text-muted-foreground text-xs font-medium">{weekdayName(date)}</span>
  <span
    class={[
      "grid h-6 min-w-6 place-items-center rounded-full px-1 text-sm tabular-nums",
      date === today && "bg-primary text-primary-foreground font-semibold",
    ]}
  >
    {dayOfMonth(date)}
  </span>
  <span class="flex-1"></span>
  <!-- Out of the way until the day is pointed at or reached by keyboard;
       always there where there is no pointer to hover with. -->
  <AddMenu
    {date}
    {spaceId}
    size="icon-xs"
    class="opacity-0 group-hover/day:opacity-100 focus-visible:opacity-100 aria-expanded:opacity-100 [@media(hover:none)]:opacity-100"
    label={`Add task or event on ${longDate(date)}`}
  />
</h2>
