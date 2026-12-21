import assert from "node:assert/strict";
import {
  DEFAULT_ARROW_HEAD,
  arrowControlPoint,
  arrowCurvePoints,
  arrowGeometry,
  arrowHeadPointsAttr,
  arrowMidpoint,
  bendHandleClear,
  distToArrow,
  arrowHeads,
  hasArrowHead,
  hasEndHead,
  parseArrowHead,
  snapEndpoint,
  straightenedArrow,
  withArrowBend,
  withArrowEnd,
} from "../src/lib/arrowShape.ts";

let failures = 0;
function check(name: string, fn: () => void) {
  try {
    fn();
    console.log(`ok - ${name}`);
  } catch (e) {
    failures++;
    console.log(`not ok - ${name}`);
    console.log(e);
  }
}

check("parseArrowHead keeps existing settings as the arrow with a head", () => {
  assert.equal(DEFAULT_ARROW_HEAD, "start");
  assert.equal(parseArrowHead("none"), "none");
  assert.equal(parseArrowHead("start"), "start");
  assert.equal(parseArrowHead("both"), "both");
  assert.equal(parseArrowHead(undefined), "start");
  assert.equal(parseArrowHead("end"), "start");
  assert.equal(parseArrowHead(0), "start");
});

check("hasArrowHead: only 'none' drops the head (old arrows without the field keep it)", () => {
  assert.equal(hasArrowHead({ head: "start" }), true);
  assert.equal(hasArrowHead({ head: "none" }), false);
  assert.equal(hasArrowHead({}), true);
});

check("snapEndpoint snaps to 0 / 45 / 90 degrees", () => {
  // nearly horizontal → horizontal
  assert.deepEqual(snapEndpoint(10, 10, 110, 14), { x: 110, y: 10 });
  // nearly vertical (upward) → vertical
  assert.deepEqual(snapEndpoint(10, 10, 13, -90), { x: 10, y: -90 });
  // nearly 45 degrees → 45 degrees (equal movement in x and y)
  assert.deepEqual(snapEndpoint(0, 0, 100, 90), { x: 90, y: 90 });
  // down-left (the 135-degree direction)
  assert.deepEqual(snapEndpoint(0, 0, -50, 52), { x: -50, y: 50 });
});

check("snapEndpoint stays inside the box spanned by the start and the pointer", () => {
  // A drag inside the image stays inside the image after snapping (a projection used to extend it to (-40, 340))
  const p = snapEndpoint(200, 100, 5, 385);
  assert.ok(p.x >= 5 && p.x <= 200, `x=${p.x}`);
  assert.ok(p.y >= 100 && p.y <= 385, `y=${p.y}`);
  for (const [x, y] of [[300, 120], [180, 400], [-20, -30], [0, 99]]) {
    const q = snapEndpoint(100, 100, x, y);
    assert.ok(q.x >= Math.min(100, x) && q.x <= Math.max(100, x));
    assert.ok(q.y >= Math.min(100, y) && q.y <= Math.max(100, y));
  }
});

check("snapEndpoint leaves a zero-length drag as is", () => {
  assert.deepEqual(snapEndpoint(5, 5, 5, 5), { x: 5, y: 5 });
});


// ---- Bent arrows (CYBERNEURA-DEV-1543) ----

const straight = { startX: 100, startY: 100, endX: 0, endY: 100 };
const bent = { ...straight, bend: { x: 50, y: 60 } };
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);
/** Point of the quadratic in a shaft path `M x y Q cx cy x y` at t */
function onShaft(shaft: string, t: number) {
  const n = shaft.match(/-?\d+(\.\d+)?(e-?\d+)?/g)!.map(Number);
  assert.equal(n.length, 6, shaft);
  const u = 1 - t;
  return { x: u * u * n[0] + 2 * u * t * n[2] + t * t * n[4], y: u * u * n[1] + 2 * u * t * n[3] + t * t * n[5] };
}

