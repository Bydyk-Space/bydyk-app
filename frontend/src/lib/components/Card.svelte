<script lang="ts">
  import type { Snippet } from "svelte";

  // The centred panel used by the setup, recovery-code and unlock screens.
  let { title, children }: { title: string; children: Snippet } = $props();
</script>

<main class="stage">
  <section class="card" aria-labelledby="card-title">
    <p class="brand">Daybook</p>
    <h1 id="card-title">{title}</h1>
    {@render children()}
  </section>
</main>

<style>
  .stage {
    min-height: 100%;
    display: grid;
    place-items: center;
    padding: 1.5rem;
  }

  .card {
    width: min(100%, 34rem);
    display: grid;
    gap: 1rem;
    padding: 2rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }

  .brand {
    color: var(--accent);
    font-size: 0.8125rem;
    font-weight: 650;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  @media (max-width: 30rem) {
    .stage {
      padding: 0;
      place-items: stretch;
    }

    .card {
      border: 0;
      border-radius: 0;
      padding: 1.5rem 1.25rem;
      align-content: start;
    }
  }
</style>
