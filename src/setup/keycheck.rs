//! Live API key checks for setup and settings.
//!
//! Contract:
//! * blocking; callers run it on a worker thread
//! * never logs the key and never puts it in an error message
//!
//! Every check calls an endpoint that requires authentication, so a 200
//! really means the key works (a public model list would not prove that).
//! Anthropic and OpenAI answer `/models` even when the account has no
//! credit, so for them "no credit" only shows up on the first real request.

use std::cmp::Reverse;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::config;
use crate::sys::http;
use crate::util::truncate_chars;

/// What a key is for: an Ask AI provider id from [`crate::config::PROVIDERS`]
/// ("gemini", "openrouter", "anthropic", "openai", "custom") or a dictation
/// service from [`crate::config::STT_PROVIDERS`] ("groq", "stt-openai",
/// "stt-custom").
pub type Service<'a> = &'a str;

/// A self-hosted server, which may need no key at all.
pub fn key_optional(service: Service) -> bool {
    matches!(service, "custom" | "stt-custom")
}

/// Whether the service is used for speech to text (its model list keeps
/// transcription models, not chat models).
fn is_stt(service: Service) -> bool {
    config::stt_by_service(service).is_some()
}

/// The vendor whose keys a service takes ("stt-openai" takes OpenAI keys).
fn vendor_of(service: Service) -> Service {
    match service {
        "stt-openai" => "openai",
        "stt-custom" => "custom",
        s => s,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    /// The key works. `models` lists chat (or, for Groq, transcription)
    /// model ids the key can use, best guess first; may be empty.
    Valid { models: Vec<String>, note: Option<String> },
    /// The provider rejected the key (401/403). Short, user-facing reason.
    Invalid(String),
    /// The key is valid but cannot be used right now (no credit, quota,
    /// rate limit, region). Short, user-facing reason.
    Limited(String),
    /// Could not reach the provider (offline, proxy, DNS, timeout, bad URL).
    Network(String),
}

const TIMEOUTS: http::Timeouts = http::Timeouts(5_000, 8_000, 8_000, 12_000);
const BODY_LIMIT: usize = 512 * 1024;
const MAX_MODELS: usize = 40;
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Human name of a service, for messages.
fn service_name(service: Service) -> &'static str {
    match service {
        "groq" => "Groq",
        "gemini" => "Gemini",
        "openrouter" => "OpenRouter",
        "anthropic" => "Anthropic",
        "openai" | "stt-openai" => "OpenAI",
        _ => "this provider's",
    }
}

/// Which vendor a key looks like it belongs to, from its prefix.
fn key_vendor(key: &str) -> Option<&'static str> {
    if key.starts_with("sk-ant-") {
        Some("anthropic")
    } else if key.starts_with("sk-or-") {
        Some("openrouter")
    } else if key.starts_with("gsk_") {
        Some("groq")
    } else if key.starts_with("AIza") {
        Some("gemini")
    } else if key.starts_with("sk-") {
        Some("openai")
    } else {
        None
    }
}

/// Cheap format check, before any network traffic: `Some(hint)` when the
/// key clearly cannot be right (wrong prefix, whitespace inside, too short).
pub fn format_problem(service: Service, key: &str) -> Option<String> {
    let service = vendor_of(service);
    let key = key.trim();
    if key.is_empty() {
        return (service != "custom").then(|| "Paste your API key first.".to_string());
    }
    let quoted = |c: char| key.starts_with(c) || key.ends_with(c);
    if quoted('"') || quoted('\'') {
        return Some("Remove the quotes around the key.".into());
    }
    if key.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("bearer ")) {
        return Some("Paste only the key, without \"Bearer\".".into());
    }
    if let Some((name, _)) = key.split_once('=') {
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
            return Some(format!("Paste only the key, without \"{name}=\"."));
        }
    }
    if key.chars().any(char::is_whitespace) {
        return Some("The key contains spaces or line breaks. Copy it again.".into());
    }
    if key.chars().any(|c| !c.is_ascii_graphic()) {
        return Some("The key contains unexpected characters. Copy it again.".into());
    }
    if service == "custom" {
        return None;
    }
    if service == "anthropic" && key.starts_with("sk-ant-admin") {
        return Some("This is an Admin key. Create a regular API key instead.".into());
    }
    if let Some(vendor) = key_vendor(key) {
        if vendor != service {
            return Some(format!("This looks like {} key, not {} key.", article_name(vendor), article_name(service)));
        }
    }
    let expected = match service {
        "groq" => Some("gsk_"),
        "anthropic" => Some("sk-ant-"),
        "openrouter" => Some("sk-or-"),
        "openai" => Some("sk-"),
        _ => None,
    };
    if let Some(prefix) = expected {
        if !key.starts_with(prefix) {
            return Some(format!("{} keys start with \"{prefix}\".", service_name(service)));
        }
    }
    if key.len() < 20 {
        return Some("This key is too short. Copy the whole key.".into());
    }
    None
}

