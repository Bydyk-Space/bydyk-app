<script lang="ts">
  import { deleteEvent } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import { openMenu } from "#lib/menu.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import TagMark from "./TagMark.svelte";
  import {
    conferenceStatusLabel,
    entryTime,
    eventSummary,
    eventTypeLabel,
    type EventEntry,
  } from "#lib/events.ts";

  // An event on one of its days in the calendar. As a card (week view) it
  // shows its times, place and type; as a chip (month view) it is one short
  // line; as a block (time grid) it fills the box its hours give it, with
  // its start time and title starting at the same place whatever its size. An event that runs on into the next day, or came from the previous
  // one, reaches the edge of its day on that side so the days read as one bar.
  let {
    entry,
    variant,
    faded = false,
    standIn = false,
    shape = "stack",
  }: {
    entry: EventEntry;
    variant: "card" | "chip" | "block";
    /** Drawn lighter: a day outside the month on screen. */
    faded?: boolean;
    /**
     * Not shown and not reachable: it only takes up the room this event
     * takes on another day, so the days of an event below it line up.
     */
    standIn?: boolean;
    /**
     * How a block is laid out, by the room it has: its time above its title,
     * both on one line, or the title alone where it is too narrow for more.
     */
    shape?: "stack" | "line" | "narrow";
  } = $props();

  let event = $derived(entry.event);
  let conference = $derived(event.eventType === "conference");
  let continues = $derived(entry.day < entry.days);
  let continued = $derived(entry.day > 1);

  // What a card says above the title: its times on this day, or which day of
  // a longer event this is.
  let when = $derived.by(() => {
    const parts = [];
    if (entry.days > 1) parts.push(`Day ${entry.day} of ${entry.days}`);
    const time = entryTime(entry);
    if (time) parts.push(time);
    return parts.length > 0 ? parts.join(" · ") : "All day";
  });

  // What a card says under the title: the place, then the type or a
  // conference's status.
  let detail = $derived.by(() => {
    const parts = [];
    if (event.location) parts.push(event.location);
    if (conference) parts.push(conferenceStatusLabel(event.conferenceStatus));
    else if (event.eventType !== "other") parts.push(eventTypeLabel(event.eventType));
    return parts.join(" · ");
  });

  function edit() {
    app.eventEditor = { mode: "edit", event };
  }

  function showMenu(pointer: MouseEvent) {
    openMenu(pointer, [
      { label: "Edit…", run: edit },
      { label: "Delete", run: () => void deleteEvent(event), destructive: true, separated: true },
    ]);
  }

  let colours = $derived(
    conference ? "bg-primary text-primary-foreground" : "bg-secondary text-secondary-foreground",
  );
</script>

<li class="contents">
  {#if variant === "card"}
    <!-- Days sit side by side only on wider windows; stacked, each card is whole. -->
    <button
      class={[
        "block cursor-pointer rounded-md px-2 py-1 text-left",
        colours,
        continues && "md:-mr-1 md:rounded-r-none",
        continued && "md:-ml-1 md:rounded-l-none",
        (event.past || faded) && "opacity-60",
        standIn && "invisible max-md:hidden",
      ]}
      type="button"
      disabled={standIn}
      aria-hidden={standIn}
      title={eventSummary(event)}
      onclick={edit}
      oncontextmenu={showMenu}
    >
      <span class="flex items-center gap-1.5 text-xs tabular-nums">
        <TagMark tags={event.tags} />
        <span class={["truncate opacity-75", event.past && "line-through"]}>{when}</span>
      </span>
      <span class="block leading-5 font-medium wrap-anywhere">
        <span class="sr-only">{event.past ? "Past event" : "Event"}:</span>
        <span class={[event.past && "line-through"]}>{event.title}</span>
      </span>
      {#if detail}
        <span class={["block truncate text-xs opacity-75", event.past && "line-through"]}>
          {detail}
        </span>
      {/if}
    </button>
  {:else if variant === "block"}
    <button
      class={[
        // The unseen border keeps its text level with a feed event's, which has one.
        "flex size-full cursor-pointer overflow-hidden rounded border border-transparent text-left text-xs leading-4",
        shape === "line" ? "items-start gap-1" : "flex-col",
        shape === "narrow" ? "px-1" : "px-1.5",
        colours,
        event.past && "opacity-60",
      ]}
      type="button"
      title={eventSummary(event)}
      onclick={edit}
      oncontextmenu={showMenu}
    >
      {#if shape !== "narrow" && entry.starts}
        <span class="flex shrink-0 items-center gap-1 whitespace-nowrap tabular-nums">
          <TagMark tags={event.tags} />
          <span class={["opacity-75", event.past && "line-through"]}>{clock(entry.starts)}</span>
        </span>
      {/if}
      <span class="sr-only">{event.past ? "Past event" : "Event"}:</span>
      <span
        class={[
          "min-w-0 font-medium",
          shape === "line" ? "truncate" : "wrap-anywhere",
          event.past && "line-through",
        ]}
      >
        {event.title}
      </span>
      {#if shape === "stack" && detail}
        <span class={["truncate opacity-75", event.past && "line-through"]}>{detail}</span>
      {/if}
    </button>
  {:else}
    <button
      class={[
        "flex cursor-pointer items-baseline gap-1 overflow-hidden rounded px-1.5 py-px text-left text-xs leading-5 font-medium",
        colours,
        continues && "-mr-1 rounded-r-none",
        continued && "-ml-1 rounded-l-none",
        (event.past || faded) && "opacity-60",
        standIn && "invisible",
      ]}
      type="button"
      disabled={standIn}
      aria-hidden={standIn}
      title={eventSummary(event)}
      onclick={edit}
      oncontextmenu={showMenu}
    >
      <TagMark tags={event.tags} class="self-center" />
      {#if entry.starts}
        <span
          class={[
            "hidden shrink-0 font-normal whitespace-nowrap tabular-nums md:inline",
            event.past && "line-through",
          ]}
        >
          {clock(entry.starts)}
        </span>
      {/if}
      <span class="sr-only">{event.past ? "Past event" : "Event"}:</span>
      <span class={["truncate", event.past && "line-through"]}>{event.title}</span>
    </button>
  {/if}
</li>
