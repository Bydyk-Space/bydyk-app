<script lang="ts" generics="T extends string">
  import * as Tabs from "./ui/tabs/index.ts";

  // A row of choices drawn as one control with the current one highlighted.
  let {
    value,
    options,
    label,
    onchange,
    class: className,
  }: {
    value: T;
    options: { value: T; label: string }[];
    /** What is being chosen, for screen readers. */
    label: string;
    onchange: (value: T) => void;
    class?: string;
  } = $props();
</script>

<Tabs.Root class={className} {value} onValueChange={(picked) => onchange(picked as T)}>
  <Tabs.List class="w-full" aria-label={label}>
    {#each options as option (option.value)}
      <Tabs.Trigger value={option.value}>{option.label}</Tabs.Trigger>
    {/each}
  </Tabs.List>
</Tabs.Root>
