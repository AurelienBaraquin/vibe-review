// Freeze & draw (SPEC ANN-01..05) and region capture (CAP-07).
// The frozen screen is drawn on a canvas at its native pixel size; all
// coordinates sent back to Rust are in capture pixels.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Tool = "pen" | "arrow" | "rect" | "text";
type Pt = { x: number; y: number };

interface Annotation {
  kind: "annotation";
  n: number;
  t: Promise<number>;
  tool: Tool;
  color: string;
  points: Pt[]; // pen: stroke, arrow/rect: [start, end], text: [anchor]
  text?: string;
}
interface Blur {
  kind: "blur";
  points: [Pt, Pt];
}
type Op = Annotation | Blur;

interface FreezeInfo {
  mode: "draw" | "region";
  width: number;
  height: number;
  scale: number;
  selftest: boolean;
}

const PALETTE = ["#ff2d55", "#0a84ff", "#30d158", "#ff9f0a", "#bf5af2", "#64d2ff", "#ffd60a"];

const view = document.getElementById("view") as HTMLCanvasElement;
const ctx = view.getContext("2d")!;
const toolbar = document.getElementById("toolbar")!;
const regionHint = document.getElementById("region-hint")!;
const textInput = document.getElementById("text-input") as HTMLInputElement;

const base = document.createElement("canvas"); // the frozen screen, untouched
let info: FreezeInfo;
/** Set once the frozen image is shown; clicks before that are ignored. */
let ready = false;
let unit = 1; // line width unit, follows display scale
let tool: Tool | "blur" = "pen";
const ops: Op[] = [];
let current: Op | null = null;
let region: [Pt, Pt] | null = null;
let finishing = false;

const nextNumber = () => ops.filter((o) => o.kind === "annotation").length + 1;
const nextColor = () => PALETTE[(nextNumber() - 1) % PALETTE.length];

/** Pointer position in capture pixels. */
function toImage(e: { clientX: number; clientY: number }): Pt {
  const r = view.getBoundingClientRect();
  return {
    x: Math.round(((e.clientX - r.left) * view.width) / r.width),
    y: Math.round(((e.clientY - r.top) * view.height) / r.height),
  };
}
function toScreen(p: Pt): Pt {
  const r = view.getBoundingClientRect();
  return { x: r.left + (p.x * r.width) / view.width, y: r.top + (p.y * r.height) / view.height };
}

function rectOf([a, b]: Pt[]): [number, number, number, number] {
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return [x, y, Math.abs(a.x - b.x), Math.abs(a.y - b.y)];
}

function textFont() {
  return `bold ${Math.round(26 * unit)}px system-ui, "Segoe UI", sans-serif`;
}

function bbox(a: Annotation, c: CanvasRenderingContext2D): [number, number, number, number] {
  if (a.tool === "text") {
    c.font = textFont();
    const m = c.measureText(a.text ?? "");
    const h = Math.round(30 * unit);
    return [a.points[0].x, a.points[0].y - h, Math.round(m.width), h];
  }
  const xs = a.points.map((p) => p.x);
  const ys = a.points.map((p) => p.y);
  const x = Math.min(...xs);
  const y = Math.min(...ys);
  return [x, y, Math.max(...xs) - x, Math.max(...ys) - y];
}

function pixelate(c: CanvasRenderingContext2D, pts: [Pt, Pt]) {
  const [x, y, w, h] = rectOf(pts);
  if (w < 2 || h < 2) return;
  // Big blocks: text must become unreadable, even in pixel art.
  const block = Math.max(Math.round(14 * unit), Math.round(Math.min(w, h) / 6));
  const tmp = document.createElement("canvas");
  tmp.width = Math.max(1, Math.round(w / block));
  tmp.height = Math.max(1, Math.round(h / block));
  tmp.getContext("2d")!.drawImage(base, x, y, w, h, 0, 0, tmp.width, tmp.height);
  c.save();
  c.imageSmoothingEnabled = false;
  c.drawImage(tmp, 0, 0, tmp.width, tmp.height, x, y, w, h);
  c.restore();
}

