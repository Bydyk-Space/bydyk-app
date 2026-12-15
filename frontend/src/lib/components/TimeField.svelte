<script lang="ts">
  // A time of day, picked as an hour and a minute. Two plain lists work the
  // same in every webview, which the built-in time input does not. "--" for
  // the hour means no time; with `required` that choice is not offered.
  let {
    value = $bindable(""),
    label,
    required = false,
  }: {
    /** `HH:MM` in 24-hour form, or "" for none. */
    value: string;
    label: string;
    /** The time cannot be cleared. */
    required?: boolean;
  } = $props();

  const NONE = "";
  const two = (n: number) => String(n).padStart(2, "0");
  const hours = Array.from({ length: 24 }, (_, hour) => two(hour));
  const minutes = Array.from({ length: 60 }, (_, minute) => two(minute));

  let hour = $derived(value.slice(0, 2));
  let minute = $derived(value.slice(3, 5));

  function setHour(picked: string) {
    value = picked === NONE ? "" : `${picked}:${minute || "00"}`;
  }
</script>

<span class="set" role="group" aria-label={label}>
  <select aria-label="Hour" value={hour} onchange={(event) => setHour(event.currentTarget.value)}>
    {#if !required || value === ""}
      <option value={NONE}>--</option>
    {/if}
    {#each hours as option (option)}
      <option value={option}>{option}</option>
    {/each}
  </select>
  <span aria-hidden="true">:</span>
  <select
    aria-label="Minute"
    value={minute}
    disabled={value === ""}
    onchange={(event) => (value = `${hour}:${event.currentTarget.value}`)}
  >
    {#if value === ""}
      <option value={NONE}>--</option>
    {/if}
    {#each minutes as option (option)}
      <option value={option}>{option}</option>
    {/each}
  </select>
  {#if value !== "" && !required}
    <button class="button plain" type="button" onclick={() => (value = "")}>Clear</button>
  {/if}
</span>

<style>
  .set {
    display: flex;
    align-items: center;
    gap: 0.375rem;
  }

  .button {
    margin-left: 0.125rem;
  }

  select {
    padding: 0.4375rem 0.5rem;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-small);
    background: var(--surface);
    font-variant-numeric: tabular-nums;
  }

  select:disabled {
    opacity: 0.5;
  }
</style>