fn article_name(service: Service) -> String {
    let name = service_name(service);
    let article = if name.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };
    format!("{article} {name}")
}

/// Check `key` against `service`. `endpoint` is only used for "custom"
/// (the chat completions URL; the check derives `/models` from it).
pub fn check(service: Service, endpoint: &str, key: &str, cancel: &AtomicBool) -> Check {
    let key = key.trim();
    if key.is_empty() && !key_optional(service) {
        return Check::Invalid("No key entered.".into());
    }
    let (url, headers) = match request_for(service, endpoint, key) {
        Ok(r) => r,
        Err(e) => return Check::Network(e),
    };
    if cancel.load(Ordering::Relaxed) {
        return Check::Network("Cancelled.".into());
    }
    let res = http::fetch("GET", &url, &headers, &[], TIMEOUTS, BODY_LIMIT, cancel);
    if cancel.load(Ordering::Relaxed) {
        return Check::Network("Cancelled.".into());
    }
    match res {
        Ok((status, body)) => interpret(service, status, &body, key),
        Err(e) => Check::Network(network_message(&e, key)),
    }
}

fn network_message(e: &str, key: &str) -> String {
    let e = scrub(e, key);
    if e.starts_with("invalid URL") {
        "Not a valid http:// or https:// URL.".into()
    } else {
        let mut s = e;
        if let Some(c) = s.get(..1) {
            s = c.to_uppercase() + &s[1..];
        }
        format!("{s}. Check your connection or proxy.")
    }
}

