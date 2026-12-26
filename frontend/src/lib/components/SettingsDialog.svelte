<script lang="ts">
  import { app, call, keepOpenForToast } from "#lib/app.svelte.ts";
  import { commands } from "#lib/bindings.ts";
  import type { Backups, TextSize, Theme, TimeFormat, WeekStart } from "#lib/bindings.ts";
  import { localToday, shortDate, systemZone } from "#lib/dates.ts";
  import ActivityLog from "./ActivityLog.svelte";
  import AssistantsSettings from "./AssistantsSettings.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import Segments from "./Segments.svelte";
  import RemindersField from "./RemindersField.svelte";
  import TimeField from "./TimeField.svelte";
  import { Checkbox } from "./ui/checkbox/index.ts";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";
  import * as Tabs from "./ui/tabs/index.ts";
  import ZoneField from "./ZoneField.svelte";

  // App settings. Open it by setting `open`; it opens on `startTab`.
  let { open = $bindable(false), startTab = "general" }: { open: boolean; startTab?: string } =
    $props();

  // Updates are not offered in a development build, which never updates itself.
  let tabs = $derived([
    { value: "general", label: "General" },
    { value: "datetime", label: "Date & time" },
    { value: "reminders", label: "Reminders" },
    { value: "backups", label: "Backups" },
    { value: "assistants", label: "Assistants" },
    { value: "activity", label: "Activity" },
    ...(app.update ? [{ value: "updates", label: "Updates" }] : []),
  ]);
  let tab = $state("general");
  $effect(() => {
    if (open) tab = startTab;
  });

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

  function chooseCheckUpdates(checkUpdates: boolean) {
    app.setCheckUpdates(checkUpdates).catch((error) => app.fail(error));
  }

  function checkForUpdate() {
    app.checkForUpdate().catch((error) => app.fail(error));
  }

  function installUpdate() {
    app.installUpdate().catch((error) => app.fail(error));
  }

  // Kept by the system, not in Bydyk's settings; null where it cannot be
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

  // Backups: one a day by itself, one wherever the user likes on request,
  // and the way back from either.
  let backups = $state<Backups | null>(null);
  let backingUp = $state(false);
  /** The backup file picked to restore, while the user is asked to confirm. */
  let restoring = $state<string | null>(null);
  let confirmingRestore = $state(false);
  // Only the file's name is shown; the folder would crowd the question.
  let restoringName = $derived(restoring?.split(/[/\\]/).pop() ?? "");

  function loadBackups() {
    call(commands.backups())
      .then((loaded) => (backups = loaded))
      .catch((error) => app.fail(error));
  }

  $effect(() => {
    if (open) loadBackups();
  });

  async function backUpNow() {
    backingUp = true;
    try {
      const path = await call(commands.saveBackup());
      if (path !== null) app.notify("Backup saved");
    } catch (error) {
      app.fail(error);
    }
    backingUp = false;
  }

  async function pickBackup() {
    try {
      const path = await call(commands.pickBackup());
      if (path === null) return;
      restoring = path;
      confirmingRestore = true;
    } catch (error) {
      app.fail(error);
    }
  }

  async function restore() {
    if (restoring === null) return;
    try {
      await app.restoreBackup(restoring);
      app.notify("Backup restored");
      loadBackups();
    } catch (error) {
      app.fail(error);
    }
    restoring = null;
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

    <!-- One tab per subject, all the same height so the dialog does not
         jump when another is picked. -->
    <Tabs.Root bind:value={tab} class="min-h-[32rem] min-w-0 gap-5">
      <!-- More tabs than one row holds: each is as wide as its label and
           the row wraps onto a second line, so a tab has a height of its
           own and not a share of the row's. -->
      <Tabs.List
        class="w-full flex-wrap justify-start gap-y-0.5 group-data-horizontal/tabs:h-auto"
        aria-label="Settings sections"
      >
        {#each tabs as each (each.value)}
          <Tabs.Trigger class="h-7.5 flex-none px-2.5 max-sm:px-2" value={each.value}>
            {each.label}
          </Tabs.Trigger>
        {/each}
      </Tabs.List>

      <Tabs.Content class="grid min-w-0 content-start gap-5" value="general">
        <div class="field">
          <span class="field-label">Theme</span>
          <Segments
            value={app.settings.theme}
            options={themes}
            label="Theme"
            onchange={chooseTheme}
          />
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
      </Tabs.Content>

      <Tabs.Content class="grid min-w-0 content-start gap-5" value="datetime">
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
            From then until it is done, a task shows on today in the calendar. A task's own start
            date wins over this.
          </span>
        </label>
      </Tabs.Content>

      <Tabs.Content class="grid min-w-0 content-start gap-5" value="reminders">
        <div class="grid gap-4">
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
            A task or an event that has a date but no time is reminded about at this time, on the
            day or as many days before as its reminder says.
          </p>
          <div class="grid gap-1.5">
            <span class="text-sm">Reminders set in one go</span>
            <RemindersField
              bind:value={() => app.settings.reminderPreset, chooseReminderPreset}
              timed
              quick={false}
            />
            <p class="hint">
              A task or an event with a time offers to set all of these at once. With none, it does
              not offer.
            </p>
          </div>
          <label class="flex items-start gap-2 text-sm">
            <Checkbox
              class="mt-0.5"
              checked={app.settings.keepRunning}
              onCheckedChange={chooseKeepRunning}
            />
            <span>
              Keep Bydyk running when its window is closed
              <span class="hint block">
                Reminders only come while Bydyk runs. Closed this way, it stays in the menu bar or
                tray; quit it from there.
              </span>
            </span>
          </label>
          {#if startAtLogin !== null}
            <label class="flex items-start gap-2 text-sm">
              <Checkbox
                class="mt-0.5"
                checked={startAtLogin}
                onCheckedChange={chooseStartAtLogin}
              />
              <span>Start Bydyk when I log in</span>
            </label>
          {/if}
        </div>
      </Tabs.Content>

      <Tabs.Content class="grid min-w-0 content-start gap-5" value="backups">
        <div class="grid gap-4">
          <p class="text-sm" aria-live="polite">
            {#if backups?.lastDaily}
              Last automatic backup: {shortDate(backups.lastDaily, localToday())}.
            {:else}
              No automatic backup has been made yet.
            {/if}
          </p>
          <p class="hint">
            One is made each day Bydyk runs and the last seven are kept{backups
              ? ` in ${backups.folder}`
              : ""}. A backup is encrypted like the data itself: only this Bydyk, or one set up with
            your recovery code, can read it.
          </p>
          <div class="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" disabled={backingUp} onclick={backUpNow}>
              Back up now…
            </Button>
            <Button variant="outline" size="sm" onclick={pickBackup}>Restore from a backup…</Button>
          </div>
        </div>
      </Tabs.Content>

      <Tabs.Content class="grid min-w-0 content-start gap-5" value="assistants">
        <AssistantsSettings />
      </Tabs.Content>

      <Tabs.Content class="grid min-w-0 content-start gap-5" value="activity">
        <ActivityLog />
      </Tabs.Content>

      {#if app.update}
        <Tabs.Content class="grid min-w-0 content-start gap-5" value="updates">
          <div class="grid gap-3">
            <p class="text-sm" aria-live="polite">
              This is Bydyk {app.update.current}.
              {#if app.update.available}
                Version {app.update.available} is available.
              {:else if app.update.checked}
                It is up to date.
              {/if}
            </p>
            {#if app.update.error}
              <p class="error-note">{app.update.error}</p>
            {/if}
            <div class="flex flex-wrap items-center gap-2">
              {#if app.update.available}
                <Button size="sm" disabled={app.updating} onclick={installUpdate}>
                  {app.updating ? "Updating…" : "Update and restart"}
                </Button>
              {/if}
              <Button
                variant="outline"
                size="sm"
                disabled={app.checkingForUpdate || app.updating}
                onclick={checkForUpdate}
              >
                {app.checkingForUpdate ? "Checking…" : "Check now"}
              </Button>
            </div>
            <label class="flex items-start gap-2 text-sm">
              <Checkbox
                class="mt-0.5"
                checked={app.settings.checkUpdates}
                onCheckedChange={chooseCheckUpdates}
              />
              <span>
                Look for new versions automatically
                <span class="hint block">
                  When Bydyk starts and once a day, it asks GitHub whether there is a newer release.
                  Nothing about you or your data is sent. Updating is always your choice.
                </span>
              </span>
            </label>
          </div>
        </Tabs.Content>
      {/if}
    </Tabs.Root>

    <Dialog.Footer>
      <Button onclick={() => (open = false)}>Done</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>

<ConfirmDialog
  bind:open={confirmingRestore}
  title="Restore this backup?"
  confirmLabel="Restore"
  onconfirm={restore}
>
  Everything in Bydyk now is replaced by what is in <strong>{restoringName}</strong>: tasks, events,
  spaces, linked calendars and settings. What is here now is first saved to the backups folder, so
  this can be undone by restoring that.
</ConfirmDialog>
