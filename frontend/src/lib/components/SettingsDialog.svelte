<script lang="ts">
  import { app, call, keepOpenForToast } from "#lib/app.svelte.ts";
  import { commands } from "#lib/bindings.ts";
  import type { TextSize, Theme, TimeFormat, WeekStart } from "#lib/bindings.ts";
  import { systemZone } from "#lib/dates.ts";
  import Segments from "./Segments.svelte";
  import RemindersField from "./RemindersField.svelte";
  import TimeField from "./TimeField.svelte";
  import { Checkbox } from "./ui/checkbox/index.ts";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";
  import ZoneField from "./ZoneField.svelte";

  // App settings. Open it by setting `open`.
  let { open = $bindable(false) }: { open: boolean } = $props();

  const themes: { value: Theme; label: string }[] = [
    { value: "system", label: "Auto" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];

  const weekStarts: { value: WeekStart; label: string }[] = [
    { value: "monday", label: "Monday" },
    { value: "sunday", label: "Sunday" },
    { value: "saturday", label: "Saturday" },
  ];

  const timeFormats: { value: TimeFormat; label: string }[] = [
    { value: "twentyFourHour", label: "24-hour" },
    { value: "twelveHour", label: "am / pm" },
  ];

  const textSizes: { value: TextSize; label: string }[] = [
    { value: "small", label: "Small" },
    { value: "medium", label: "Medium" },
    { value: "large", label: "Large" },
  ];

  let zone = $derived(app.settings.defaultZone ?? "");

  /** Saves the default zone; "" clears it. */
  function saveZone(value: string) {
    app.setDefaultZone(value === "" ? null : value).catch((error) => app.fail(error));
  }

  function chooseTheme(theme: Theme) {
    app.setTheme(theme).catch((error) => app.fail(error));
  }

  function chooseWeekStart(weekStart: WeekStart) {
    app.setWeekStart(weekStart).catch((error) => app.fail(error));
  }

  // The choices offered, plus whatever is set if it is none of them.
  let leads = $derived(
    [...new Set([0, 1, 2, 3, 5, 7, 10, 14, 21, 30, app.settings.leadDays])].sort((a, b) => a - b),
  );

  function chooseLeadDays(days: number) {
    app.setLeadDays(days).catch((error) => app.fail(error));
  }

  function chooseTextSize(textSize: TextSize) {
    app.setTextSize(textSize).catch((error) => app.fail(error));
  }

  function chooseReminderTime(time: string) {
    app.setReminderTime(time).catch((error) => app.fail(error));
  }

  function chooseReminderPreset(minutes: number[]) {
    app.setReminderPreset(minutes).catch((error) => app.fail(error));
  }

  function chooseKeepRunning(keepRunning: boolean) {
    app.setKeepRunning(keepRunning).catch((error) => app.fail(error));
  }

  // Kept by the system, not in Daybook's settings; null where it cannot be
  // set (a development build), and then the choice is not offered.
  let startAtLogin = $state<boolean | null>(null);
  $effect(() => {
    if (open) {
      call(commands.startAtLogin())
        .then((enabled) => (startAtLogin = enabled))
        .catch((error) => app.fail(error));
    }
  });

  function chooseStartAtLogin(enabled: boolean) {
    call(commands.setStartAtLogin(enabled))
      .then((now) => (startAtLogin = now))
      .catch((error) => app.fail(error));
  }

  function chooseTimeFormat(timeFormat: TimeFormat) {
    app.setTimeFormat(timeFormat).catch((error) => app.fail(error));
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content
    class="max-h-[calc(100dvh-2rem)] gap-5 overflow-y-auto"
    onInteractOutside={keepOpenForToast}
  >
    <Dialog.Header>
      <Dialog.Title>Settings</Dialog.Title>
    </Dialog.Header>

    <div class="field">
      <span class="field-label">Theme</span>
      <Segments value={app.settings.theme} options={themes} label="Theme" onchange={chooseTheme} />
      <p class="hint">Auto follows your system's light or dark setting.</p>
    </div>

    <div class="field">
      <span class="field-label">Text size</span>
      <Segments
        value={app.settings.textSize}
        options={textSizes}
        label="Text size"
        onchange={chooseTextSize}
      />
      <p class="hint">Everything in the window grows or shrinks with the text.</p>
    </div>

    <div class="field">
      <span class="field-label">Week starts on</span>
      <Segments
        value={app.settings.weekStart}
        options={weekStarts}
        label="Week starts on"
        onchange={chooseWeekStart}
      />
      <p class="hint">The first column of the calendar and of the date picker.</p>
    </div>

    <div class="field">
      <span class="field-label">Time format</span>
      <Segments
        value={app.settings.timeFormat}
        options={timeFormats}
        label="Time format"
        onchange={chooseTimeFormat}
      />
      <p class="hint">
        Half past three in the afternoon is
        {app.settings.timeFormat === "twelveHour" ? "3:30 pm" : "15:30"}.
      </p>
    </div>

    <label class="field">
      <span class="field-label">Start working on tasks</span>
      <NativeSelect.Root
        class="w-full"
        value={String(app.settings.leadDays)}
        onchange={(event) => chooseLeadDays(Number(event.currentTarget.value))}
      >
        {#each leads as days (days)}
          <NativeSelect.Option value={String(days)}>
            {days === 0
              ? "On the due day"
              : `${days} ${days === 1 ? "day" : "days"} before they are due`}
          </NativeSelect.Option>
        {/each}
      </NativeSelect.Root>
      <span class="hint">
        From then until it is done, a task shows on today in the calendar. A task's own start date
        wins over this.
      </span>
    </label>

    <div class="group-box">
      <span class="field-label">Reminders</span>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
        <span>Without a time of day, remind at</span>
        <TimeField
          value={app.settings.reminderTime}
          label="Time of day for reminders"
          required
          onchange={chooseReminderTime}
        />
      </div>
      <p class="hint">
        A task or an event that has a date but no time is reminded about at this time, on the day or
        as many days before as its reminder says.
      </p>
      <div class="grid gap-1.5">
        <span class="text-sm">Reminders set in one go</span>
        <RemindersField
          bind:value={() => app.settings.reminderPreset, chooseReminderPreset}
          timed
          quick={false}
        />
        <p class="hint">
          A task or an event with a time offers to set all of these at once. With none, it does not
          offer.
        </p>
      </div>
      <label class="flex items-start gap-2 text-sm">
        <Checkbox
          class="mt-0.5"
          checked={app.settings.keepRunning}
          onCheckedChange={chooseKeepRunning}
        />
        <span>
          Keep Daybook running when its window is closed
          <span class="hint block">
            Reminders only come while Daybook runs. Closed this way, it stays in the menu bar or
            tray; quit it from there.
          </span>
        </span>
      </label>
      {#if startAtLogin !== null}
        <label class="flex items-start gap-2 text-sm">
          <Checkbox class="mt-0.5" checked={startAtLogin} onCheckedChange={chooseStartAtLogin} />
          <span>Start Daybook when I log in</span>
        </label>
      {/if}
    </div>

    <div class="grid gap-1.5">
      <ZoneField
        value={zone}
        label="Default time zone"
        placeholder="None: times follow me"
        onchange={saveZone}
      />
      <p class="hint" aria-live="polite">
        {#if zone}
          When you give a task or an event a time, it starts pinned to {zone}. You can change or
          clear the zone each time.
        {:else}
          With no default, a time means that time wherever you are.
        {/if}
      </p>
      <div class="flex flex-wrap items-center gap-2">
        <Button variant="outline" size="sm" onclick={() => saveZone(systemZone)}>
          Use {systemZone}
        </Button>
        {#if zone}
          <Button variant="link" size="sm" onclick={() => saveZone("")}>None</Button>
        {/if}
      </div>
    </div>

    <Dialog.Footer>
      <Button onclick={() => (open = false)}>Done</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
