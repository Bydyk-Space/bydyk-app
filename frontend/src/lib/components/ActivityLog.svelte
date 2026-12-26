<script lang="ts">
  import { onMount } from "svelte";

  import {
    actionLabel,
    byDay,
    dayHeading,
    factText,
    fieldLabel,
    isCreation,
    isItemAction,
    valueText,
  } from "#lib/activity.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands } from "#lib/bindings.ts";
  import type { Activity } from "#lib/bindings.ts";
  import { formatTime } from "#lib/clock.ts";
  import { localToday } from "#lib/dates.ts";
  import { Button } from "./ui/button/index.ts";

  // The audit log, newest first, a page at a time. Loaded afresh each time
  // it is shown.
  const PAGE = 50;

  let entries = $state<Activity[]>([]);
  let loaded = $state(false);
  let loading = $state(false);
  let more = $state(false);
  const today = localToday();
  let days = $derived(byDay(entries));

  async function load(older: boolean) {
    loading = true;
    try {
      const before = older ? (entries.at(-1)?.id ?? null) : null;
      const page = await call(commands.activity(before, PAGE));
      entries = older ? [...entries, ...page] : page;
      more = page.length === PAGE;
      loaded = true;
    } catch (error) {
      app.fail(error);
    }
    loading = false;
  }

  onMount(() => {
    load(false);
  });

  function value(field: string, text: string | null | undefined): string {
    return valueText(field, text, (time) => formatTime(time, app.settings.timeFormat), today);
  }
</script>

<div class="grid gap-4">
  <p class="hint">
    What was done in Bydyk on this computer, newest first: changes to your tasks, events, spaces and
    settings, backups, unlocking and the recovery code. Looking at things is not recorded. Entries
    are kept for a year; when an item is erased from the Trash, so is what they say about it.
  </p>

  {#if loaded && entries.length === 0}
    <p class="text-sm">Nothing has been recorded yet.</p>
  {/if}

  {#each days as day (day.date)}
    <section class="grid gap-2" aria-label={dayHeading(day.date, today)}>
      <h3 class="field-label">{dayHeading(day.date, today)}</h3>
      <ol class="grid gap-3">
        {#each day.entries as entry (entry.id)}
          <li class="grid grid-cols-[4.5rem_minmax(0,1fr)] gap-x-2 text-sm">
            <span class="text-muted-foreground tabular-nums">
              {formatTime(entry.time, app.settings.timeFormat)}
            </span>
            <div class="grid min-w-0 gap-1">
              <p class="break-words">
                {actionLabel(entry.action)}
                {#if entry.title}
                  <span class="font-medium">“{entry.title}”</span>
                {:else if isItemAction(entry.action)}
                  <span class="text-muted-foreground">(erased)</span>
                {/if}
                {#if entry.actor}
                  <span class="text-muted-foreground">by {entry.actor}</span>
                {/if}
              </p>
              {#if entry.changes.length > 0 || entry.facts.length > 0}
                <ul class="grid gap-0.5 text-xs text-muted-foreground">
                  {#each entry.changes as change (change.field)}
                    <li class="line-clamp-3 break-words">
                      {fieldLabel(change.field)}:
                      <!-- What something was added with has no "before". -->
                      {#if !isCreation(entry.action)}
                        {value(change.field, change.before)} →
                      {/if}
                      <span class="text-foreground">{value(change.field, change.after)}</span>
                    </li>
                  {/each}
                  {#each entry.facts as fact (fact.name)}
                    <li class="break-words">{factText(fact, today)}</li>
                  {/each}
                </ul>
              {/if}
            </div>
          </li>
        {/each}
      </ol>
    </section>
  {/each}

  {#if more}
    <div>
      <Button variant="outline" size="sm" disabled={loading} onclick={() => load(true)}>
        {loading ? "Loading…" : "Show older"}
      </Button>
    </div>
  {/if}
</div>
