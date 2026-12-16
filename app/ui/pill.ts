import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type PillState =
  | {
      state: "recording";
      elapsed: number;
      captures: number;
      level: number;
      paused: boolean;
      push_to_talk: boolean;
    }
  | { state: "captured"; captures: number }
  | { state: "notice"; message: string }
  | { state: "processing"; message: string }
  | { state: "ready"; message: string }
  | { state: "error"; message: string }
  | { state: "hidden" };

interface PillInfo {
  expanded: boolean;
  shortcuts: { keys: string; action: string }[];
}

const pill = document.querySelector<HTMLElement>("#pill")!;
const label = document.querySelector<HTMLElement>("#label")!;
const level = document.querySelector<HTMLElement>("#level")!;
const toggle = document.querySelector<HTMLButtonElement>("#toggle")!;
const keys = document.querySelector<HTMLUListElement>("#keys")!;

let audio: AudioContext | null = null;
/** A confirmation ("Replay saved") stays readable this long over the timer. */
const NOTICE_MS = 1600;
let noticeUntil = 0;
let expanded = false;
let reviewing = false;

/** Short "click" confirming a screenshot (SPEC CAP-10). */
function click() {
  try {
    audio ??= new AudioContext();
    const osc = audio.createOscillator();
    const gain = audio.createGain();
    osc.frequency.value = 1400;
    gain.gain.setValueAtTime(0.15, audio.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.001, audio.currentTime + 0.08);
    osc.connect(gain).connect(audio.destination);
    osc.start();
    osc.stop(audio.currentTime + 0.09);
  } catch {
    /* sound is optional */
  }
}

function time(seconds: number) {
  const s = Math.floor(seconds);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function shots(n: number) {
  return `${n} screenshot${n === 1 ? "" : "s"}`;
}

function flash(text: string) {
  label.textContent = text;
  noticeUntil = Date.now() + NOTICE_MS;
  pill.classList.remove("flash");
  void pill.offsetWidth; // restart the animation
  pill.classList.add("flash");
}

/** Tells Rust where the visible boxes are, so only they take clicks. */
function reportHitBox() {
  const boxes = [pill, ...(keys.hidden ? [] : [keys])].map((e) => e.getBoundingClientRect());
  const x = Math.min(...boxes.map((b) => b.left));
  const y = Math.min(...boxes.map((b) => b.top));
  const right = Math.max(...boxes.map((b) => b.right));
  const bottom = Math.max(...boxes.map((b) => b.bottom));
  invoke("pill_hit_box", { x, y, w: right - x, h: bottom - y }).catch(() => {});
}
new ResizeObserver(reportHitBox).observe(pill);

function showKeys() {
  keys.hidden = !(expanded && reviewing);
  pill.classList.toggle("open", expanded);
  reportHitBox();
}

async function loadShortcuts() {
  const info = await invoke<PillInfo>("pill_info");
  expanded = info.expanded;
  keys.replaceChildren(
    ...info.shortcuts.map(({ keys: k, action }) => {
      const li = document.createElement("li");
      const name = document.createElement("span");
      name.textContent = action;
      const kbd = document.createElement("kbd");
      kbd.textContent = k;
      li.append(name, kbd);
      return li;
    }),
  );
  showKeys();
}

toggle.addEventListener("click", async () => {
  expanded = !expanded;
  showKeys();
  await invoke("set_pill_expanded", { expanded });
});

listen<PillState>("vr://pill", ({ payload: p }) => {
  const wasReviewing = reviewing;
  reviewing = ["recording", "captured", "notice"].includes(p.state);
  if (reviewing && !wasReviewing) void loadShortcuts();
  if (reviewing !== wasReviewing) showKeys();
  pill.dataset.state = p.state;
  switch (p.state) {
    case "recording":
      pill.classList.toggle("paused", p.paused);
      level.style.transform = `scaleX(${Math.min(1, p.level * 8).toFixed(2)})`;
      if (Date.now() < noticeUntil) break;
      label.textContent = p.paused
        ? `${p.push_to_talk ? "Hold to talk" : "Paused"} · ${time(p.elapsed)} · ${shots(p.captures)}`
        : `${time(p.elapsed)} · ${shots(p.captures)}`;
      break;
    case "captured":
      flash(`Screenshot ${p.captures} saved`);
      click();
      break;
    case "notice":
      flash(p.message);
      click();
      break;
    case "processing":
    case "ready":
    case "error":
      noticeUntil = 0;
      label.textContent = p.message;
      level.style.transform = "scaleX(0)";
      break;
  }
});
