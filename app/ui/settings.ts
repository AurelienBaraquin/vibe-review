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
  mouse_x1: string;
  mouse_x2: string;
  replay: boolean;
  push_to_talk: boolean;
  capture_mode: "active_window" | "full_screen";
  language: string | null;
  engine: "local" | "groq";
  model: string;
  groq_api_key: string | null;
  keep_audio: boolean;
  preview: boolean;
  remote: boolean;
  tunnel: boolean;
  skill_fallback: boolean;
  vocabulary: string;
  projects: Project[];
  active_project: string | null;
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
    if (combo && combo !== input.value) {
      input.value = combo;
      input.dispatchEvent(new Event("change", { bubbles: true }));
    }
  });
}

type Project = { name: string; repo: string; words: string };

/** "Name (owner/repo): words" lines <-> projects; the repo part is optional. */
export function parseProjects(text: string): Project[] {
  return text
    .split("\n")
    .map((line) => {
      const i = line.indexOf(":");
      let head = (i < 0 ? line : line.slice(0, i)).trim();
      const words = i < 0 ? "" : line.slice(i + 1).trim();
      let repo = "";
      const m = head.match(/^(.*?)\s*\(([^()]*)\)$/);
      if (m) {
        head = m[1].trim();
        repo = m[2].trim();
      }
      return { name: head, repo, words };
    })
    .filter((p) => p.name !== "");
}

export function formatProject(p: Project): string {
  return `${p.name}${p.repo ? ` (${p.repo})` : ""}: ${p.words}`;
}

function fillProjects(active: string | null) {
  const select = $<HTMLSelectElement>("active_project");
  const names = parseProjects($<HTMLTextAreaElement>("projects").value).map((p) => p.name);
  select.replaceChildren(new Option("None", ""), ...names.map((n) => new Option(n, n)));
  select.value = active && names.includes(active) ? active : "";
}
$<HTMLTextAreaElement>("projects").addEventListener("input", () =>
  fillProjects($<HTMLSelectElement>("active_project").value || null),
);

function showEngine() {
  const groq = $<HTMLSelectElement>("engine").value === "groq";
  document.querySelectorAll<HTMLElement>(".groq-only").forEach((el) => (el.hidden = !groq));
  document.querySelectorAll<HTMLElement>(".local-only").forEach((el) => (el.hidden = groq));
}
$<HTMLSelectElement>("engine").addEventListener("change", showEngine);

/** Last settings read from Rust: keeps fields this page does not show. */
let loaded: Settings | null = null;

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
  $<HTMLSelectElement>("mouse_x1").value = s.mouse_x1;
  $<HTMLSelectElement>("mouse_x2").value = s.mouse_x2;
  $<HTMLInputElement>("replay").checked = s.replay;
  $<HTMLInputElement>("push_to_talk").checked = s.push_to_talk;
  $<HTMLSelectElement>("capture_mode").value = s.capture_mode;
  $<HTMLSelectElement>("engine").value = s.engine;
  model.value = s.model;
  $<HTMLInputElement>("groq_api_key").value = s.groq_api_key ?? "";
  $<HTMLSelectElement>("language").value = s.language ?? "";
  $<HTMLInputElement>("keep_audio").checked = s.keep_audio;
  $<HTMLInputElement>("preview").checked = s.preview;
  $<HTMLInputElement>("remote").checked = s.remote;
  $<HTMLInputElement>("tunnel").checked = s.tunnel;
  $<HTMLInputElement>("skill_fallback").checked = s.skill_fallback;
  $<HTMLTextAreaElement>("vocabulary").value = s.vocabulary;
  $<HTMLTextAreaElement>("projects").value = s.projects.map(formatProject).join("\n");
  fillProjects(s.active_project);
  showEngine();
  loaded = s;
}