check("a straight arrow draws exactly what it drew before bends existed", () => {
  // head size 20: tip at the start, base 20 toward the end, half width 8; the shaft starts 10 inside the head
  const g = arrowGeometry({ ...straight, head: "start" }, 20)!;
  assert.equal(g.shaft, "M 90 100 L 0 100");
  assert.equal(arrowHeadPointsAttr(g.head!), "100,100 80,108 80,92");
  // no head: the line starts at the start
  const line = arrowGeometry({ ...straight, head: "none" }, 20)!;
  assert.equal(line.shaft, "M 100 100 L 0 100");
  assert.equal(line.head, null);
  // an arrow from before `head` existed has a head
  assert.ok(arrowGeometry(straight, 20)!.head);
  // both ends on one point: a dot (round caps), no head
  assert.deepEqual(arrowGeometry({ startX: 5, startY: 5, endX: 5, endY: 5 }, 20), {
    shaft: "M 5 5 L 5 5",
    head: null,
    endHead: null,
  });
  assert.equal(g.endHead, null);
  assert.equal(line.endHead, null);
});

check("the curve passes through the bend at its middle", () => {
  const c = arrowControlPoint(bent)!;
  assert.deepEqual(c, { x: 50, y: 20 });
  assert.equal(arrowControlPoint(straight), null);
  assert.deepEqual(arrowMidpoint(bent), { x: 50, y: 60 });
  assert.deepEqual(arrowMidpoint(straight), { x: 50, y: 100 });
  const pts = arrowCurvePoints(bent);
  assert.equal(pts.length, 17);
  assert.deepEqual(pts[0], { x: 100, y: 100 });
  assert.deepEqual(pts[8], { x: 50, y: 60 });
  assert.deepEqual(pts[16], { x: 0, y: 100 });
  assert.deepEqual(arrowCurvePoints(straight), [{ x: 100, y: 100 }, { x: 0, y: 100 }]);
});

check("a bent line without a head is the plain quadratic", () => {
  const g = arrowGeometry({ ...bent, head: "none" }, 20)!;
  assert.equal(g.shaft, "M 100 100 Q 50 20 0 100");
  assert.equal(g.head, null);
});

check("the head of a bent arrow follows the curve's direction at the start", () => {
  const g = arrowGeometry({ ...bent, head: "start" }, 20)!;
  const [tip, a, b] = g.head!;
  assert.deepEqual(tip, { x: 100, y: 100 });
  // the centre of the base is 20 px from the tip and sits on the curve
  const base = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  near(Math.hypot(base.x - 100, base.y - 100), 20);
  assert.ok(distToArrow(bent, base.x, base.y) < 0.1, `base off the curve by ${distToArrow(bent, base.x, base.y)}`);
  near(Math.hypot(a.x - b.x, a.y - b.y), 16);
});

