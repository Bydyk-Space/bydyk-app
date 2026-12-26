<script lang="ts">
  import { onMount } from "svelte";

  import { app, call } from "#lib/app.svelte.ts";
  import { commands } from "#lib/bindings.ts";
  import type { AssistantAccess, AssistantSetup } from "#lib/bindings.ts";
  import Segments from "./Segments.svelte";
  import { Button } from "./ui/button/index.ts";

  // What an assistant the user already has (Claude and other MCP clients)
  // may do in Bydyk, and how to connect one.
  const choices: { value: AssistantAccess; label: string }[] = [
    { value: "off", label: "Nothing" },
    { value: "readOnly", label: "Read" },
    { value: "readAndChange", label: "Read and change" },
  ];

  function choose(access: AssistantAccess) {
    app.setAssistantAccess(access).catch((error) => app.fail(error));
  }

  // The command an assistant's app is given: this Bydyk, as a bridge.
  let setup = $state<AssistantSetup | null>(null);
  onMount(() => {
    call(commands.assistantSetup())
      .then((loaded) => (setup = loaded))
      .catch((error) => app.fail(error));
  });

  let config = $derived(
    setup
      ? JSON.stringify(
          { mcpServers: { bydyk: { command: setup.command, args: setup.args } } },
          null,
          2,
        )
      : "",
  );
  let commandLine = $derived(
    setup ? `claude mcp add bydyk -- "${setup.command}" ${setup.args.join(" ")}` : "",
  );

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      app.notify("Copied");
    } catch (error) {
      app.fail(error);
    }
  }
</script>

<div class="grid gap-5">
  <div class="field">
    <span class="field-label">Assistants may</span>
    <Segments
      value={app.settings.assistantAccess}
      options={choices}
      label="What assistants may do"
      onchange={choose}
    />
    <p class="hint" aria-live="polite">
      {#if app.settings.assistantAccess === "off"}
        An assistant you use, such as Claude, can work with your tasks and events once you let it.
        Until then every request is refused.
      {:else if app.settings.assistantAccess === "readOnly"}
        A connected assistant can see your spaces, tags, tasks, events and calendar, and cannot
        change anything.
      {:else}
        A connected assistant can also add, edit, complete and delete tasks and events, and add or
        rename spaces and tags. What it deletes goes to the Trash.
      {/if}
    </p>
    <p class="hint">
      Never offered: settings, backups, the recovery code and the addresses of linked calendars.
      What an assistant does is listed under Activity with its name.
    </p>
  </div>

  {#if app.settings.assistantAccess !== "off" && setup}
    <div class="grid gap-2">
      <span class="field-label">Connect an assistant</span>
      <p class="hint">
        Bydyk has to be running and unlocked. Give the assistant's app this command to launch; it
        connects to this Bydyk and nothing leaves your computer except what the assistant reads.
      </p>
      <p class="text-sm">Claude Desktop, in its configuration file (Settings › Developer):</p>
      <pre class="snippet" aria-label="Configuration for Claude Desktop">{config}</pre>
      <div>
        <Button variant="outline" size="sm" onclick={() => copy(config)}>Copy configuration</Button>
      </div>
      <p class="text-sm">Claude Code, in a terminal:</p>
      <pre class="snippet" aria-label="Command for Claude Code">{commandLine}</pre>
      <div>
        <Button variant="outline" size="sm" onclick={() => copy(commandLine)}>Copy command</Button>
      </div>
    </div>
  {/if}
</div>

<style>
  .snippet {
    /* A long path wraps, so all of it can be read. */
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    border-radius: 0.375rem;
    background: var(--muted);
    padding: 0.5rem 0.75rem;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.75rem;
    line-height: 1.4;
    user-select: text;
  }
</style>
