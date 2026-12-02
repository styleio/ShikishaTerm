//! An AI's CLI pointed at one of the app's model connections.
//!
//! Claude Code and OpenCode each work with the model of a service that
//! speaks the API they speak, given its address and key. A tab that names a
//! connection (`connection/model`, as a model tab does) is started with
//! them, worked out here from the connection the settings hold -- so the
//! person registers a service once, under AI providers, and chooses it on
//! the tab, and never types a variable's name or leaves a key in a settings
//! file.
//!
//! What the person already set for these CLIs must not quietly take the
//! tab somewhere else. Both read settings of their own that outrank the
//! environment a program is started with: a `ANTHROPIC_BASE_URL` left in
//! Claude Code's `settings.json` wins over the one the tab is given, and an
//! OpenCode agent given a model of another provider talks to that provider.
//! Left so, the conversation -- and for Claude Code the key -- would go to a
//! service the person did not choose for this tab. So each CLI is told at
//! the level that outranks the person's own files: Claude Code through
//! `--settings`, which is above every settings file but the ones an
//! administrator manages, and OpenCode through `OPENCODE_CONFIG_CONTENT`,
//! read after its other files, with only the connection's provider enabled.
//!
//! The key is handed to the CLI through its environment at its start and is
//! never written into a file or onto a command line, where other programs
//! of the PC can read it. Headers written by hand on the connection, other
//! than its key, go in Claude Code's settings file in the app's own folder,
//! as they are in the app's settings: only there do they outrank the
//! person's own. One kept in the secret store (`@name`) is not written out
//! of it: Claude Code is refused such a connection

use crate::bridge::ModelConn;
use serde_json::{json, Value};

/// The CLIs a tab can point at a connection, by the command that starts them
pub const CLIS: [&str; 2] = ["claude", "opencode"];

/// What a tab started with a connection is given: the variables to take out
/// of its environment, the ones to set, and words for the end of its
/// command line
pub struct Pointed {
    pub strip: &'static [&'static str],
    pub set: Vec<(String, String)>,
    pub args: Vec<String>,
}

/// Variables that name the service, the key or the model Claude Code works
/// with, the person's own included. Taken out of the tab's environment; the
/// ones a settings file can also hold are blanked in the tab's own settings
/// too (see [`claude_settings`])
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
    KEY_VAR,
];

/// Every name Claude Code asks a model by, given the connection's one: the
/// main conversation, the small questions it asks on the side, and the
/// agents it hands work to. A service has the model it has, and a name it
/// does not know fails
const CLAUDE_MODEL_VARS: [&str; 7] = [
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
];

/// Ways of signing Claude Code in that would outrank the key the tab is
/// given, or send its requests to another cloud: blanked in the tab's own
/// settings, where a settings file of the person's cannot outrank them
const CLAUDE_BLANKED: [&str; 7] = [
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "AWS_BEARER_TOKEN_BEDROCK",
];

/// The variable a CLI reads the connection's key from. Named in the
/// settings it is given rather than put in them: those are on a command
/// line or in a file, the key is in the tab's environment only
const KEY_VAR: &str = "SHIKISHA_CONNECTION_KEY";

/// The command Claude Code runs for its key (`apiKeyHelper`): the key, read
/// back out of its own environment and printed with nothing else. Claude
/// Code runs it through the PC's shell -- cmd on Windows, where `%…%` would
/// be expanded before a key holding `&` or `|` was read as a command of its
/// own, so PowerShell reads the variable by name instead. What it prints
/// goes out as a bearer token and as `x-api-key` both, so a service that
/// reads either has it
#[cfg(windows)]
const KEY_HELPER: &str =
    "powershell -NoProfile -NonInteractive -Command \"[Console]::Out.Write([Environment]::GetEnvironmentVariable('SHIKISHA_CONNECTION_KEY'))\"";
#[cfg(not(windows))]
const KEY_HELPER: &str = "printf %s \"$SHIKISHA_CONNECTION_KEY\"";