// Settings are saved as soon as something changes: no button to forget.
form.addEventListener("change", () => form.requestSubmit());

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  const s: Settings = {
    ...loaded!,
    hotkey_record: $<HTMLInputElement>("hotkey_record").value,
    hotkey_capture: $<HTMLInputElement>("hotkey_capture").value,
    hotkey_pause: $<HTMLInputElement>("hotkey_pause").value,
    hotkey_freeze: $<HTMLInputElement>("hotkey_freeze").value,
    hotkey_region: $<HTMLInputElement>("hotkey_region").value,
    hotkey_replay: $<HTMLInputElement>("hotkey_replay").value,
    hotkey_note: $<HTMLInputElement>("hotkey_note").value,
    mouse_x1: $<HTMLSelectElement>("mouse_x1").value,
    mouse_x2: $<HTMLSelectElement>("mouse_x2").value,
    replay: $<HTMLInputElement>("replay").checked,
    push_to_talk: $<HTMLInputElement>("push_to_talk").checked,
    capture_mode: $<HTMLSelectElement>("capture_mode").value as Settings["capture_mode"],
    engine: $<HTMLSelectElement>("engine").value as Settings["engine"],
    model: $<HTMLSelectElement>("model").value,
    groq_api_key: $<HTMLInputElement>("groq_api_key").value.trim() || null,
    language: $<HTMLSelectElement>("language").value || null,
    keep_audio: $<HTMLInputElement>("keep_audio").checked,
    preview: $<HTMLInputElement>("preview").checked,
    remote: $<HTMLInputElement>("remote").checked,
    tunnel: $<HTMLInputElement>("tunnel").checked,
    skill_fallback: $<HTMLInputElement>("skill_fallback").checked,
    vocabulary: $<HTMLTextAreaElement>("vocabulary").value.trim(),
    projects: parseProjects($<HTMLTextAreaElement>("projects").value),
    active_project: $<HTMLSelectElement>("active_project").value || null,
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

// Project picked from the tray menu.
listen("vr://settings-changed", () => load());

listen<string>("vr://log", (event) => {
  log.textContent = `${new Date().toLocaleTimeString()}  ${event.payload}\n` + log.textContent;
});

// ---- Reviews (history, export, import) -----------------------------------

type ReviewInfo = {
  id: string;
  created: string;
  duration_s: number;
  project: string | null;
  captures: number;
  replays: number;
  notes: number;
  words: number;
};

const reviewsStatus = $<HTMLSpanElement>("reviews-status");

function say(text: string, ok = true) {
  reviewsStatus.textContent = text;
  reviewsStatus.className = ok ? "ok" : "error";
}

function button(label: string, action: () => Promise<unknown>): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.textContent = label;
  b.addEventListener("click", async () => {
    b.disabled = true;
    try {
      await action();
    } catch (err) {
      say(String(err), false);
    } finally {
      b.disabled = false;
    }
  });
  return b;
}

async function loadReviews() {
  const list = await invoke<ReviewInfo[]>("list_reviews");
  const table = $<HTMLTableElement>("review-list");
  table.replaceChildren(
    ...list.map((r) => {
      const row = table.insertRow();
      const minutes = Math.floor(r.duration_s / 60);
      const seconds = Math.round(r.duration_s % 60);
      const parts = [
        `${minutes}:${String(seconds).padStart(2, "0")}`,
        `${r.captures} capture${r.captures === 1 ? "" : "s"}`,
        r.replays ? `${r.replays} replay${r.replays === 1 ? "" : "s"}` : "",
        r.notes ? `${r.notes} note${r.notes === 1 ? "" : "s"}` : "",
      ].filter(Boolean);
      const info = row.insertCell();
      info.innerHTML = `<strong></strong><br><span class="muted"></span>`;
      info.querySelector("strong")!.textContent = r.created + (r.project ? ` · ${r.project}` : "");
      info.querySelector("span")!.textContent = parts.join(" · ");
      row.insertCell().append(
        button("Copy command", async () => {
          say("Preparing…");
          await invoke("resend_review", { id: r.id });
          say("Command copied — paste it in your agent");
        }),
        button("Folder", () => invoke("open_review_folder", { id: r.id })),
        button("Export", async () => {
          const path = await invoke<string>("export_review", { id: r.id });
          say(`Saved ${path}`);
        }),
        button("Delete", async () => {
          if (confirm(`Delete the review of ${r.created}? This cannot be undone.`)) {
            await invoke("delete_review", { id: r.id });
          }
        }),
      );
      return row;
    }),
  );
  if (list.length === 0) {
    table.insertRow().insertCell().textContent = "No reviews yet.";
  }
}

$<HTMLInputElement>("import").addEventListener("change", async (e) => {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  try {
    say("Importing…");
    await invoke("import_review", new Uint8Array(await file.arrayBuffer()));
    say("Imported — command copied, paste it in your agent");
  } catch (err) {
    say(String(err), false);
  }
});

listen("vr://reviews-changed", () => loadReviews());

$<HTMLButtonElement>("install-skill").addEventListener("click", async () => {
  const status = $<HTMLSpanElement>("skill-status");
  try {
    const dirs = await invoke<string[]>("install_skill");
    status.textContent = `Installed in ${dirs.join(" and ")}`;
    status.className = "ok";
  } catch (err) {
    status.textContent = String(err);
    status.className = "error";
  }
});
loadReviews().catch((err) => say(String(err), false));

load().catch((err) => {
  status.textContent = String(err);
  status.className = "error";
});
