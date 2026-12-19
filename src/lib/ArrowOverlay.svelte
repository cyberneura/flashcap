<script lang="ts">
  import type { Arrow, ArrowSettings } from "./types";
  import { exceedsDragSlop } from "./textHit";
  import { offsetArrowCopy } from "./duplicate";
  import {
    arrowGeometry,
    arrowHeads,
    arrowHeadPointsAttr,
    arrowMidpoint,
    bendHandleClear,
    distToArrow,
    snapEndpoint,
    straightenedArrow,
    withArrowBend,
    withArrowEnd,
  } from "./arrowShape";

  interface Props {
    arrows: Arrow[];
    settings: ArrowSettings;
    toolActive: boolean;
    interactive: boolean;
    scale: number;
    /** 線の太さ・文字の大きさに掛ける倍率。Retina の撮影なら 2 (AGENTS.md の「Annotations on Retina captures」) */
    annotationScale?: number;
    onArrowsChange: (arrows: Arrow[]) => void;
    onBeforeMutate?: () => void;
    /** 選択中の注釈の id。+page.svelte が bind して、ツールバーに選択中の注釈の設定を出す */
    selectedId?: string | null;
  }

  let { arrows, settings, toolActive, interactive, scale, annotationScale = 1, onArrowsChange, onBeforeMutate, selectedId = $bindable(null) }: Props = $props();

  // "duplicate" = Option / Alt で押して、動き始めるのを待っている。"move-all" = 複製した矢印を丸ごと動かす
  // "move-bend" = 中点のハンドルを引いて曲げている (CYBERNEURA-DEV-1543)
  let dragging = $state<"draw" | "move-start" | "move-end" | "move-bend" | "duplicate" | "move-all" | null>(null);
  /** 曲げのドラッグで、元に戻す用の履歴をもう積んだか (ハンドルを押しただけ・ダブルクリックでは積まない) */
  let bendMutated = false;
  /** Option / Alt+ドラッグで複製する元と、押した位置 */
  let duplicateSource: Arrow | null = null;
  let duplicateStart: { x: number; y: number } | null = null;
  /** 丸ごと動かしている複製の、動かし始めの位置 */
  let moveOrig: Arrow | null = null;
  let drawingArrow = $state<Arrow | null>(null);
  /** 端点の移動中に一度でもポインターが動いたか。動かずに離したら mouseup で座標を書き換えない */
  let endpointMoved = false;
  let hoverCursor = $state<string>("default");

  function headSize(thickness: number): number {
    return thickness * annotationScale * 4;
  }

  /** 描く形 (軸と頭)。画面と書き出し (renderComposite) が同じ arrowGeometry を使う */
  function geometry(arrow: Arrow) {
    return arrowGeometry(arrow, headSize(arrow.thickness));
  }

  /** 中点のハンドルを直線の中点へここまで寄せたら直線に戻す (画面上の px) */
  const STRAIGHTEN_SNAP_PX = 4;
  /**
   * 中点のハンドルを出す・つかめるのは、両端のハンドルからこれだけ離れている時だけ (画面上の px)。
   * 端点の当たり判定 (10px) と重なると、中点を押したつもりで端点が動く。短い矢印は端点で伸ばしてから曲げる
   */
  const BEND_HANDLE_CLEARANCE_PX = 18;

  function bendHandleAt(arrow: Arrow, pt: { x: number; y: number }): boolean {
    if (!bendHandleClear(arrow, BEND_HANDLE_CLEARANCE_PX / scale)) return false;
    const mid = arrowMidpoint(arrow);
    return nearPoint(pt.x, pt.y, mid.x, mid.y);
  }

  function nearPoint(px: number, py: number, x: number, y: number): boolean {
    return Math.sqrt((px - x) ** 2 + (py - y) ** 2) < 10 / scale;
  }

  function getSvgCoords(e: MouseEvent): { x: number; y: number } | null {
    const svg = (e.currentTarget as SVGSVGElement) ?? (e.target as Element).closest("svg");
    if (!svg) return null;
    const rect = svg.getBoundingClientRect();
    return { x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale };
  }

  function handleMouseDown(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    // Option / Alt を押しながら注釈を押した: 動かし始めたら複製して、複製の方を動かす (矢印は端点ではなく丸ごと)
    // (CYBERNEURA-DEV-1321)。押しただけで離したら複製せずに選ぶだけ
    if (e.altKey) {
      const source = [...arrows].reverse().find((a) => distToArrow(a, pt.x, pt.y) < a.thickness * annotationScale + 6 / scale);
      if (source) {
        duplicateSource = source;
        duplicateStart = pt;
        dragging = "duplicate";
        return;
      }
    }

    // Drag endpoints of selected arrow
    if (selectedId) {
      const sel = arrows.find((a) => a.id === selectedId);
      if (sel) {
        if (nearPoint(pt.x, pt.y, sel.startX, sel.startY)) {
          onBeforeMutate?.();
          dragging = "move-start";
          return;
        }
        if (nearPoint(pt.x, pt.y, sel.endX, sel.endY)) {
          onBeforeMutate?.();
          dragging = "move-end";
          return;
        }
        // 中点のハンドル: 引くと曲がる
        if (bendHandleAt(sel, pt)) {
          bendMutated = false;
          dragging = "move-bend";
          return;
        }
      }
    }

    // Click existing arrow to select
    const hit = [...arrows].reverse().find((a) => distToArrow(a, pt.x, pt.y) < a.thickness * annotationScale + 6 / scale);
    if (hit) {
      selectedId = hit.id;
      return;
    }

    if (!toolActive) {
      selectedId = null;
      return;
    }

    // Start drawing new arrow
    onBeforeMutate?.();
    const id = crypto.randomUUID();
    drawingArrow = {
      id,
      startX: pt.x,
      startY: pt.y,
      endX: pt.x,
      endY: pt.y,
      ...settings,
    };
    dragging = "draw";
    selectedId = null;
  }

  function updateHoverCursor(pt: { x: number; y: number }) {
    // ドラッグ中はカーソルを変えない
    if (dragging) return;

    // 選択中の矢印のエンドポイント上 → grab
    if (selectedId) {
      const sel = arrows.find((a) => a.id === selectedId);
      if (sel) {
        if (nearPoint(pt.x, pt.y, sel.startX, sel.startY) ||
            nearPoint(pt.x, pt.y, sel.endX, sel.endY) ||
            bendHandleAt(sel, pt)) {
          hoverCursor = "move";
          return;
        }
      }
    }

    // 既存の矢印の上 → pointer（再選択可能）
    const hit = [...arrows].reverse().find((a) => distToArrow(a, pt.x, pt.y) < a.thickness * annotationScale + 6 / scale);
    if (hit) {
      hoverCursor = "pointer";
      return;
    }

    hoverCursor = toolActive ? "crosshair" : "default";
  }

  function handleMouseMove(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    if (!dragging) {
      updateHoverCursor(pt);
      return;
    }

    if (dragging === "duplicate" && duplicateSource && duplicateStart) {
      const dx = pt.x - duplicateStart.x;
      const dy = pt.y - duplicateStart.y;
      if (!exceedsDragSlop(dx, dy, scale)) return;
      onBeforeMutate?.();
      const copy = offsetArrowCopy(duplicateSource, 0, 0, crypto.randomUUID());
      moveOrig = copy;
      onArrowsChange([...arrows, offsetArrowCopy(copy, dx, dy, copy.id)]);
      selectedId = copy.id;
      duplicateSource = null;
      dragging = "move-all";
    } else if (dragging === "move-all" && selectedId && moveOrig && duplicateStart) {
      const moved = offsetArrowCopy(moveOrig, pt.x - duplicateStart.x, pt.y - duplicateStart.y, moveOrig.id);
      onArrowsChange(arrows.map((a) => (a.id === selectedId ? moved : a)));
    } else if (dragging === "move-bend" && selectedId) {
      // ボタンを画像の外で離すと mouseup がここへ来ない。押していないのに動いたら、そこで終える
      if (e.buttons === 0) {
        dragging = null;
        return;
      }
      const current = arrows.find((a) => a.id === selectedId);
      if (!current) return;
      const next = withArrowBend(current, pt, STRAIGHTEN_SNAP_PX / scale);
      // 直線のまま (吸着の範囲内で動かしただけ) なら何も変えない。履歴も積まない (Redo を捨てないため)
      if (next === current) return;
      if (!bendMutated) {
        onBeforeMutate?.();
        bendMutated = true;
      }
      onArrowsChange(arrows.map((a) => (a.id === selectedId ? next : a)));
    } else {
      if (dragging === "move-start" || dragging === "move-end") endpointMoved = true;
      applyEndpointDrag(pt, e.shiftKey);
    }
  }

  /** 中点のハンドルをダブルクリック: 直線に戻す */
  function handleDoubleClick(e: MouseEvent) {
    if (!selectedId) return;
    const pt = getSvgCoords(e);
    const sel = arrows.find((a) => a.id === selectedId);
    if (!pt || !sel?.bend) return;
    if (!bendHandleAt(sel, pt)) return;
    onBeforeMutate?.();
    onArrowsChange(arrows.map((a) => (a.id === selectedId ? straightenedArrow(a) : a)));
  }

  /**
   * 描画中・端点の移動中の座標を反映する。Shift を押している間は 0 / 45 / 90 度に吸着 (矢印・直線の両方)。
   * mouseup でも呼ぶ (止まったまま Shift を押して離した時も吸着させるため)
   */
  function applyEndpointDrag(pt: { x: number; y: number }, shift: boolean) {
    if (dragging === "draw" && drawingArrow) {
      const end = shift ? snapEndpoint(drawingArrow.startX, drawingArrow.startY, pt.x, pt.y) : pt;
      drawingArrow = { ...drawingArrow, endX: end.x, endY: end.y };
    } else if (dragging === "move-start" && selectedId) {
      onArrowsChange(
        arrows.map((a) => {
          if (a.id !== selectedId) return a;
          const start = shift ? snapEndpoint(a.endX, a.endY, pt.x, pt.y) : pt;
          // 曲げてある矢印は、曲がりも端点に付いて動く (withArrowEnd)
          return withArrowEnd(a, "start", start);
        })
      );
    } else if (dragging === "move-end" && selectedId) {
      onArrowsChange(
        arrows.map((a) => {
          if (a.id !== selectedId) return a;
          const end = shift ? snapEndpoint(a.startX, a.startY, pt.x, pt.y) : pt;
          return withArrowEnd(a, "end", end);
        })
      );
    }
  }

  function handleMouseUp(e: MouseEvent) {
    // 端点は実際に動かした時だけ (ハンドルを押して離しただけで、押した位置へ端点がずれないように)
    if (dragging === "draw" || ((dragging === "move-start" || dragging === "move-end") && endpointMoved)) {
      const pt = getSvgCoords(e);
      if (pt) applyEndpointDrag(pt, e.shiftKey);
    }
    endpointMoved = false;
    // Option / Alt を押して離しただけ: 複製せずに選ぶ
    if (dragging === "duplicate" && duplicateSource) selectedId = duplicateSource.id;
    duplicateSource = null;
    duplicateStart = null;
    moveOrig = null;
    if (dragging === "draw" && drawingArrow) {
      const dx = drawingArrow.endX - drawingArrow.startX;
      const dy = drawingArrow.endY - drawingArrow.startY;
      // Minimum drag distance check
      if (Math.sqrt(dx * dx + dy * dy) > 5) {
        onArrowsChange([...arrows, drawingArrow]);
        selectedId = drawingArrow.id;
      }
    }
    drawingArrow = null;
    dragging = null;
  }

  function handleKeyDown(e: KeyboardEvent) {
    if ((e.key === "Delete" || e.key === "Backspace") && selectedId) {
      e.preventDefault();
      e.stopPropagation();
      onBeforeMutate?.();
      onArrowsChange(arrows.filter((a) => a.id !== selectedId));
      selectedId = null;
    }
  }

  let allArrows = $derived(drawingArrow ? [...arrows, drawingArrow] : arrows);

  export function deselect() {
    selectedId = null;
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svg
  class="arrow-overlay"
  onmousedown={handleMouseDown}
  onmousemove={handleMouseMove}
  onmouseup={handleMouseUp}
  ondblclick={handleDoubleClick}
  style:cursor={dragging === "move-start" || dragging === "move-end" || dragging === "move-bend" ? "move" : hoverCursor}
  style:pointer-events={interactive ? "auto" : "none"}
>
  <defs>
    <!-- userSpaceOnUse: 既定の objectBoundingBox だと、水平・垂直の直線 (頭なし) は高さか幅が 0 になり
         影が描かれない (書き出しの Canvas には影が付くので見た目がずれる) -->
    <filter id="arrow-shadow" filterUnits="userSpaceOnUse" x="0" y="0" width="100%" height="100%">
      <feDropShadow dx={2 * annotationScale} dy={2 * annotationScale} stdDeviation={2 * annotationScale} flood-opacity="0.5" />
    </filter>
  </defs>

  {#each allArrows as arrow (arrow.id)}
    {@const geo = geometry(arrow)}
    {@const shaft = geo?.shaft ?? ""}
    <!-- One head, two for a double-headed arrow (CYBERNEURA-DEV-1591), none for a line -->
    {@const hps = geo ? arrowHeads(geo).map(arrowHeadPointsAttr) : []}
    {@const isSelected = arrow.id === selectedId}

    {#if arrow.dropShadow && arrow.whiteStroke}
      <!-- 白枠のみに影を適用 -->
      <g filter="url(#arrow-shadow)">
        <path
          d={shaft} fill="none"
          stroke="white"
          stroke-width={(arrow.thickness + 4) * annotationScale}
          stroke-linecap="round"
        />
        {#each hps as hp}<polygon points={hp} fill="white" stroke="white" stroke-width={4 * annotationScale} stroke-linejoin="round" />{/each}
      </g>
      <!-- 本体は影なし -->
      <path
        d={shaft} fill="none"
        stroke={arrow.color}
        stroke-width={arrow.thickness * annotationScale}
        stroke-linecap="round"
      />
      {#each hps as hp}<polygon points={hp} fill={arrow.color} />{/each}
    {:else if arrow.dropShadow}
      <!-- 影あり・白枠なし -->
      <g filter="url(#arrow-shadow)">
        <path
          d={shaft} fill="none"
          stroke={arrow.color}
          stroke-width={arrow.thickness * annotationScale}
          stroke-linecap="round"
        />
        {#each hps as hp}<polygon points={hp} fill={arrow.color} />{/each}
      </g>
    {:else}
      <!-- 影なし -->
      {#if arrow.whiteStroke}
        <path
          d={shaft} fill="none"
          stroke="white"
          stroke-width={(arrow.thickness + 4) * annotationScale}
          stroke-linecap="round"
        />
        {#each hps as hp}<polygon points={hp} fill="white" stroke="white" stroke-width={4 * annotationScale} stroke-linejoin="round" />{/each}
      {/if}
      <path
        d={shaft} fill="none"
        stroke={arrow.color}
        stroke-width={arrow.thickness * annotationScale}
        stroke-linecap="round"
      />
      {#each hps as hp}<polygon points={hp} fill={arrow.color} />{/each}
    {/if}

    {#if isSelected}
      <circle cx={arrow.startX} cy={arrow.startY} r={6 / scale} fill="white" stroke="#0066cc" stroke-width={2 / scale} class="handle" />
      <circle cx={arrow.endX} cy={arrow.endY} r={6 / scale} fill="white" stroke="#0066cc" stroke-width={2 / scale} class="handle" />
      <!-- 中点のハンドル (引くと曲がる、ダブルクリックで直線に戻す)。端点より小さく、色を反転して見分ける -->
      {#if bendHandleClear(arrow, BEND_HANDLE_CLEARANCE_PX / scale)}
        {@const mid = arrowMidpoint(arrow)}
        <circle cx={mid.x} cy={mid.y} r={4.5 / scale} fill="#0066cc" stroke="white" stroke-width={1.5 / scale} class="handle" />
      {/if}
    {/if}
  {/each}
</svg>

<style>
  @reference "../app.css";

  .arrow-overlay {
    @apply absolute top-0 left-0 w-full h-full;
  }

  .handle {
    @apply cursor-grab;
  }

  .handle:active {
    @apply cursor-grabbing;
  }
</style>
