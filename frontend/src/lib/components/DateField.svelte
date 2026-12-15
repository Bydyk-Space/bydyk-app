<script lang="ts">
  import { parseDate } from "@internationalized/date";
  import CalendarIcon from "@lucide/svelte/icons/calendar";
  import XIcon from "@lucide/svelte/icons/x";
  import { app } from "#lib/app.svelte.ts";
  import { mediumDate, weekdayNumber } from "#lib/dates.ts";
  import { Button } from "./ui/button/index.ts";
  import { Calendar } from "./ui/calendar/index.ts";
  import * as Popover from "./ui/popover/index.ts";

  // A date picked from a small calendar, optional unless `required`. The
  // calendar's weeks start on the day chosen in Settings.
  let {
    value = $bindable(""),
    label,
    emptyLabel = "Pick a date",
    required = false,
  }: {
    /** `YYYY-MM-DD`, or "" for none. */
    value: string;
    /** What the date is, for screen readers. */
    label: string;
    /** What the button says while no date is set. */
    emptyLabel?: string;
    /** The date cannot be cleared. */
    required?: boolean;
  } = $props();

  let open = $state(false);

  let picked = $derived.by(() => {
    try {
      return value ? parseDate(value) : undefined;
    } catch {
      return undefined;
    }
  });

  function pick(date: { toString(): string } | undefined) {
    if (date) value = date.toString();
    else if (!required) value = "";
    open = false;
  }
</script>

<span class="flex items-center gap-1">
  <Popover.Root bind:open>
    <Popover.Trigger>
      {#snippet child({ props })}
        <Button
          {...props}
          variant="outline"
          class={["w-40 justify-start font-normal", !value && "text-muted-foreground"]}
          aria-label={value ? `${label}: ${mediumDate(value)}` : label}
        >
          <CalendarIcon />
          {value ? mediumDate(value) : emptyLabel}
        </Button>
      {/snippet}
    </Popover.Trigger>
    <Popover.Content class="w-auto p-0" align="start">
      <Calendar
        type="single"
        value={picked}
        onValueChange={pick}
        preventDeselect={required}
        weekStartsOn={weekdayNumber(app.settings.weekStart)}
        locale={navigator.language}
      />
    </Popover.Content>
  </Popover.Root>
  {#if value !== "" && !required}
    <Button
      variant="ghost"
      size="icon-xs"
      class="text-muted-foreground"
      aria-label={`Clear ${label.toLowerCase()}`}
      title="Clear"
      onclick={() => (value = "")}
    >
      <XIcon />
    </Button>
  {/if}
</span>
