<script lang="ts">
  import type { Snippet } from "svelte";
  import * as Card from "./ui/card/index.ts";

  // The centred panel used by the setup, recovery-code and unlock screens.
  let { title, children }: { title: string; children: Snippet } = $props();
</script>

<main class="grid min-h-full place-items-center p-6">
  <Card.Root class="w-full max-w-xl">
    <Card.Header>
      <Card.Description>Daybook</Card.Description>
      <Card.Title class="text-xl">
        <h1>{title}</h1>
      </Card.Title>
    </Card.Header>
    <Card.Content class="grid gap-4">
      {@render children()}
    </Card.Content>
  </Card.Root>
</main>
