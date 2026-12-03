<script lang="ts">
  // About の 2 行 (Version N.N.N / (ビルド日時 略称))。About ウインドウと Preferences の
  // About 節で共有する。情報は about_info (src-tauri/src/about.rs) から受け取る
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { builtLine, versionLine } from "$lib/built";

  interface AboutInfo {
    version: string;
    /** ビルド日時 (Unix 秒、UTC) */
    built_at: number;
    /** その日時でのタイムゾーン略称 (tzdata の tm_zone)。Windows では null */
    zone: string | null;
  }

  let { class: className = "" }: { class?: string } = $props();

  let version = $state("");
  let built = $state("");

  onMount(() => {
    invoke<AboutInfo>("about_info")
      .then((info) => {
        version = versionLine(info.version);
        // 日時を出せなくても (Intl が投げても) バージョンは出す
        try {
          built = builtLine(new Date(info.built_at * 1000), info.zone);
        } catch (e) {
          console.error("Failed to format the build time:", e);
        }
      })
      .catch((e) => {
        console.error("Failed to load the app info:", e);
      });
  });
</script>

<div class={className}>
  <div>{version}</div>
  <div>{built}</div>
</div>