check("the shaft of a bent arrow is the same curve, started inside the head", () => {
  const full = arrowGeometry({ ...bent, head: "none" }, 20)!.shaft;
  const cut = arrowGeometry({ ...bent, head: "start" }, 20)!.shaft;
  assert.notEqual(cut, full);
  // it starts where the curve is half a head (10 px) away from the tip ...
  const from = onShaft(cut, 0);
  assert.ok(Math.abs(Math.hypot(from.x - 100, from.y - 100) - 10) < 0.01);
  // ... and from there on it is the full curve: its end and its tangent at the end are the same
  const end = onShaft(cut, 1);
  near(end.x, 0);
  near(end.y, 100);
  const n = cut.match(/-?\d+(\.\d+)?(e-?\d+)?/g)!.map(Number);
  near((n[2] - 0) * (20 - 100) - (n[3] - 100) * (50 - 0), 0);
  // a bend close to the start (the curve is slow there): still no gap between head and shaft
  const slow = arrowGeometry({ startX: 0, startY: 0, endX: 100, endY: 0, bend: { x: 25, y: 1 }, head: "start" }, 20)!;
  const slowFrom = onShaft(slow.shaft, 0);
  assert.ok(Math.abs(Math.hypot(slowFrom.x, slowFrom.y) - 10) < 0.05, JSON.stringify(slowFrom));
  // ... and the shaft starts inside the head: near its axis (tip -> base centre), not out through a side.
  // (With the head on the tangent at the start it pointed straight up here while the curve left sideways.)
  const [, sa, sb] = slow.head!;
  const axis = { x: (sa.x + sb.x) / 2, y: (sa.y + sb.y) / 2 };
  const off = Math.abs(slowFrom.x * axis.y - slowFrom.y * axis.x) / Math.hypot(axis.x, axis.y);
  assert.ok(off < 1, `shaft starts ${off} px off the head's axis`);
  assert.ok(slowFrom.x * axis.x + slowFrom.y * axis.y > 0, "on the head's side of the tip");
  // so the bend handle is still on the drawn line
  assert.ok(distToArrow(bent, 50, 60) < 1e-9);
  // a short, sharp bend under a huge head: the shaft never starts beyond the middle of the curve,
  // and not outside the head either (the head lies along the chord, x from 0, half as wide as 0.4 x)
  const tight = arrowGeometry({ startX: 0, startY: 0, endX: 2, endY: 0, bend: { x: 1, y: 1 }, head: "start" }, 400)!;
  const tightFrom = onShaft(tight.shaft, 0);
  assert.ok(tightFrom.x >= 0 && tightFrom.x <= 1 + 1e-9, JSON.stringify(tightFrom));
  assert.ok(Math.abs(tightFrom.y) <= 0.4 * tightFrom.x + 1e-9, JSON.stringify(tightFrom));
});

check("degenerate bends still give something to draw", () => {
  // control point on the start (bend a quarter of the way along the straight line): still along the line
  const g = arrowGeometry({ ...straight, bend: { x: 75, y: 100 }, head: "start" }, 20)!;
  const quarter = g.head!.map((p) => `${Math.round(p.x * 1e6) / 1e6},${Math.round(p.y * 1e6) / 1e6}`).join(" ");
  assert.equal(quarter, "100,100 80,108 80,92");
  assert.ok(!g.shaft.includes("NaN"));
  // both ends on one point, bent: a loop out to the bend and back (the head follows the curve)
  const loop = { startX: 5, startY: 5, endX: 5, endY: 5, bend: { x: 5, y: 25 } };
  assert.equal(arrowGeometry({ ...loop, head: "none" }, 20)!.shaft, "M 5 5 Q 5 45 5 5");
  assert.equal(arrowHeadPointsAttr(arrowGeometry({ ...loop, head: "start" }, 20)!.head!), "5,5 13,25 -3,25");
  // the curve does reach a head length away, but the interpolated point lands a hair short of it:
  // that must not be read as "not reached" (the head would turn to the farthest point, the end)
  const near25 = arrowGeometry({ startX: 0, startY: 0, endX: 100, endY: 0, bend: { x: 25, y: 20 }, head: "start" }, 20)!;
  const [, na, nb] = near25.head!;
  const nAxis = { x: (na.x + nb.x) / 2, y: (na.y + nb.y) / 2 };
  assert.ok(nAxis.y > 10, `the head follows the curve upwards, got axis ${JSON.stringify(nAxis)}`);
  // ... and wherever the bend is, the shaft starts inside the head (a tight bend leaves the triangle
  // through its side early, so the shaft starts earlier too)
  for (const bend of [{ x: 25, y: 20 }, { x: 25, y: 1 }, { x: 25, y: 40 }, { x: 10, y: 30 }, { x: 50, y: 60 }, { x: 90, y: -30 }]) {
    const g2 = arrowGeometry({ startX: 0, startY: 0, endX: 100, endY: 0, bend, head: "start" }, 20)!;
    const [fx, fy] = g2.shaft.match(/^M (\S+) (\S+) Q/)!.slice(1).map(Number);
    const [t0, t1, t2] = g2.head!;
    const side = (a: { x: number; y: number }, b: { x: number; y: number }) =>
      (fx - b.x) * (a.y - b.y) - (a.x - b.x) * (fy - b.y);
    const d = [side(t0, t1), side(t1, t2), side(t2, t0)];
    const inside = !(d.some((v) => v < -1e-6) && d.some((v) => v > 1e-6));
    assert.ok(inside, `bend ${JSON.stringify(bend)}: shaft starts at ${fx},${fy}, outside ${JSON.stringify(g2.head)}`);
  }
  // a loop smaller than the head never gets a head length away from the start: it is still drawn,
  // and the head aims at its farthest point (the bend) instead of collapsing everything into a dot
  const small = { startX: 50, startY: 50, endX: 50, endY: 50, bend: { x: 50, y: 80 } };
  assert.equal(arrowGeometry({ ...small, head: "none" }, 40)!.shaft, "M 50 50 Q 50 110 50 50");
  const smallHead = arrowGeometry({ ...small, head: "start" }, 40)!;
  assert.equal(arrowHeadPointsAttr(smallHead.head!), "50,50 66,90 34,90");
  assert.ok(smallHead.shaft.includes(" Q "), smallHead.shaft);
  // everything on one point: only the loop of zero size, no head
  const dot = arrowGeometry({ startX: 5, startY: 5, endX: 5, endY: 5, bend: { x: 5, y: 5 }, head: "start" }, 20)!;
  assert.equal(dot.head, null);
  // the bend handle is offered only when it is clear of both end handles
  assert.equal(bendHandleClear(straight, 18), true);
  assert.equal(bendHandleClear({ startX: 0, startY: 0, endX: 16, endY: 0 }, 18), false);
  assert.equal(bendHandleClear({ ...straight, bend: { x: 95, y: 100 } }, 18), false);
});

