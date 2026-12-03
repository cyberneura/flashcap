<script lang="ts">
  // About ウインドウ (src-tauri/src/about.rs が開く。macOS のアプリメニューの About Flashcap)。
  // 標準の About パネルは 2 行目 (ビルド日時) を出せないので自前で出す
  import { onMount } from "svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import AboutLines from "$lib/AboutLines.svelte";

  onMount(() => {
    const onKeydown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void getCurrentWebviewWindow().close();
      }
    };
    window.addEventListener("keydown", onKeydown);
    return () => window.removeEventListener("keydown", onKeydown);
  });
</script>

<svelte:head>
  <title>About Flashcap</title>
</svelte:head>

<div class="h-screen flex flex-col items-center justify-center gap-3 bg-[#1a1a1a] text-white p-6 select-text font-[-apple-system,BlinkMacSystemFont,'Segoe_UI',Roboto,sans-serif]">
  <div class="text-xl font-semibold">Flashcap</div>
  <AboutLines class="text-center text-[13px] leading-relaxed text-gray-300" />
  <div class="text-xs text-gray-500">© Cyberneura</div>
</div>
