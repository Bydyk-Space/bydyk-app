<script lang="ts">
  // A small round button showing only an icon. `label` says what it does,
  // for screen readers and the tooltip.
  type Icon = "plus" | "pencil" | "gear" | "left" | "right";

  let { icon, label, onclick }: { icon: Icon; label: string; onclick: () => void } = $props();

  const paths: Record<Icon, string> = {
    plus: "M8 3v10M3 8h10",
    left: "M10 3L5 8l5 5",
    right: "M6 3l5 5-5 5",
    pencil: "M11.2 2.6l2.2 2.2L5.6 12.6 2.8 13.2l.6-2.8zM9.8 4l2.2 2.2",
    // A ring with a hub and eight teeth.
    gear:
      "M8 3.5a4.5 4.5 0 1 0 0 9a4.5 4.5 0 0 0 0-9zM8 6.25a1.75 1.75 0 1 0 0 3.5a1.75 1.75 0 0 0 0-3.5z" +
      "M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2" +
      "M3.4 3.4l1.42 1.42M11.18 11.18l1.42 1.42M3.4 12.6l1.42-1.42M11.18 4.82l1.42-1.42",
  };
</script>

<button class="icon" type="button" aria-label={label} title={label} {onclick}>
  <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
    <path
      d={paths[icon]}
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
</button>

<style>
  .icon {
    flex: none;
    display: inline-grid;
    place-items: center;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 50%;
    background: none;
    color: var(--text-muted);
    cursor: pointer;
  }

  .icon:hover {
    border-color: var(--border-strong);
    background: var(--surface);
    color: var(--accent);
  }
</style>
