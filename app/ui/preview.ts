// Preview before sending (SPEC EXP-06).
import { invoke } from "@tauri-apps/api/core";

interface Item {
  id: string;
  file: string;
  label: string;
}
interface PreviewData {
  transcript: string;
  items: Item[];
}

const transcript = document.getElementById("transcript") as HTMLTextAreaElement;
const itemsBox = document.getElementById("items")!;
const status = document.getElementById("status")!;
const zoom = document.getElementById("zoom")!;
const zoomImg = zoom.querySelector("img")!;
const removed = new Set<string>();

/** Same rule as vr-core `remove_markers`: `[id]` and `[id #n]` with the space before. */
function stripMarkers(text: string, id: string): string {
  const escaped = id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return text.replace(new RegExp(` ?\\[${escaped}(?: #\\d+)?\\]`, "g"), "");
}

async function imageUrl(file: string): Promise<string> {
  const bytes = await invoke<ArrayBuffer>("preview_image", { file });
  return URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
}

async function load() {
  const data = await invoke<PreviewData>("preview_load");
  transcript.value = data.transcript;
  for (const item of data.items) {
    const fig = document.createElement("figure");
    const img = document.createElement("img");
    img.alt = item.id;
    img.src = await imageUrl(item.file);
    img.addEventListener("click", () => {
      zoomImg.src = img.src;
      zoom.hidden = false;
    });
    const cap = document.createElement("figcaption");
    const label = document.createElement("span");
    label.textContent = item.label;
    const btn = document.createElement("button");
    btn.textContent = "Remove";
    btn.addEventListener("click", () => {
      if (removed.has(item.id)) return;
      removed.add(item.id);
      transcript.value = stripMarkers(transcript.value, item.id);
      fig.classList.add("removed");
      btn.textContent = "Removed";
      btn.disabled = true;
    });
    cap.append(label, btn);
    fig.append(img, cap);
    itemsBox.append(fig);
  }
}

zoom.addEventListener("click", () => (zoom.hidden = true));

document.getElementById("send")!.addEventListener("click", async () => {
  try {
    await invoke("preview_send", { transcript: transcript.value, removed: [...removed] });
  } catch (err) {
    status.textContent = String(err);
    status.className = "error";
  }
});

document.getElementById("discard")!.addEventListener("click", async () => {
  if (!confirm("Delete this review? This cannot be undone.")) return;
  try {
    await invoke("preview_discard");
  } catch (err) {
    status.textContent = String(err);
    status.className = "error";
  }
});

load().catch((err) => {
  status.textContent = String(err);
  status.className = "error";
});
