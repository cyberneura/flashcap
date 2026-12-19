<script lang="ts">
  // 左サイドバーのサムネイルブラウザ (CYBERNEURA-DEV-995)。
  // 保存先フォルダの画像を新しい順に並べる。一覧とサムネイルは Rust (thumbnails.rs) が作る。
  // クリックで開く / ドラッグで他のアプリへ渡すのは親 (+page.svelte) の仕事で、ここは知らせるだけ
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import {
    formatFileSize,
    formatRelativeTime,
    pickImage,
    thumbnailCacheKey,
    trashTargets,
    type PickMode,
    type Picked,
    type SavedImage,
  } from "$lib/thumbnailBrowser";

  let {
    currentPath,
    refreshToken,
    onSelect,
    onDragOut,
    onTrash,
  }: {
    /** メイン画面に出ている画像のパス (強調表示する) */
    currentPath: string | null;
    /** 変わるたびに一覧を読み直す (撮影・貼り付け・保存先の変更など) */
    refreshToken: unknown;
    onSelect: (path: string) => void;
    onDragOut: (path: string) => void;
    /** Move these images to the OS Trash (CYBERNEURA-DEV-1590); the list reloads afterwards */
    onTrash: (paths: string[]) => Promise<void>;
  } = $props();

  let images = $state<SavedImage[]>([]);
  let loadError = $state<string | null>(null);
  let loaded = $state(false);
  // サムネイルの取り置き。キーは thumbnailCacheKey (書き戻されたものは作り直す)。
  // null = 作れなかった (読めない・壊れた画像)。何度も作り直しに行かない
  let thumbs = $state<Record<string, string | null>>({});
  let now = $state(Date.now());

  let listEl = $state<HTMLDivElement | null>(null);

  // 一覧の読み込みが重なった時に、古い結果で新しい結果を上書きしないための通し番号
  let listSeq = 0;

  async function reload() {
    const seq = ++listSeq;
    try {
      const result = await invoke<SavedImage[]>("list_saved_images");
      if (seq !== listSeq) return;
      images = result;
      loadError = null;
      // Picked images that left the folder are no longer picked
      const listed = new Set(result.map((image) => image.path));
      picked = {
        paths: picked.paths.filter((p) => listed.has(p)),
        anchor: picked.anchor && listed.has(picked.anchor) ? picked.anchor : null,
      };
      now = Date.now();
      // 一覧から消えたもの・中身が変わったものの取り置きを捨てる
      const keep = new Set(result.map(thumbnailCacheKey));
      const next: Record<string, string | null> = {};
      for (const [key, value] of Object.entries(thumbs)) {
        if (keep.has(key)) next[key] = value;
      }
      thumbs = next;
    } catch (e) {
      if (seq !== listSeq) return;
      loadError = String(e);
    } finally {
      if (seq === listSeq) loaded = true;
    }
  }

  // refreshToken が変わるたびに読み直す (初回の表示もここ)
  $effect(() => {
    void refreshToken;
    reload();
  });

  onMount(() => {
    // 他のアプリから戻った時 (Finder で消した・別の手段で撮った等) に追従する
    const onFocus = () => reload();
    window.addEventListener("focus", onFocus);
    // 相対時刻 ("5 minutes ago") を進める
    const timer = setInterval(() => (now = Date.now()), 60 * 1000);
    return () => {
      window.removeEventListener("focus", onFocus);
      clearInterval(timer);
      // 閉じた後まで残りのサムネイルを作り続けない (作りかけの分は捨てられるだけ)
      destroyed = true;
      queue.length = 0;
    };
  });

  // --- サムネイルは見えたものから順に作る ---
  // 保存先には何百枚もありうるうえ、1 枚ごとに原寸の画像をデコードするので、
  // 一度に全部頼まず、画面に入ったものだけを少数ずつ頼む
  const MAX_CONCURRENT = 2;
  let inFlight = 0;
  let destroyed = false;
  const queue: SavedImage[] = [];
  const requested = new Set<string>();

  function requestThumbnail(image: SavedImage) {
    const key = thumbnailCacheKey(image);
    if (key in thumbs || requested.has(key)) return;
    requested.add(key);
    queue.push(image);
    pump();
  }

  /** まだ頼んでいない (キューで待っている) ものを取り下げる。作りかけのものは止めない */
  function cancelThumbnail(image: SavedImage) {
    const key = thumbnailCacheKey(image);
    const index = queue.findIndex((queued) => thumbnailCacheKey(queued) === key);
    if (index < 0) return;
    queue.splice(index, 1);
    requested.delete(key);
  }

  function pump() {
    while (!destroyed && inFlight < MAX_CONCURRENT && queue.length > 0) {
      const image = queue.shift()!;
      const key = thumbnailCacheKey(image);
      inFlight++;
      invoke<string>("saved_image_thumbnail", { path: image.path })
        .then((url) => (thumbs[key] = url))
        .catch(() => (thumbs[key] = null))
        .finally(() => {
          requested.delete(key);
          inFlight--;
          pump();
        });
    }
  }

  /** 要素がサイドバーのスクロール範囲に入ったらサムネイルを頼む */
  function lazyThumbnail(node: HTMLElement, image: SavedImage) {
    let current = image;
    const observer = new IntersectionObserver(
      (entries) => {
        // 素早くスクロールして通り過ぎただけのものは作らない (何百枚もデコードしない)
        if (entries[entries.length - 1].isIntersecting) requestThumbnail(current);
        else cancelThumbnail(current);
      },
      // 少し先まで読んでおき、スクロールした時に空の枠が見えにくいようにする
      { root: listEl, rootMargin: "200px 0px" }
    );
    observer.observe(node);
    return {
      update(next: SavedImage) {
        cancelThumbnail(current);
        current = next;
        // 同じ要素のまま中身が書き換わった (書き戻された) 時は、見えていれば作り直す
        observer.unobserve(node);
        observer.observe(node);
      },
      destroy() {
        observer.disconnect();
      },
    };
  }

  // --- クリックとドラッグの切り分け ---
  // 押した位置から DRAG_SLOP 以上動いたらドラッグ (OS のファイルドラッグを始める)、
  // 動かずに離したらクリック (メイン画面に開く)
  const DRAG_SLOP = 4;
  let press: { path: string; x: number; y: number } | null = null;
  let dragged = false;

  function handleMouseDown(e: MouseEvent, path: string) {
    if (e.button !== 0) return;
    press = { path, x: e.clientX, y: e.clientY };
    dragged = false;
  }

  function handleWindowMouseMove(e: MouseEvent) {
    if (!press || dragged || (e.buttons & 1) === 0) return;
    if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < DRAG_SLOP) return;
    dragged = true;
    const path = press.path;
    press = null;
    onDragOut(path);
  }

  function handleWindowMouseUp() {
    press = null;
  }

  function handleClick(e: MouseEvent, path: string) {
    // ドラッグを始めた押下の click は無視する (ドラッグ先によっては click が届く)
    if (dragged) {
      dragged = false;
      return;
    }
    // ⌘ / Ctrl-click and Shift-click pick several images (for Move to Trash) without opening one
    const mode: PickMode = e.metaKey || e.ctrlKey ? "toggle" : e.shiftKey ? "range" : "plain";
    picked = pickImage(
      picked,
      images.map((image) => image.path),
      path,
      mode
    );
    if (mode === "plain") onSelect(path);
  }

  function handleKeydown(e: KeyboardEvent, path: string) {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onSelect(path);
    } else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      // Not on to the window: the page deletes the selected annotation on Delete
      e.stopPropagation();
      void trash(trashTargets(picked.paths, path));
    }
  }

  // --- Move to Trash (CYBERNEURA-DEV-1590) ---
  /** Images picked with ⌘ / Shift-click (a plain click picks just the one it opens) */
  let picked = $state<Picked>({ paths: [], anchor: null });
  const pickedSet = $derived(new Set(picked.paths));
  /** The right-click menu: where it is and which images it acts on */
  let menu = $state<{ x: number; y: number; paths: string[] } | null>(null);
  let trashing = $state(false);

  function openMenu(e: MouseEvent, path: string) {
    e.preventDefault();
    // Right-clicking an image outside the picked set acts on that image alone (Finder does the same)
    if (!pickedSet.has(path)) picked = { paths: [path], anchor: path };
    menu = { x: e.clientX, y: e.clientY, paths: trashTargets(picked.paths, path) };
  }

  async function trash(paths: string[]) {
    menu = null;
    if (trashing || paths.length === 0) return;
    trashing = true;
    try {
      await onTrash(paths);
      picked = { paths: [], anchor: null };
    } finally {
      trashing = false;
    }
    // No reload here: the page bumps refreshToken when the move ends, which reloads the list
  }

  // Keep the menu inside the window (a right-click near the bottom or the right edge)
  function keepInWindow(node: HTMLElement) {
    const rect = node.getBoundingClientRect();
    if (rect.bottom > window.innerHeight - 4) {
      node.style.top = `${Math.max(4, window.innerHeight - rect.height - 4)}px`;
    }
    if (rect.right > window.innerWidth - 4) {
      node.style.left = `${Math.max(4, window.innerWidth - rect.width - 4)}px`;
    }
  }
