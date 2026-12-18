<script lang="ts">
  import { untrack } from "svelte";
  import { addFeed, saveFeed } from "#lib/actions.ts";
  import { app, keepOpenForToast } from "#lib/app.svelte.ts";
  import type { Feed } from "#lib/bindings.ts";
  import { reminderLabel } from "#lib/reminders.ts";
  import { Button } from "./ui/button/index.ts";
  import * as Dialog from "./ui/dialog/index.ts";
  import { Input } from "./ui/input/index.ts";
  import * as NativeSelect from "./ui/native-select/index.ts";

  // Links a calendar by its feed address, or with `feed` changes that link.
  // A new one starts in the space `spaceId`. Open it by setting `open`.
  let {
    open = $bindable(false),
    feed,
    spaceId: startSpaceId,
  }: { open: boolean; feed?: Feed; spaceId?: string } = $props();

  let url = $state("");
  let name = $state("");
  let spaceId = $state("");
  let email = $state("");
  /** Minutes before each event that a reminder is given; "" for none. */
  let reminder = $state("");
  let busy = $state(false);

  // Start from the feed's current values each time the dialog opens. The
  // address is never shown again once saved, so that field starts empty.
  $effect(() => {
    if (open) {
      untrack(() => {
        url = "";
        name = feed?.name ?? "";
        spaceId =
          feed?.spaceId ?? startSpaceId ?? app.spaces.find((space) => space.isInbox)?.id ?? "";
        email = feed?.email ?? "";
        reminder = feed?.reminder == null ? "" : String(feed.reminder);
      });
    }
  });

  // What a calendar's own app would offer, plus whatever is set already.
  const reminderChoices = [0, 5, 10, 15, 30, 60];
  let reminderOptions = $derived(
    feed?.reminder == null || reminderChoices.includes(feed.reminder)
      ? reminderChoices
      : [...reminderChoices, feed.reminder].sort((a, b) => a - b),
  );

  let valid = $derived(feed !== undefined || url.trim() !== "");

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!valid || busy) return;
    busy = true;
    const minutes = reminder === "" ? null : Number(reminder);
    const saved = feed
      ? await saveFeed(feed.id, {
          name,
          spaceId,
          url: url.trim() || null,
          email,
          reminder: minutes,
        })
      : (await addFeed({
          url,
          name: name.trim() || null,
          spaceId,
          email: email.trim() || null,
          reminder: minutes,
        })) !== null;
    busy = false;
    if (saved) open = false;
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content onInteractOutside={keepOpenForToast}>
    <form class="grid gap-4" onsubmit={submit}>
      <Dialog.Header>
        <Dialog.Title>{feed ? "Edit calendar" : "Add calendar"}</Dialog.Title>
        {#if !feed}
          <Dialog.Description>
            Shows a calendar you keep somewhere else, read-only, next to your own events.
          </Dialog.Description>
        {/if}
      </Dialog.Header>

      <label class="field">
        <span class="field-label">Address</span>
        <Input
          type="url"
          autocomplete="off"
          spellcheck="false"
          placeholder={feed ? `Keep the current address at ${feed.host}` : "https://…/calendar.ics"}
          required={!feed}
          bind:value={url}
        />
        <span class="hint">
          {#if feed}
            Leave empty to keep the address. Daybook doesn't show it again once saved.
          {:else}
            The calendar's secret iCal address, starting with https:// or webcal://. Anyone who has
            it can read the calendar, so Daybook keeps it in its encrypted database and doesn't show
            it again.
          {/if}
        </span>
      </label>

      <label class="field">
        <span class="field-label">Name</span>
        <Input type="text" maxlength={80} placeholder="The calendar's own name" bind:value={name} />
      </label>

      <label class="field">
        <span class="field-label">Space</span>
        <NativeSelect.Root class="w-full" bind:value={spaceId}>
          {#each app.spaces as space (space.id)}
            <NativeSelect.Option value={space.id}>{space.name}</NativeSelect.Option>
          {/each}
        </NativeSelect.Root>
        <span class="hint">The calendar's events show and hide with this space.</span>
      </label>

      <label class="field">
        <span class="field-label">Remind me</span>
        <NativeSelect.Root class="w-full" bind:value={reminder}>
          <NativeSelect.Option value="">No reminders</NativeSelect.Option>
          {#each reminderOptions as minutes (minutes)}
            <NativeSelect.Option value={String(minutes)}>
              {reminderLabel(minutes, true)}
            </NativeSelect.Option>
          {/each}
        </NativeSelect.Root>
        <span class="hint">
          For every event in this calendar that has a time, except meetings you declined. Reminders
          the calendar itself carries are not used.
        </span>
      </label>

      <label class="field">
        <span class="field-label">Your email in this calendar</span>
        <Input
          type="email"
          autocomplete="off"
          spellcheck="false"
          maxlength={254}
          placeholder="Worked out from the calendar"
          bind:value={email}
        />
        <span class="hint">
          Meetings you declined are left out of the calendar. Daybook takes the guest invited to
          everything in this calendar to be you; fill this in only if it gets that wrong. The
          address is compared with the guest lists and not sent anywhere.
        </span>
      </label>

      <Dialog.Footer>
        <Button variant="outline" onclick={() => (open = false)}>Cancel</Button>
        <Button type="submit" disabled={!valid || busy}>
          {#if busy}
            {feed ? "Saving…" : "Fetching…"}
          {:else}
            {feed ? "Save" : "Add calendar"}
          {/if}
        </Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
