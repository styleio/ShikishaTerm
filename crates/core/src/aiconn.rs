//! An AI's CLI pointed at one of the app's model connections.
//!
//! Claude Code and OpenCode each work with the model of a service that
//! speaks the API they speak, given its address and key: Claude Code reads
//! them from its own environment variables (`ANTHROPIC_*`), OpenCode from a
//! provider written into its settings, which it also takes whole from one
//! variable (`OPENCODE_CONFIG_CONTENT`). A tab that names a connection
//! (`connection/model`, as a model tab does) is started with those, worked
//! out here from the connection the settings hold -- so the person registers
//! a service once, under AI providers, and chooses it on the tab, and never
//! types a variable's name or leaves a key in a settings file.
//!
//! The key is handed to the CLI at its start and is never written anywhere.
//! A variable the person set that would name another service or another key
//! is taken out of the tab's environment first, or it would quietly outrank
//! the connection the tab names

use crate::bridge::ModelConn;

/// The CLIs a tab can point at a connection, by the command that starts them
pub const CLIS: [&str; 2] = ["claude", "opencode"];

/// What a tab of `program` started with `connection` is given: the
/// variables to take out of its environment, then the ones to set
pub struct Pointed {
    pub strip: &'static [&'static str],
    pub set: Vec<(String, String)>,
}

/// Variables that name the service, the key or the model Claude Code works
/// with, the person's own included
const CLAUDE_STRIP: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_CUSTOM_HEADERS",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_MAX_CONTEXT_TOKENS",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "AWS_BEARER_TOKEN_BEDROCK",
];

/// The variable OpenCode's key is read from, named in the provider written
/// for it rather than put in it: the settings it is given can be shown by
/// OpenCode itself, the key cannot
const OPENCODE_KEY_VAR: &str = "SHIKISHA_CONNECTION_KEY";

/// What a tab of `program` is started with to work through `connection`
/// (`name/model`, the model name may hold `/` itself). `existing` reads a
/// variable of the environment the tab would otherwise have, for settings
/// the person already hands OpenCode that way. Refused, in words a person
/// can act on, for a CLI that cannot be pointed, a connection not
/// registered, one that decides rather than talks, or one without a model
pub fn pointed(program: &str, connection: &str, existing: &dyn Fn(&str) -> Option<String>) -> Result<Pointed, String> {
    let named = connection.trim();
    let conn = crate::bridge::conn_named(named)
        .ok_or_else(|| crate::i18n::tp("err.aiconn.unknown", &[("name", named)]))?;
    if conn.speaks == crate::config::SPEAKS_CHOICE {
        return Err(crate::i18n::tp("err.aiconn.choice", &[("name", &conn.provider)]));
    }
    if conn.model.trim().is_empty() {
        return Err(crate::i18n::tp("err.aiconn.no_model", &[("name", named)]));
    }
    let context = crate::config::looked(|c| c.providers.get(&conn.provider).and_then(|p| p.context_tokens)).flatten();
    match program {
        "claude" => Ok(Pointed { strip: CLAUDE_STRIP, set: for_claude(&conn, context) }),
        "opencode" => Ok(Pointed { strip: &[OPENCODE_KEY_VAR], set: for_opencode(&conn, context, existing("OPENCODE_CONFIG_CONTENT")) }),
        other => Err(crate::i18n::tp("err.aiconn.cli", &[("cli", other)])),
    }
}

/// The key a connection sends, and the headers it sends besides: a bearer
/// token or an `x-api-key` is the key; anything else was written by hand
/// for a gateway and goes with it as it is
fn key_and_rest(conn: &ModelConn) -> (Option<String>, Vec<(String, String)>) {
    let mut key = None;
    let mut rest = Vec::new();
    for (k, v) in &conn.headers {
        if k.eq_ignore_ascii_case("authorization") && let Some(token) = v.strip_prefix("Bearer ") {
            key = Some(token.trim().to_string());
        } else if k.eq_ignore_ascii_case("x-api-key") {
            key = Some(v.trim().to_string());
        } else {
            rest.push((k.clone(), v.clone()));
        }
    }
    rest.sort();
    (key, rest)
}