</script>

<svelte:window
  onmousemove={handleWindowMouseMove}
  onmouseup={handleWindowMouseUp}
  onmousedown={(e) => {
    if (menu && !(e.target instanceof Element && e.target.closest("[data-sidebar-menu]"))) menu = null;
  }}
  onkeydowncapture={(e) => {
    // Capture phase, so the page's Escape (close the window / stop recording) never sees it
    if (menu && e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      menu = null;
    }
  }}
  onblur={() => (menu = null)}
/>

<aside class="w-56 shrink-0 flex flex-col bg-neutral-800/60 border-r border-neutral-700 min-h-0">
  <div class="flex items-center gap-2 px-3 py-2 border-b border-neutral-700 text-xs text-neutral-400">
    <span class="flex-1 truncate">Saved images{loaded && !loadError ? ` (${images.length})` : ""}</span>
    <button
      class="flex items-center justify-center w-6 h-6 rounded border-none bg-transparent text-neutral-400 hover:bg-neutral-700 hover:text-white cursor-pointer"
      onclick={reload}
      aria-label="Reload"
      title="Reload"
    >
      <i class="bi bi-arrow-clockwise"></i>
    </button>
  </div>

  <div bind:this={listEl} class="flex-1 overflow-y-auto p-2 flex flex-col gap-2" onscroll={() => (menu = null)}>
    {#if loadError}
      <div class="text-xs text-red-400 break-words p-1">Could not read the save folder: {loadError}</div>
    {:else if loaded && images.length === 0}
      <div class="text-xs text-neutral-500 p-1">No images in the save folder</div>
    {/if}

    {#each images as image (image.path)}
      {@const key = thumbnailCacheKey(image)}
      {@const thumb = thumbs[key]}
      <div
        class="group rounded-md p-1.5 cursor-pointer select-none outline-none hover:bg-neutral-700/70 focus-visible:ring-2 focus-visible:ring-blue-500"
        class:selected={image.path === currentPath}
        class:picked={pickedSet.has(image.path)}
        aria-pressed={pickedSet.has(image.path)}
        role="button"
        tabindex="0"
        title={image.path}
        use:lazyThumbnail={image}
        onmousedown={(e) => handleMouseDown(e, image.path)}
        onclick={(e) => handleClick(e, image.path)}
        oncontextmenu={(e) => openMenu(e, image.path)}
        onkeydown={(e) => handleKeydown(e, image.path)}
      >
        <div class="h-28 flex items-center justify-center rounded bg-neutral-900/70 overflow-hidden">
          {#if thumb}
            <img src={thumb} alt={image.name} class="max-w-full max-h-full object-contain pointer-events-none" draggable="false" />
          {:else if thumb === null}
            <i class="bi bi-file-earmark-image text-2xl text-neutral-600"></i>
          {:else}
            <i class="bi bi-image text-2xl text-neutral-700"></i>
          {/if}
        </div>
        <div class="mt-1 text-[11px] text-neutral-200 truncate">{image.name}</div>
        <div class="text-[11px] text-neutral-500 truncate">
          {formatRelativeTime(image.created_ms, now)} · {formatFileSize(image.size)}
        </div>
      </div>
    {/each}
  </div>
</aside>

{#if menu}
  <div
    data-sidebar-menu
    class="fixed z-50 min-w-40 rounded-md border border-neutral-600 bg-neutral-800 py-1 shadow-lg text-xs text-neutral-200"
    style="left: {menu.x}px; top: {menu.y}px"
    role="menu"
    use:keepInWindow
  >
    <button
      class="flex w-full items-center gap-2 px-3 py-1.5 border-none bg-transparent text-left text-neutral-200 hover:bg-neutral-700 cursor-pointer disabled:opacity-50"
      role="menuitem"
      disabled={trashing}
      onclick={() => menu && trash(menu.paths)}
    >
      <i class="bi bi-trash"></i>
      {menu.paths.length === 1 ? "Move to Trash" : `Move ${menu.paths.length} Images to Trash`}
    </button>
  </div>
{/if}

<style>
  @reference "../app.css";

  .selected {
    @apply bg-blue-600/30;
  }

  .selected:hover {
    @apply bg-blue-600/40;
  }

  /* Picked with ⌘ / Shift-click for Move to Trash. The ring also shows on the open image, so
     un-picking it with ⌘-click is visible (Delete then acts on the focused image alone) */
  .picked {
    @apply ring-2 ring-blue-400/80;
  }
  .picked:not(.selected) {
    @apply bg-neutral-600/60;
  }
</style>
