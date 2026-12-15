<script lang="ts">
  import { restoreEvent, restoreScope, restoreTask } from "#lib/actions.ts";
  import type { TrashedScope } from "#lib/bindings.ts";
  import { Button } from "#lib/components/ui/button/index.ts";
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
          <li class="hover:bg-muted/60 flex items-center gap-3 rounded-md px-2 py-1.5">
            <span class="min-w-0 flex-1 wrap-anywhere">
              {scope.name}
              <span class="text-muted-foreground text-xs whitespace-nowrap">
                with {scopeContents(scope)}
              </span>
            </span>
            <span class="text-muted-foreground text-xs whitespace-nowrap">
              {erasedIn(scope.daysLeft)}
            </span>
            <Button variant="outline" size="sm" onclick={() => restoreScope(scope.id)}>
              Restore
            </Button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if trash.events.length > 0}
      <h2 class="section-title"><strong>Events</strong></h2>
      <ul>
        {#each trash.events as event (event.id)}
          <li class="hover:bg-muted/60 flex items-center gap-3 rounded-md px-2 py-1.5">
            <span class="min-w-0 flex-1 wrap-anywhere">
              {event.title}
              {#if event.taskCount > 0}
                <span class="text-muted-foreground text-xs whitespace-nowrap">
                  with {tasksWord(event.taskCount)}
                </span>
              {/if}
            </span>
            <span class="text-muted-foreground text-xs whitespace-nowrap">
              {erasedIn(event.daysLeft)}
            </span>
            <Button variant="outline" size="sm" onclick={() => restoreEvent(event.id)}>
              Restore
            </Button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if trash.tasks.length > 0}
      <h2 class="section-title"><strong>Tasks</strong></h2>
      <ul>
        {#each trash.tasks as task (task.id)}
          <li class="hover:bg-muted/60 flex items-center gap-3 rounded-md px-2 py-1.5">
            <span class="min-w-0 flex-1 wrap-anywhere">{task.title}</span>
            <span class="text-muted-foreground text-xs whitespace-nowrap">
              {erasedIn(task.daysLeft)}
            </span>
            <Button variant="outline" size="sm" onclick={() => restoreTask(task.id)}>
              Restore
            </Button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>
