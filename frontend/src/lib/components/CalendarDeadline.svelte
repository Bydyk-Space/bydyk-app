<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import type { Entry } from "#lib/bindings.ts";
  import { clock } from "#lib/clock.ts";
  import { openMenu } from "#lib/menu.svelte.ts";
  import TagMark from "./TagMark.svelte";

  // The day a conference's call for proposals closes, in the calendar. It
  // lasts the whole day and looks like the conference's own days, so the
  // deadline reads as part of the conference; the time it closes at, if it
  // has one, is said in words. It is the conference's deadline and opens the
  // conference. As a card (week view) or a chip (month view).
  let {
    entry,
    variant,
    faded = false,
  }: {
    entry: Extract<Entry, { kind: "deadline" }>;
    variant: "card" | "chip";
    /** Drawn lighter: a day outside the month on screen. */
    faded?: boolean;
  } = $props();

  let event = $derived(entry.event);
  // Short enough for a day's column; the tooltip says it in full.
  let closes = $derived(entry.time ? `CFP · ${clock(entry.time)}` : "CFP deadline");
  let summary = $derived(
    `${event.title} · ${entry.time ? `CFP closes at ${clock(entry.time)}` : "CFP deadline"}`,
  );

  function edit() {
    app.eventEditor = { mode: "edit", event };
  }

  function showMenu(pointer: MouseEvent) {
    openMenu(pointer, [{ label: "Edit conference…", run: edit }]);
  }
</script>

<li class="contents">
  {#if variant === "card"}
    <button
      class={[
        "bg-primary text-primary-foreground block cursor-pointer rounded-md px-2 py-1 text-left",
        (entry.past || faded) && "opacity-60",
      ]}
      type="button"
      title={summary}
      onclick={edit}
      oncontextmenu={showMenu}
    >
      <span class="flex items-center gap-1.5 text-xs tabular-nums">
        <TagMark tags={event.tags} />
        <span class={["truncate opacity-75", entry.past && "line-through"]}>{closes}</span>
      </span>
      <span class="block leading-5 font-medium wrap-anywhere">
        <span class="sr-only">{entry.past ? "Past CFP deadline" : "CFP deadline"} of</span>
        <span class={[entry.past && "line-through"]}>{event.title}</span>
      </span>
    </button>
  {:else}
    <button
      class={[
        "bg-primary text-primary-foreground flex cursor-pointer items-baseline gap-1 overflow-hidden rounded px-1.5 py-px text-left text-xs leading-5 font-medium",
        (entry.past || faded) && "opacity-60",
      ]}
      type="button"
      title={summary}
      onclick={edit}
      oncontextmenu={showMenu}
    >
      <TagMark tags={event.tags} class="self-center" />
      <span class={["font-normal", entry.past && "line-through"]}>CFP</span>
      <span class="sr-only">{entry.past ? "deadline, past," : "deadline"} of</span>
      <span class={["truncate", entry.past && "line-through"]}>{event.title}</span>
    </button>
  {/if}
</li>
