<script lang="ts">
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { setScopeVisible } from "#lib/actions.ts";
  import { app } from "#lib/app.svelte.ts";
  import IconButton from "./IconButton.svelte";
  import ScopeDialog from "./ScopeDialog.svelte";
  import SettingsDialog from "./SettingsDialog.svelte";

  let { onnavigate }: { onnavigate?: () => void } = $props();

  let addingScope = $state(false);
  let showingSettings = $state(false);

  const current = (path: string) => (page.url.pathname === path ? "page" : undefined);
</script>

<nav class="sidebar" aria-label="Main">
  <p class="brand">Daybook</p>

  <ul>
    <li>
      <a class="link" href={resolve("/")} aria-current={current(resolve("/"))} onclick={onnavigate}>
        Upcoming
      </a>
    </li>
    <li>
      <a
        class="link"
        href={resolve("/calendar")}
        aria-current={current(resolve("/calendar"))}
        onclick={onnavigate}
      >
        Calendar
      </a>
    </li>
  </ul>

  <div class="heading">
    <h2>Scopes</h2>
    <IconButton icon="plus" label="Add scope" onclick={() => (addingScope = true)} />
  </div>
  <ul>
    {#each app.scopes as scope (scope.id)}
      {@const href = resolve("/scope/[id]", { id: scope.id })}
      <li class="scope">
        <input
          type="checkbox"
          checked={scope.visible}
          aria-label={`Show ${scope.name} in Upcoming and Calendar`}
          title="Show in Upcoming and Calendar"
          onchange={(event) => setScopeVisible(scope.id, event.currentTarget.checked)}
        />
        <a class="link" {href} aria-current={current(href)} onclick={onnavigate}>
          <span class="name">{scope.name}</span>
          {#if scope.openTasks > 0}
            <span class="count" aria-label={`${scope.openTasks} open tasks`}>
              {scope.openTasks}
            </span>
          {/if}
        </a>
      </li>
    {/each}
  </ul>

  <div class="footer">
    <a
      class="link"
      href={resolve("/trash")}
      aria-current={current(resolve("/trash"))}
      onclick={onnavigate}
    >
      Trash
    </a>
    <IconButton icon="gear" label="Settings" onclick={() => (showingSettings = true)} />
  </div>
</nav>

<ScopeDialog bind:open={addingScope} oncreated={onnavigate} />
<SettingsDialog bind:open={showingSettings} />

<style>
  .sidebar {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 1rem 0.75rem;
    background: var(--sunken);
    border-right: 1px solid var(--border);
    overflow-y: auto;
    user-select: none;
  }

  .brand {
    padding: 0 0.5rem 0.75rem;
    font-weight: 650;
    font-size: 1.0625rem;
  }

  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 1rem 0 0.25rem;
    padding: 0 0.125rem 0 0.5rem;
  }

  h2 {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 1px;
  }

  .link {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.375rem 0.5rem;
    border-radius: var(--radius-small);
    text-decoration: none;
  }

  .link:hover {
    background: var(--border);
  }

  .link[aria-current="page"] {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .scope {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding-left: 0.375rem;
  }

  .scope input {
    flex: none;
    width: 0.9375rem;
    height: 0.9375rem;
    margin: 0;
    accent-color: var(--accent);
  }

  .scope .link {
    flex: 1;
    min-width: 0;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    flex: none;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }

  .footer {
    margin-top: auto;
    padding-top: 1rem;
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }

  .footer .link {
    flex: 1;
  }
</style>