check("hit testing measures against the curve, not the straight line", () => {
  near(distToArrow(straight, 50, 110), 10);
  near(distToArrow(straight, 120, 100), 20);
  // the chord's middle is 40 px from the bent curve; the bend itself is on it
  assert.ok(distToArrow(bent, 50, 100) > 35);
  assert.ok(distToArrow(bent, 50, 61) < 1.5);
  near(distToArrow({ startX: 3, startY: 4, endX: 3, endY: 4 }, 0, 0), 5);
});

check("bending, straightening and moving an end", () => {
  const b = withArrowBend({ ...straight, id: "a" }, { x: 40, y: 70 });
  assert.deepEqual(b.bend, { x: 40, y: 70 });
  assert.equal(b.id, "a");
  // dragged back onto the middle of the straight line: the key is gone, not undefined
  const back = withArrowBend(b, { x: 51, y: 102 }, 4);
  assert.equal("bend" in back, false);
  assert.deepEqual(back, { ...straight, id: "a" });
  assert.deepEqual(withArrowBend(b, { x: 51, y: 102 }, 1).bend, { x: 51, y: 102 });
  assert.equal("bend" in straightenedArrow(b), false);
  const s = { ...straight };
  assert.equal(straightenedArrow(s), s);
  // moving an end moves the bend by half as much (its offset from the chord's middle is kept)
  const moved = withArrowEnd(bent, "end", { x: 20, y: 140 });
  assert.deepEqual(moved, { startX: 100, startY: 100, endX: 20, endY: 140, bend: { x: 60, y: 80 } });
  const movedStart = withArrowEnd(bent, "start", { x: 80, y: 100 });
  assert.deepEqual(movedStart.bend, { x: 40, y: 60 });
  assert.equal("bend" in withArrowEnd(straight, "end", { x: 1, y: 2 }), false);
});


