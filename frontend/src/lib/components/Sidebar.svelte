<script lang="ts">
  import { resolve } from "$app/paths";
  import { page } from "$app/state";
  import { app, describeError } from "#lib/app.svelte.ts";
  import type { Theme } from "#lib/bindings.ts";

  let { onnavigate }: { onnavigate?: () => void } = $props();

  const themes: { value: Theme; label: string }[] = [
    { value: "system", label: "Auto" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];

  let error = $state<string | null>(null);

  async function chooseTheme(theme: Theme) {
    error = null;
    try {
      await app.setTheme(theme);
    } catch (e) {
      error = describeError(e);
    }
  }
</script>

<nav class="sidebar" aria-label="Main">
  <p class="brand">Daybook</p>

  <ul>
    <li>
      <a
        href={resolve("/")}
        aria-current={page.url.pathname === "/" ? "page" : undefined}
        onclick={onnavigate}
      >
        Upcoming
      </a>
    </li>
  </ul>

  <h2>Scopes</h2>
  <ul>
    {#each app.scopes as scope (scope.id)}
      <li><span class="scope">{scope.name}</span></li>
    {/each}
  </ul>

  <div class="footer">
    <fieldset>
      <legend>Theme</legend>
      {#each themes as theme (theme.value)}
        <label class:selected={app.settings.theme === theme.value}>
          <input
            class="visually-hidden"
            type="radio"
            name="theme"
            value={theme.value}
            checked={app.settings.theme === theme.value}
            onchange={() => chooseTheme(theme.value)}
          />
          {theme.label}
        </label>
      {/each}
    </fieldset>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </div>
</nav>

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

  h2 {
    margin: 1rem 0 0.25rem;
    padding: 0 0.5rem;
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

  a,
  .scope {
    display: block;
    padding: 0.375rem 0.5rem;
    border-radius: var(--radius-small);
    text-decoration: none;
  }

  a:hover {
    background: var(--border);
  }

  a[aria-current="page"] {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .footer {
    margin-top: auto;
    padding-top: 1rem;
    display: grid;
    gap: 0.5rem;
  }

  fieldset {
    margin: 0;
    padding: 0.1875rem;
    border: 1px solid var(--border);
    border-radius: var(--radius-small);
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 0.125rem;
  }

  legend {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  fieldset label {
    padding: 0.25rem 0;
    border-radius: 3px;
    font-size: 0.8125rem;
    text-align: center;
    color: var(--text-muted);
    cursor: pointer;
  }

  fieldset label.selected {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
  }

  fieldset label:has(:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
</style>
