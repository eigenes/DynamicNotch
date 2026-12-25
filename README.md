<div align="center">

# Dynamic Notch

**The notch Windows never had.**

A small black island at the top of your screen for music, timers, downloads, dictation and AI.
It grows when something happens and gets out of the way when nothing does.

[![CI](https://github.com/eigenes/DynamicNotch/actions/workflows/ci.yml/badge.svg)](https://github.com/eigenes/DynamicNotch/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/eigenes/DynamicNotch?label=release)](https://github.com/eigenes/DynamicNotch/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/eigenes/DynamicNotch/total)](https://github.com/eigenes/DynamicNotch/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Windows 10 | 11, x64 | ARM64](https://img.shields.io/badge/Windows-10%20%7C%2011%20·%20x64%20%7C%20ARM64-0078D4)

[**Download**](https://github.com/eigenes/DynamicNotch/releases/latest) · [Website and live demo](https://eigenes.github.io/DynamicNotch/) · [Changelog](CHANGELOG.md) · [Report a bug](https://github.com/eigenes/DynamicNotch/issues/new/choose)

<img src="docs/images/expanded.png" alt="The open notch: now playing, a timer, the last clipboard item and a running download" width="860">

</div>

<table>
  <tr>
    <td><img src="docs/images/live-activity.png" alt="Live activities: a countdown and the album art of the current track"></td>
    <td><img src="docs/images/peek-download.png" alt="Peek: download complete, with an Open button"></td>
    <td><img src="docs/images/peek-claude.png" alt="Peek: Claude finished, click to jump back to the terminal"></td>
  </tr>
  <tr>
    <td align="center"><sub>Live activities</sub></td>
    <td align="center"><sub>Peeks</sub></td>
    <td align="center"><sub>Claude Code hook</sub></td>
  </tr>
</table>

<sub>Screenshots are taken from the interactive demo on the <a href="https://eigenes.github.io/DynamicNotch/">website</a>, which mirrors the app's layout and animations.</sub>

## Contents

- [How it works](#how-it-works)
- [Modules](#modules)
- [Install](#install)
- [Hotkeys](#hotkeys)
- [Configuration](#configuration)
- [AI and dictation keys](#ai-and-dictation-keys)
- [Scripting](#scripting)
- [Claude Code hook](#claude-code-hook)
- [Performance](#performance)
- [Privacy](#privacy)
- [Building from source](#building-from-source)
- [Troubleshooting](#troubleshooting)

## How it works

The notch has four sizes and moves between them with spring physics.

1. **Rests.** A 188 × 32 px notch at the top of your monitor. Hover it and it leans toward your cursor. It hides for fullscreen games, videos and presentations.
2. **Lives.** When music plays or a timer runs, the notch widens just enough to show it: album art and a visualizer, or a countdown ring. A second live activity gets its own bubble.
3. **Peeks.** Events slide out for about three seconds: a finished download, a plugged-in charger, Caps Lock, a new track. Click a peek to open what it's about.
4. **Opens.** Hover, click or press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>N</kbd> for the full panel on frosted glass. It closes as soon as your mouse leaves.

## Modules

Each module is a single Rust file that sleeps until Windows tells it something changed. Turn any of them off from the tray menu or in the config.

| Module | What it does | Built on |
| --- | --- | --- |
| **Media** | Artwork, title and controls for whatever is playing. The visualizer takes its color from the album art and moves with what you hear. | System Media Transport Controls, WASAPI loopback |
| **Timer** | Timers and a stopwatch, with a countdown ring in the notch and a chime when done. | Ticks only while running |
| **Downloads** | Browser downloads with size and speed, and a peek when they finish. Open the file or its folder. | `ReadDirectoryChangesW` |
| **Clipboard** | Your recent copies: text, links, files and images. Click one to copy it again. | Memory only, skips password managers |
| **Shelf** | Drop files on the notch to park them, then drag them out into any folder or app later. | OLE drag and drop |
| **Dictation** | Hold <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>D</kbd> and speak. The text is typed into the app you were using. | WASAPI capture, Whisper on Groq |
| **Ask AI** | A quick prompt with streamed answers and follow-ups. | Gemini API, free tier |
| **Mic & Camera** | A dot whenever an app uses your microphone or camera, and a peek naming it. | Capability consent store |
| **Dev Servers** | Local dev servers on localhost as they start, each with an Open button. | TCP listener table |
| **Lock Keys** | A short peek when Caps Lock, Num Lock or Scroll Lock changes. | Raw keyboard input |
| **Battery** | Level and charging state in the header, with peeks for plugged in, unplugged, low and full. | `WM_POWERBROADCAST` |
| **Volume & Brightness** | Replaces the Windows volume flyout with a notch peek; brightness changes on the built-in display peek too. | `IAudioEndpointVolume`, WMI |
| **Bluetooth** | Connect and disconnect peeks with the device's battery level, plus a low-battery warning. | `DeviceWatcher`, GATT Battery Service |
| **System Stats** | CPU, RAM and GPU load on the home page, sampled only while the notch is open. | `GetSystemTimes`, PDH GPU counters |
| **Claude Code** | Tells you when Claude finishes or needs you. Click the peek to bring its terminal back. | Stop and Notification hooks |
| **Codex & OpenCode** | The same peeks for Codex and OpenCode: finished, needs your approval, or stopped with an error. | Codex hooks, an OpenCode plugin |
| **Updates** | Checks once a day for a new release and peeks once per new version. Click it to open the release page. | GitHub Releases API |

## Install

1. Download `dynamic-notch-…-windows-setup.exe` from the [latest release](https://github.com/eigenes/DynamicNotch/releases/latest) and run it. It installs the right build for your PC (x64 or ARM64) into `%LOCALAPPDATA%\Programs\Dynamic Notch`, needs no admin rights, and adds a Start menu entry and an uninstaller.
2. The setup wizard opens on first start: pick your modules and look, add AI and dictation keys if you want them, and you're done. Settings is always one click away: the gear in the open notch, the tray icon, or the Start menu entry while the notch is running.

**Portable instead:** download the zip for your PC (`windows-x64` for most Intel and AMD PCs, `windows-arm64` for Snapdragon and other Windows on ARM PCs), unzip it anywhere and run `dynamic-notch.exe`. Nothing else to install.

The installer and exe aren't code-signed yet, so SmartScreen may warn the first time you run them. Choose **More info → Run anyway**.

**Requirements:** Windows 10 version 1903 or later. Windows 11 is recommended for the frosted glass.

The notch tells you when a new version is out: a peek once per release, and **Update to …** in the tray menu (or **Check for updates** to ask right away). To update, run the newer setup.exe: it closes the running notch, updates it in place and starts it again. With the zip, quit the notch from the tray and replace the exe. Either way your settings live in `%APPDATA%\DynamicNotch` and are kept, also when you uninstall. The uninstaller asks whether to remove API keys saved in the Windows Credential Manager; the default keeps them.

## Hotkeys

| Shortcut | Action |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>N</kbd> | Open or close the notch |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> | Ask AI |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>D</kbd> | Dictate: tap to start and stop, or hold to talk. <kbd>Esc</kbd> cancels |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> | Type the last dictation again |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>T</kbd> | Timer |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>V</kbd> | Clipboard history |
| Volume keys | Volume peek instead of the Windows flyout |

Every shortcut can be changed or turned off in the `[hotkeys]` section of the config. Play/pause has no default shortcut.

## Configuration

Open **Settings** with the gear in the top-right corner of the open notch, by clicking the tray icon, by starting Dynamic Notch again from the Start menu while it runs, or with `dynamic-notch settings`. Right-click the notch or the tray icon for the quick menu. Nearly every option has a control there, and changes apply right away. **Layout** reorders or hides the notch's tabs and picks the home cards.

Under the hood, settings live in `%APPDATA%\DynamicNotch\config.toml`, which is created with comments on first start. You can also edit it by hand (tray → **Open config.toml**); changes apply as soon as you save the file.

```toml
[general]
monitor = "primary"        # "primary", "active" (follow the focused window) or 1, 2, ...
expand_on_hover = true
idle_style = "notch"       # "notch", "pill" (slim line when idle) or "hidden"
hide_in_fullscreen = true

[appearance]
blur = true
bounce = 0.3               # 0 = no overshoot ... 1 = very bouncy
accent = "auto"            # from the album art, or "#RRGGBB"
scale = 1.0

[hotkeys]
toggle = "Ctrl+Alt+N"
ai = "Ctrl+Alt+Space"
dictate = "Ctrl+Alt+D"
paste_last = "Ctrl+Alt+Shift+D"

[modules]
bluetooth = true           # every module can be switched off here

[ai]
model = "gemini-3.5-flash-lite"   # any Gemini model id
```

Every key is optional. A missing or invalid value falls back to its default, and the [full default config](src/config.rs) documents each option.

## AI and dictation keys

Ask AI and dictation are optional; everything else works without a key. The easiest way to add one is **Settings → Ask AI** or **Settings → Dictation** (or the setup wizard): paste the key, press **Test & save**, and it is checked with the provider and stored encrypted in the Windows Credential Manager. Keys are never written to `config.toml` or the log.

| Feature | Provider | Key | Get one |
| --- | --- | --- | --- |
| Ask AI | Gemini (default, free tier) | `GEMINI_API_KEY` | [aistudio.google.com/apikey](https://aistudio.google.com/apikey) |
| Ask AI | OpenRouter | `OPENROUTER_API_KEY` | [openrouter.ai/keys](https://openrouter.ai/keys) |
| Ask AI | Anthropic | `ANTHROPIC_API_KEY` | [platform.claude.com](https://platform.claude.com/settings/keys) |
| Ask AI | OpenAI | `OPENAI_API_KEY` | [platform.openai.com](https://platform.openai.com/api-keys) |
| Ask AI | Any OpenAI-compatible endpoint | `CUSTOM_AI_API_KEY` (optional) | Ollama, LM Studio, … |
| Dictation | Groq Whisper (default, free tier) | `GROQ_API_KEY` | [console.groq.com/keys](https://console.groq.com/keys) |
| Dictation | OpenAI (gpt-transcribe) | `OPENAI_API_KEY` | [platform.openai.com](https://platform.openai.com/api-keys) |
| Dictation | Any OpenAI-compatible speech server, e.g. a local Whisper | `CUSTOM_STT_API_KEY` (optional) | Speaches, LocalAI, … |

You can still provide keys the old way, as environment variables or in a `.env` file (copy `.env.example`). These take priority over a key saved in settings, and settings tells you when one is in use. The notch looks for a key in this order:

1. the process environment
2. `.env` next to `dynamic-notch.exe`, then up to three parent folders
3. `.env` in the current working directory
4. `%APPDATA%\DynamicNotch\.env`
5. the Windows Credential Manager (keys saved from settings)

## Scripting

Run the exe again while the notch is running and it hands the command to the running notch. Put it at the end of a build, a render or a backup.

```powershell
dynamic-notch notify "Build finished" "All 112 tests passed"
dynamic-notch progress "Rendering" 42          # 0-100, then "done" or "cancel"
dynamic-notch timer 25                          # start a 25 minute timer, 0 resets
dynamic-notch ask "convert 72F to C"            # ask the AI
dynamic-notch expand timer                      # open the notch on a tab
dynamic-notch settings [section]                # open settings, e.g. "settings ai"
dynamic-notch setup                             # run the setup wizard again
dynamic-notch update                            # check for a new release now
dynamic-notch toggle | expand | collapse | ai | reload | quit
```

Run `dynamic-notch --help` for the full list.

## Claude Code hook

The easiest way is **Settings → Claude Code → Install hooks** (also offered by the setup wizard). It adds the hooks below with the full path to the exe, keeps everything else in the file and writes a backup first. To set it up by hand, add `dynamic-notch claude` as a `Stop` and `Notification` hook in your Claude Code settings (`~/.claude/settings.json`). The exe needs to be on your `PATH`, or use its full path.

```json
{
  "hooks": {
    "Stop": [{ "hooks": [{ "type": "command", "command": "dynamic-notch claude" }] }],
    "Notification": [{ "hooks": [{ "type": "command", "command": "dynamic-notch claude" }] }]
  }
}
```

It stays quiet while you're looking at the terminal Claude runs in, and peeks when you're not. Clicking the peek brings that terminal to the front. Add `--always` to peek even when the terminal is focused. The hook never starts the notch, so it returns immediately when the notch isn't running.

### Codex and OpenCode

**Settings → Codex & OpenCode** sets both up the same way.

- **Codex** gets `dynamic-notch agent codex` (started through `cmd`, so it works from PowerShell too) as a `Stop` and `PermissionRequest` hook in `~/.codex/hooks.json` (or `$CODEX_HOME`), with a backup of the old file. The hooks run in the background (`"async": true`), so they can never approve, deny or slow down anything. Codex skips new hooks until you trust them: open `/hooks` in the CLI, or Settings → Hooks in the Codex app. One-shot `codex exec` runs quit before background hooks get to run, so they don't peek.
- **OpenCode** gets a small plugin, `~/.config/opencode/plugins/dynamic-notch.js` (or under `$XDG_CONFIG_HOME`). It peeks when the main session finishes, asks for permission or a question, or fails; sub-agent sessions and cancelled turns stay quiet. It works with OpenCode 2 and with OpenCode 1 from 1.18.29. When OpenCode runs as a background server there is no terminal to find, so the peek also shows while you look at it and a click can't jump back. Restart OpenCode after setting it up. If you edit the file, Dynamic Notch leaves it alone from then on.

## Performance

Dynamic Notch is written in Rust directly on the Windows compositor. Nothing is drawn unless something changes. The music visualizer is animated by the compositor; to follow the music it listens to the speakers (never the microphone) only while music plays and the notch is closed, and hands four numbers to the compositor about 60 times a second, without redrawing anything. Turn off **Follow the music** under Settings → Media and playback costs no CPU at all.

| | |
| --- | --- |
| Idle CPU | 0 ms per 10 s |
| Memory | about 25 MB private, idle |
| Download | about 1.5 MB, no runtime needed |
| Startup | 0.35 s to first frame |

<sub>Measured on an ARM64 laptop at 4K and 150% scaling, release build.</sub>

## Privacy

- No telemetry, no accounts.
- Once a day the notch asks GitHub whether a newer release exists: one anonymous request to `api.github.com`, with no identifier other than the app version in the user agent. Nothing is downloaded or installed; the peek only opens the release page. Turn it off under **Settings → Modules**, in the tray's Modules menu, or with `updates = false` under `[modules]`.
- Clipboard history is kept in memory only and cleared when you quit. Content that password managers mark as sensitive is never read.
- Data leaves your PC only when you use AI or dictation: your prompt goes to Google's Gemini API (on the free tier, Google may use prompts to improve its products), and your recording (plus the optional clean-up pass) goes to Groq, or to the dictation provider you picked (OpenAI, or your own server, in which case it stays on your network).
- API keys are never written to the config or the log. Keys added in settings are stored encrypted in the Windows Credential Manager. Testing a key sends one request to that provider and nothing else.

## Building from source

You need [Rust](https://rustup.rs) (stable) and the MSVC build tools (Visual Studio Build Tools with "Desktop development with C++").

```powershell
git clone https://github.com/eigenes/DynamicNotch.git
cd DynamicNotch
cargo build --release
.\target\release\dynamic-notch.exe
```

Debug builds keep a console window open for log output. To build for the other architecture, add its target first:

```powershell
rustup target add aarch64-pc-windows-msvc   # or x86_64-pc-windows-msvc
cargo build --release --target aarch64-pc-windows-msvc
```

Before opening a pull request, run the same checks as CI:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Project layout

```
src/
  main.rs        entry point, single instance, command-line forwarding
  app.rs         notch state machine: modes, peeks, pages, hit testing
  host.rs        Windows.UI.Composition visual tree and backdrop blur
  window.rs      Win32 window plumbing and message loop
  anim.rs        spring animations
  pacer.rs       frame pacing: draw only while something moves
  gfx/           Direct2D / DirectWrite drawing, icons, images
  modules/       one file per module
  sys/           Windows helpers: audio, clipboard, drag and drop, HTTP, speech to text
  config.rs      config.toml, defaults and hot reload
  panel/         settings window and setup wizard (own UI thread)
  setup/         key checks and the Claude Code hook installer
  claude.rs      Claude Code hook bridge
site/            the website, deployed to GitHub Pages
installer/       Inno Setup script for the release setup.exe
```

### Writing a module

A module implements the `Module` trait in [`src/modules/mod.rs`](src/modules/mod.rs) and is added to `modules::all()`. It runs on the UI thread, gets messages from its own worker threads through the `Bus`, and can contribute any of:

- a live activity in the collapsed notch
- status indicators in the header
- peeks
- a card on the home page
- its own tab

Give it a switch in `[modules]` in [`src/config.rs`](src/config.rs) so it can be turned off.

### Releasing

Add a section for the new version to [CHANGELOG.md](CHANGELOG.md), bump `version` in `Cargo.toml`, then tag and push:

```powershell
git tag v0.3.0
git push origin v0.3.0
```

The [release workflow](.github/workflows/release.yml) builds x64 and ARM64 zips plus one installer for both, writes checksums and publishes the release with the changelog section as notes.

The installer is an [Inno Setup](https://jrsoftware.org/isinfo.php) script, [`installer/dynamic-notch.iss`](installer/dynamic-notch.iss). To build it locally, build both targets, then run `iscc installer\dynamic-notch.iss`; the setup.exe lands in `dist\`.

## Troubleshooting

- **The notch doesn't appear.** It hides while a fullscreen app is in front, and with `idle_style = "hidden"` it only shows on activity. Check the tray menu: **Hide notch** may be on.
- **Ask AI or dictation says the key is missing.** Put the key in a `.env` file in one of the [places listed above](#ai-and-dictation-keys) and try again. The file is read on every request, so no restart is needed.
- **Something else.** The log is at `%APPDATA%\DynamicNotch\notch.log`. Please attach the relevant lines when you [open an issue](https://github.com/eigenes/DynamicNotch/issues/new/choose), and check them for anything private first.

## License

[MIT](LICENSE)
