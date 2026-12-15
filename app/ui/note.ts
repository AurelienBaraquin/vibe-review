// Text note (SPEC CAP-11): Enter saves, Esc cancels.
import { invoke } from "@tauri-apps/api/core";

const input = document.getElementById("text") as HTMLInputElement;
let done = false;

function finish(save: boolean) {
  if (done) return;
  done = true;
  void (save ? invoke("save_note", { text: input.value }) : invoke("cancel_note"));
}

document.getElementById("form")!.addEventListener("submit", (e) => {
  e.preventDefault();
  finish(true);
});
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") finish(false);
});
// Clicking elsewhere keeps what was typed.
window.addEventListener("blur", () => finish(input.value.trim() !== ""));

input.focus();
