//! Install the `dynamic-notch claude` Stop/Notification hooks into
//! `~/.claude/settings.json`.
//!
//! Only our own hook groups are added or removed; every other key and hook
//! is kept, in its original order (serde_json's `preserve_order`). Before
//! settings.json is changed, a copy is saved as
//! `settings.json.bak-dynamic-notch` (replacing an older copy), and the new
//! file is written to a temporary file first and then renamed into place.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum HookStatus {
    /// `~/.claude` does not exist: Claude Code is probably not installed.
    NoClaude,
    NotInstalled,
    /// Only one of Stop / Notification is set up.
    Partial,
    Installed,
    /// settings.json exists but could not be read or parsed.
    Error(String),
}

/// The Claude Code events we hook.
const EVENTS: [&str; 2] = ["Stop", "Notification"];
#[cfg(test)]
const TEMP_NAME: &str = "settings.json.tmp-dynamic-notch";

fn claude_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude"))
}

/// `%USERPROFILE%\.claude\settings.json` (whether or not it exists).
pub fn settings_path() -> Option<PathBuf> {
    claude_dir().map(|d| d.join("settings.json"))
}

pub fn status() -> HookStatus {
    let Some(path) = settings_path() else { return HookStatus::NoClaude };
    status_at(&path)
}

/// Add the hooks (keeping every existing hook and setting). Returns the
/// backup file written first, if settings.json existed. Returns `Ok(None)`
/// without writing anything when the hooks are already installed.
pub fn install() -> Result<Option<PathBuf>, String> {
    let path = settings_path().ok_or("Cannot find your user folder.")?;
    let exe = std::env::current_exe().map_err(|e| format!("Cannot find dynamic-notch.exe: {e}"))?;
    install_at(&path, &hook_command(&exe))
}

/// Remove our hooks again, leaving everything else as it was.
pub fn uninstall() -> Result<(), String> {
    let Some(path) = settings_path() else { return Ok(()) };
    uninstall_at(&path)
}

// --- file level (take the path, so tests can use a temp folder) ------------

fn status_at(path: &Path) -> HookStatus {
    if !path.parent().is_some_and(Path::is_dir) {
        return HookStatus::NoClaude;
    }
    if !path.exists() {
        return HookStatus::NotInstalled;
    }
    match std::fs::read_to_string(path).map_err(|e| format!("Cannot read settings.json: {e}")).and_then(|t| parse(&t)) {
        Ok(v) => status_of(&v),
        Err(e) => HookStatus::Error(e),
    }
}

fn install_at(path: &Path, command: &str) -> Result<Option<PathBuf>, String> {
    if !path.parent().is_some_and(Path::is_dir) {
        return Err("Claude Code's settings folder (~/.claude) was not found. Is Claude Code installed?".into());
    }
    if !path.exists() {
        let mut v = Value::Object(Map::new());
        add_hooks(&mut v, command)?;
        write_atomic(path, &to_text(&v))?;
        return Ok(None);
    }
    let original = std::fs::read_to_string(path).map_err(|e| format!("Cannot read settings.json: {e}"))?;
    let mut v = parse(&original)?;
    if !add_hooks(&mut v, command)? {
        return Ok(None);
    }
    let backup = backup(path, &original)?;
    write_atomic(path, &to_text(&v))?;
    Ok(Some(backup))
}

fn uninstall_at(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let original = std::fs::read_to_string(path).map_err(|e| format!("Cannot read settings.json: {e}"))?;
    let mut v = parse(&original)?;
    if remove_hooks(&mut v) {
        backup(path, &original)?;
        write_atomic(path, &to_text(&v))?;
    }
    Ok(())
}

/// `<file>.bak-dynamic-notch` next to `path`, replacing an older copy.
pub(crate) fn backup(path: &Path, original: &str) -> Result<PathBuf, String> {
    let b = path.with_file_name(format!("{}.bak-dynamic-notch", file_name(path)));
    std::fs::write(&b, original).map_err(|e| format!("Cannot write the backup {}: {e}", b.display()))?;
    Ok(b)
}

