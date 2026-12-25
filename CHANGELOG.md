# Changelog

All notable changes to Dynamic Notch are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.4.0] - 2026-12-25

### Added

- **Dictation providers.** Settings → Dictation has a provider picker: Groq (still the default), OpenAI (gpt-transcribe, using the same key as Ask AI's OpenAI) or any OpenAI-compatible speech server, such as a local Whisper for offline dictation (key optional). Switching resets the speech and clean-up models to that provider's defaults. Existing configs stay on Groq (or on the endpoint you had set, with the same key); in `config.toml` it is `provider` under `[voice]`.
- **Esc cancels a dictation** while it records or transcribes. Esc is only taken from other apps for that long.
- **Paste last dictation** with Ctrl+Alt+Shift+D (`paste_last` under `[hotkeys]`, or Settings → Shortcuts): types your last dictation again into the focused app.
- **The visualizer follows the music.** The bars in the closed notch now move with what you hear: bass, low mids, mids and highs. It listens to the speakers, never the microphone, and only while music plays and the notch is closed. Quiet tracks are evened out so the bars still move. Turn it off with **Follow the music** in Settings → Media (`follow_audio` under `[media]`) to get the old animation back.
- **Codex and OpenCode peeks.** Settings → Codex & OpenCode sets up peeks for when Codex or OpenCode finishes, needs your approval or stops with an error, like the Claude Code ones. Codex gets two background hooks in `~/.codex/hooks.json` (trust them in `/hooks`); OpenCode (2.x, or 1.x from 1.18.29) gets a small plugin file. Click a peek to jump back to the terminal.
- **Smarter clean-up.** The clean-up pass now applies spoken self-corrections ("at 3, actually no, 4" becomes 4), turns spoken punctuation ("comma", "new line", "new paragraph") into the real thing, and formats dictated lists one item per line.

### Changed

- **Settings is easier to find.** The open notch has a gear in its top-right corner, a left-click on the tray icon opens Settings (it used to open the notch; right-click still shows the menu), and starting Dynamic Notch again while it runs, from the Start menu or a shortcut, opens Settings instead of the notch.

### Fixed

- **Dictation clean-up works again.** Groq shut down both clean-up models on 2026-08-16, so dictations were pasted as heard, fillers included. The default is now `openai/gpt-oss-20b`; configs that still name `llama-3.1-8b-instant` or `llama-3.3-70b-versatile` use its replacement automatically.
- Error messages from a dictation provider never show or log any part of your API key.

## [0.3.0] - 2026-12-01

### Added

- **Setup wizard.** On first start, a short guide walks through modules and look, Ask AI, dictation (with a microphone test), shortcuts and the Claude Code hook. Every step can be skipped. Existing users who have no AI or dictation key see a shorter version once after updating; "Not now" means it never asks again. Run it again from the tray or with `dynamic-notch setup`.
- **Settings window.** Nearly every option in `config.toml` now has a control, grouped into sections: General, Appearance, Layout, Modules, Shortcuts, Ask AI, Dictation and one per module. Changes apply right away. Open it from the tray (**Settings…**), by right-clicking the notch, or with `dynamic-notch settings [section]`.
- **API keys in the Windows Credential Manager.** Keys added in setup or settings are checked live with the provider, then stored encrypted per user. The environment and `.env` files still work and take priority, and settings shows where the active key comes from.
- **More Ask AI providers.** Gemini, OpenRouter, Anthropic, OpenAI, or any OpenAI-compatible endpoint (Ollama, LM Studio). A key check fills the model list.
- **Layout manager.** Reorder the notch's tabs or hide them (hidden tabs still open from their shortcut and peeks), choose the large home card (Media or Clock) and which tiles show on Home.
- **Shortcut recorder.** Click a shortcut in settings and press the new keys; duplicates are flagged.
- **One-click Claude Code hook.** Installs or removes the Stop and Notification hooks in `~/.claude/settings.json`, keeping everything else and writing a backup first.
- **Update check**: once a day the notch asks GitHub whether a newer release is out and peeks once per new version; click the peek to open the release page. The tray menu gets **Check for updates** (or **Update to …** when one is out), and `dynamic-notch update` checks from the command line. Nothing is downloaded automatically. Turn it off under **Settings → Modules** or with `updates = false` under `[modules]`; **Settings → About** can check right away.
- **Uninstalling asks about saved API keys.** Answer yes to also remove the keys Dynamic Notch saved in the Windows Credential Manager. A silent uninstall keeps them.

### Fixed

- **Hide during fullscreen** now also works when the fullscreen video or game is on the notch's screen but you're working on another monitor.

## [0.2.0] - 2026-11-27

### Added

- **Installer**: each release now has a `windows-setup.exe` next to the zips. One file for x64 and ARM64, per-user (no admin), with a Start menu entry and an uninstaller. Running a newer one closes the notch, updates it in place and starts it again. The zips stay for portable use.
- **App icon**: `dynamic-notch.exe`, the installer, the shortcuts and the Apps & features entry now have their own icon.

### Changed

- **Ask AI** now uses the Gemini API (Google AI Studio, free tier works) by default instead of OpenRouter. Put `GEMINI_API_KEY` in your `.env`; the default model is `gemini-3.5-flash-lite`.
- **OpenRouter still works.** If your config points at OpenRouter and `OPENROUTER_API_KEY` is set, nothing changes. Only an OpenRouter config without that key is moved to the Gemini endpoint and model on start.

### Fixed

- **Start with Windows** now follows the exe when it moves, for example from an unzipped copy to the installed one, instead of launching the old copy.
- **The panel no longer gets stuck open** when Windows drops a mouse-leave, focus-loss or drag-leave notification. While something holds the panel open, the notch now re-checks hover, keyboard focus and drag state and closes as expected.

## [0.1.0] - 2026-10-08

The first public release.

### Notch

- A MacBook-style notch at the top of the screen that rests, shows live activities, peeks on events and opens into a frosted-glass panel.
- Spring animations, hover lean, fast collapse when the mouse leaves.
- Hides automatically for fullscreen games, videos and presentations.
- Idle styles: always-visible notch, slim pill, or hidden until something happens.
- Primary monitor, a fixed monitor, or follow the active window.
- Per-monitor DPI aware; renders with Direct2D on a composition swap chain and draws nothing while idle.

### Modules

- **Media**: artwork, title and controls for anything using the Windows media controls, with a compositor-driven visualizer tinted from the album art.
- **Timer**: timers and a stopwatch with a countdown ring in the notch and a chime when done.
- **Downloads**: browser downloads with size and speed, and a peek when they finish.
- **Clipboard**: in-memory history of text, links, files and images; content flagged by password managers is skipped.
- **Shelf**: drop files on the notch to park them, drag them out later.
- **Dictation**: hold or tap `Ctrl+Alt+D`, speak, and the text is pasted into the app you were using (Whisper on Groq, with an optional clean-up pass).
- **Ask AI**: a quick prompt on `Ctrl+Alt+Space` with streamed answers and follow-ups, through any OpenRouter model.
- **Mic and camera**: an indicator and a peek naming the app whenever the microphone or camera is in use.
- **Ports**: local dev servers as they start listening, each with an Open button.
- **Lock keys**: peeks for Caps Lock, Num Lock and Scroll Lock.
- **Battery**: level and charging state, with peeks for plugged in, unplugged, low and full.
- **Volume and brightness**: the notch replaces the Windows volume flyout; brightness changes on the built-in display peek too.
- **Bluetooth**: connect and disconnect peeks with the device's battery level, and a low-battery warning.
- **System stats**: CPU, RAM and GPU load on the home page, sampled only while the notch is open.

### Integrations

- Command-line API: `notify`, `progress`, `timer`, `ask`, `toggle`, `expand`, `collapse`, `ai`, `reload` and `quit` are forwarded to the running notch.
- Claude Code hook bridge: `dynamic-notch claude` peeks when Claude finishes or needs you and brings its terminal back on click.
- Tray icon with modules, monitor, display options and autostart.
- `%APPDATA%\DynamicNotch\config.toml` with hot reload; API keys are read only from the environment or a git-ignored `.env`.

[Unreleased]: https://github.com/eigenes/DynamicNotch/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/eigenes/DynamicNotch/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/eigenes/DynamicNotch/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/eigenes/DynamicNotch/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/eigenes/DynamicNotch/releases/tag/v0.1.0
