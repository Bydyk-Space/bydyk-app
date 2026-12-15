<script lang="ts">
  import CheckIcon from "@lucide/svelte/icons/check";
  import ChevronsUpDownIcon from "@lucide/svelte/icons/chevrons-up-down";
  import { zoneNames } from "#lib/dates.ts";
  import { Button } from "./ui/button/index.ts";
  import * as Command from "./ui/command/index.ts";
  import * as Popover from "./ui/popover/index.ts";

  // A time zone picked from a searchable list of the IANA names this system
  // knows. `value` is "" for none.
  let {
    value = $bindable(""),
    label,
    placeholder,
    onchange,
  }: {
    value: string;
    label: string;
    /** What the button says while no zone is set. */
    placeholder: string;
    /** Called when a zone is picked. */
    onchange?: (value: string) => void;
  } = $props();

  const zones = zoneNames();
  let open = $state(false);

  /** Zone names as people type them: lower case, with spaces for underscores. */
  const plain = (text: string) => text.toLowerCase().replaceAll("_", " ");

  /** Only names that contain what was typed; the default loose matching offers unrelated zones. */
  function matches(name: string, search: string): number {
    return plain(name).includes(plain(search).trim()) ? 1 : 0;
  }

  function choose(name: string) {
    value = name;
    open = false;
    onchange?.(name);
  }
</script>

<div class="field">
  <span class="field-label">{label}</span>
  <Popover.Root bind:open>
    <Popover.Trigger>
      {#snippet child({ props })}
        <Button
          {...props}
          variant="outline"
          role="combobox"
          aria-expanded={open}
          aria-label={value ? `${label}: ${value}` : label}
          class={["w-full justify-between font-normal", !value && "text-muted-foreground"]}
        >
          <span class="truncate">{value || placeholder}</span>
          <ChevronsUpDownIcon class="opacity-50" />
        </Button>
      {/snippet}
    </Popover.Trigger>
    <Popover.Content class="w-(--bits-popover-anchor-width) min-w-64 p-0" align="start">
      <Command.Root filter={matches}>
        <Command.Input placeholder="Search time zones…" />
        <Command.List>
          <Command.Empty>No time zone found.</Command.Empty>
          <Command.Group>
            {#each zones as name (name)}
              <Command.Item value={name} onSelect={() => choose(name)}>
                <CheckIcon class={[name !== value && "opacity-0"]} />
                {name}
              </Command.Item>
            {/each}
          </Command.Group>
        </Command.List>
      </Command.Root>
    </Popover.Content>
  </Popover.Root>
</div>