function drawAnnotation(c: CanvasRenderingContext2D, a: Annotation) {
  c.save();
  c.strokeStyle = a.color;
  c.fillStyle = a.color;
  c.lineWidth = 5 * unit;
  c.lineCap = "round";
  c.lineJoin = "round";
  c.shadowColor = "rgba(0,0,0,0.45)";
  c.shadowBlur = 3 * unit;
  const p = a.points;
  if (a.tool === "pen") {
    c.beginPath();
    p.forEach((q, i) => (i ? c.lineTo(q.x, q.y) : c.moveTo(q.x, q.y)));
    if (p.length === 1) c.lineTo(p[0].x + 0.1, p[0].y);
    c.stroke();
  } else if (a.tool === "rect") {
    c.strokeRect(...rectOf(p));
  } else if (a.tool === "arrow") {
    const [s, e] = p;
    const ang = Math.atan2(e.y - s.y, e.x - s.x);
    const head = 22 * unit;
    c.beginPath();
    c.moveTo(s.x, s.y);
    c.lineTo(e.x, e.y);
    c.stroke();
    c.beginPath();
    c.moveTo(e.x, e.y);
    c.lineTo(e.x - head * Math.cos(ang - 0.45), e.y - head * Math.sin(ang - 0.45));
    c.lineTo(e.x - head * Math.cos(ang + 0.45), e.y - head * Math.sin(ang + 0.45));
    c.closePath();
    c.fill();
  } else if (a.tool === "text") {
    c.font = textFont();
    c.lineWidth = 4 * unit;
    c.strokeStyle = "rgba(0,0,0,0.75)";
    c.strokeText(a.text ?? "", p[0].x, p[0].y - 6 * unit);
    c.fillText(a.text ?? "", p[0].x, p[0].y - 6 * unit);
  }
  // Numbered badge at the top-left of the shape (ANN-03).
  const [bx, by] = bbox(a, c);
  const r = 13 * unit;
  const cx = Math.max(r, bx - r * 0.6);
  const cy = Math.max(r, by - r * 0.6);
  c.shadowBlur = 0;
  c.beginPath();
  c.arc(cx, cy, r, 0, Math.PI * 2);
  c.fillStyle = a.color;
  c.fill();
  c.lineWidth = 2 * unit;
  c.strokeStyle = "#fff";
  c.stroke();
  c.fillStyle = "#fff";
  c.font = `bold ${Math.round(15 * unit)}px system-ui, sans-serif`;
  c.textAlign = "center";
  c.textBaseline = "middle";
  c.fillText(String(a.n), cx, cy + unit);
  c.restore();
}

/** Renders the image with blurs and, optionally, the drawings. */
function render(c: CanvasRenderingContext2D, withDrawings: boolean, extra: Op | null = null) {
  c.drawImage(base, 0, 0);
  const all = extra ? [...ops, extra] : ops;
  for (const op of all) if (op.kind === "blur") pixelate(c, op.points);
  if (!withDrawings) return;
  for (const op of all) if (op.kind === "annotation") drawAnnotation(c, op);
}

function redraw() {
  if (info.mode === "region") {
    ctx.drawImage(base, 0, 0);
    if (region) {
      const [x, y, w, h] = rectOf(region);
      ctx.save();
      ctx.fillStyle = "rgba(0,0,0,0.45)";
      ctx.fillRect(0, 0, view.width, y);
      ctx.fillRect(0, y + h, view.width, view.height - y - h);
      ctx.fillRect(0, y, x, h);
      ctx.fillRect(x + w, y, view.width - x - w, h);
      ctx.strokeStyle = "#fff";
      ctx.lineWidth = 2 * unit;
      ctx.setLineDash([8 * unit, 6 * unit]);
      ctx.strokeRect(x, y, w, h);
      ctx.restore();
    }
    return;
  }
  render(ctx, true, current);
}

function selectTool(t: Tool | "blur") {
  tool = t;
  toolbar.querySelectorAll<HTMLButtonElement>("[data-tool]").forEach((b) => {
    b.classList.toggle("active", b.dataset.tool === t);
  });
}

function sessionTime(): Promise<number> {
  return invoke<number>("annotation_time").catch(() => 0);
}

// --- Text tool -------------------------------------------------------------

let pendingText: { at: Pt; t: Promise<number> } | null = null;