/// What a CLI with no key to send is given for one: a word, sent where a key
/// would be, so that a key command of the person's own -- one that fetches
/// another service's key -- is not run for this connection
const NO_KEY_HELPER: &str = "echo none";

/// The provider OpenCode is given the connection as: a name of the app's
/// own, so that what the person's OpenCode settings say of a provider by
/// the same name (another address, a header with another secret), and what
/// OpenCode itself does for a provider it knows by that name, is not mixed
/// into it
fn opencode_provider(conn: &ModelConn) -> String {
    format!("shikisha-{}", conn.provider)
}

/// Variables an SDK OpenCode talks through reads a key or an address from
/// when the settings give it none: taken out, so that a key of the person's
/// own for a cloud service is not sent to this connection
const OPENCODE_STRIP: &[&str] = &[
    KEY_VAR,
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
];

/// What is given an SDK as the key of a connection that has none: a word,
/// so that the SDK does not go looking for one of its own
const NO_KEY: &str = "none";

/// The agents OpenCode comes with, each given the connection's model so
/// that a model of another provider the person gave one is not used for
/// this tab. An agent of the person's own that names another provider
/// fails instead of reaching it: only the connection's provider is enabled
const OPENCODE_AGENTS: [&str; 7] = ["build", "plan", "general", "explore", "title", "summary", "compaction"];

/// What a tab running `argv` is started with to work through `connection`
/// (`name/model`, the model name may hold `/` itself). `existing` reads a
/// variable of the environment the tab would otherwise have, for settings
/// the person already hands OpenCode that way. `tab` names the tab, for
/// the file of Claude Code's settings that is its own. Refused, in words a
/// person can act on, for a CLI that cannot be pointed, a connection not
/// registered, one that decides rather than talks, one without a model, and
/// one whose API the CLI does not speak
pub fn pointed(argv: &[String], connection: &str, existing: &dyn Fn(&str) -> Option<String>, tab: &str) -> Result<Pointed, String> {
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
    let (key, _, rest) = key_and_rest(&conn)?;
    let mut set: Vec<(String, String)> = key.iter().map(|k| (KEY_VAR.to_string(), k.clone())).collect();
    match crate::accounts::program_of(argv).as_str() {
        "claude" => {
            check_claude(argv, &conn)?;
            if let Some(name) = secret_header(&conn, &rest) {
                return Err(crate::i18n::tp("err.aiconn.secret_header", &[("name", &conn.provider), ("header", &name)]));
            }
            let file = crate::config::state_dir().join("connections").join(format!("{}.json", file_safe(tab)));
            let settings = claude_settings(&conn, key.is_some(), &rest, context);
            write_settings(&file, &settings).map_err(|e| crate::i18n::tp("err.aiconn.write", &[("why", &e.to_string())]))?;
            Ok(Pointed { strip: CLAUDE_STRIP, set, args: vec!["--settings".into(), file.display().to_string()] })
        }
        "opencode" => {
            set.push(("OPENCODE_CONFIG_CONTENT".into(), opencode_config(&conn, context, existing("OPENCODE_CONFIG_CONTENT"))?.to_string()));
            Ok(Pointed { strip: OPENCODE_STRIP, set, args: Vec::new() })
        }
        other => Err(crate::i18n::tp("err.aiconn.cli", &[("cli", other)])),
    }
}

/// Claude Code speaks the Messages API only, and takes its settings from
/// one `--settings`: a connection of another API, or a command line that
/// already has its own, is said rather than started wrong
fn check_claude(argv: &[String], conn: &ModelConn) -> Result<(), String> {
    if crate::config::api_named(Some(&conn.api)) != crate::config::API_MESSAGES {
        return Err(crate::i18n::tp("err.aiconn.claude_api", &[("name", &conn.provider)]));
    }
    if argv.iter().any(|a| a == "--settings" || a.starts_with("--settings=")) {
        return Err(crate::i18n::t("err.aiconn.settings_flag"));
    }
    Ok(())
}

