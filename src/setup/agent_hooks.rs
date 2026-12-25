//! Install peeks for Codex and OpenCode, next to the Claude Code hooks in
//! `claude_hook.rs`.
//!
//! * Codex: `Stop` and `PermissionRequest` command hooks in
//!   `$CODEX_HOME/hooks.json` (default `~/.codex/hooks.json`), running
//!   `dynamic-notch agent codex`. They are registered with `"async": true`:
//!   Codex runs them in the background, so they can never approve, deny or
//!   hold up anything. Codex skips a new hook until the user trusts it
//!   (`/hooks` in the CLI, Settings → Hooks in the app).
//! * OpenCode: a small plugin, `plugins/dynamic-notch.js` in OpenCode's
//!   config folder (`$XDG_CONFIG_HOME/opencode`, default `~/.config/opencode`).
//!   It starts `dynamic-notch agent opencode <event>` and never waits for it.
//!   One file serves both plugin APIs: OpenCode 2 calls `setup`, OpenCode 1
//!   (from 1.18.29, the first to take an object) calls `server`.
//!
//! The same rules as for Claude Code: only our own entries are added or
//! removed, a backup is written before a JSON file changes, new files go
//! through a temporary file. The plugin carries a checksum of its own text,
//! so a copy the user edited is never overwritten or deleted.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::claude_hook::{
    add_hooks_with, backup, has_hook_with, parse, remove_hooks_with, runs_us_with, to_text, write_atomic,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    Codex,
    OpenCode,
}

impl Agent {
    pub const ALL: [Agent; 2] = [Agent::Codex, Agent::OpenCode];