function openTextInput(at: Pt) {
  pendingText = { at, t: sessionTime() };
  const s = toScreen(at);
  textInput.style.left = `${s.x}px`;
  textInput.style.top = `${s.y - 30}px`;
  textInput.style.color = nextColor();
  textInput.value = "";
  textInput.hidden = false;
  setTimeout(() => textInput.focus(), 0);
}

function closeTextInput(commit: boolean) {
  if (!pendingText) return;
  const text = textInput.value.trim();
  if (commit && text) {
    ops.push({
      kind: "annotation",
      n: nextNumber(),
      t: pendingText.t,
      tool: "text",
      color: nextColor(),
      points: [pendingText.at],
      text,
    });
  }
  pendingText = null;
  textInput.hidden = true;
  redraw();
}

textInput.addEventListener("keydown", (e) => {
  e.stopPropagation();
  if (e.key === "Enter") closeTextInput(true);
  if (e.key === "Escape") closeTextInput(false);
});
textInput.addEventListener("blur", () => closeTextInput(true));

// --- Pointer ---------------------------------------------------------------

view.addEventListener("pointerdown", (e) => {
  if (!ready || finishing || e.button !== 0) return;
  const p = toImage(e);
  if (info.mode === "region") {
    region = [p, p];
    view.setPointerCapture(e.pointerId);
    return;
  }
  if (pendingText) closeTextInput(true);
  if (tool === "text") {
    openTextInput(p);
    e.preventDefault();
    return;
  }
  view.setPointerCapture(e.pointerId);
  current =
    tool === "blur"
      ? { kind: "blur", points: [p, p] }
      : {
          kind: "annotation",
          n: nextNumber(),
          t: sessionTime(), // stroke start time, on the session clock (TRX-04)
          tool,
          color: nextColor(),
          points: [p, p],
        };
  if (current.kind === "annotation" && current.tool === "pen") current.points = [p];
  redraw();
});

view.addEventListener("pointermove", (e) => {
  const p = toImage(e);
  if (region && e.buttons) {
    region[1] = p;
    redraw();
    return;
  }
  if (!current) return;
  if (current.kind === "annotation" && current.tool === "pen") {
    const last = current.points[current.points.length - 1];
    if (Math.hypot(p.x - last.x, p.y - last.y) >= 3 * unit) current.points.push(p);
  } else {
    current.points[1] = p;
  }
  redraw();
});

view.addEventListener("pointerup", () => {
  if (info.mode === "region" && region) {
    const [, , w, h] = rectOf(region);
    if (w > 8 && h > 8) void finishRegion(region);
    else region = null;
    redraw();
    return;
  }
  if (!current) return;
  const op = current;
  current = null;
  const [, , w, h] = op.kind === "blur" ? rectOf(op.points) : bbox(op, ctx);
  const isDot = op.kind === "annotation" && op.tool === "pen";
  if (w > 4 * unit || h > 4 * unit || isDot) ops.push(op);
  redraw();
});

// --- Finish ----------------------------------------------------------------

function toPng(canvas: HTMLCanvasElement): Promise<ArrayBuffer> {
  return new Promise((resolve, reject) =>
    canvas.toBlob((b) => (b ? b.arrayBuffer().then(resolve) : reject("PNG export failed")), "image/png"),
  );
}

function simplify(points: Pt[], max = 200): Pt[] {
  if (points.length <= max) return points;
  const step = points.length / max;
  const out: Pt[] = [];
  for (let i = 0; i < max; i++) out.push(points[Math.floor(i * step)]);
  out.push(points[points.length - 1]);
  return out;
}

async function finishDraw() {
  if (finishing) return;
  finishing = true;
  if (pendingText) closeTextInput(true);
  current = null;
  try {
    const out = document.createElement("canvas");
    out.width = view.width;
    out.height = view.height;
    const octx = out.getContext("2d")!;
    render(octx, true);
    await invoke("save_freeze_png", await toPng(out), { headers: { "x-kind": "annotated" } });
    render(octx, false);
    await invoke("save_freeze_png", await toPng(out), { headers: { "x-kind": "raw" } });

    const annotations = [];
    for (const op of ops) {
      if (op.kind !== "annotation") continue;
      annotations.push({
        n: op.n,
        t: await op.t,
        tool: op.tool,
        color: op.color,
        bbox: bbox(op, ctx).map(Math.round),
        path:
          op.tool === "pen" || op.tool === "arrow"
            ? simplify(op.points).map((p) => ({ x: Math.round(p.x), y: Math.round(p.y) }))
            : null,
        text: op.text ?? null,
      });
    }
    await invoke("finish_freeze", { annotations });
  } catch (err) {
    console.error(err);
    await invoke("cancel_freeze");
  }
}