type Headers = Vec<(&'static str, String)>;

/// The URL and headers for a key check.
fn request_for(service: Service, endpoint: &str, key: &str) -> Result<(String, Headers), String> {
    let mut headers: Headers = vec![("Accept", "application/json".to_string())];
    let bearer = |h: &mut Headers| h.push(("Authorization", format!("Bearer {key}")));
    let url = match service {
        "gemini" => {
            bearer(&mut headers);
            "https://generativelanguage.googleapis.com/v1beta/openai/models".to_string()
        }
        "groq" => {
            bearer(&mut headers);
            "https://api.groq.com/openai/v1/models".to_string()
        }
        "openai" | "stt-openai" => {
            bearer(&mut headers);
            "https://api.openai.com/v1/models".to_string()
        }
        "openrouter" => {
            bearer(&mut headers);
            "https://openrouter.ai/api/v1/key".to_string()
        }
        "anthropic" => {
            headers.push(("x-api-key", key.to_string()));
            headers.push(("anthropic-version", ANTHROPIC_VERSION.to_string()));
            "https://api.anthropic.com/v1/models?limit=100".to_string()
        }
        "custom" | "stt-custom" => {
            let url = models_url(endpoint).ok_or_else(|| "Enter the endpoint URL first.".to_string())?;
            if http::parse_url(&url).is_none() {
                return Err("Not a valid http:// or https:// URL.".into());
            }
            if !key.is_empty() {
                bearer(&mut headers);
            }
            url
        }
        _ => return Err("Unknown service.".into()),
    };
    Ok((url, headers))
}

/// `<base>/models` for an OpenAI-compatible chat completions URL.
fn models_url(endpoint: &str) -> Option<String> {
    let e = endpoint.trim();
    let e = e.split(['?', '#']).next().unwrap_or(e).trim_end_matches('/');
    if e.is_empty() {
        return None;
    }
    let base = e.strip_suffix("/chat/completions").or_else(|| e.strip_suffix("/completions")).unwrap_or(e);
    let base = base.strip_suffix("/models").unwrap_or(base);
    Some(format!("{base}/models"))
}

/// Map an HTTP answer to a [`Check`]. Pure, so it is unit-tested.
fn interpret(service: Service, status: u16, body: &[u8], key: &str) -> Check {
    let json: Option<Value> = serde_json::from_slice(body).ok();
    let msg = json.as_ref().and_then(provider_message).map(|m| scrub(&m, key)).filter(|m| !m.is_empty());
    let lower = msg.as_deref().unwrap_or("").to_ascii_lowercase();
    let mentions = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let region = mentions(&["location", "region", "country", "network settings"]);
    let money = mentions(&["credit", "billing", "quota", "balance", "payment", "insufficient"]);
    let or = |default: &str| msg.clone().unwrap_or_else(|| default.to_string());
    match status {
        200..=299 => {
            if service == "openrouter" {
                return openrouter_key(json.as_ref());
            }
            match json {
                Some(v) => Check::Valid { models: parse_models(service, &v), note: None },
                None if key_optional(service) => Check::Valid {
                    models: Vec::new(),
                    note: Some("The server answered but did not list its models.".into()),
                },
                None => Check::Valid { models: Vec::new(), note: None },
            }
        }
        401 => Check::Invalid(or("The key was rejected.")),
        403 if region => Check::Limited(or("Not available in your region.")),
        403 if money => Check::Limited(or("No credit or quota left on this account.")),
        403 => Check::Invalid(or("The key is not allowed to use this API.")),
        402 => Check::Limited(or("No credit left on this account.")),
        429 if money => Check::Limited(or("Quota used up.")),
        429 => Check::Limited(or("Rate limit reached. Try again in a minute.")),
        400 if region => Check::Limited(or("Not available in your region.")),
        400 if mentions(&["api key", "api_key", "apikey", "expired", "credential", "x-api-key"]) => {
            Check::Invalid(or("The key was rejected."))
        }
        400 if money => Check::Limited(or("No credit or quota left on this account.")),
        400 if key_optional(service) => {
            Check::Network(format!("The server rejected the request ({}).", or("HTTP 400")))
        }
        400 => Check::Invalid(or("The key was rejected (HTTP 400).")),
        404 if key_optional(service) => {
            Check::Network("This server has no /models endpoint (HTTP 404). Check the endpoint URL.".into())
        }
        500..=599 => Check::Network(format!(
            "{} had a problem (HTTP {status}). Try again in a moment.",
            if key_optional(service) { "The server" } else { service_name(service) }
        )),
        _ => Check::Network(format!("Unexpected answer (HTTP {status}).")),
    }
}

/// The error text in a provider's JSON error body: `{"error": {"message"}}`
/// (OpenAI, Groq, OpenRouter, Anthropic), the same wrapped in an array
/// (Gemini), `{"error": "…"}` or `{"message": "…"}`.
fn provider_message(v: &Value) -> Option<String> {
    let e = v.get("error").or_else(|| v.pointer("/0/error"));
    let m = match e {
        Some(Value::String(s)) => Some(s.as_str()),
        Some(e) => e.get("message").and_then(Value::as_str),
        None => v.get("message").and_then(Value::as_str),
    }?;
    Some(m.trim().to_string())
}

/// Remove anything that could be (part of) the key from a provider message,
/// e.g. OpenAI's "Incorrect API key provided: sk-proj-****abcd".
pub(crate) fn scrub(msg: &str, key: &str) -> String {
    let mut s = msg.to_string();
    if key.len() >= 4 {
        s = s.replace(key, "");
    }
    let head = key.get(..8).filter(|_| key.len() >= 8);
    let tail = key.get(key.len().saturating_sub(8)..).filter(|_| key.len() >= 8);
    let looks_secret = |t: &str| {
        let t = t.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '*');
        t.contains('*')
            || key_vendor(t).is_some()
            || head.is_some_and(|h| t.contains(h))
            || tail.is_some_and(|h| t.contains(h))
    };
    let mut words: Vec<String> = Vec::new();
    for w in s.split_whitespace() {
        if !looks_secret(w) {
            words.push(w.to_string());
            continue;
        }
        // "provided: sk-…1234." → "provided."
        if let (Some(p @ ('.' | ',' | ';')), Some(last)) = (w.chars().last(), words.last_mut()) {
            if last.ends_with(':') {
                last.pop();
                last.push(p);
            }
        }
    }
    let out = words.join(" ");
    let out = out.trim_end_matches([':', ' ']);
    truncate_chars(out, 160)
}

