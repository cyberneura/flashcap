<script lang="ts">
  import ToolbarMenu from "$lib/ToolbarMenu.svelte";
  import { shellCommandLabel, type ShellCommand } from "$lib/shellCommands";

  let {
    commands,
    onRun,
    onOpenLogs,
  }: {
    /** Only the runnable ones (already passed through runnableShellCommands) */
    commands: ShellCommand[];
    onRun: (command: ShellCommand) => void;
    onOpenLogs: () => void;
  } = $props();
</script>

<ToolbarMenu label="Run shell command" title="Run shell command" tooltipClass="tooltip-end" width={288}>
  {#snippet icon()}
    <i class="bi bi-terminal"></i>
  {/snippet}
  {#snippet children(close)}
    {#each commands as command (command.id)}
      <button class="menu-item" role="menuitem" onclick={() => { close(); onRun(command); }} title={command.command}>
        <span class="flex flex-col gap-0.5 min-w-0">
          <span class="text-neutral-100 truncate">{shellCommandLabel(command)}</span>
          <span class="text-[11px] text-neutral-500 font-mono truncate">{command.command}</span>
        </span>
      </button>
    {/each}
    <div class="my-1 h-px bg-neutral-700"></div>
    <button class="menu-item" role="menuitem" onclick={() => { close(); onOpenLogs(); }}>
      <i class="bi bi-journal-text text-neutral-400"></i>
      <span class="text-[12px] text-neutral-400">Open logs folder</span>
    </button>
  {/snippet}
</ToolbarMenu>
