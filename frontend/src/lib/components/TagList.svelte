<script lang="ts">
  import { tick } from "svelte";
  import ArrowDownIcon from "@lucide/svelte/icons/arrow-down";
  import ArrowUpIcon from "@lucide/svelte/icons/arrow-up";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import XIcon from "@lucide/svelte/icons/x";
  import { deleteTag, moveTag, saveTag } from "#lib/actions.ts";
  import type { Color, Space, Tag } from "#lib/bindings.ts";
  import { tagColors, tone } from "#lib/tags.ts";
  import { Button } from "./ui/button/index.ts";
  import { Input } from "./ui/input/index.ts";
  import * as Popover from "./ui/popover/index.ts";

  // The tags of a space, in its settings: each can be renamed, recolored,
  // moved and deleted, and each of those changes is saved at once. A new
  // tag is different: the + button opens a field for its name, and the
  // dialog's Save adds it. `draft` is that name, or null while no tag is
  // being added.
  let { space, draft = $bindable(null) }: { space: Space; draft?: string | null } = $props();

  let draftField = $state<HTMLInputElement | null>(null);

  async function startDraft() {
    draft ??= "";
    await tick();
    draftField?.focus();
  }
  /** The tag whose colors are open, if any. */
  let coloring = $state<string | null>(null);

  const itemsWord = (count: number) => (count === 1 ? "1 item" : `${count} items`);

  /** Why a tag cannot be deleted, or null when it can. */
  function kept(tag: Tag): string | null {
    if (space.tags.length === 1) return "A space needs at least one tag";
    if (tag.onlyTagOf > 0) {
      return `The only tag of ${itemsWord(tag.onlyTagOf)}: give ${tag.onlyTagOf === 1 ? "it" : "them"} another tag first`;
    }
    return null;
  }

  /** Saves a name typed into a tag's field; one that is refused is put back. */
  async function rename(tag: Tag, field: HTMLInputElement) {
    const name = field.value.trim();
    if (name === tag.name) return;
    if (name === "" || !(await saveTag(tag, name, tag.color))) field.value = tag.name;
  }

  function recolor(tag: Tag, color: Color) {
    coloring = null;
    if (color !== tag.color) void saveTag(tag, tag.name, color);
  }

  function shift(index: number, by: -1 | 1) {
    const tag = space.tags[index];
    const before = by === -1 ? space.tags[index - 1] : space.tags[index + 2];
    if (tag) void moveTag(tag.id, before?.id ?? null);
  }

  /** Enter in one of these fields is for the field, not for the dialog's Save. */
  function onEnter(event: KeyboardEvent, run: () => void) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    run();
  }
</script>

<div class="field">
  <div class="flex items-center gap-1">
    <span class="field-label flex-1">Tags</span>
    <Button
      variant="ghost"
      size="icon-xs"
      aria-label="Add tag"
      title="Add tag"
      disabled={draft !== null}
      onclick={startDraft}
    >
      <PlusIcon />
    </Button>
  </div>
  <ul class="grid gap-1.5">
    {#each space.tags as tag, index (tag.id)}
      {const reason = $derived(kept(tag))}
      <li class="flex items-center gap-1">
        <Popover.Root
          open={coloring === tag.id}
          onOpenChange={(open) => (coloring = open ? tag.id : null)}
        >
          <Popover.Trigger
            class="ring-offset-background focus-visible:ring-ring mr-1 size-5 shrink-0 cursor-pointer rounded-full ring-offset-2 outline-none focus-visible:ring-2"
            style={`background-color: ${tone(tag.color)}`}
            aria-label={`Color of ${tag.name}`}
            title="Change color"
          />
          <Popover.Content class="w-auto p-3" align="start">
            <div class="grid grid-cols-6 gap-2.5" role="radiogroup" aria-label="Color">
              {#each tagColors as option (option.value)}
                {const chosen = $derived(tag.color === option.value)}
                <button
                  class={[
                    "ring-offset-popover size-6 cursor-pointer rounded-full ring-offset-2 outline-none focus-visible:ring-2",
                    chosen && "ring-foreground ring-2",
                  ]}
                  style:background-color={tone(option.value)}
                  type="button"
                  role="radio"
                  aria-checked={chosen}
                  aria-label={option.label}
                  title={option.label}
                  onclick={() => recolor(tag, option.value)}
                ></button>
              {/each}
            </div>
          </Popover.Content>
        </Popover.Root>
        <Input
          class="h-8 min-w-0 flex-1"
          type="text"
          maxlength={40}
          value={tag.name}
          aria-label={`Name of the tag ${tag.name}`}
          onchange={(event) => rename(tag, event.currentTarget)}
          onkeydown={(event) => onEnter(event, () => event.currentTarget.blur())}
        />
        <span class="text-muted-foreground w-16 shrink-0 text-right text-xs tabular-nums">
          {itemsWord(tag.items)}
        </span>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={`Move ${tag.name} up`}
          title="Move up"
          disabled={index === 0}
          onclick={() => shift(index, -1)}
        >
          <ArrowUpIcon />
        </Button>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={`Move ${tag.name} down`}
          title="Move down"
          disabled={index === space.tags.length - 1}
          onclick={() => shift(index, 1)}
        >
          <ArrowDownIcon />
        </Button>
        <!-- Kept focusable while it cannot be used, so the reason can be read. -->
        <Button
          variant="ghost"
          size="icon-xs"
          class={[
            "text-destructive hover:text-destructive",
            reason && "cursor-not-allowed opacity-40",
          ]}
          aria-label={reason ? `${tag.name} can't be deleted: ${reason}` : `Delete ${tag.name}`}
          aria-disabled={reason !== null}
          title={reason ?? "Delete tag"}
          onclick={() => {
            if (!reason) void deleteTag(tag);
          }}
        >
          <Trash2Icon />
        </Button>
      </li>
    {/each}
  </ul>
  {#if draft !== null}
    <!-- Enter here is the dialog's Save, which adds the tag. -->
    <div class="flex items-center gap-1">
      <Input
        class="h-8 min-w-0 flex-1"
        type="text"
        maxlength={40}
        placeholder="New tag"
        aria-label="New tag"
        bind:ref={draftField}
        bind:value={draft}
      />
      <Button
        variant="ghost"
        size="icon-xs"
        aria-label="Don't add the tag"
        title="Don't add"
        onclick={() => (draft = null)}
      >
        <XIcon />
      </Button>
    </div>
  {/if}
  <span class="hint">
    Tags carry the colors that mark this space's tasks and events in the calendar. Each task or
    event has at least one and can have several. New ones start with the first tag in this list.
    {#if draft !== null}The new tag is added when you save.{/if}
  </span>
</div>
