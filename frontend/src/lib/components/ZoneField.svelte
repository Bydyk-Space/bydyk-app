<script lang="ts">
  import { zoneNames } from "#lib/dates.ts";

  // A text field for an IANA time zone name, with the known names offered as
  // you type. `value` is "" for none; `problem` is set while what has been
  // typed is not a known zone.
  let {
    value = $bindable(""),
    problem = $bindable(null),
    label,
    placeholder,
    onchange,
  }: {
    value: string;
    problem?: string | null;
    label: string;
    placeholder: string;
    /** Called when the field is committed (Enter or leaving it) with a usable value. */
    onchange?: (value: string) => void;
  } = $props();

  const zones = zoneNames();
  const listId = $props.id();

  $effect(() => {
    problem = value !== "" && !zones.includes(value) ? "Pick a zone from the list." : null;
  });
</script>

<label class="field">
  <span>{label}</span>
  <input
    type="text"
    list={listId}
    {placeholder}
    autocomplete="off"
    spellcheck="false"
    bind:value
    onchange={() => {
      if (problem === null) onchange?.(value);
    }}
  />
  <datalist id={listId}>
    {#each zones as name (name)}
      <option value={name}></option>
    {/each}
  </datalist>
</label>