/// `data[].id` from a `/models` list, filtered to what the service is used
/// for here and sorted with the preset models first.
fn parse_models(service: Service, v: &Value) -> Vec<String> {
    let Some(data) = v.get("data").and_then(Value::as_array) else { return Vec::new() };
    let mut ids: Vec<String> = Vec::new();
    for m in data {
        let Some(id) = m.get("id").and_then(Value::as_str) else { continue };
        let id = id.strip_prefix("models/").unwrap_or(id).trim();
        if id.is_empty() || ids.iter().any(|x| x == id) {
            continue;
        }
        let keep = if is_stt(service) { is_transcription_model(id) } else { is_chat_model(id) };
        // a self-hosted speech server may name its models anything
        if keep || service == "stt-custom" {
            ids.push(id.to_string());
        }
    }
    if service == "stt-custom" && ids.iter().any(|id| is_transcription_model(id)) {
        ids.retain(|id| is_transcription_model(id));
    }
    let (default, presets): (&str, &[&str]) = if let Some(p) = config::stt_by_service(service) {
        (p.default_model, p.models)
    } else if service == "custom" {
        ("", &[])
    } else {
        let p = config::provider(service);
        if p.id == service {
            (p.default_model, p.models)
        } else {
            ("", &[])
        }
    };
    let rank_preset = |id: &str| {
        if !default.is_empty() && id == default {
            0
        } else {
            presets.iter().position(|p| *p == id).map_or(usize::MAX, |i| i + 1)
        }
    };
    let (mut front, mut rest): (Vec<String>, Vec<String>) =
        ids.into_iter().partition(|id| rank_preset(id) != usize::MAX);
    front.sort_by_key(|id| rank_preset(id));
    // Anthropic lists newest first and a custom server knows best; for the
    // others newer versions sort higher, dated snapshots after the aliases.
    if !matches!(service, "anthropic" | "custom" | "stt-custom") {
        rest.sort_by(|a, b| (is_dated(a), Reverse(a.as_str())).cmp(&(is_dated(b), Reverse(b.as_str()))));
    }
    front.extend(rest);
    front.truncate(MAX_MODELS);
    front
}

fn is_transcription_model(id: &str) -> bool {
    let l = id.to_ascii_lowercase();
    // "live" / "realtime" models only take streamed audio
    if l.contains("-live") || l.contains("realtime") {
        return false;
    }
    l.contains("whisper") || l.contains("transcrib") || l.contains("parakeet") || l.contains("canary")
}

fn is_chat_model(id: &str) -> bool {
    const SKIP: &[&str] = &[
        "embed",
        "tts",
        "whisper",
        "transcrib",
        "audio",
        "speech",
        "image",
        "imagen",
        "dall-e",
        "veo",
        "sora",
        "lyria",
        "moderation",
        "guard",
        "realtime",
        "-live",
        "aqa",
        "babbage",
        "davinci",
        "turbo-instruct",
        "codex",
        "computer-use",
        "rerank",
    ];
    let l = id.to_ascii_lowercase();
    !SKIP.iter().any(|s| l.contains(s))
}

/// Ends in a date stamp like `-2024-08-06` or `-20250514`.
fn is_dated(id: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = id.rsplitn(4, '-').collect();
    (parts.len() >= 3 && parts[0].len() == 2 && parts[1].len() == 2 && parts[2].len() == 4)
        && digits(parts[0])
        && digits(parts[1])
        && digits(parts[2])
        || parts.first().is_some_and(|p| p.len() == 8 && digits(p))
}

