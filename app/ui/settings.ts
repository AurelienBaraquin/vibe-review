import { listen } from "@tauri-apps/api/event";

// Development log: shows backend events until the real settings UI exists.
const log = document.querySelector<HTMLElement>("#log")!;

listen<string>("vr://log", (event) => {
  log.textContent = `${new Date().toLocaleTimeString()}  ${event.payload}\n` + log.textContent;
});
