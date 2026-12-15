<script lang="ts">
  import { localToday } from "#lib/dates.ts";

  // A date, optional unless `required`.
  //
  // By default the date input is always there, ready to use. With `addLabel`
  // it stays behind a button until wanted, for dates most tasks never have:
  // an empty date input shows placeholder digits that can pass for a value.
  let {
    value = $bindable(""),
    label,
    addLabel,
    required = false,
  }: {
    /** `YYYY-MM-DD`, or "" for none. */
    value: string;
    label: string;
    /** If given, an empty field shows this button instead of the input. */
    addLabel?: string;
    /** The date cannot be cleared. */
    required?: boolean;
  } = $props();
</script>

{#if value === "" && addLabel}
  <button class="button" type="button" onclick={() => (value = localToday())}>{addLabel}</button>
{:else}
  <span class="set">
    <input type="date" aria-label={label} {required} bind:value />
    {#if value !== "" && !required}
      <button class="button plain" type="button" onclick={() => (value = "")}>Clear</button>
    {/if}
  </span>
{/if}

<style>
  .button {
    justify-self: start;
  }

  .set {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  input {
    padding: 0.4375rem 0.625rem;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-small);
    background: var(--surface);
  }
</style>