    pub fn id(self) -> &'static str {
        match self {
            Agent::Codex => "codex",
            Agent::OpenCode => "opencode",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Agent::Codex => "Codex",
            Agent::OpenCode => "OpenCode",
        }
    }

    /// The file we add to (whether or not it exists yet).
    pub fn file(self) -> Option<PathBuf> {
        match self {
            Agent::Codex => codex_home().map(|d| d.join("hooks.json")),
            Agent::OpenCode => opencode_dir().map(|d| d.join("plugins").join(PLUGIN_FILE)),
        }
    }

    pub fn status(self) -> AgentStatus {
        let Some(path) = self.file() else { return AgentStatus::NotFound };
        match self {
            Agent::Codex => codex_status_at(&path),
            Agent::OpenCode => plugin_status_at(&path, &plugin_text(&exe_path())),
        }
    }

    /// Set up (or bring up to date). Returns a note for the user.
    pub fn install(self) -> Result<String, String> {
        let path = self.file().ok_or("Cannot find your user folder.")?;
        match self {
            Agent::Codex => {
                let backup = codex_install_at(&path, &codex_command(&exe_path()))?;
                let mut note = "Added. Open /hooks in Codex (Settings → Hooks in the app) and trust the two Dynamic Notch hooks; Codex skips new hooks until you do.".to_string();
                if let Some(b) = backup {
                    note.push_str(&format!(" Your previous hooks.json is saved as {}.", b.display()));
                }
                Ok(note)
            }
            Agent::OpenCode => {
                plugin_install_at(&path, &plugin_text(&exe_path()))?;
                Ok("Added. Restart OpenCode so it loads the plugin.".into())
            }
        }
    }

    pub fn uninstall(self) -> Result<(), String> {
        let Some(path) = self.file() else { return Ok(()) };
        match self {
            Agent::Codex => codex_uninstall_at(&path),
            Agent::OpenCode => plugin_uninstall_at(&path),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AgentStatus {
    /// The agent's config folder does not exist: probably not installed.
    NotFound,
    NotInstalled,
    /// Some of our hooks are missing, or the plugin points at an older copy
    /// of dynamic-notch.exe.
    NeedsUpdate,
    Installed,
    /// A plugin file with our name that the user changed: left alone.
    Modified,
    Error(String),
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn codex_home() -> Option<PathBuf> {
    env_dir("CODEX_HOME").or_else(|| home().map(|h| h.join(".codex")))
}

/// OpenCode uses xdg-basedir: `$XDG_CONFIG_HOME`, else `~/.config`, on every OS.
fn opencode_dir() -> Option<PathBuf> {
    env_dir("XDG_CONFIG_HOME").or_else(|| home().map(|h| h.join(".config"))).map(|d| d.join("opencode"))
}

fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("dynamic-notch.exe"))
}

/// Codex on Windows runs hooks in the session's shell, usually PowerShell,
/// where a line starting with a quoted path is a syntax error; `&` in front
/// would break cmd.exe. This line works in both. `call` keeps cmd from
/// stripping the quotes when the path contains `&` or parentheses.
fn codex_command(exe: &Path) -> String {
    format!("cmd /d /c call \"{}\" agent codex", exe.display())
}

// --- Codex ------------------------------------------------------------------

const CODEX_EVENTS: [&str; 2] = ["Stop", "PermissionRequest"];

fn is_codex_hook(h: &Value) -> bool {
    ["command", "commandWindows"]
        .iter()
        .any(|k| h.get(*k).and_then(Value::as_str).is_some_and(|c| runs_us_with(c, &["agent", "codex"])))
}

fn codex_handler(command: &str) -> Value {
    // async: runs in the background, so it can never block, approve or deny
    json!({ "type": "command", "command": command, "timeout": 10, "async": true })
}

fn codex_status_of(v: &Value) -> AgentStatus {
    match CODEX_EVENTS.iter().filter(|e| has_hook_with(v, e, is_codex_hook)).count() {
        0 => AgentStatus::NotInstalled,
        n if n == CODEX_EVENTS.len() => AgentStatus::Installed,
        _ => AgentStatus::NeedsUpdate,
    }
}

fn codex_status_at(path: &Path) -> AgentStatus {
    if !path.parent().is_some_and(Path::is_dir) {
        return AgentStatus::NotFound;
    }
    if !path.exists() {
        return AgentStatus::NotInstalled;
    }
    match std::fs::read_to_string(path).map_err(|e| format!("Cannot read hooks.json: {e}")).and_then(|t| parse(&t)) {
        Ok(v) => codex_status_of(&v),
        Err(e) => AgentStatus::Error(e),
    }
}

/// Returns the backup written first, if hooks.json existed and changed.
fn codex_install_at(path: &Path, command: &str) -> Result<Option<PathBuf>, String> {
    if !path.parent().is_some_and(Path::is_dir) {
        return Err("Codex's settings folder (~/.codex) was not found. Is Codex installed?".into());
    }
    let original = if path.exists() {
        Some(std::fs::read_to_string(path).map_err(|e| format!("Cannot read hooks.json: {e}"))?)
    } else {
        None
    };
    let mut v = parse(original.as_deref().unwrap_or(""))?;
    if !add_hooks_with(&mut v, &CODEX_EVENTS, &codex_handler(command), is_codex_hook)? {
        return Ok(None);
    }
    let b = match &original {
        Some(o) => Some(backup(path, o)?),
        None => None,
    };
    write_atomic(path, &to_text(&v))?;
    Ok(b)
}

fn codex_uninstall_at(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let original = std::fs::read_to_string(path).map_err(|e| format!("Cannot read hooks.json: {e}"))?;
    let mut v = parse(&original)?;
    if remove_hooks_with(&mut v, &CODEX_EVENTS, is_codex_hook) {
        backup(path, &original)?;
        write_atomic(path, &to_text(&v))?;
    }
    Ok(())
}

// --- OpenCode -----------------------------------------------------------------

const PLUGIN_FILE: &str = "dynamic-notch.js";
const CHECKSUM_PREFIX: &str = "// dynamic-notch-checksum: ";

/// The plugin for `exe`. The first line is a checksum of everything after it.
fn plugin_text(exe: &Path) -> String {
    let exe_js = serde_json::to_string(&exe.display().to_string()).unwrap_or_else(|_| "\"dynamic-notch.exe\"".into());
    let body = PLUGIN_TEMPLATE.replace("__EXE__", &exe_js);
    format!("{CHECKSUM_PREFIX}{:016x}\n{body}", fnv(&body))
}

/// The plugin body with a checksum line that matches it, i.e. a file we
/// wrote and nobody changed since.
fn unmodified_body(text: &str) -> Option<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (first, body) = text.split_once('\n')?;
    let sum = first.trim_end_matches('\r').strip_prefix(CHECKSUM_PREFIX)?;
    (u64::from_str_radix(sum.trim(), 16).ok()? == fnv(body)).then_some(body)
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn plugin_status_at(path: &Path, wanted: &str) -> AgentStatus {
    // OpenCode creates its config folder on first run
    if !path.parent().and_then(Path::parent).is_some_and(Path::is_dir) {
        return AgentStatus::NotFound;
    }
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => AgentStatus::NotInstalled,
        Err(e) => AgentStatus::Error(format!("Cannot read {PLUGIN_FILE}: {e}")),
        Ok(t) if t == wanted => AgentStatus::Installed,
        Ok(t) if unmodified_body(&t).is_some() => AgentStatus::NeedsUpdate,
        Ok(_) => AgentStatus::Modified,
    }
}

