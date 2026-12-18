<script lang="ts">
  import BellIcon from "@lucide/svelte/icons/bell";
  import XIcon from "@lucide/svelte/icons/x";
  import { app } from "#lib/app.svelte.ts";
  import { clock } from "#lib/clock.ts";
  import {
    dayChoices,
    maxReminders,
    reminderLabel,
    remindersLabel,
    timedChoices,
  } from "#lib/reminders.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";

  // The reminders of a task or an event: each a time before it, shown as a
  // removable chip, with a list to add another from. Kept longest first.
  // For something with a time, one button sets the reminders chosen in
  // Settings for that (10 minutes and 1 minute before, unless changed).
  let {
    value = $bindable([]),
    timed,
    dated = true,
    quick = true,
  }: {
    /** Minutes before the item that each reminder is given. */
    value: number[];
    /** The item has a time of day, not only a date. */
    timed: boolean;
    /** The item has a date at all; without one there is nothing to count back from. */
    dated?: boolean;
    /** Offer to set the reminders from Settings in one go. */
    quick?: boolean;
  } = $props();

  let preset = $derived(app.settings.reminderPreset);
  let offersPreset = $derived(
    quick &&
      timed &&
      dated &&
      preset.length > 0 &&
      (preset.length !== value.length || preset.some((minutes) => !value.includes(minutes))),
  );

  let choices = $derived(
    (timed ? timedChoices : dayChoices).filter((minutes) => !value.includes(minutes)),
  );

  function add(picked: string) {
    if (picked === "") return;
    value = [...value, Number(picked)].sort((a, b) => b - a);
  }

  function remove(minutes: number) {
    value = value.filter((other) => other !== minutes);
  }
</script>

<div class="grid gap-2">
  {#if value.length > 0}
    <ul class="flex flex-wrap gap-1.5">
      {#each value as minutes (minutes)}
        <li class="bg-secondary text-secondary-foreground flex items-center rounded-md text-sm">
          <span class="flex items-center gap-1.5 py-1 pl-2">
            <BellIcon class="size-3.5 opacity-70" aria-hidden="true" />
            {reminderLabel(minutes, timed)}
          </span>
          <button
            class="hover:bg-foreground/10 ml-0.5 grid size-7 place-items-center rounded-md"
            type="button"
            aria-label={`Remove the reminder ${reminderLabel(minutes, timed).toLowerCase()}`}
            title="Remove"
            onclick={() => remove(minutes)}
          >
            <XIcon class="size-3.5" aria-hidden="true" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if !dated}
    <p class="hint">Set a date first; a reminder is counted back from it.</p>
  {:else if value.length < maxReminders && choices.length > 0}
    <!-- Picking from it adds; it holds nothing itself, so it is made afresh
         after every change and starts on its first line again. -->
    {#key value}
      <NativeSelect.Root
        class="w-full"
        aria-label="Add a reminder"
        value=""
        onchange={(event) => add(event.currentTarget.value)}
      >
        <NativeSelect.Option value="">
          {value.length === 0 ? "No reminder" : "Add another…"}
        </NativeSelect.Option>
        {#each choices as minutes (minutes)}
          <NativeSelect.Option value={String(minutes)}>
            {reminderLabel(minutes, timed)}
          </NativeSelect.Option>
        {/each}
      </NativeSelect.Root>
    {/key}
  {/if}

  {#if offersPreset}
    <button
      class="text-primary justify-self-start text-sm underline-offset-4 hover:underline"
      type="button"
      onclick={() => (value = [...preset])}
    >
      Remind {remindersLabel(preset)}
    </button>
  {/if}

  {#if dated && !timed && value.length > 0}
    <p class="hint">
      Without a time of day, reminders are given at {clock(app.settings.reminderTime)}. That time is
      set in Settings.
    </p>
  {/if}
</div>