/// OpenRouter's `GET /api/v1/key`: limits of this key. The account balance
/// itself is not visible here; an empty balance shows up as 402 on use.
fn openrouter_key(v: Option<&Value>) -> Check {
    let presets = || config::provider("openrouter").models.iter().map(|m| m.to_string()).collect::<Vec<_>>();
    let Some(d) = v.and_then(|v| v.get("data")) else {
        return Check::Valid { models: presets(), note: None };
    };
    let num = |p: &str| d.pointer(p).and_then(Value::as_f64);
    if num("/limit_remaining").is_some_and(|r| r <= 0.0) {
        return Check::Limited(
            "This key has used up its credit limit. Raise it at openrouter.ai/settings/keys.".into(),
        );
    }
    if num("/effective_budget/remaining_usd").is_some_and(|r| r <= 0.0) {
        return Check::Limited("This key's budget is used up. Raise it at openrouter.ai/settings/keys.".into());
    }
    let free = d.get("is_free_tier").and_then(Value::as_bool).unwrap_or(false);
    if free && num("/free_model_daily_requests/remaining").is_some_and(|r| r <= 0.0) {
        return Check::Limited("Today's free requests are used up. Try again tomorrow or add credit.".into());
    }
    let note = if free {
        Some("No credit on this account yet: only free models (ids ending in \":free\") will work.".into())
    } else {
        num("/limit_remaining").map(|r| format!("${r:.2} left on this key's limit."))
    };
    Check::Valid { models: presets(), note }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FAKE_OPENAI: &str = "sk-proj-abcdefghijklmnopqrstuvwxyz0123456789";

    #[test]
    fn format_problems() {
        assert_eq!(format_problem("gemini", "AIzaSyA1234567890abcdefghijklmnopqrstu"), None);
        assert_eq!(format_problem("openai", FAKE_OPENAI), None);
        assert_eq!(format_problem("anthropic", "sk-ant-api03-abcdefghijklmnopqrstuvwxyz"), None);
        assert_eq!(format_problem("openrouter", "sk-or-v1-abcdefghijklmnopqrstuvwxyz"), None);
        assert_eq!(format_problem("groq", "gsk_abcdefghijklmnopqrstuvwxyz"), None);
        assert_eq!(format_problem("custom", ""), None);
        assert_eq!(format_problem("custom", "anything-goes"), None);
        assert_eq!(format_problem("groq", "  gsk_abcdefghijklmnopqrstuvwxyz\n"), None, "outer whitespace is fine");

        assert!(format_problem("gemini", "").is_some());
        assert!(format_problem("groq", "gsk_abc def ghijklmnopqrstuvwxyz").unwrap().contains("spaces"));
        assert!(format_problem("groq", "\"gsk_abcdefghijklmnopqrstuvwxyz\"").unwrap().contains("quotes"));
        assert!(format_problem("groq", "GROQ_API_KEY=gsk_abcdefghijklmnopqrstuvwxyz")
            .unwrap()
            .contains("GROQ_API_KEY="));
        assert!(format_problem("openai", &format!("Bearer {FAKE_OPENAI}")).unwrap().contains("Bearer"));
        assert_eq!(
            format_problem("openai", "sk-ant-api03-abcdefghijklmnopqrstuvwxyz").as_deref(),
            Some("This looks like an Anthropic key, not an OpenAI key.")
        );
        assert_eq!(
            format_problem("anthropic", FAKE_OPENAI).as_deref(),
            Some("This looks like an OpenAI key, not an Anthropic key.")
        );
        assert!(format_problem("openrouter", FAKE_OPENAI).unwrap().contains("OpenAI key"));
        assert!(format_problem("gemini", "gsk_abcdefghijklmnopqrstuvwxyz").unwrap().contains("Groq key"));
        assert!(format_problem("groq", "xyz_abcdefghijklmnopqrstuvwxyz").unwrap().contains("\"gsk_\""));
        assert!(format_problem("anthropic", "sk-ant-admin01-abcdefghijklmnopqrstuvwxyz").unwrap().contains("Admin"));
        assert!(format_problem("gemini", "AIzaShort").unwrap().contains("too short"));
        // pasted non-ASCII text never panics (byte slicing) and is reported
        for k in ["ééééééééééé", "sk-…abcdefghijklmnopqrstuvwxyz", "“gsk_abcdefghijklmnopqrstuvwxyz”", "é"]
        {
            for s in ["gemini", "openrouter", "anthropic", "openai", "custom", "groq"] {
                assert!(format_problem(s, k).is_some(), "{s} {k}");
            }
        }
        // the key itself never appears in a hint
        for (s, k) in [("openai", "sk-ant-api03-secretsecretsecret"), ("groq", "A=gsk_secretsecretsecret")] {
            let h = format_problem(s, k).unwrap();
            assert!(!h.contains("secret"), "{h}");
        }
    }

    #[test]
    fn request_shapes() {
        let (url, h) = request_for("anthropic", "", "sk-ant-x").unwrap();
        assert!(url.starts_with("https://api.anthropic.com/v1/models"));
        assert!(h.iter().any(|(k, v)| *k == "x-api-key" && v == "sk-ant-x"));
        assert!(h.iter().any(|(k, v)| *k == "anthropic-version" && v == ANTHROPIC_VERSION));
        assert!(!h.iter().any(|(k, _)| *k == "Authorization"));

        let (url, h) = request_for("openrouter", "", "sk-or-x").unwrap();
        assert_eq!(url, "https://openrouter.ai/api/v1/key");
        assert!(h.iter().any(|(k, v)| *k == "Authorization" && v == "Bearer sk-or-x"));

        let (url, h) = request_for("custom", "http://localhost:11434/v1/chat/completions", "").unwrap();
        assert_eq!(url, "http://localhost:11434/v1/models");
        assert!(!h.iter().any(|(k, _)| *k == "Authorization"), "no key, no Authorization header");
        let (_, h) = request_for("custom", "http://localhost:1234/v1/chat/completions", "k").unwrap();
        assert!(h.iter().any(|(k, v)| *k == "Authorization" && v == "Bearer k"));

        assert!(request_for("custom", "", "").is_err());
        assert!(request_for("custom", "ftp://x/chat/completions", "").is_err());
        assert!(request_for("nope", "", "k").is_err());
    }

    #[test]
    fn models_urls() {
        assert_eq!(models_url("https://h/v1/chat/completions/").as_deref(), Some("https://h/v1/models"));
        assert_eq!(models_url("https://h/v1").as_deref(), Some("https://h/v1/models"));
        assert_eq!(models_url("https://h/v1/models").as_deref(), Some("https://h/v1/models"));
        assert_eq!(models_url("https://h/api/v1/chat/completions?x=1").as_deref(), Some("https://h/api/v1/models"));
        assert_eq!(models_url("  "), None);
    }

    #[test]
    fn gemini_models_parsed() {
        let body = json!({ "object": "list", "data": [
            { "id": "models/gemini-2.5-flash" },
            { "id": "models/text-embedding-004" },
            { "id": "models/gemini-3.8-flash" },
            { "id": "models/imagen-4.0-generate" },
            { "id": "models/gemini-3.5-flash-lite" },
            { "id": "models/gemini-2.5-flash-preview-tts" },
        ]});
        let Check::Valid { models, .. } = interpret("gemini", 200, body.to_string().as_bytes(), "AIzaKEY") else {
            panic!()
        };
        assert_eq!(models, ["gemini-3.5-flash-lite", "gemini-3.8-flash", "gemini-2.5-flash"]);
    }

    #[test]
    fn speech_services() {
        assert!(key_optional("stt-custom") && !key_optional("stt-openai"));
        assert_eq!(format_problem("stt-openai", "sk-proj-abcdefghijklmnopqrstuvwxyz"), None);
        assert!(format_problem("stt-openai", "gsk_abcdefghijklmnopqrstuvwxyz").unwrap().contains("OpenAI key"));
        assert_eq!(format_problem("stt-custom", ""), None);
        let (url, _) = request_for("stt-openai", "", "sk-x").unwrap();
        assert_eq!(url, "https://api.openai.com/v1/models");
        let (url, h) = request_for("stt-custom", "http://localhost:8000/v1", "").unwrap();
        assert_eq!(url, "http://localhost:8000/v1/models");
        assert!(!h.iter().any(|(k, _)| *k == "Authorization"));
        // OpenAI: transcription models only, the preset default first
        let body = r#"{"data":[{"id":"gpt-5-mini"},{"id":"whisper-1"},{"id":"gpt-live-transcribe"},{"id":"gpt-transcribe"},{"id":"tts-1"}]}"#;
        let Check::Valid { models, .. } = interpret("stt-openai", 200, body.as_bytes(), "sk-x") else { panic!() };
        assert_eq!(models, ["gpt-transcribe", "whisper-1"]);
        // a local server: speech models when it names them, else everything
        let body = r#"{"data":[{"id":"Systran/faster-whisper-small"},{"id":"llama3"}]}"#;
        let Check::Valid { models, .. } = interpret("stt-custom", 200, body.as_bytes(), "") else { panic!() };
        assert_eq!(models, ["Systran/faster-whisper-small"]);
        let body = r#"{"data":[{"id":"my-asr"}]}"#;
        let Check::Valid { models, .. } = interpret("stt-custom", 200, body.as_bytes(), "") else { panic!() };
        assert_eq!(models, ["my-asr"]);
    }

    #[test]
    fn groq_keeps_transcription_models() {
        let body = json!({ "data": [
            { "id": "llama-3.1-8b-instant" },
            { "id": "whisper-large-v3" },
            { "id": "distil-whisper-large-v3-en" },
            { "id": "whisper-large-v3-turbo" },
        ]});
        let Check::Valid { models, .. } = interpret("groq", 200, body.to_string().as_bytes(), "gsk_x") else {
            panic!()
        };
        assert_eq!(models, ["whisper-large-v3-turbo", "whisper-large-v3", "distil-whisper-large-v3-en"]);
    }

    #[test]
    fn openai_models_sorted_and_filtered() {
        let body = json!({ "data": [
            { "id": "gpt-4o-2024-08-06" }, { "id": "gpt-4o" }, { "id": "gpt-5" }, { "id": "dall-e-3" },
            { "id": "text-embedding-3-small" }, { "id": "gpt-5-mini" }, { "id": "omni-moderation-latest" },
            { "id": "gpt-4o-mini-tts" }, { "id": "gpt-5.1" },
        ]});
        let Check::Valid { models, .. } = interpret("openai", 200, body.to_string().as_bytes(), FAKE_OPENAI) else {
            panic!()
        };
        assert_eq!(models, ["gpt-5-mini", "gpt-5", "gpt-5.1", "gpt-4o", "gpt-4o-2024-08-06"]);
    }

    #[test]
    fn anthropic_keeps_api_order() {
        let body = json!({ "data": [
            { "type": "model", "id": "claude-opus-5-5" },
            { "type": "model", "id": "claude-haiku-5-5" },
            { "type": "model", "id": "claude-opus-4-8" },
        ], "has_more": false });
        let Check::Valid { models, .. } = interpret("anthropic", 200, body.to_string().as_bytes(), "k") else {
            panic!()
        };
        assert_eq!(models, ["claude-haiku-5-5", "claude-opus-5-5", "claude-opus-4-8"]);
    }

    #[test]
    fn model_list_is_capped() {
        let data: Vec<Value> = (0..100).map(|i| json!({ "id": format!("m{i:03}") })).collect();
        let body = json!({ "data": data }).to_string();
        let Check::Valid { models, .. } = interpret("custom", 200, body.as_bytes(), "") else { panic!() };
        assert_eq!(models.len(), MAX_MODELS);
        assert_eq!(models[0], "m000", "custom keeps the server's order");
    }

    #[test]
    fn status_mapping() {
        let k = FAKE_OPENAI;
        let openai_401 = br#"{"error":{"message":"Incorrect API key provided: sk-proj-****6789. You can find your API key at https://platform.openai.com/account/api-keys.","type":"invalid_request_error","code":"invalid_api_key"}}"#;
        let Check::Invalid(m) = interpret("openai", 401, openai_401, k) else { panic!() };
        assert!(m.starts_with("Incorrect API key provided."), "{m}");
        assert!(!m.contains("sk-") && !m.contains('*') && !m.contains("6789"), "{m}");

        let gemini_400 = br#"[{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}]"#;
        assert_eq!(
            interpret("gemini", 400, gemini_400, "AIzaX"),
            Check::Invalid("API key not valid. Please pass a valid API key.".into())
        );
        let gemini_region = br#"[{"error":{"code":400,"message":"User location is not supported for the API use.","status":"FAILED_PRECONDITION"}}]"#;
        assert!(matches!(interpret("gemini", 400, gemini_region, "AIzaX"), Check::Limited(_)));

        let anthropic_401 =
            br#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        assert_eq!(interpret("anthropic", 401, anthropic_401, "sk-ant-x"), Check::Invalid("invalid x-api-key".into()));
        assert!(matches!(interpret("openai", 403, b"", k), Check::Invalid(_)));
        assert!(matches!(
            interpret(
                "groq",
                403,
                br#"{"error":{"message":"Access denied. Please check your network settings."}}"#,
                "gsk_x"
            ),
            Check::Limited(_)
        ));
        assert!(matches!(interpret("openrouter", 402, b"{}", "sk-or-x"), Check::Limited(_)));
        let quota =
            br#"{"error":{"message":"You exceeded your current quota, please check your plan and billing details."}}"#;
        assert!(matches!(interpret("openai", 429, quota, k), Check::Limited(m) if m.contains("quota")));
        assert!(matches!(interpret("groq", 429, b"", "gsk_x"), Check::Limited(m) if m.contains("Rate limit")));
        assert!(matches!(interpret("openai", 500, b"", k), Check::Network(m) if m.contains("500")));
        assert!(matches!(interpret("anthropic", 529, b"", "sk-ant-x"), Check::Network(_)));
        assert!(matches!(interpret("custom", 404, b"", ""), Check::Network(m) if m.contains("/models")));
        assert!(matches!(interpret("custom", 400, b"", ""), Check::Network(_)));
        assert!(matches!(interpret("openai", 418, b"", k), Check::Network(_)));
        assert!(matches!(
            interpret("custom", 200, b"<html>ok</html>", ""),
            Check::Valid { models, note: Some(_) } if models.is_empty()
        ));
    }

    #[test]
    fn scrub_removes_key_material() {
        let k = FAKE_OPENAI;
        assert_eq!(scrub(&format!("bad key {k} here"), k), "bad key here");
        assert_eq!(scrub("key sk-proj-abcdefgh… rejected", k), "key rejected");
        assert_eq!(scrub("Invalid API Key", "gsk_x"), "Invalid API Key");
        assert_eq!(scrub("token AIza**** expired", "AIzaX"), "token expired");
    }

    #[test]
    fn openrouter_key_info() {
        let ok = json!({ "data": { "label": "x", "limit": 10.0, "limit_remaining": 7.5, "usage": 2.5, "is_free_tier": false } });
        let Check::Valid { models, note } = openrouter_key(Some(&ok)) else { panic!() };
        assert_eq!(models[0], config::provider("openrouter").default_model);
        assert_eq!(note.as_deref(), Some("$7.50 left on this key's limit."));

        let unlimited = json!({ "data": { "limit": null, "limit_remaining": null, "is_free_tier": false } });
        assert!(matches!(openrouter_key(Some(&unlimited)), Check::Valid { note: None, .. }));

        let spent = json!({ "data": { "limit": 5.0, "limit_remaining": 0.0, "is_free_tier": false } });
        assert!(matches!(openrouter_key(Some(&spent)), Check::Limited(_)));

        let free = json!({ "data": { "is_free_tier": true, "free_model_daily_requests": { "used": 3, "limit": 50, "remaining": 47 } } });
        assert!(matches!(openrouter_key(Some(&free)), Check::Valid { note: Some(n), .. } if n.contains(":free")));
        let free_out = json!({ "data": { "is_free_tier": true, "free_model_daily_requests": { "used": 50, "limit": 50, "remaining": 0 } } });
        assert!(matches!(openrouter_key(Some(&free_out)), Check::Limited(_)));

        assert!(matches!(interpret("openrouter", 200, ok.to_string().as_bytes(), "sk-or-x"), Check::Valid { .. }));
    }

    #[test]
    fn dated_ids() {
        assert!(is_dated("gpt-4o-2024-08-06"));
        assert!(is_dated("claude-sonnet-4-5-20250929"));
        assert!(!is_dated("gpt-5-mini"));
        assert!(!is_dated("claude-haiku-5-5"));
    }
}