async function finishRegion(r: [Pt, Pt]) {
  if (finishing) return;
  finishing = true;
  try {
    await invoke("finish_region", { rect: rectOf(r).map((v) => Math.max(0, Math.round(v))) });
  } catch (err) {
    console.error(err);
    await invoke("cancel_freeze");
  }
}

function cancel() {
  if (finishing) return;
  finishing = true;
  void invoke("cancel_freeze");
}

// --- Keys and toolbar --------------------------------------------------------

const TOOLS: (Tool | "blur")[] = ["pen", "arrow", "rect", "text", "blur"];

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") return cancel();
  if (info?.mode === "region") return;
  if (e.key === "Enter") return void finishDraw();
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
    ops.pop();
    return redraw();
  }
  const i = Number(e.key) - 1;
  if (i >= 0 && i < TOOLS.length) selectTool(TOOLS[i]);
});

toolbar.querySelectorAll<HTMLButtonElement>("[data-tool]").forEach((b) => {
  b.addEventListener("click", () => selectTool(b.dataset.tool as Tool | "blur"));
});
document.getElementById("undo")!.addEventListener("click", () => {
  ops.pop();
  redraw();
});
document.getElementById("done")!.addEventListener("click", () => void finishDraw());

// The hotkey pressed again, or the review stopped.
listen("vr://overlay-done", () => {
  if (info?.mode === "region") cancel();
  else void finishDraw();
});

// --- Start ---------------------------------------------------------------------

async function init() {
  info = await invoke<FreezeInfo>("freeze_info");
  unit = Math.max(1, info.scale);
  const pixels = await invoke<ArrayBuffer>("freeze_pixels");
  base.width = view.width = info.width;
  base.height = view.height = info.height;
  base
    .getContext("2d")!
    .putImageData(new ImageData(new Uint8ClampedArray(pixels), info.width, info.height), 0, 0);
  if (info.mode === "region") regionHint.hidden = false;
  else toolbar.hidden = false;
  selectTool("pen");
  redraw();
  ready = true;
  if (info.selftest) await (info.mode === "region" ? selftestRegion() : selftest());
}

async function selftestRegion() {
  region = [
    { x: Math.round(info.width * 0.25), y: Math.round(info.height * 0.25) },
    { x: Math.round(info.width * 0.75), y: Math.round(info.height * 0.6) },
  ];
  redraw();
  await new Promise((r) => setTimeout(r, 800));
  await finishRegion(region);
}

/** Dev self-test: one shape of each kind, then done. */
async function selftest() {
  const W = info.width;
  const H = info.height;
  const t = sessionTime();
  const add = (tool: Tool, points: Pt[], text?: string) =>
    ops.push({ kind: "annotation", n: nextNumber(), t, tool, color: nextColor(), points, text });
  add("rect", [{ x: W * 0.1, y: H * 0.2 }, { x: W * 0.3, y: H * 0.4 }]);
  add("arrow", [{ x: W * 0.5, y: H * 0.6 }, { x: W * 0.4, y: H * 0.45 }]);
  add("pen", [0, 1, 2, 3, 4, 5].map((i) => ({ x: W * (0.6 + i * 0.03), y: H * (0.3 + (i % 2) * 0.05) })));
  add("text", [{ x: W * 0.15, y: H * 0.7 }], "tree here");
  ops.push({ kind: "blur", points: [{ x: W * 0.7, y: H * 0.7 }, { x: W * 0.9, y: H * 0.85 }] });
  redraw();
  await new Promise((r) => setTimeout(r, 1200));
  await finishDraw();
}

init().catch((err) => {
  console.error(err);
  void invoke("cancel_freeze");
});
