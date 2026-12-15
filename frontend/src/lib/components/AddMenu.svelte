<script lang="ts">
  import { app } from "#lib/app.svelte.ts";
  import IconButton from "./IconButton.svelte";

  // The plus button on pages that show both tasks and events: it opens a
  // two-item menu, and each item opens that kind's dialog.
  let { date }: { /** `YYYY-MM-DD` the new item starts on, if any. */ date: string | null } =
    $props();

  let open = $state(false);
  let wrapper = $state<HTMLElement>();

  function newTask() {
    open = false;
    app.taskEditor = { mode: "new", scopeId: null, date };
  }

  function newEvent() {
    open = false;
    app.eventEditor = { mode: "new", date };
  }

  function clickAway(event: MouseEvent) {
    if (open && wrapper && !wrapper.contains(event.target as Node)) open = false;
  }

  function keydown(event: KeyboardEvent) {
    if (open && event.key === "Escape") open = false;
  }
</script>

<svelte:window onclick={clickAway} onkeydown={keydown} />

<span class="wrapper" bind:this={wrapper}>
  <IconButton icon="plus" label="Add task or event" onclick={() => (open = !open)} />
  {#if open}
    <span class="menu" role="menu" aria-label="Add">
      <button type="button" role="menuitem" onclick={newTask}>Task</button>
      <button type="button" role="menuitem" onclick={newEvent}>Event</button>
    </span>
  {/if}
</span>

<style>
  .wrapper {
    position: relative;
    display: inline-flex;
  }

  .menu {
    position: absolute;
    top: calc(100% + 0.25rem);
    left: 0;
    z-index: 1;
    display: grid;
    min-width: 7rem;
    padding: 0.25rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
  }

  .menu button {
    padding: 0.375rem 0.625rem;
    border: 0;
    border-radius: var(--radius-small);
    background: none;
    text-align: left;
    cursor: pointer;
  }

  .menu button:hover,
  .menu button:focus-visible {
    background: var(--sunken);
  }
</style>
