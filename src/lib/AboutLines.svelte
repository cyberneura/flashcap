<script lang="ts">
  // The two About lines (Version N.N.N / (build date-time zone abbreviation)). Shared by the About window and the
  // About section of Preferences. The information comes from about_info (src-tauri/src/about.rs)
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { builtLine, versionLine } from "$lib/built";

  interface AboutInfo {
    version: string;
    /** Build date-time (Unix seconds, UTC) */
    built_at: number;
    /** Time zone abbreviation at that date-time (tzdata's tm_zone). null on Windows */
    zone: string | null;
  }

  let { class: className = "" }: { class?: string } = $props();

  let version = $state("");
  let built = $state("");

  onMount(() => {
    invoke<AboutInfo>("about_info")
      .then((info) => {
        version = versionLine(info.version);
        // Show the version even if the date-time cannot be shown (even if Intl throws)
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
