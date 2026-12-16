# Install and use

Vibe Review has two parts: the **app** on your computer (records the review) and the **skill** where your agent runs (reads it). There is no release yet: build the app from source.

## 1. The app (Windows)

### Prerequisites

Install once:

- [Rust](https://rustup.rs) and [Node.js 22+](https://nodejs.org)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload
- [CMake](https://cmake.org/download/) and LLVM: `winget install Kitware.CMake LLVM.LLVM`
- WebView2 (already on Windows 10/11)

### Build and run

Clone in a **short path** (the MSVC linker fails over 260 characters):

```powershell
git clone https://github.com/AurelienBaraquin/vibe-review C:\dev\vibe-review
cd C:\dev\vibe-review
npm --prefix app install
scripts\win-dev.cmd npm --prefix app run tauri dev     # run it
scripts\win-dev.cmd npm --prefix app run tauri build   # or build an installer (target\release\bundle\nsis)
```

`scripts\win-dev.cmd` loads the Visual Studio environment and LLVM, needed to compile whisper.cpp. The first build takes a few minutes.

The app has no main window: it lives in the **tray** (next to the clock, maybe behind the `^` arrow). Right-click → **Settings…**.

## 2. The skill (where the agent runs)

The skill is the folder [`skill/vibe-review`](../skill/vibe-review): `SKILL.md` and a plain POSIX `sh` script (Git Bash on Windows, WSL, Linux, macOS).

- **On this computer**: Settings → Agent skill → **Install the skill on this computer**. It goes to `~/.claude/skills` (Claude Code; Cursor reads it too) and `~/.codex/skills` if Codex is installed.
- **WSL, a server you reach over SSH, Linux, macOS**:

  ```sh
  curl -fsSL https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/install.sh | sh
  ```

- **In a repository** (so cloud sessions such as Claude Code on the web have it): run this at the repo root, then commit the two folders it creates (`.claude/skills` for Claude Code and Cursor, `.agents/skills` for Codex):

  ```sh
  curl -fsSL https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/install.sh | sh -s -- --repo
  ```

- **Windows PowerShell**: `irm https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/install.ps1 | iex`.

Other agents: skip the skill. The pasted command is a path to a folder with `review.md` and images, and with remote sources it carries a second line that works without any skill.

## 3. Use it

1. Open what you want to review (site, app, game).
2. **`Alt+Shift+V`**: start. A small bar appears at the top of the screen.
3. Talk while you use it. **`Alt+Shift+S`** takes a screenshot (active window, with your cursor circled in red).
   **`Alt+Shift+D`** freezes the screen so you can draw on it while you keep talking (`Enter` when done, `Esc` to cancel). **`Alt+Shift+A`** captures a rectangle you drag. **`Alt+Shift+X`** saves the last seconds as a few frames (motion bugs). **`Alt+Shift+N`** types a note instead of saying it.
   **`Alt+Shift+P`** pauses / resumes (or, with push-to-talk on, hold it to talk).
4. **`Alt+Shift+V`** again: stop. "Ready" comes about a second later (your voice was transcribed on your computer while you talked). With "Preview before sending" on, a window opens first: fix a word, remove a capture, then click "Copy the command".
5. Paste (`Ctrl+V`) into your agent: `/vibe-review C:\Users\…\reviews\<id>`. In WSL the skill converts the path itself.

The bar at the top shows a list of all shortcuts during a review; click its arrow to hide it. Settings are saved as soon as you change them.

Reviews are stored in `%LOCALAPPDATA%\dev.vibereview.app\reviews\`. The audio is deleted after transcription unless you tick "Keep the audio file".

### Agent on another machine (SSH, container, cloud)

Turn on **Agent runs elsewhere** (Settings → Remote agents, or the tray menu). The review is then encrypted, and the command you paste also says where to download it; the key is only in that command. Audio never leaves your computer.

- **Cloud agents (Claude Code on the web…)**: they usually cannot open outside links, but they always reach their own repo. Give the active project its repo in Settings → Projects, e.g. `My game (me/my-game): Gobelin, SettingsPanel`. When you stop, the app pushes the encrypted review to a temporary branch `vibe-review/<id>` with your own git login (Git must be installed and able to push there; the first push may open a GitHub sign-in window). The app deletes those branches after a day.
- **SSH, containers, any machine with internet**: the app opens a free Cloudflare link (no account) when you start the review; `cloudflared` is downloaded once (~55 MB) if it is not installed. The link closes after the download or 15 minutes; the tray menu can close it sooner.
- **Container on this PC**: simplest is to mount the reviews folder (`%LOCALAPPDATA%\dev.vibereview.app\reviews`) at the same path, so the local path works; otherwise use the link.

The agent side needs `tar` and `openssl` (or Node). Install the skill there too (in the repo for cloud sessions: `.claude/skills/vibe-review`). Without the skill, the second line of the pasted text works on its own.

### Past reviews and review files

Settings → **Reviews** lists your reviews: **Copy command** again (an expired link or branch is made again), open the **Folder**, **Export** a `.vibereview` file (saved in Downloads) or **Delete**. A tester can record a review and send you the `.vibereview` file: **Import** it there, or paste `/vibe-review <path to the file>` to your agent.

### Settings

| Setting | What it changes |
|---|---|
| Hotkeys | Click the field, press the new combination |
| Mouse buttons | Give the back / forward side buttons an action (e.g. hold to talk) |
| Screenshots | Active window or full screen |
| Engine | On this computer (free, private) or Groq (your own API key, faster) |
| Model | Small (default, fast) · Medium · Large v3 turbo (best, ~5x slower on CPU). Downloaded on first use |
| Language | Auto-detect or forced |
| Words to recognise | Names Whisper should spell right: tools you always mention |
| Projects | One glossary per project (`Name (owner/repo): words, words`, repo optional); pick the active one here or in the tray menu |
| Agent runs elsewhere | Add remote sources to the command (see below); also in the tray menu |
| Preview before sending | Check and edit the transcript, remove captures, then copy the command |
| Replay | Keep the last seconds of screen in memory for the replay hotkey (on by default) |
| Push-to-talk | Record only while the pause key is held |
