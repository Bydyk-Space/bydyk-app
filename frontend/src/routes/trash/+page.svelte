<script lang="ts">
  import { restoreEvent, restoreFeed, restoreSpace, restoreTask } from "#lib/actions.ts";
  import type { TrashedSpace } from "#lib/bindings.ts";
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
  const spaceContents = (space: TrashedSpace) =>
    space.eventCount === 0
      ? tasksWord(space.taskCount)
      : `${tasksWord(space.taskCount)} and ${eventsWord(space.eventCount)}`;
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
    {#if trash.spaces.length + trash.events.length + trash.tasks.length + trash.feeds.length === 0}
      <p class="empty">The Trash is empty.</p>
    {/if}

    {#if trash.spaces.length > 0}
      <h2 class="section-title"><strong>Spaces</strong></h2>
      <ul>
        {#each trash.spaces as space (space.id)}
          <li class="hover:bg-muted/60 flex items-center gap-3 rounded-md px-2 py-1.5">
            <span class="min-w-0 flex-1 wrap-anywhere">
              {space.name}
              <span class="text-muted-foreground text-xs whitespace-nowrap">
                with {spaceContents(space)}
              </span>
            </span>
            <span class="text-muted-foreground text-xs whitespace-nowrap">
              {erasedIn(space.daysLeft)}
            </span>
            <Button variant="outline" size="sm" onclick={() => restoreSpace(space.id)}>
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

    {#if trash.feeds.length > 0}
      <h2 class="section-title"><strong>Calendars</strong></h2>
      <ul>
        {#each trash.feeds as feed (feed.id)}
          <li class="hover:bg-muted/60 flex items-center gap-3 rounded-md px-2 py-1.5">
            <span class="min-w-0 flex-1 wrap-anywhere">{feed.name}</span>
            <span class="text-muted-foreground text-xs whitespace-nowrap">
              {erasedIn(feed.daysLeft)}
            </span>
            <Button variant="outline" size="sm" onclick={() => restoreFeed(feed.id)}>
              Restore
            </Button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>
