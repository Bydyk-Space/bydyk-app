<script lang="ts">
  import { untrack } from "svelte";
  import { goto } from "$app/navigation";
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import ArrowDownIcon from "@lucide/svelte/icons/arrow-down";
  import ArrowUpIcon from "@lucide/svelte/icons/arrow-up";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import {
    createSpace,
    deleteFeed,
    deleteSpace,
    moveSpace,
    refreshFeeds,
    renameSpace,
    setSpaceColor,
  } from "#lib/actions.ts";
  import { app, call, keepOpenForToast } from "#lib/app.svelte.ts";
  import { commands, type Color, type Feed, type Space } from "#lib/bindings.ts";
  import { minutesAgo } from "#lib/events.ts";
  import { freeColor, spaceColors, tone } from "#lib/spaces.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import FeedDialog from "./FeedDialog.svelte";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import { Input } from "./ui/input/index.ts";

  // A space's settings: its name and color, and the calendars linked to it,
  // which are added, changed, refreshed and removed here.
  // With `space` it changes that space; without, it creates a new one and
  // goes to it. Open it by setting `open`.
  let {
    open = $bindable(false),
    space,
    oncreated,
  }: { open: boolean; space?: Space; oncreated?: () => void } = $props();

  let name = $state("");
  let color = $state<Color>("slate");
  let busy = $state(false);
  /** The calendars linked to the space; `null` until loaded. */
  let feeds = $state<Feed[] | null>(null);
  let addingFeed = $state(false);
  // The calendar being edited; kept while its dialog fades out.
  let editedFeed = $state<Feed | undefined>(undefined);
  let editingFeed = $state(false);
  let refreshing = $state(false);

  const eventsWord = (count: number) => (count === 1 ? "1 event" : `${count} events`);

  function editFeed(feed: Feed) {
    editedFeed = feed;
    editingFeed = true;
  }

  // The Inbox always comes first; the others can be reordered among themselves.
  let movable = $derived(app.spaces.filter((candidate) => !candidate.isInbox));
  let place = $derived(movable.findIndex((candidate) => candidate.id === space?.id));
  let confirmingDelete = $state(false);

  /** Moves the space one place up or down in the menu. */
  function shift(by: -1 | 1) {
    if (!space) return;
    const before = by === -1 ? movable[place - 1] : movable[place + 2];
    void moveSpace(space.id, before?.id ?? null);
  }

  /** Deletes the space; its own view has nothing left to show, so that goes home. */
  async function remove() {
    if (!space) return;
    const viewing = page.url.pathname === resolve("/space/[id]", { id: space.id });
    if (await deleteSpace(space)) {
      open = false;
      if (viewing) await goto(resolve("/"));
    }
  }

  async function refresh() {
    if (refreshing || !feeds) return;
    refreshing = true;
    for (const feed of feeds) await refreshFeeds(feed.id);
    refreshing = false;
  }

  // Start from the current values each time the dialog opens; a new space
  // starts in the first color nobody has.
  $effect(() => {
    if (open) {
      untrack(() => {
        name = space?.name ?? "";
        color = space?.color ?? freeColor();
      });
    }
  });

  // The space's calendars, read again whenever the dialog opens or data changes.
  $effect(() => {
    void app.revision;
    const id = space?.id;
    if (!open || !id) return;
    call(commands.listFeeds())
      .then((all) => (feeds = all.filter((feed) => feed.spaceId === id)))
      .catch((error) => app.fail(error));
  });

  /** Who has each color already, so every space can have one of its own. */
  let takenBy = $derived(
    new Map(
      app.spaces
        .filter((other) => other.id !== space?.id)
        .map((other) => [other.color, other.name]),
    ),
  );
  // Once there are more spaces than colors, sharing is the only way.
  let mustShare = $derived(takenBy.size >= spaceColors.length);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    if (space) {
      const renamed = name.trim() === space.name || (await renameSpace(space.id, name));
      const colored = color === space.color || (await setSpaceColor(space.id, color));
      if (renamed && colored) open = false;
    } else {
      const id = await createSpace(name, color);
      if (id) {
        open = false;
        oncreated?.();
        await goto(resolve("/space/[id]", { id }));
      }
    }
    busy = false;
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content
    class="max-h-[calc(100dvh-2rem)] overflow-y-auto"
    onInteractOutside={keepOpenForToast}
  >
    <form class="grid gap-4" onsubmit={submit}>
      <Dialog.Header>
        <Dialog.Title>{space ? "Space settings" : "New space"}</Dialog.Title>
      </Dialog.Header>
      <label class="field">
        <span class="field-label">Name</span>
        <Input
          type="text"
          maxlength={80}
          placeholder="Work, Personal, Speaking…"
          bind:value={name}
        />
      </label>
      <div class="field">
        <span class="field-label" id="space-color-label">Color</span>
        <div
          class="grid w-fit grid-cols-6 gap-2.5"
          role="radiogroup"
          aria-labelledby="space-color-label"
        >
          {#each spaceColors as option (option.value)}
            {@const owner = takenBy.get(option.value)}
            {@const chosen = color === option.value}
            <button
              class={[
                "ring-offset-background size-7 cursor-pointer rounded-full ring-offset-2 outline-none focus-visible:ring-2 disabled:cursor-not-allowed disabled:opacity-25",
                chosen && "ring-foreground ring-2",
              ]}
              style:background-color={tone(option.value)}
              type="button"
              role="radio"
              aria-checked={chosen}
              aria-label={option.label}
              title={owner ? `${option.label}: used by ${owner}` : option.label}
              disabled={owner !== undefined && !mustShare && !chosen}
              onclick={() => (color = option.value)}
            ></button>
          {/each}
        </div>
        <span class="hint">
          Marks this space's tasks and events in the calendar. Faded colors belong to other spaces.
        </span>
      </div>
      {#if space}
        <div class="field">
          <div class="flex items-center gap-1">
            <span class="field-label flex-1">Calendars</span>
            {#if feeds && feeds.length > 0}
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label="Refresh calendars now"
                title="Refresh now"
                disabled={refreshing}
                onclick={refresh}
              >
                <RefreshCwIcon class={[refreshing && "animate-spin"]} />
              </Button>
            {/if}
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="Add calendar"
              title="Add calendar"
              onclick={() => (addingFeed = true)}
            >
              <PlusIcon />
            </Button>
          </div>
          {#if feeds && feeds.length > 0}
            <ul class="grid gap-1">
              {#each feeds as feed (feed.id)}
                <li class="flex items-start gap-1">
                  <div class="grid min-w-0 flex-1 gap-0.5">
                    <span class="wrap-anywhere">{feed.name}</span>
                    <span class="text-muted-foreground text-xs wrap-anywhere">
                      {feed.host}
                      {#if feed.minutesSinceUpdate != null}
                        · {eventsWord(feed.events)} · updated {minutesAgo(feed.minutesSinceUpdate)}
                      {:else if !feed.error}
                        · not fetched yet
                      {/if}
                    </span>
                    {#if feed.error}
                      <span class="text-destructive text-xs wrap-anywhere" role="status">
                        Couldn't update: {feed.error}.
                        {#if feed.minutesSinceUpdate != null}
                          The calendar shows what was fetched before.
                        {/if}
                      </span>
                    {/if}
                  </div>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    aria-label={`Edit ${feed.name}`}
                    title="Edit calendar"
                    onclick={() => editFeed(feed)}
                  >
                    <PencilIcon />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    class="text-destructive hover:text-destructive"
                    aria-label={`Remove ${feed.name}`}
                    title="Remove calendar"
                    onclick={() => deleteFeed(feed)}
                  >
                    <Trash2Icon />
                  </Button>
                </li>
              {/each}
            </ul>
          {:else if feeds}
            <p class="text-muted-foreground">No calendars are linked to this space.</p>
          {/if}
          <span class="hint">
            Calendars you keep somewhere else, shown read-only with this space's events. Link one by
            its secret iCal address: in Google Calendar it is under the calendar's settings, in
            Outlook under "Publish calendar". Daybook fetches each every half hour while it is open.
          </span>
        </div>
      {/if}

      {#if space && !space.isInbox}
        <div class="field">
          <span class="field-label">Place in the menu</span>
          <div class="flex gap-2">
            <Button variant="outline" size="sm" disabled={place <= 0} onclick={() => shift(-1)}>
              <ArrowUpIcon />
              Move up
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={place >= movable.length - 1}
              onclick={() => shift(1)}
            >
              <ArrowDownIcon />
              Move down
            </Button>
          </div>
        </div>
      {/if}

      <Dialog.Footer>
        {#if space && !space.isInbox}
          <Button
            class="text-destructive hover:text-destructive sm:mr-auto"
            variant="ghost"
            onclick={() => (confirmingDelete = true)}
          >
            <Trash2Icon />
            Delete space
          </Button>
        {/if}
        <Button variant="outline" onclick={() => (open = false)}>Cancel</Button>
        <Button type="submit" disabled={!name.trim() || busy}>
          {space ? "Save" : "Add space"}
        </Button>
      </Dialog.Footer>
    </form>
    <!-- Over this dialog, and outside its form. -->
    {#if space}
      <FeedDialog bind:open={addingFeed} spaceId={space.id} />
      <FeedDialog bind:open={editingFeed} feed={editedFeed} />
      <ConfirmDialog
        bind:open={confirmingDelete}
        title={`Delete ${space.name}?`}
        confirmLabel="Delete space"
        onconfirm={remove}
      >
        {#if space.openTasks === 0}
          The space and any completed tasks in it move to the Trash.
        {:else}
          The space and its {space.openTasks} open {space.openTasks === 1 ? "task" : "tasks"} move to
          the Trash, along with any completed ones.
        {/if}
        {#if space.events === 1}
          Its 1 event goes too, with the tasks that belong to it.
        {:else if space.events > 1}
          Its {space.events} events go too, with the tasks that belong to them.
        {/if}
        {#if space.feeds === 1}
          Its calendar is removed with it.
        {:else if space.feeds > 1}
          Its {space.feeds} calendars are removed with it.
        {/if}
        You can restore them for 30 days.
      </ConfirmDialog>
    {/if}
  </Dialog.Content>
</Dialog.Root>
