<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    label,
    tooltip = label,
    tooltipClass = "",
    role = "menu",
    title,
    width,
    disabled = false,
    active = false,
    icon,
    children,
  }: {
    label: string;
    tooltip?: string;
    /** `tooltip-end` for a button near the window's right edge */
    tooltipClass?: string;
    role?: "menu" | "dialog";
    /** Heading inside the popover */
    title?: string;
    /** Popover width in px. Also decides which side it opens to */
    width: number;
    disabled?: boolean;
    /** Highlight the button even while closed */
    active?: boolean;
    icon: Snippet;
    children: Snippet<[close: () => void]>;
  } = $props();

  let open = $state(false);
  let rootEl = $state<HTMLDivElement | null>(null);
  // Normally aligned to the button's right edge. Without the path field the bar is packed to the left,
  // and a right-aligned popover would leave the window
  let alignLeft = $state(false);

  function close() {
    open = false;
  }

  function toggle() {
    if (!open && rootEl) alignLeft = rootEl.getBoundingClientRect().right < width;
    open = !open;
  }

  // Only while open, close on an outside click and on Esc
  $effect(() => {
    if (!open) return;

    function onPointerDown(e: PointerEvent) {
      if (rootEl && !rootEl.contains(e.target as Node)) open = false;
    }
    // **Catch it in the capture phase and stop propagation.** +page.svelte assigns Esc to "close the window"
    // via a window keydown, so without stopping it here an Esc meant to close the popover
    // would quit the whole app
    function onKeydown(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      open = false;
    }
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeydown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeydown, true);
    };
  });
</script>

<div class="relative shrink-0" bind:this={rootEl}>
  <button
    class="tool-btn {tooltipClass}"
    class:active={open || active}
    onclick={toggle}
    {disabled}
    aria-label={label}
    aria-haspopup={role}
    aria-expanded={open}
    data-tooltip={open ? null : tooltip}
  >
    {@render icon()}
  </button>

  {#if open}
    <div
      class="absolute top-[calc(100%+6px)] z-100 p-1.5 rounded-lg bg-neutral-800 border border-neutral-600 shadow-[0_8px_24px_rgba(0,0,0,0.5)] {alignLeft
        ? 'left-0'
        : 'right-0'}"
      style="width:{width}px"
      {role}
      aria-label={label}
    >
      {#if title}
        <div class="text-[11px] font-semibold text-neutral-400 px-2 pt-1 pb-1.5">{title}</div>
      {/if}
      {@render children(close)}
    </div>
  {/if}
</div>
