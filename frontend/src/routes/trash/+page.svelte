<script lang="ts">
  import { restoreEvent, restoreScope, restoreTask } from "#lib/actions.ts";
  import type { TrashedScope } from "#lib/bindings.ts";
  import { app, call } from "#lib/app.svelte.ts";
  import { commands, type Trash } from "#lib/bindings.ts";

  let trash = $state<Trash | null>(null);

  $effect(() => {
    void app.revision;
    call(commands.trash())
      .then((loaded) => (trash = loaded))
      .catch((error) => app.fail(error));
  });

  const erasedIn = (days: number) =>
    days === 0 ? "erased today" : days === 1 ? "erased in 1 day" : `erased in ${days} days`;
  const tasksWord = (count: number) => (count === 1 ? "1 task" : `${count} tasks`);
  const eventsWord = (count: number) => (count === 1 ? "1 event" : `${count} events`);
  const scopeContents = (scope: TrashedScope) =>
    scope.eventCount === 0
      ? tasksWord(scope.taskCount)
      : `${tasksWord(scope.taskCount)} and ${eventsWord(scope.eventCount)}`;
</script>

<svelte:head>
  <title>Trash · Daybook</title>
</svelte:head>

<div class="page">
  <div class="page-header">
    <h1>Trash</h1>
  </div>
  <p class="hint">Deleted items can be restored for 30 days. After that their content is erased.</p>

  {#if trash}
    {#if trash.scopes.length === 0 && trash.events.length === 0 && trash.tasks.length === 0}
      <p class="empty">The Trash is empty.</p>
    {/if}

    {#if trash.scopes.length > 0}
      <h2 class="section-title"><strong>Scopes</strong></h2>
      <ul>
        {#each trash.scopes as scope (scope.id)}
          <li class="item">
            <span class="what">
              {scope.name}
              <span class="detail">with {scopeContents(scope)}</span>
            </span>
            <span class="detail">{erasedIn(scope.daysLeft)}</span>
            <button class="button" type="button" onclick={() => restoreScope(scope.id)}>
              Restore
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if trash.events.length > 0}
      <h2 class="section-title"><strong>Events</strong></h2>
      <ul>
        {#each trash.events as event (event.id)}
          <li class="item">
            <span class="what">
              {event.title}
              {#if event.taskCount > 0}
                <span class="detail">with {tasksWord(event.taskCount)}</span>
              {/if}
            </span>
            <span class="detail">{erasedIn(event.daysLeft)}</span>
            <button class="button" type="button" onclick={() => restoreEvent(event.id)}>
              Restore
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if trash.tasks.length > 0}
      <h2 class="section-title"><strong>Tasks</strong></h2>
      <ul>
        {#each trash.tasks as task (task.id)}
          <li class="item">
            <span class="what">{task.title}</span>
            <span class="detail">{erasedIn(task.daysLeft)}</span>
            <button class="button" type="button" onclick={() => restoreTask(task.id)}>
              Restore
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>

<style>
  .item {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.375rem 0.5rem;
    border-radius: var(--radius-small);
  }

  .item:hover {
    background: var(--sunken);
  }

  .what {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .detail {
    color: var(--text-muted);
    font-size: 0.8125rem;
    white-space: nowrap;
  }
</style>