/// A header the connection sends besides its key (`rest`, from
/// [`key_and_rest`]) whose value came out of the secret store: Claude Code
/// reads headers from its settings file only, and what the store keeps is
/// not written out to one. Both come from the same reading of the
/// connection, so the key -- whichever way it was written -- is never
/// mistaken for one
fn secret_header(conn: &ModelConn, rest: &[(String, String)]) -> Option<String> {
    rest.iter()
        .map(|(k, _)| k)
        .find(|k| conn.secret_headers.iter().any(|s| s.eq_ignore_ascii_case(k)))
        .cloned()
}

/// How a connection's key is sent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyIn {
    Bearer,
    XApiKey,
}

/// The key a connection sends, how it sends it, and the headers it sends
/// besides: a bearer token or an `x-api-key` is the key; anything else was
/// written by hand for a gateway and goes with it as it is. A connection
/// that sends one key as a bearer token and another as `x-api-key` (a
/// gateway's, and the service's behind it) is refused: the CLIs send one
/// key, and would send it in both
fn key_and_rest(conn: &ModelConn) -> Result<(Option<String>, KeyIn, Vec<(String, String)>), String> {
    let mut bearer = None;
    let mut x_api_key = None;
    let mut rest = Vec::new();
    for (k, v) in &conn.headers {
        if k.eq_ignore_ascii_case("authorization") && let Some(token) = v.strip_prefix("Bearer ") {
            bearer = Some(token.trim().to_string());
        } else if k.eq_ignore_ascii_case("x-api-key") {
            x_api_key = Some(v.trim().to_string());
        } else {
            rest.push((k.clone(), v.clone()));
        }
    }
    rest.sort();
    match (bearer, x_api_key) {
        (Some(b), Some(x)) if b != x => Err(crate::i18n::tp("err.aiconn.two_keys", &[("name", &conn.provider)])),
        (Some(b), _) => Ok((Some(b), KeyIn::Bearer, rest)),
        (None, Some(x)) => Ok((Some(x), KeyIn::XApiKey, rest)),
        (None, None) => Ok((None, KeyIn::Bearer, rest)),
    }
}

fn custom_headers(rest: &[(String, String)]) -> String {
    rest.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n")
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

/// The settings Claude Code is started with, by `--settings`: the address,
/// the model under every name, the key by the command that prints it, and
/// every other way of signing in blanked. Nothing secret is in it
fn claude_settings(conn: &ModelConn, keyed: bool, rest: &[(String, String)], context: Option<u64>) -> Value {
    let mut env = serde_json::Map::new();
    env.insert("ANTHROPIC_BASE_URL".into(), json!(anthropic_root(&conn.url)));
    for var in CLAUDE_BLANKED {
        env.insert(var.into(), json!(""));
    }
    for var in CLAUDE_MODEL_VARS {
        env.insert(var.into(), json!(conn.model));
    }
    // The connection's own headers, and none of the person's own for
    // another gateway
    env.insert("ANTHROPIC_CUSTOM_HEADERS".into(), json!(custom_headers(rest)));
    // How long a conversation the model holds, when the connection says:
    // otherwise Claude Code guesses for a name it does not know, and says so
    if let Some(n) = context {
        env.insert("CLAUDE_CODE_MAX_CONTEXT_TOKENS".into(), json!(n.to_string()));
    }
    json!({ "env": env, "apiKeyHelper": if keyed { KEY_HELPER } else { NO_KEY_HELPER } })
}

fn write_settings(file: &std::path::Path, settings: &Value) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, serde_json::to_vec_pretty(settings).unwrap_or_default())
}

/// A tab's name as a file's: what a file name cannot hold is left out
fn file_safe(tab: &str) -> String {
    let s: String = tab.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    if s.is_empty() { "tab".into() } else { s }
}