fn plugin_install_at(path: &Path, wanted: &str) -> Result<(), String> {
    match plugin_status_at(path, wanted) {
        AgentStatus::NotFound => {
            Err("OpenCode's settings folder (~/.config/opencode) was not found. Is OpenCode installed?".into())
        }
        AgentStatus::Installed => Ok(()),
        AgentStatus::Modified => Err(format!(
            "{} was changed by hand, so it was left alone. Delete it to let Dynamic Notch write a fresh copy.",
            path.display()
        )),
        AgentStatus::Error(e) => Err(e),
        AgentStatus::NotInstalled | AgentStatus::NeedsUpdate => {
            let dir = path.parent().ok_or("Bad plugin path.")?;
            std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
            write_atomic(path, wanted)
        }
    }
}

fn plugin_uninstall_at(path: &Path) -> Result<(), String> {
    match std::fs::read_to_string(path) {
        Err(_) => Ok(()),
        Ok(t) if unmodified_body(&t).is_some() => {
            std::fs::remove_file(path).map_err(|e| format!("Cannot remove {}: {e}", path.display()))
        }
        Ok(_) => Err(format!("{} was changed by hand, so it was left in place.", path.display())),
    }
}

const PLUGIN_TEMPLATE: &str = r#"// Dynamic Notch: a peek in the notch when OpenCode finishes or needs you.
// Written by Dynamic Notch (Settings -> Codex & OpenCode), which also removes it.
// If you edit this file, Dynamic Notch leaves it alone from then on.
import { spawn } from "node:child_process"

const EXE = __EXE__

const send = (cwd, event, message) => {
  try {
    const args = ["agent", "opencode", event]
    if (message) args.push(String(message).slice(0, 300))
    spawn(EXE, args, { cwd, stdio: "ignore", windowsHide: true }).on("error", () => {}).unref()
  } catch {}
}

const EVENTS_V2 = [
  "session.execution.started",
  "session.execution.succeeded",
  "session.execution.failed",
  "session.execution.interrupted",
  "permission.asked",
  "form.created",
]