/// Write to `<file>.tmp-dynamic-notch`, then rename over `path`. A symlink
/// (settings kept in a dotfiles folder) stays one: its target is replaced.
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = real.as_path();
    let tmp = path.with_file_name(format!("{}.tmp-dynamic-notch", file_name(path)));
    let res = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, path));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Cannot write {}: {e}", file_name(path)));
    }
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

// --- pure helpers -----------------------------------------------------------

/// The hook command for `exe`, quoted because the path may contain spaces.
fn hook_command(exe: &Path) -> String {
    format!("\"{}\" claude", exe.display())
}

/// settings.json text → JSON (a BOM and an empty file are fine).
pub(crate) fn parse(text: &str) -> Result<Value, String> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    if t.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    serde_json::from_str(t)
        .map_err(|e| format!("The file is not valid JSON (line {}, column {})", e.line(), e.column()))
}

/// Pretty-printed with 2-space indentation, ending in a newline.
pub(crate) fn to_text(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default() + "\n"
}

/// Split a command line into words, honouring double and single quotes.
pub(crate) fn words(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in cmd.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                started = false;
            }
            (None, c) => cur.push(c),
        }
    }
    if started || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Does `cmd` run `dynamic-notch[.exe] claude` (any path, quoted or not,
/// optional flags such as `--always`)?
fn is_our_command(cmd: &str) -> bool {
    runs_us_with(cmd, &["claude"])
}

/// Does `cmd` run `dynamic-notch[.exe]` (any path, quoted or not) followed
/// directly by the words `verb`?
pub(crate) fn runs_us_with(cmd: &str, verb: &[&str]) -> bool {
    let w = words(cmd);
    w.iter().enumerate().any(|(i, word)| {
        let base = word.rsplit(['\\', '/']).next().unwrap_or(word).to_ascii_lowercase();
        (base == "dynamic-notch" || base == "dynamic-notch.exe")
            && verb.iter().enumerate().all(|(k, v)| w.get(i + 1 + k).is_some_and(|next| next.eq_ignore_ascii_case(v)))
    })
}

fn is_our_hook(h: &Value) -> bool {
    h.get("command").and_then(Value::as_str).is_some_and(is_our_command)
}

/// Is a hook matching `is_ours` registered for `event`?
pub(crate) fn has_hook_with(settings: &Value, event: &str, is_ours: fn(&Value) -> bool) -> bool {
    let Some(groups) = settings.pointer(&format!("/hooks/{event}")).and_then(Value::as_array) else { return false };
    groups.iter().any(|g| g.get("hooks").and_then(Value::as_array).is_some_and(|hs| hs.iter().any(is_ours)))
}

fn has_hook(settings: &Value, event: &str) -> bool {
    has_hook_with(settings, event, is_our_hook)
}

fn status_of(settings: &Value) -> HookStatus {
    match EVENTS.iter().filter(|e| has_hook(settings, e)).count() {
        0 => HookStatus::NotInstalled,
        n if n == EVENTS.len() => HookStatus::Installed,
        _ => HookStatus::Partial,
    }
}

/// Append a hook group running `command` to every event that lacks ours.
/// Returns whether anything changed.
fn add_hooks(settings: &mut Value, command: &str) -> Result<bool, String> {
    add_hooks_with(settings, &EVENTS, &json!({ "type": "command", "command": command }), is_our_hook)
}

/// Append a group holding `handler` to every event in `events` that has no
/// hook matching `is_ours` yet. Returns whether anything changed; on error
/// nothing is changed.
pub(crate) fn add_hooks_with(
    settings: &mut Value,
    events: &[&str],
    handler: &Value,
    is_ours: fn(&Value) -> bool,
) -> Result<bool, String> {
    let missing: Vec<&str> = events.iter().copied().filter(|e| !has_hook_with(settings, e, is_ours)).collect();
    if missing.is_empty() {
        return Ok(false);
    }
    let root = settings.as_object_mut().ok_or("The file does not contain a JSON object.")?;
    let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    let hooks = hooks.as_object_mut().ok_or("\"hooks\" in the file is not an object.")?;
    for event in &missing {
        if hooks.get(*event).is_some_and(|v| !v.is_array()) {
            return Err(format!("\"hooks.{event}\" in the file is not a list."));
        }
    }
    for event in missing {
        let list = hooks.entry(event).or_insert_with(|| Value::Array(Vec::new()));
        if let Some(list) = list.as_array_mut() {
            list.push(json!({ "hooks": [handler.clone()] }));
        }
    }
    Ok(true)
}

/// Remove our hooks, plus the groups, event lists and `hooks` object that
/// only became empty because of that. Returns whether anything changed.
fn remove_hooks(settings: &mut Value) -> bool {
    remove_hooks_with(settings, &EVENTS, is_our_hook)
}

/// `remove_hooks` for any set of events and any notion of "ours".
pub(crate) fn remove_hooks_with(settings: &mut Value, events: &[&str], is_ours: fn(&Value) -> bool) -> bool {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return false };
    let mut changed = false;
    for &event in events {
        let Some(groups) = hooks.get_mut(event).and_then(Value::as_array_mut) else { continue };
        let before = groups.len();
        let mut removed_here = false;
        groups.retain_mut(|g| {
            let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let n = hs.len();
            hs.retain(|h| !is_ours(h));
            if hs.len() == n {
                return true;
            }
            removed_here = true;
            !hs.is_empty()
        });
        if removed_here {
            changed = true;
            if groups.is_empty() && before > 0 {
                hooks.shift_remove(event);
            }
        }
    }
    if changed && hooks.is_empty() {
        if let Some(root) = settings.as_object_mut() {
            root.shift_remove("hooks");
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMD: &str = r#""C:\Users\me\AppData\Local\Programs\Dynamic Notch\dynamic-notch.exe" claude"#;

    #[test]
    fn command_is_quoted() {
        let exe = Path::new(r"C:\Users\me\AppData\Local\Programs\Dynamic Notch\dynamic-notch.exe");
        assert_eq!(hook_command(exe), CMD);
        assert!(is_our_command(&hook_command(exe)));
        assert_eq!(words(CMD)[0], r"C:\Users\me\AppData\Local\Programs\Dynamic Notch\dynamic-notch.exe");
    }

    #[test]
    fn detects_our_command() {
        for c in [
            "dynamic-notch claude",
            "dynamic-notch.exe claude --always",
            "dynamic-notch --always claude",
            CMD,
            r"C:\Tools\dynamic-notch.exe claude",
            "'C:/Program Files/Dynamic Notch/Dynamic-Notch.EXE' claude stop",
            r#"& "C:\x y\dynamic-notch.exe" claude"#,
        ] {
            let expect = !c.contains("--always claude");
            assert_eq!(is_our_command(c), expect, "{c}");
        }
        for c in ["dynamic-notch expand ai", "echo dynamic-notch claude-code", "my-dynamic-notch claude", "", "claude"]
        {
            assert!(!is_our_command(c), "{c}");
        }
    }

    fn other_settings() -> Value {
        parse(
            r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "lint.sh" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }]
  },
  "env": { "A": "1" },
  "zeta": true,
  "alpha": false
}"#,
        )
        .unwrap()
    }

    #[test]
    fn install_keeps_everything_else_in_order() {
        let mut v = other_settings();
        assert_eq!(status_of(&v), HookStatus::NotInstalled);
        assert!(add_hooks(&mut v, CMD).unwrap());
        assert_eq!(status_of(&v), HookStatus::Installed);
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "hooks", "env", "zeta", "alpha"]);
        let hook_keys: Vec<&String> = v["hooks"].as_object().unwrap().keys().collect();
        assert_eq!(hook_keys, ["PreToolUse", "Stop", "Notification"]);
        let stop = v["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2);
        assert_eq!(stop[0]["hooks"][0]["command"], "say done");
        assert_eq!(stop[1], json!({ "hooks": [{ "type": "command", "command": CMD }] }));
        assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "Bash");

        // idempotent
        let snapshot = v.clone();
        assert!(!add_hooks(&mut v, CMD).unwrap());
        assert_eq!(v, snapshot);

        // pretty-printed with 2 spaces, keys in order
        let text = to_text(&v);
        assert!(text.starts_with("{\n  \"model\": \"opus\",\n  \"hooks\": {\n    \"PreToolUse\""), "{text}");
        assert!(text.ends_with("}\n"));
    }

    #[test]
    fn partial_install_completed() {
        let mut v =
            parse(r#"{"hooks":{"Notification":[{"hooks":[{"type":"command","command":"dynamic-notch claude"}]}]}}"#)
                .unwrap();
        assert_eq!(status_of(&v), HookStatus::Partial);
        assert!(add_hooks(&mut v, CMD).unwrap());
        assert_eq!(v["hooks"]["Notification"].as_array().unwrap().len(), 1, "existing one kept, not duplicated");
        assert_eq!(v["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert_eq!(status_of(&v), HookStatus::Installed);
    }

    #[test]
    fn empty_settings_and_bad_shapes() {
        let mut v = parse("\u{feff}  \n").unwrap();
        assert!(add_hooks(&mut v, CMD).unwrap());
        assert_eq!(status_of(&v), HookStatus::Installed);

        assert!(parse("{ not json").is_err());
        assert!(add_hooks(&mut json!([1]), CMD).is_err());
        assert!(add_hooks(&mut json!({ "hooks": [] }), CMD).is_err());
        let mut bad = json!({ "hooks": { "Stop": {} } });
        assert!(add_hooks(&mut bad, CMD).is_err());
        assert_eq!(bad, json!({ "hooks": { "Stop": {} } }), "left untouched on error");
    }

    #[test]
    fn uninstall_removes_only_ours() {
        let mut v = other_settings();
        add_hooks(&mut v, CMD).unwrap();
        // a group mixing ours with another hook keeps the other hook
        v["hooks"]["Notification"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "hooks": [{ "type": "command", "command": "beep" }, { "type": "command", "command": "dynamic-notch claude --always" }] }));
        assert!(remove_hooks(&mut v));
        assert_eq!(status_of(&v), HookStatus::NotInstalled);
        assert_eq!(v["hooks"]["Stop"], json!([{ "hooks": [{ "type": "command", "command": "say done" }] }]));
        assert_eq!(v["hooks"]["Notification"], json!([{ "hooks": [{ "type": "command", "command": "beep" }] }]));
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "hooks", "env", "zeta", "alpha"]);
        assert!(!remove_hooks(&mut v), "nothing left to remove");
    }

    #[test]
    fn uninstall_drops_what_became_empty() {
        let mut v = json!({ "a": 1, "hooks": {}, "b": 2 });
        add_hooks(&mut v, CMD).unwrap();
        assert!(remove_hooks(&mut v));
        assert_eq!(to_text(&v), "{\n  \"a\": 1,\n  \"b\": 2\n}\n");

        // empty structures that were there before are left alone
        let mut v = json!({ "hooks": { "Stop": [] } });
        assert!(!remove_hooks(&mut v));
        assert_eq!(v, json!({ "hooks": { "Stop": [] } }));
    }

    #[test]
    fn files_in_temp_folder() {
        let dir = std::env::temp_dir().join(format!("dn-claude-hook-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        assert_eq!(status_at(&path), HookStatus::NoClaude);
        assert!(install_at(&path, CMD).is_err(), "no ~/.claude folder");

        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(status_at(&path), HookStatus::NotInstalled);
        assert_eq!(install_at(&path, CMD).unwrap(), None, "new file, no backup");
        assert_eq!(status_at(&path), HookStatus::Installed);
        assert_eq!(install_at(&path, CMD).unwrap(), None, "already installed: nothing written");

        std::fs::write(&path, "{\"theme\": \"dark\"}").unwrap();
        let backup = install_at(&path, CMD).unwrap().expect("backup");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "{\"theme\": \"dark\"}");
        assert!(!dir.join(TEMP_NAME).exists());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"theme\": \"dark\",\n  \"hooks\""), "{text}");

        uninstall_at(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n  \"theme\": \"dark\"\n}\n");
        assert_eq!(status_at(&path), HookStatus::NotInstalled);

        std::fs::write(&path, "{ broken").unwrap();
        assert!(matches!(status_at(&path), HookStatus::Error(_)));
        assert!(install_at(&path, CMD).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken", "never clobbered");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