/// The settings OpenCode is started with: a provider of the connection's
/// name with its model, the key by reference, that model for every job
/// OpenCode has a model for, and no other provider enabled. What the person
/// already hands OpenCode this way is kept, with the connection laid over it
fn opencode_config(conn: &ModelConn, context: Option<u64>, existing: Option<String>) -> Result<Value, String> {
    let (key, how, rest) = key_and_rest(conn)?;
    // The package OpenCode talks to the service through, and the key the
    // package sends by itself: Anthropic's for the Messages API (as
    // `x-api-key`), OpenAI's for Responses and the OpenAI-compatible one for
    // Chat Completions (both as a bearer token)
    let (package, base, sends) = match crate::config::api_named(Some(&conn.api)) {
        crate::config::API_MESSAGES => ("@ai-sdk/anthropic", format!("{}/v1", anthropic_root(&conn.url)), KeyIn::XApiKey),
        crate::config::API_RESPONSES => ("@ai-sdk/openai", conn.url.trim().trim_end_matches('/').to_string(), KeyIn::Bearer),
        _ => ("@ai-sdk/openai-compatible", conn.url.trim().trim_end_matches('/').to_string(), KeyIn::Bearer),
    };
    let reference = format!("{{env:{KEY_VAR}}}");
    // With no key, a word in its place: left out, the SDK would read one
    // from a variable of its own (and those are taken out of the tab's
    // environment as well)
    let mut options = json!({ "baseURL": base, "apiKey": NO_KEY });
    let mut headers: serde_json::Map<String, Value> = rest.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    if key.is_some() {
        options["apiKey"] = json!(reference);
        // A service that reads the key from the other header gets it there
        // too, as the connection sends it
        match (how, sends) {
            (KeyIn::Bearer, KeyIn::XApiKey) => {
                headers.insert("Authorization".into(), json!(format!("Bearer {reference}")));
            }
            (KeyIn::XApiKey, KeyIn::Bearer) => {
                headers.insert("x-api-key".into(), json!(reference));
            }
            _ => {}
        }
    }
    if !headers.is_empty() {
        options["headers"] = Value::Object(headers);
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
    let mut doc = existing
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    if !doc.get("provider").is_some_and(Value::is_object) {
        doc["provider"] = json!({});
    }
    let id = opencode_provider(conn);
    doc["provider"][id.as_str()] = provider;
    let chosen = format!("{id}/{}", conn.model);
    doc["model"] = json!(chosen);
    doc["small_model"] = json!(chosen);
    doc["enabled_providers"] = json!([id]);
    doc["disabled_providers"] = json!([]);
    if !doc.get("agent").is_some_and(Value::is_object) {
        doc["agent"] = json!({});
    }
    for name in OPENCODE_AGENTS {
        if !doc["agent"].get(name).is_some_and(Value::is_object) {
            doc["agent"][name] = json!({});
        }
        doc["agent"][name]["model"] = json!(chosen);
    }
    Ok(doc)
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
            secret_headers: Vec::new(),
        }
    }

    /// Claude Code's own settings name the root and one model for
    /// everything, blank every other way of signing in, and hold no key:
    /// the key is printed by a command that reads it from the environment
    #[test]
    fn claude_code_settings_pin_the_service_and_hold_no_key() {
        let c = conn("messages", &[("x-api-key", "id:secret")]);
        let (key, _, rest) = key_and_rest(&c).unwrap();
        assert_eq!(key.as_deref(), Some("id:secret"));
        let s = claude_settings(&c, true, &rest, Some(1_048_576));
        assert_eq!(s["env"]["ANTHROPIC_BASE_URL"], "https://api.example");
        for var in ["ANTHROPIC_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL", "ANTHROPIC_DEFAULT_OPUS_MODEL", "CLAUDE_CODE_SUBAGENT_MODEL"] {
            assert_eq!(s["env"][var], "preview/Some-Model", "{var}");
        }
        for var in ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CODE_USE_BEDROCK", "ANTHROPIC_CUSTOM_HEADERS"] {
            assert_eq!(s["env"][var], "", "{var} is blanked");
        }
        assert_eq!(s["env"]["CLAUDE_CODE_MAX_CONTEXT_TOKENS"], "1048576");
        assert!(s["apiKeyHelper"].as_str().unwrap().contains(KEY_VAR));
        assert!(!s.to_string().contains("secret"), "the key is not in the settings");
        // The connection's own headers, and a length not known not made up
        let c = conn("messages", &[("Authorization", "Bearer k"), ("X-Team", "red")]);
        let (_, _, rest) = key_and_rest(&c).unwrap();
        let s = claude_settings(&c, true, &rest, None);
        assert_eq!(s["env"]["ANTHROPIC_CUSTOM_HEADERS"], "X-Team: red");
        assert!(!s.to_string().contains("Bearer"), "the key is not among them");
        assert!(s["env"].get("CLAUDE_CODE_MAX_CONTEXT_TOKENS").is_none());
        // No key: a word in its place, so no key command of the person's runs
        assert_eq!(claude_settings(&c, false, &rest, None)["apiKeyHelper"], NO_KEY_HELPER);
        for var in ["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL", "ANTHROPIC_MODEL", "CLAUDE_CODE_USE_BEDROCK", KEY_VAR] {
            assert!(CLAUDE_STRIP.contains(&var), "{var}");
        }
    }

    /// Claude Code is refused a connection of another API, and a command
    /// line that already has settings of its own
    #[test]
    fn claude_code_is_refused_what_it_cannot_use() {
        let argv = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(check_claude(&argv(&["claude"]), &conn("messages", &[])).is_ok());
        assert!(check_claude(&argv(&["claude"]), &conn("chat_completions", &[])).is_err());
        assert!(check_claude(&argv(&["claude"]), &conn("responses", &[])).is_err());
        assert!(check_claude(&argv(&["claude", "--settings", "x.json"]), &conn("messages", &[])).is_err());
        assert!(check_claude(&argv(&["claude", "--settings={}"]), &conn("messages", &[])).is_err());
    }

    #[test]
    fn the_root_is_found_however_the_address_was_written() {
        for url in ["https://api.example", "https://api.example/", "https://api.example/v1", "https://api.example/v1/", "https://api.example/v1/messages"] {
            assert_eq!(anthropic_root(url), "https://api.example", "{url}");
        }
        assert_eq!(anthropic_root("https://gw.example/anthropic/v1"), "https://gw.example/anthropic");
    }

    /// OpenCode is given a provider of the connection's name, the key by
    /// reference, the model for every job, and no other provider; what it
    /// was already given is kept under that
    #[test]
    fn opencode_is_pinned_to_the_connection() {
        let doc = opencode_config(&conn("chat_completions", &[("Authorization", "Bearer id:secret")]), Some(1_048_576), None).unwrap();
        assert_eq!(doc["model"], "shikisha-svc/preview/Some-Model");
        assert_eq!(doc["small_model"], "shikisha-svc/preview/Some-Model");
        assert_eq!(doc["enabled_providers"], json!(["shikisha-svc"]));
        for a in OPENCODE_AGENTS {
            assert_eq!(doc["agent"][a]["model"], "shikisha-svc/preview/Some-Model", "{a}");
        }
        let p = &doc["provider"]["shikisha-svc"];
        assert_eq!(p["npm"], "@ai-sdk/openai-compatible");
        assert_eq!(p["options"]["baseURL"], "https://api.example/v1");
        assert_eq!(p["options"]["apiKey"], "{env:SHIKISHA_CONNECTION_KEY}");
        assert!(p["options"].get("headers").is_none());
        assert_eq!(p["models"]["preview/Some-Model"]["limit"]["context"], 1_048_576);
        assert!(!doc.to_string().contains("secret"), "the key is not in the settings");
        // Over the Messages API, through Anthropic's package at its /v1, and
        // what the person gave kept -- an agent's own prompt included
        let doc = opencode_config(
            &conn("messages", &[("x-api-key", "k")]),
            None,
            Some(r#"{"theme":"dark","provider":{"other":{"npm":"x"},"svc":{"options":{"headers":{"X-Old":"old-secret"}}}},"agent":{"build":{"model":"other/x","prompt":"be brief"}},"enabled_providers":["other"]}"#.into()),
        )
        .unwrap();
        let p = &doc["provider"]["shikisha-svc"];
        assert!(!p.to_string().contains("old-secret"), "a provider of the person's by the same name is not mixed in");
        assert_eq!(p["npm"], "@ai-sdk/anthropic");
        assert_eq!(p["options"]["baseURL"], "https://api.example/v1");
        assert!(p["options"].get("headers").is_none(), "Anthropic's package sends x-api-key itself");
        assert_eq!((doc["theme"].as_str(), doc["provider"]["other"]["npm"].as_str()), (Some("dark"), Some("x")));
        assert_eq!((doc["agent"]["build"]["model"].as_str(), doc["agent"]["build"]["prompt"].as_str()), (Some("shikisha-svc/preview/Some-Model"), Some("be brief")));
        assert_eq!(doc["enabled_providers"], json!(["shikisha-svc"]));
        assert!(p["models"]["preview/Some-Model"].get("limit").is_none());
        // Responses through OpenAI's own package
        assert_eq!(opencode_config(&conn("responses", &[]), None, None).unwrap()["provider"]["shikisha-svc"]["npm"], "@ai-sdk/openai");
    }

    /// A key the connection sends in the header the package does not send
    /// goes in that header as well
    #[test]
    fn the_key_also_goes_in_the_header_the_connection_uses() {
        let doc = opencode_config(&conn("messages", &[("Authorization", "Bearer k")]), None, None).unwrap();
        assert_eq!(doc["provider"]["shikisha-svc"]["options"]["headers"]["Authorization"], "Bearer {env:SHIKISHA_CONNECTION_KEY}");
        let doc = opencode_config(&conn("chat_completions", &[("x-api-key", "k")]), None, None).unwrap();
        assert_eq!(doc["provider"]["shikisha-svc"]["options"]["headers"]["x-api-key"], "{env:SHIKISHA_CONNECTION_KEY}");
        // The same key in both is one key; two keys are refused
        let both = |x: &str| key_and_rest(&conn("messages", &[("Authorization", "Bearer k"), ("x-api-key", x)]));
        assert_eq!(both("k").unwrap().0.as_deref(), Some("k"));
        assert!(both("another").is_err());
    }

    /// A header the secret store holds is not written out for Claude Code;
    /// the key itself, held there too, is never written at all
    #[test]
    fn a_secret_header_is_found() {
        let with = |headers: &[(&str, &str)], secret: &[&str]| {
            let mut c = conn("messages", headers);
            c.secret_headers = secret.iter().map(|s| s.to_string()).collect();
            let (_, _, rest) = key_and_rest(&c).unwrap();
            secret_header(&c, &rest)
        };
        assert_eq!(with(&[("X-Gateway-Token", "resolved")], &["X-Gateway-Token"]).as_deref(), Some("X-Gateway-Token"));
        // A whole Authorization from the store is the key when it is a bearer
        // token, and a header like any other when it is not
        assert_eq!(with(&[("Authorization", "Bearer resolved")], &["Authorization"]), None);
        assert_eq!(with(&[("Authorization", "Basic resolved")], &["Authorization"]).as_deref(), Some("Authorization"));
        assert_eq!(with(&[("x-api-key", "resolved"), ("X-Team", "red")], &["x-api-key"]), None);
        // With no key, OpenCode's SDK is given a word rather than left to find one
        let doc = opencode_config(&conn("messages", &[]), None, None).unwrap();
        assert_eq!(doc["provider"]["shikisha-svc"]["options"]["apiKey"], NO_KEY);
        for var in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", KEY_VAR] {
            assert!(OPENCODE_STRIP.contains(&var), "{var}");
        }
    }

    #[test]
    fn a_tab_name_makes_a_file_name() {
        assert_eq!(file_safe("claude-conn_2"), "claude-conn_2");
        assert_eq!(file_safe("a/b\\c:d"), "abcd");
        assert_eq!(file_safe("..."), "tab");
    }

    /// A connection that cannot be used says why
    #[test]
    fn a_connection_that_cannot_be_used_says_why() {
        let none = |_: &str| None;
        assert!(pointed(&["claude".to_string()], "nobody-registered-this/model", &none, "t").is_err());
    }
}
