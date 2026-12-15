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
  | { state: "processing"; message: string }
  | { state: "ready"; message: string }
  | { state: "error"; message: string }
  | { state: "hidden" };

const pill = document.querySelector<HTMLElement>("#pill")!;
const label = document.querySelector<HTMLElement>("#label")!;
const level = document.querySelector<HTMLElement>("#level")!;

let audio: AudioContext | null = null;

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

listen<PillState>("vr://pill", ({ payload: p }) => {
  pill.dataset.state = p.state;
  switch (p.state) {
    case "recording":
      pill.classList.toggle("paused", p.paused);
      label.textContent = p.paused
        ? `${p.push_to_talk ? "Hold to talk" : "Paused"} · ${time(p.elapsed)} · ${shots(p.captures)}`
        : `${time(p.elapsed)} · ${shots(p.captures)}`;
      level.style.transform = `scaleX(${Math.min(1, p.level * 8).toFixed(2)})`;
      break;
    case "captured":
      label.textContent = shots(p.captures);
      pill.classList.remove("flash");
      void pill.offsetWidth; // restart the animation
      pill.classList.add("flash");
      click();
      break;
    case "processing":
    case "ready":
    case "error":
      label.textContent = p.message;
      level.style.transform = "scaleX(0)";
      break;
  }
});