/// The address Claude Code is given: the service's root, under which it
/// asks `/v1/messages` itself. A connection is written down to its API's
/// version (`…/v1`) or to the whole address (`…/v1/messages`), as the
/// other two APIs want it; both are cut back
fn anthropic_root(url: &str) -> String {
    let mut u = url.trim().trim_end_matches('/');
    for tail in ["/messages", "/v1"] {
        if let Some(cut) = u.strip_suffix(tail) {
            u = cut.trim_end_matches('/');
        }
    }
    u.to_string()
}

fn for_claude(conn: &ModelConn, context: Option<u64>) -> Vec<(String, String)> {
    let (key, rest) = key_and_rest(conn);
    let mut set = vec![("ANTHROPIC_BASE_URL".to_string(), anthropic_root(&conn.url))];
    if let Some(key) = key {
        // Sent as a bearer token: Claude Code asks for no approval of it, as
        // it does of an `ANTHROPIC_API_KEY` the first time
        set.push(("ANTHROPIC_AUTH_TOKEN".into(), key));
    }
    if !rest.is_empty() {
        let lines: Vec<String> = rest.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        set.push(("ANTHROPIC_CUSTOM_HEADERS".into(), lines.join("\n")));
    }
    // One model for everything Claude Code asks: the main conversation, the
    // small questions it asks on the side, and the agents it hands work to.
    // A service has the model it has, and a name it does not know fails
    for var in [
        "ANTHROPIC_MODEL",
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "ANTHROPIC_DEFAULT_FABLE_MODEL",
        "CLAUDE_CODE_SUBAGENT_MODEL",
    ] {
        set.push((var.into(), conn.model.clone()));
    }
    if let Some(n) = context {
        set.push(("CLAUDE_CODE_MAX_CONTEXT_TOKENS".into(), n.to_string()));
    }
    set
}

