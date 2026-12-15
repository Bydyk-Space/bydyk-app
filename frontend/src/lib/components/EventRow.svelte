<script lang="ts">
  import { setConferenceStatus } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import type { ConferenceStatus } from "#lib/bindings.ts";
  import { entryTime, conferenceStatuses, type EventEntry } from "#lib/events.ts";

  // An event on one of its days, in a list grouped by day.
  let { entry }: { entry: EventEntry } = $props();

  let event = $derived(entry.event);
  let scopeName = $derived(app.scopes.find((scope) => scope.id === event.scopeId)?.name ?? "");
  let time = $derived(entryTime(entry));

  // Times pinned to another zone are shown in local time; say what was entered.
  let entered = $derived(
    event.when.zone
      ? `Entered as ${event.when.startTime}–${event.when.endTime} ${event.when.zone}`
      : undefined,
  );
</script>

<li class="row" class:past={event.past}>
  <span class="marker" class:conference={event.conference} aria-hidden="true"></span>

  <button class="title" type="button" onclick={() => (app.eventEditor = { mode: "edit", event })}>
    <span class="visually-hidden">Event:</span>
    {event.title}
    {#if event.location}
      <span class="location">· {event.location}</span>
    {/if}
  </button>

  <span class="meta">
    {#if entry.days > 1}
      <span class="tag">day {entry.day} of {entry.days}</span>
    {/if}
    {#if time}
      <span title={entered}>{time}</span>
    {/if}
    {#if event.conference}
      <select
        class="status"
        data-status={event.conferenceStatus}
        aria-label={`Status of ${event.title}`}
        value={event.conferenceStatus}
        onchange={(change) =>
          setConferenceStatus(event.id, change.currentTarget.value as ConferenceStatus)}
      >
        {#each conferenceStatuses as option (option.value)}
          <option value={option.value}>{option.label}</option>
        {/each}
      </select>
    {/if}
    {#if scopeName}
      <span class="tag">{scopeName}</span>
    {/if}
  </span>
</li>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    min-height: 2.5rem;
    padding: 0.25rem 0.5rem;
    border-top: 2px solid transparent;
    border-radius: var(--radius-small);
  }

  .row:hover,
  .row:focus-within {
    background: var(--sunken);
  }

  /* A bar where a task has its checkbox: an event is not something to tick off. */
  .marker {
    flex: none;
    width: 1.125rem;
    height: 1.125rem;
    display: grid;
    place-items: center;
  }

  .marker::before {
    content: "";
    width: 0.25rem;
    height: 1.125rem;
    border-radius: 2px;
    background: var(--accent);
  }

  .marker.conference::before {
    width: 0.625rem;
    height: 0.625rem;
    border-radius: 2px;
    transform: rotate(45deg);
  }

  .title {
    flex: 1;
    min-width: 0;
    padding: 0.25rem 0;
    border: 0;
    background: none;
    text-align: left;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .location {
    color: var(--text-muted);
  }

  .past .title,
  .past .marker {
    opacity: 0.55;
  }

  .meta {
    flex: none;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }

  .tag {
    padding: 0.0625rem 0.4375rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    white-space: nowrap;
  }

  .status {
    padding: 0.0625rem 0.25rem;
    border: 1px solid var(--border-strong);
    border-radius: 999px;
    background: var(--surface);
    font-size: inherit;
    cursor: pointer;
  }

  .status[data-status="speaking"] {
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  .status[data-status="rejected"] {
    border-color: var(--danger);
    color: var(--danger);
  }

  @media (max-width: 30rem) {
    .row {
      flex-wrap: wrap;
    }

    .meta {
      flex-basis: 100%;
      flex-wrap: wrap;
      padding-left: 1.75rem;
    }
  }
</style>