export default {
  id: "dynamic-notch",

  // OpenCode 2
  setup(ctx) {
    const controller = new AbortController()
    const here = ctx.location?.directory
    const children = new Map() // running sub-agent session -> its parent
    const handle = async (type, data) => {
      const id = data.sessionID ?? data.form?.sessionID
      let session
      try {
        session = await ctx.session.get({ sessionID: id })
      } catch {}
      // every open project loads this plugin and sees the events of all of them
      const cwd = session?.location?.directory ?? here
      if (cwd !== here) return
      const child = session?.parentID
      switch (type) {
        case "session.execution.started":
          if (child) children.set(id, child)
          break
        case "session.execution.succeeded":
          children.delete(id)
          // a running sub-agent wakes its parent again: not finished yet
          if (!child && ![...children.values()].includes(id)) send(cwd, "stop")
          break
        case "session.execution.failed":
          children.delete(id)
          if (!child) send(cwd, "error", data.error?.message)
          break
        case "session.execution.interrupted":
          children.delete(id)
          break
        case "permission.asked":
          send(cwd, "attention", data.message ?? data.action)
          break
        case "form.created":
          send(cwd, "attention", data.form?.title)
          break
      }
    }
    void (async () => {
      try {
        for await (const event of ctx.event.subscribe({ types: EVENTS_V2, signal: controller.signal })) {
          await handle(event.type, event.data ?? {})
        }
      } catch {}
    })()
    return () => controller.abort()
  },

  // OpenCode 1
  async server({ client, directory }) {
    // sub-agent sessions finish all the time; only the main session matters
    const isChild = async (id) => {
      if (!id) return false
      try {
        const r = await client.session.get({ path: { id } })
        return Boolean(r?.data?.parentID)
      } catch {
        return false
      }
    }
    // a failed or cancelled turn also ends with session.idle: not "finished"
    const failed = new Set()
    return {
      event: async ({ event }) => {
        const p = event?.properties ?? {}
        switch (event?.type) {
          case "session.status":
            if (p.status?.type === "busy") failed.delete(p.sessionID)
            break
          case "session.idle":
            if (!failed.has(p.sessionID) && !(await isChild(p.sessionID))) send(directory, "stop")
            break
          case "permission.updated":
          case "permission.asked":
            send(directory, "attention", p.title ?? p.permission)
            break
          case "question.asked":
            send(directory, "attention")
            break
          case "session.error":
            if (p.sessionID) failed.add(p.sessionID)
            if (p.error?.name !== "MessageAbortedError" && !(await isChild(p.sessionID))) {
              send(directory, "error", p.error?.data?.message)
            }
            break
        }
      },
    }
  },
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\me\AppData\Local\Programs\Dynamic Notch\dynamic-notch.exe";

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dn-agent-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn codex_commands() {
        let cmd = codex_command(Path::new(EXE));
        assert!(!cmd.starts_with('"'), "PowerShell would not run it");
        assert!(runs_us_with(&cmd, &["agent", "codex"]));
        assert!(is_codex_hook(&codex_handler(&cmd)));
        assert!(!is_codex_hook(&json!({ "command": "dynamic-notch agent opencode" })));
        assert!(!is_codex_hook(&json!({ "command": "dynamic-notch claude" })));
        assert!(is_codex_hook(&json!({ "commandWindows": "dynamic-notch.exe agent codex" })));
    }

    #[test]
    fn codex_file_round_trip() {
        let dir = temp("codex");
        let path = dir.join("hooks.json");
        let cmd = codex_command(Path::new(EXE));
        assert_eq!(codex_status_at(&path), AgentStatus::NotFound);
        assert!(codex_install_at(&path, &cmd).is_err());

        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(codex_status_at(&path), AgentStatus::NotInstalled);
        assert_eq!(codex_install_at(&path, &cmd).unwrap(), None, "new file, no backup");
        assert_eq!(codex_status_at(&path), AgentStatus::Installed);
        let v = parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["async"], true);
        assert_eq!(v["hooks"]["PermissionRequest"][0]["hooks"][0]["command"], cmd.as_str());

        // someone else's hooks survive install and uninstall
        let other = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"say done"}]}]},"x":1}"#;
        std::fs::write(&path, other).unwrap();
        assert_eq!(codex_status_at(&path), AgentStatus::NotInstalled);
        let b = codex_install_at(&path, &cmd).unwrap().expect("backup");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), other);
        assert_eq!(b.file_name().unwrap(), "hooks.json.bak-dynamic-notch");
        assert_eq!(codex_install_at(&path, &cmd).unwrap(), None, "idempotent");
        codex_uninstall_at(&path).unwrap();
        let v = parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v, parse(other).unwrap());

        std::fs::write(&path, "{ nope").unwrap();
        assert!(matches!(codex_status_at(&path), AgentStatus::Error(_)));
        assert!(codex_install_at(&path, &cmd).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ nope");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plugin_text_and_checksum() {
        let t = plugin_text(Path::new(EXE));
        assert!(
            t.contains(r#"const EXE = "C:\\Users\\me\\AppData\\Local\\Programs\\Dynamic Notch\\dynamic-notch.exe""#)
        );
        assert!(unmodified_body(&t).is_some());
        // one default export with both entry points; OpenCode 1 would run a
        // second export as another plugin, OpenCode 2 loads nothing else
        assert_eq!(t.matches("\nexport ").count(), 1);
        for part in ["\nexport default {", "\n  id: ", "\n  setup(ctx) {", "\n  async server({"] {
            assert!(t.contains(part), "{part}");
        }
        assert!(unmodified_body(&t.replace("\"stop\"", "\"x\"")).is_none());
        assert!(unmodified_body(&t.replace('\n', "\r\n")).is_none(), "line endings changed = edited");
        assert!(unmodified_body("export const X = 1\n").is_none());
    }

    #[test]
    fn plugin_file_round_trip() {
        let dir = temp("opencode");
        let path = dir.join("plugins").join(PLUGIN_FILE);
        let wanted = plugin_text(Path::new(EXE));
        assert_eq!(plugin_status_at(&path, &wanted), AgentStatus::NotFound);
        assert!(plugin_install_at(&path, &wanted).is_err());

        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(plugin_status_at(&path, &wanted), AgentStatus::NotInstalled);
        plugin_install_at(&path, &wanted).unwrap();
        assert_eq!(plugin_status_at(&path, &wanted), AgentStatus::Installed);

        // dynamic-notch.exe moved: ours, but out of date → replaced
        let moved = plugin_text(Path::new(r"D:\Apps\dynamic-notch.exe"));
        assert_eq!(plugin_status_at(&path, &moved), AgentStatus::NeedsUpdate);
        plugin_install_at(&path, &moved).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), moved);

        // edited by hand → never overwritten or removed
        let edited = moved.replace("\"stop\"", "\"done\"");
        assert_ne!(edited, moved);
        std::fs::write(&path, &edited).unwrap();
        assert_eq!(plugin_status_at(&path, &wanted), AgentStatus::Modified);
        assert!(plugin_install_at(&path, &wanted).is_err());
        assert!(plugin_uninstall_at(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);

        std::fs::write(&path, &wanted).unwrap();
        plugin_uninstall_at(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(plugin_status_at(&path, &wanted), AgentStatus::NotInstalled);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
