<script lang="ts">
  import { Input } from "./ui/input/index.ts";

  // Two inputs for choosing a passphrase. `value` is the passphrase once both
  // inputs agree and it is long enough, otherwise null.
  let { value = $bindable(null), label }: { value: string | null; label: string } = $props();

  const MIN_LENGTH = 8;

  let first = $state("");
  let second = $state("");

  let problem = $derived.by(() => {
    if (first.length === 0) return null;
    if ([...first].length < MIN_LENGTH) return `Use at least ${MIN_LENGTH} characters.`;
    if (second.length > 0 && first !== second) return "The two passphrases don't match.";
    return null;
  });

  $effect(() => {
    value = [...first].length >= MIN_LENGTH && first === second ? first : null;
  });
</script>

<label class="field">
  <span class="field-label">{label}</span>
  <Input type="password" autocomplete="new-password" bind:value={first} />
</label>
<label class="field">
  <span class="field-label">Repeat it</span>
  <Input type="password" autocomplete="new-password" bind:value={second} />
</label>
<p class="hint" aria-live="polite">
  {problem ?? "You'll type this each time Daybook starts."}
</p>
