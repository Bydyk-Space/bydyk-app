<script lang="ts">
  import XIcon from "@lucide/svelte/icons/x";
  import { app } from "#lib/app.svelte.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";
  import { Button } from "./ui/button/index.ts";

  // A time of day, picked as an hour and a minute from two lists. "--" for
  // the hour means no time; with `required` that choice is not offered.
  let {
    value = $bindable(""),
    label,
    required = false,
    onchange,
  }: {
    /** `HH:MM` in 24-hour form, or "" for none, whatever form is shown. */
    value: string;
    label: string;
    /** The time cannot be cleared. */
    required?: boolean;
    /** Called with the new value when the user picks one. */
    onchange?: (value: string) => void;
  } = $props();

  const NONE = "";
  const two = (n: number) => String(n).padStart(2, "0");
  // The hours are always kept in 24-hour form; with am and pm chosen in
  // Settings they are only labelled differently ("3 pm" for 15).
  const hours = Array.from({ length: 24 }, (_, hour) => two(hour));
  const hourLabel = (hour: string) =>
    app.settings.timeFormat === "twelveHour"
      ? `${Number(hour) % 12 || 12} ${Number(hour) < 12 ? "am" : "pm"}`
      : hour;
  const minutes = Array.from({ length: 60 }, (_, minute) => two(minute));

  let hour = $derived(value.slice(0, 2));
  let minute = $derived(value.slice(3, 5));

  function set(picked: string) {
    value = picked;
    onchange?.(picked);
  }

  function setHour(picked: string) {
    set(picked === NONE ? "" : `${picked}:${minute || "00"}`);
  }
</script>

<span class="flex items-center gap-1 tabular-nums" role="group" aria-label={label}>
  <NativeSelect.Root
    aria-label="Hour"
    value={hour}
    onchange={(event) => setHour(event.currentTarget.value)}
  >
    {#if !required || value === ""}
      <NativeSelect.Option value={NONE}>--</NativeSelect.Option>
    {/if}
    {#each hours as option (option)}
      <NativeSelect.Option value={option}>{hourLabel(option)}</NativeSelect.Option>
    {/each}
  </NativeSelect.Root>
  <span aria-hidden="true">:</span>
  <NativeSelect.Root
    aria-label="Minute"
    value={minute}
    disabled={value === ""}
    onchange={(event) => set(`${hour}:${event.currentTarget.value}`)}
  >
    {#if value === ""}
      <NativeSelect.Option value={NONE}>--</NativeSelect.Option>
    {/if}
    {#each minutes as option (option)}
      <NativeSelect.Option value={option}>{option}</NativeSelect.Option>
    {/each}
  </NativeSelect.Root>
  {#if value !== "" && !required}
    <Button
      variant="ghost"
      size="icon-xs"
      class="text-muted-foreground"
      aria-label={`Clear ${label.toLowerCase()}`}
      title="Clear"
      onclick={() => set("")}
    >
      <XIcon />
    </Button>
  {/if}
</span>
