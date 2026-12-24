<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import { startingTags, tagsOf, tone } from "#lib/tags.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";

  // The space something belongs to and the tags it carries, for the task,
  // event and calendar forms. The space is chosen when the thing is added
  // and stays; `fixed` shows it without the choice. There is always at
  // least one tag: the last one cannot be switched off.
  let {
    spaceId = $bindable(),
    tags = $bindable(),
    fixed = false,
  }: { spaceId: string; tags: string[]; fixed?: boolean } = $props();

  const uid = $props.id();
  let available = $derived(tagsOf(spaceId));
  let spaceName = $derived(app.spaces.find((space) => space.id === spaceId)?.name ?? "");

  /** Another space has other tags: start from its first one. */
  function changeSpace() {
    tags = startingTags(spaceId);
  }

  function toggle(id: string) {
    if (!tags.includes(id)) tags = [...tags, id];
    else if (tags.length > 1) tags = tags.filter((tag) => tag !== id);
  }
</script>

{#if fixed}
  <div class="field">
    <span class="field-label">Space</span>
    <span>{spaceName}</span>
  </div>
{:else}
  <label class="field">
    <span class="field-label">Space</span>
    <NativeSelect.Root class="w-full" bind:value={spaceId} onchange={changeSpace}>
      {#each app.spaces as space (space.id)}
        <NativeSelect.Option value={space.id}>{space.name}</NativeSelect.Option>
      {/each}
    </NativeSelect.Root>
  </label>
{/if}

<div class="field">
  <span class="field-label" id="{uid}-label">Tags</span>
  <div class="flex flex-wrap gap-1.5" role="group" aria-labelledby="{uid}-label">
    {#each available as tag (tag.id)}
      {const on = $derived(tags.includes(tag.id))}
      {const last = $derived(on && tags.length === 1)}
      <button
        class={[
          "focus-visible:ring-ring/50 flex max-w-full cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-sm outline-none focus-visible:ring-[3px]",
          on ? "bg-accent text-accent-foreground border-foreground/30" : "text-muted-foreground",
          last && "cursor-default",
        ]}
        type="button"
        aria-pressed={on}
        aria-disabled={last}
        title={last ? "At least one tag is needed" : undefined}
        onclick={() => toggle(tag.id)}
      >
        <span
          class={["size-2 shrink-0 rounded-full", !on && "opacity-50"]}
          style:background-color={tone(tag.color)}
          aria-hidden="true"
        ></span>
        <span class="truncate">{tag.name}</span>
      </button>
    {/each}
  </div>
  {#if available.length === 1}
    <span class="hint">Add more tags in the space's settings.</span>
  {/if}
</div>