fn for_opencode(conn: &ModelConn, context: Option<u64>, existing: Option<String>) -> Vec<(String, String)> {
    use serde_json::{json, Value};
    let (key, rest) = key_and_rest(conn);
    // The package OpenCode talks to the service through: Anthropic's for a
    // connection that speaks the Messages API, the OpenAI-compatible one
    // (Chat Completions) for the rest -- every service of the other two kinds
    // answers it
    let (package, base) = match crate::config::api_named(Some(&conn.api)) {
        crate::config::API_MESSAGES => ("@ai-sdk/anthropic", format!("{}/v1", anthropic_root(&conn.url))),
        _ => ("@ai-sdk/openai-compatible", conn.url.trim().trim_end_matches('/').to_string()),
    };
    let mut options = json!({ "baseURL": base });
    if key.is_some() {
        options["apiKey"] = json!(format!("{{env:{OPENCODE_KEY_VAR}}}"));
    }
    if !rest.is_empty() {
        options["headers"] = Value::Object(rest.iter().map(|(k, v)| (k.clone(), json!(v))).collect());
    }
    let mut model = json!({ "name": conn.model, "tool_call": true });
    if let Some(n) = context {
        model["limit"] = json!({ "context": n, "output": n.min(32_000) });
    }
    let provider = json!({
        "npm": package,
        "name": conn.provider,
        "options": options,
        "models": { conn.model.clone(): model },
    });
    // What the person already hands OpenCode this way is kept, and the
    // connection laid over it
    let mut doc = existing
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    if !doc.get("provider").is_some_and(Value::is_object) {
        doc["provider"] = json!({});
    }
    doc["provider"][conn.provider.as_str()] = provider;
    doc["model"] = json!(format!("{}/{}", conn.provider, conn.model));
    let mut set = vec![("OPENCODE_CONFIG_CONTENT".to_string(), doc.to_string())];
    if let Some(key) = key {
        set.push((OPENCODE_KEY_VAR.into(), key));
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn conn(api: &str, headers: &[(&str, &str)]) -> ModelConn {
        ModelConn {
            provider: "svc".into(),
            url: "https://api.example/v1".into(),
            model: "preview/Some-Model".into(),
            headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>(),
            timeout: None,
            speaks: crate::config::SPEAKS_CHAT.into(),
            api: api.into(),
            max_choices: crate::config::DEFAULT_MAX_CHOICES,
        }
    }

    fn get<'a>(set: &'a [(String, String)], k: &str) -> Option<&'a str> {
        set.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    /// Claude Code is given the service's root, the key as a bearer token,
    /// and the one model for everything it asks
    #[test]
    fn claude_code_is_given_the_root_the_key_and_one_model() {
        let set = for_claude(&conn("messages", &[("x-api-key", "id:secret")]), Some(1_048_576));
        assert_eq!(get(&set, "ANTHROPIC_BASE_URL"), Some("https://api.example"));
        assert_eq!(get(&set, "ANTHROPIC_AUTH_TOKEN"), Some("id:secret"));
        for var in ["ANTHROPIC_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL", "ANTHROPIC_DEFAULT_OPUS_MODEL", "CLAUDE_CODE_SUBAGENT_MODEL"] {
            assert_eq!(get(&set, var), Some("preview/Some-Model"), "{var}");
        }
        assert_eq!(get(&set, "CLAUDE_CODE_MAX_CONTEXT_TOKENS"), Some("1048576"));
        assert_eq!(get(&set, "ANTHROPIC_CUSTOM_HEADERS"), None);
        // Not known, not said
        let set = for_claude(&conn("chat_completions", &[("Authorization", "Bearer k"), ("X-Team", "red")]), None);
        assert_eq!(get(&set, "ANTHROPIC_AUTH_TOKEN"), Some("k"));
        assert_eq!(get(&set, "ANTHROPIC_CUSTOM_HEADERS"), Some("X-Team: red"));
        assert_eq!(get(&set, "CLAUDE_CODE_MAX_CONTEXT_TOKENS"), None);
        // Everything that would name another service is taken out first
        for var in ["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL", "ANTHROPIC_MODEL", "CLAUDE_CODE_USE_BEDROCK"] {
            assert!(CLAUDE_STRIP.contains(&var), "{var}");
        }
    }

    #[test]
    fn the_root_is_found_however_the_address_was_written() {
        for url in ["https://api.example", "https://api.example/", "https://api.example/v1", "https://api.example/v1/", "https://api.example/v1/messages"] {
            assert_eq!(anthropic_root(url), "https://api.example", "{url}");
        }
        assert_eq!(anthropic_root("https://gw.example/anthropic/v1"), "https://gw.example/anthropic");
    }

    /// OpenCode is given a provider of the connection's name with the model,
    /// the key by reference, and what it was already given kept
    #[test]
    fn opencode_is_given_a_provider_and_the_key_by_reference() {
        let set = for_opencode(&conn("chat_completions", &[("Authorization", "Bearer id:secret")]), Some(1_048_576), None);
        let doc: serde_json::Value = serde_json::from_str(get(&set, "OPENCODE_CONFIG_CONTENT").unwrap()).unwrap();
        assert_eq!(doc["model"], "svc/preview/Some-Model");
        let p = &doc["provider"]["svc"];
        assert_eq!(p["npm"], "@ai-sdk/openai-compatible");
        assert_eq!(p["options"]["baseURL"], "https://api.example/v1");
        assert_eq!(p["options"]["apiKey"], "{env:SHIKISHA_CONNECTION_KEY}");
        assert_eq!(p["models"]["preview/Some-Model"]["limit"]["context"], 1_048_576);
        assert_eq!(get(&set, OPENCODE_KEY_VAR), Some("id:secret"));
        assert!(!get(&set, "OPENCODE_CONFIG_CONTENT").unwrap().contains("secret"), "the key is not in the settings");
        // Over the Messages API, through Anthropic's package, at its /v1
        let set = for_opencode(&conn("messages", &[("x-api-key", "k")]), None, Some(r#"{"theme":"dark","provider":{"other":{"npm":"x"}}}"#.into()));
        let doc: serde_json::Value = serde_json::from_str(get(&set, "OPENCODE_CONFIG_CONTENT").unwrap()).unwrap();
        assert_eq!(doc["provider"]["svc"]["npm"], "@ai-sdk/anthropic");
        assert_eq!(doc["provider"]["svc"]["options"]["baseURL"], "https://api.example/v1");
        assert_eq!((doc["theme"].as_str(), doc["provider"]["other"]["npm"].as_str()), (Some("dark"), Some("x")), "the person's own is kept");
        assert!(doc["provider"]["svc"]["models"]["preview/Some-Model"].get("limit").is_none());
    }

    /// A connection that cannot be used says why
    #[test]
    fn a_connection_that_cannot_be_used_says_why() {
        let none = |_: &str| None;
        assert!(pointed("claude", "nobody-registered-this/model", &none).is_err());
    }
}
