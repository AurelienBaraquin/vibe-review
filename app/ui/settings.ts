import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

interface Settings {
  hotkey_record: string;
  hotkey_capture: string;
  hotkey_pause: string;
  hotkey_freeze: string;
  hotkey_region: string;
  hotkey_replay: string;
  hotkey_note: string;
  replay: boolean;
  push_to_talk: boolean;
  capture_mode: "active_window" | "full_screen";
  language: string | null;
  engine: "local" | "groq";
  model: string;
  groq_api_key: string | null;
  keep_audio: boolean;
  preview: boolean;
  vocabulary: string;
}

interface ModelInfo {
  file: string;
  label: string;
  installed: boolean;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const form = $<HTMLFormElement>("form");
const status = $<HTMLElement>("status");
const log = $<HTMLElement>("log");

/** Turns a keydown into the format the global-shortcut plugin parses ("Alt+Shift+V"). */
export function comboFromEvent(e: KeyboardEvent): string | null {
  const key = e.code.startsWith("Key")
    ? e.code.slice(3)
    : e.code.startsWith("Digit")
      ? e.code.slice(5)
      : /^F\d{1,2}$/.test(e.code)
        ? e.code
        : null;
  if (!key) return null; // modifier alone or unsupported key
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(
    Boolean,
  ) as string[];
  if (mods.length === 0 && !key.startsWith("F")) return null; // a bare letter would block typing
  return [...mods, key].join("+");
}

for (const input of document.querySelectorAll<HTMLInputElement>(".hotkey")) {
  input.addEventListener("keydown", (e) => {
    e.preventDefault();
    const combo = comboFromEvent(e);
    if (combo) input.value = combo;
  });
}

function showEngine() {
  const groq = $<HTMLSelectElement>("engine").value === "groq";
  document.querySelectorAll<HTMLElement>(".groq-only").forEach((el) => (el.hidden = !groq));
  document.querySelectorAll<HTMLElement>(".local-only").forEach((el) => (el.hidden = groq));
}
$<HTMLSelectElement>("engine").addEventListener("change", showEngine);

async function load() {
  const [s, models] = await Promise.all([invoke<Settings>("get_settings"), invoke<ModelInfo[]>("list_models")]);
  const model = $<HTMLSelectElement>("model");
  model.replaceChildren(
    ...models.map((m) => new Option(`${m.label}${m.installed ? " ✓" : " (downloaded on first use)"}`, m.file)),
  );
  $<HTMLInputElement>("hotkey_record").value = s.hotkey_record;
  $<HTMLInputElement>("hotkey_capture").value = s.hotkey_capture;
  $<HTMLInputElement>("hotkey_pause").value = s.hotkey_pause;
  $<HTMLInputElement>("hotkey_freeze").value = s.hotkey_freeze;
  $<HTMLInputElement>("hotkey_region").value = s.hotkey_region;
  $<HTMLInputElement>("hotkey_replay").value = s.hotkey_replay;
  $<HTMLInputElement>("hotkey_note").value = s.hotkey_note;
  $<HTMLInputElement>("replay").checked = s.replay;
  $<HTMLInputElement>("push_to_talk").checked = s.push_to_talk;
  $<HTMLSelectElement>("capture_mode").value = s.capture_mode;
  $<HTMLSelectElement>("engine").value = s.engine;
  model.value = s.model;
  $<HTMLInputElement>("groq_api_key").value = s.groq_api_key ?? "";
  $<HTMLSelectElement>("language").value = s.language ?? "";
  $<HTMLInputElement>("keep_audio").checked = s.keep_audio;
  $<HTMLInputElement>("preview").checked = s.preview;
  $<HTMLTextAreaElement>("vocabulary").value = s.vocabulary;
  showEngine();
}

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  const s: Settings = {
    hotkey_record: $<HTMLInputElement>("hotkey_record").value,
    hotkey_capture: $<HTMLInputElement>("hotkey_capture").value,
    hotkey_pause: $<HTMLInputElement>("hotkey_pause").value,
    hotkey_freeze: $<HTMLInputElement>("hotkey_freeze").value,
    hotkey_region: $<HTMLInputElement>("hotkey_region").value,
    hotkey_replay: $<HTMLInputElement>("hotkey_replay").value,
    hotkey_note: $<HTMLInputElement>("hotkey_note").value,
    replay: $<HTMLInputElement>("replay").checked,
    push_to_talk: $<HTMLInputElement>("push_to_talk").checked,
    capture_mode: $<HTMLSelectElement>("capture_mode").value as Settings["capture_mode"],
    engine: $<HTMLSelectElement>("engine").value as Settings["engine"],
    model: $<HTMLSelectElement>("model").value,
    groq_api_key: $<HTMLInputElement>("groq_api_key").value.trim() || null,
    language: $<HTMLSelectElement>("language").value || null,
    keep_audio: $<HTMLInputElement>("keep_audio").checked,
    preview: $<HTMLInputElement>("preview").checked,
    vocabulary: $<HTMLTextAreaElement>("vocabulary").value.trim(),
  };
  const keys = [
    s.hotkey_record,
    s.hotkey_capture,
    s.hotkey_pause,
    s.hotkey_freeze,
    s.hotkey_region,
    s.hotkey_replay,
    s.hotkey_note,
  ];
  if (new Set(keys).size !== keys.length) {
    status.textContent = "Each hotkey must be different.";
    status.className = "error";
    return;
  }
  try {
    await invoke("save_settings", { new: s });
    status.textContent = "Saved.";
    status.className = "ok";
  } catch (err) {
    status.textContent = String(err);
    status.className = "error";
  }
});

listen<string>("vr://log", (event) => {
  log.textContent = `${new Date().toLocaleTimeString()}  ${event.payload}\n` + log.textContent;
});

load().catch((err) => {
  status.textContent = String(err);
  status.className = "error";
});
