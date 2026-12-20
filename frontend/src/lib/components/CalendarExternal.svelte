<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import { openMenu } from "#lib/menu.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import { entryTime, type ExternalEntry } from "#lib/events.ts";
  import TagMark from "./TagMark.svelte";

  // An event from a calendar feed on one of its days. It is laid out like
  // one of Bydyk's own events but drawn as an outline, because it cannot
  // be changed here; clicking it shows its details.
  let {
    entry,
    variant,
    faded = false,
    standIn = false,
  }: {
    entry: ExternalEntry;
    variant: "card" | "chip";
    /** Drawn lighter: a day outside the month on screen. */
    faded?: boolean;
    /**
     * Not shown and not reachable: it only takes up the room this event
     * takes on another day, so the days of an event below it line up.
     */
    standIn?: boolean;
  } = $props();

  let event = $derived(entry.event);
  let continues = $derived(entry.day < entry.days);
  let continued = $derived(entry.day > 1);

  let when = $derived.by(() => {
    const parts = [];
    if (entry.days > 1) parts.push(`Day ${entry.day} of ${entry.days}`);
    const time = entryTime(entry);
    if (time) parts.push(time);
    return parts.length > 0 ? parts.join(" · ") : "All day";
  });

  // Which calendar it comes from is in its details; here its space's color says enough.
  let detail = $derived(event.location);
  // An event that is over needs nothing more: it is crossed out.
  // Read-only, so its menu only leads to its details and its calendar.
  function showMenu(pointer: MouseEvent) {
    openMenu(pointer, [
      { label: "Details", run: () => (app.externalEvent = event) },
      { label: "Manage calendar…", run: () => (app.spaceSettings = event.spaceId) },
    ]);
  }

  let tooltip = $derived(`${event.title}${event.past ? " · over" : ""}`);
</script>

<li class="contents">
  {#if variant === "card"}
    <button
      class={[
        "bg-background hover:bg-muted block cursor-pointer rounded-md border px-2 py-1 text-left",
        continues && "md:-mr-1 md:rounded-r-none md:border-r-0",
        continued && "md:-ml-1 md:rounded-l-none md:border-l-0",
        (event.past || faded) && "opacity-60",
        standIn && "invisible max-md:hidden",
      ]}
      type="button"
      disabled={standIn}
      aria-hidden={standIn}
      title={tooltip}
      onclick={() => (app.externalEvent = event)}
      oncontextmenu={showMenu}
    >
      <span class="flex items-center gap-1.5 text-xs tabular-nums">
        <TagMark tags={event.tags} />
        <span class={["text-muted-foreground truncate", event.past && "line-through"]}>{when}</span>
      </span>
      <span class="block leading-5 font-medium wrap-anywhere">
        <span class="sr-only">
          {event.past ? "Past calendar feed event" : "Calendar feed event"}:
        </span>
        <span class={[event.past && "line-through"]}>{event.title}</span>
      </span>
      {#if detail}
        <span
          class={["text-muted-foreground block truncate text-xs", event.past && "line-through"]}
        >
          {detail}
        </span>
      {/if}
    </button>
  {:else}
    <button
      class={[
        "bg-background hover:bg-muted flex cursor-pointer items-baseline gap-1 overflow-hidden rounded border px-1.5 text-left text-xs leading-5 font-medium",
        continues && "-mr-1 rounded-r-none border-r-0",
        continued && "-ml-1 rounded-l-none border-l-0",
        (event.past || faded) && "opacity-60",
        standIn && "invisible",
      ]}
      type="button"
      disabled={standIn}
      aria-hidden={standIn}
      title={tooltip}
      onclick={() => (app.externalEvent = event)}
      oncontextmenu={showMenu}
    >
      <TagMark tags={event.tags} class="self-center" />
      {#if entry.starts}
        <span
          class={[
            "text-muted-foreground hidden shrink-0 font-normal whitespace-nowrap tabular-nums md:inline",
            event.past && "line-through",
          ]}
        >
          {clock(entry.starts)}
        </span>
      {/if}
      <span class="sr-only">
        {event.past ? "Past calendar feed event" : "Calendar feed event"}:
      </span>
      <span class={["truncate", event.past && "line-through"]}>{event.title}</span>
    </button>
  {/if}
</li>