check("a double-headed straight arrow mirrors the head at the end", () => {
  const g = arrowGeometry({ ...straight, head: "both" }, 20)!;
  assert.equal(arrowHeadPointsAttr(g.head!), "100,100 80,108 80,92");
  assert.equal(arrowHeadPointsAttr(g.endHead!), "0,100 20,92 20,108");
  // the shaft starts and ends half a head inside each head
  assert.equal(g.shaft, "M 90 100 L 10 100");
  assert.equal(arrowHeads(g).length, 2);
  assert.equal(arrowHeads(arrowGeometry({ ...straight, head: "start" }, 20)!).length, 1);
  assert.equal(arrowHeads(arrowGeometry({ ...straight, head: "none" }, 20)!).length, 0);
  assert.ok(hasArrowHead({ head: "both" }));
  assert.ok(hasEndHead({ head: "both" }));
  assert.ok(!hasEndHead({ head: "start" }));
  assert.ok(!hasEndHead({}));
});

check("a double-headed bent arrow follows the curve at both ends and keeps the same curve", () => {
  const both = arrowGeometry({ ...bent, head: "both" }, 20)!;
  const start = arrowGeometry({ ...bent, head: "start" }, 20)!;
  // the start head is the same as a single-headed arrow's
  assert.deepEqual(both.head, start.head);
  // the end head is the start head of the same arrow drawn the other way round
  const reversed = arrowGeometry(
    { startX: bent.endX, startY: bent.endY, endX: bent.startX, endY: bent.startY, bend: bent.bend, head: "start" },
    20,
  )!;
  assert.deepEqual(both.endHead, reversed.head);
  // the shaft is a piece of the full curve: its points lie on it, and it stops inside both heads
  const full = arrowGeometry({ ...bent, head: "none" }, 20)!.shaft;
  const fullPts = Array.from({ length: 201 }, (_, i) => onShaft(full, i / 200));
  for (const t of [0, 0.25, 0.5, 0.75, 1]) {
    const p = onShaft(both.shaft, t);
    const d = Math.min(...fullPts.map((q) => Math.hypot(q.x - p.x, q.y - p.y)));
    assert.ok(d < 0.5, `t=${t}: ${d}`);
  }
  const first = onShaft(both.shaft, 0);
  const last = onShaft(both.shaft, 1);
  assert.ok(Math.hypot(first.x - bent.startX, first.y - bent.startY) > 1);
  assert.ok(Math.hypot(last.x - bent.endX, last.y - bent.endY) > 1);
  // the bend handle is still on the drawn line (t = 0.5 of the full curve)
  const mid = onShaft(full, 0.5);
  assert.ok(Math.abs(mid.x - 50) < 1e-9 && Math.abs(mid.y - 60) < 1e-9);
});

check("a short, tightly bent double-headed arrow does not cross its own ends", () => {
  const g = arrowGeometry({ startX: 0, startY: 0, endX: 2, endY: 0, bend: { x: 1, y: 1 }, head: "both" }, 400)!;
  assert.ok(g.head && g.endHead);
  assert.ok(!g.shaft.includes("NaN"), g.shaft);
  // both trims stop at the bend at the latest: the piece runs from the start side to the end side
  const first = onShaft(g.shaft, 0);
  const last = onShaft(g.shaft, 1);
  assert.ok(first.x <= last.x + 1e-9, g.shaft);
});

check("a double-headed arrow shorter than two heads shrinks them to half the line each", () => {
  const g = arrowGeometry({ startX: 10, startY: 0, endX: 0, endY: 0, head: "both" }, 16)!;
  // each head is 5 long (half of 10): the tips are the ends and the bases meet in the middle
  assert.equal(g.head!.map((p) => `${p.x},${p.y}`).join(" "), "10,0 5,2 5,-2");
  assert.equal(g.endHead!.map((p) => `${p.x},${p.y}`).join(" "), "0,0 5,-2 5,2");
  // the shaft runs forward, from inside the start head to inside the end head
  assert.equal(g.shaft, "M 7.5 0 L 2.5 0");
  // a single head is not shrunk
  assert.equal(arrowGeometry({ startX: 10, startY: 0, endX: 0, endY: 0, head: "start" }, 16)!.head![1].x, -6);
});

if (failures > 0) {
  console.log(`${failures} failed`);
  process.exit(1);
}
