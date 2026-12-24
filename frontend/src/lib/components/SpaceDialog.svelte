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
    addTag,
    createSpace,
    deleteFeed,
    deleteSpace,
    moveSpace,
    refreshFeeds,
    renameSpace,
    setSpaceIcon,
  } from "#lib/actions.ts";
  import { app, call, keepOpenForToast } from "#lib/app.svelte.ts";
  import { commands, type Feed, type Icon, type Space } from "#lib/bindings.ts";
  import { spaceIcons } from "#lib/icons.ts";
  import { minutesAgo } from "#lib/events.ts";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import FeedDialog from "./FeedDialog.svelte";
  import TagList from "./TagList.svelte";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import { Input } from "./ui/input/index.ts";
  import * as Tabs from "./ui/tabs/index.ts";

  // A space's settings, a tab for each part: its name and place in the menu,
  // its icon, its tags, and the calendars linked to it. The name and icon are
  // kept by Save; tags and calendars are added, changed and removed each at
  // once. With `space` it changes that space; without, it creates a new one
  // (a name and an icon, no tabs) and goes to it. Open it by setting `open`.
  let {
    open = $bindable(false),
    space,
    oncreated,
  }: { open: boolean; space?: Space; oncreated?: () => void } = $props();

  const tabs = [
    { value: "general", label: "General" },
    { value: "icon", label: "Icon" },
    { value: "tags", label: "Tags" },
    { value: "calendars", label: "Calendars" },
  ];
  let tab = $state("general");
  /** The name of a tag being added, kept by Save; null when none is. */
  let tagDraft = $state<string | null>(null);
  let name = $state("");
  let icon = $state<Icon>("folder");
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

  // Start from the current name and icon each time the dialog opens, and
  // again if it is handed another space while open: the space can arrive a
  // moment after the dialog is told to open. The same space read anew (after
  // a tag was added, say) leaves what was typed alone.
  let spaceId = $derived(space?.id);
  $effect(() => {
    void spaceId;
    if (open) {
      untrack(() => {
        tab = "general";
        tagDraft = null;
        name = space?.name ?? "";
        icon = space?.icon ?? "folder";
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

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    if (space) {
      const renamed = name.trim() === space.name || (await renameSpace(space.id, name));
      const drawn = icon === space.icon || (await setSpaceIcon(space.id, icon));
      // A tag that is refused (its name is taken, say) is left in its field.
      const tagged = !tagDraft?.trim() || (await addTag(space.id, tagDraft));
      if (!tagged) tab = "tags";
      if (renamed && drawn && tagged) open = false;
    } else {
      const id = await createSpace(name, icon);
      if (id) {
        open = false;
        oncreated?.();
        await goto(resolve("/space/[id]", { id }));
      }
    }
    busy = false;
  }
</script>

{#snippet nameField()}
  <label class="field">
    <span class="field-label">Name</span>
    <Input type="text" maxlength={80} placeholder="Work, Personal, Speaking…" bind:value={name} />
  </label>
{/snippet}

{#snippet iconField()}
  <div class="field">
    <span class="field-label" id="space-icon-label">Icon</span>
    <div class="grid w-fit grid-cols-10 gap-1" role="radiogroup" aria-labelledby="space-icon-label">
      {#each spaceIcons as option (option.value)}
        {const chosen = $derived(icon === option.value)}
        {const Glyph = $derived(option.glyph)}
        <button
          class={[
            "focus-visible:ring-ring/50 flex size-8 cursor-pointer items-center justify-center rounded-md outline-none focus-visible:ring-[3px]",
            chosen
              ? "bg-foreground text-background"
              : "text-muted-foreground hover:bg-muted hover:text-foreground",
          ]}
          type="button"
          role="radio"
          aria-checked={chosen}
          aria-label={option.label}
          title={option.label}
          onclick={() => (icon = option.value)}
        >
          <Glyph class="size-4" aria-hidden="true" />
        </button>
      {/each}
    </div>
    <span class="hint">
      Shown beside the space's name. In the menu it is also the switch that shows or hides the space
      in the calendar.
    </span>
  </div>
{/snippet}

{#snippet calendarsField()}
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
      Calendars you keep somewhere else, shown read-only with this space's events. Link one by its
      secret iCal address: in Google Calendar it is under the calendar's settings, in Outlook under
      "Publish calendar". Bydyk fetches each every half hour while it is open.
    </span>
  </div>
{/snippet}

{#snippet placeField()}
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
{/snippet}

<Dialog.Root bind:open>
  <Dialog.Content
    class="max-h-[calc(100dvh-2rem)] overflow-y-auto"
    onInteractOutside={keepOpenForToast}
  >
    <form class="grid gap-4" onsubmit={submit}>
      <Dialog.Header>
        <Dialog.Title>{space ? "Space settings" : "New space"}</Dialog.Title>
      </Dialog.Header>
      {#if space}
        <Tabs.Root bind:value={tab} class="min-h-[22rem] min-w-0 gap-4">
          <Tabs.List class="w-full" aria-label="Space settings sections">
            {#each tabs as each (each.value)}
              <Tabs.Trigger class="min-w-0 max-sm:px-1 max-sm:text-xs" value={each.value}>
                {each.label}
              </Tabs.Trigger>
            {/each}
          </Tabs.List>
          <Tabs.Content class="grid min-w-0 content-start gap-4" value="general">
            {@render nameField()}
            {@render placeField()}
          </Tabs.Content>
          <Tabs.Content class="grid min-w-0 content-start gap-4" value="icon">
            {@render iconField()}
          </Tabs.Content>
          <Tabs.Content class="grid min-w-0 content-start gap-4" value="tags">
            <TagList {space} bind:draft={tagDraft} />
          </Tabs.Content>
          <Tabs.Content class="grid min-w-0 content-start gap-4" value="calendars">
            {@render calendarsField()}
          </Tabs.Content>
        </Tabs.Root>
      {:else}
        {@render nameField()}
        {@render iconField()}
        <p class="hint">
          The space starts with one tag named after it. You can add more, and choose their colors,
          in the space's settings.
        </p>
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
