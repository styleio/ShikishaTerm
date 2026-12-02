//! model bridge: hits a model's API to get response text -- OpenAI's Chat
//! Completions (`/chat/completions`, the usual one), Anthropic's Messages
//! (`/messages`) or OpenAI's Responses (`/responses`), whichever the
//! connection is set to speak.
//!
//! DeepSeek (cloud), Ollama (local Qwen/DeepSeek), OpenRouter, etc. all go
//! through the same path — **just swap base_url and model**. SHIKISHA's own
//! identity is "a conductor that directs existing AIs," so this module is
//! deliberately kept to a thin pipe that just does "prompt -> hit the API ->
//! return the response," not an "AI" itself.
//!
//! A model tab **does not spawn a subprocess**. Because the main binary is a
//! GUI subsystem and its ConPTY children have no console I/O, when a message
//! arrives at a model tab, the main binary calls `complete()` directly on a
//! thread and draws the response on the tab's screen (in-process).
//!
//! The `--bridge` child process is kept around for direct terminal execution
//! via pipes. It reads the connection info from env, reads stdin once, and
//! writes the response to stdout (for testing / one-off use).

use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use crate::netproxy::Outward;
use std::io::Read;
use std::sync::Mutex;

/// A resolved model connection (held by a tab, passed to complete() each turn)
#[derive(Debug, Clone)]
pub struct ModelConn {
    /// The provider name as registered in settings (e.g. "deepseek"). Shown on
    /// the tab's title box; not used for the request itself.
    pub provider: String,
    pub url: String,
    pub model: String,
    pub headers: HashMap<String, String>,
    /// How long to wait for a whole reply. `None` waits as long as it takes
    /// (the setting's 0), which is what a local thinking model needs.
    pub timeout: Option<std::time::Duration>,
    /// Which protocol the far end answers: `"chat"` or `"choice"`
    /// (see [`crate::config::ProviderSpec::speaks`])
    pub speaks: String,
    /// Which API a conversation is held over (see
    /// [`crate::config::ProviderSpec::api`])
    pub api: String,
    /// The most choices one question to a service that decides may list
    /// (see [`crate::config::ProviderSpec::max_choices`])
    pub max_choices: usize,
    /// The headers whose value came out of the secret store (`@name`), by
    /// name: kept with the connection they were read into, so that what is
    /// done with a secret is decided from the same reading as the value
    pub secret_headers: Vec<String>,
}

/// Who answers a question asked from automation (`ai_choose`, `ai_text`)
#[derive(Debug, Clone)]
pub enum Answerer {
    /// A model reached over the network, on a connection the app registered
    Api(ModelConn),
    /// An AI program installed on this PC (`claude`, `codex`, `gemini`),
    /// answering on the person's own subscription. `model` left out is the
    /// model that program uses by itself
    Installed { ai: String, model: Option<String> },
}

/// What marks an installed AI in a `<connection>/<model>` name: `@claude`,
/// `@claude/haiku`. A connection's own name cannot begin with it -- settings
/// hold those to letters, digits and `_ . -` -- so the two never collide
pub const INSTALLED_MARK: char = '@';

/// The installed AI a name means, and the model it names, when it names one:
/// `@claude` -> ("claude", None), `@claude/haiku` -> ("claude", Some("haiku")).
/// `None` for a connection's name, and for an AI this program does not know
pub fn installed_named(name: &str) -> Option<(String, Option<String>)> {
    let rest = name.trim().strip_prefix(INSTALLED_MARK)?;
    let (ai, model) = match rest.split_once('/') {
        Some((ai, model)) => (ai.trim(), Some(model.trim()).filter(|m| !m.is_empty())),
        None => (rest.trim(), None),
    };
    crate::webui::assistant_label(ai)?;
    Some((ai.to_string(), model.map(str::to_string)))
}

/// Who a name held in a setting reaches: an installed AI (`@claude/haiku`),
/// or one of the app's connections (`deepseek/deepseek-chat`)
pub fn answerer_named(name: &str) -> Option<Answerer> {
    if name.trim().starts_with(INSTALLED_MARK) {
        let (ai, model) = installed_named(name)?;
        return Some(Answerer::Installed { ai, model });
    }
    conn_named(name).map(Answerer::Api)
}

/// How long an answer is waited for, as the asking itself waits: a
/// connection's own setting (`None` is as long as it takes), and an installed
/// AI's fixed limit
pub fn patience(who: &Answerer) -> Option<std::time::Duration> {
    match who {
        Answerer::Api(conn) => conn.timeout,
        Answerer::Installed { .. } => Some(crate::webui::INSTALLED_TIMEOUT),
    }
}

/// The assistant AI as a model name ("@claude"): what drives a page when
/// neither the page nor the app chose a model. The one chosen under AI
/// agents › Assistant AI, or the first installed -- the one every other
/// question the app asks goes to. `None` when none is installed.
///
/// Held for a few seconds: the board asks on every frame it draws, and
/// finding an installed program means reading the settings and walking PATH
pub fn assistant_model() -> Option<String> {
    use std::time::{Duration, Instant};
    static HELD: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);
    const FOR: Duration = Duration::from_secs(5);
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, name)) = held.as_ref()
        && at.elapsed() < FOR
    {
        return name.clone();
    }
    let want = crate::config::load().and_then(|c| c.ai_engine).filter(|w| !w.trim().is_empty());
    let name = crate::webui::assistant_ai(want.as_deref()).map(|(ai, _)| format!("{INSTALLED_MARK}{ai}"));
    *held = Some((Instant::now(), name.clone()));
    name
}

/// Whether the model a name reaches is a service built for deciding: what
/// makes driving a page quick. An installed AI and a model that writes pick
/// a move too, a good deal slower
pub fn decides_fast(name: &str) -> bool {
    matches!(answerer_named(name), Some(Answerer::Api(conn)) if conn.speaks == crate::config::SPEAKS_CHOICE)
}

/// A name as a person reads it: an installed AI by the name it is known by
/// (`Claude Code`, `Claude Code / haiku`), a connection as it is written
pub fn shown_name(name: &str) -> String {
    match installed_named(name) {
        Some((ai, model)) => {
            let label = crate::webui::assistant_label(&ai).unwrap_or_default();
            match model {
                Some(m) => format!("{label} / {m}"),
                None => label.to_string(),
            }
        }
        None => name.trim().to_string(),
    }
}

/// The `--bridge` child process (for direct terminal execution via pipes).
/// Reads stdin once and returns the response to stdout.
pub fn run() -> Result<()> {
    let url = std::env::var("SHIKISHA_BRIDGE_URL")
        .with_context(|| crate::i18n::t("err.bridge.url_unset"))?;
    let model = std::env::var("SHIKISHA_BRIDGE_MODEL")
        .with_context(|| crate::i18n::t("err.bridge.model_unset"))?;
    let headers = std::env::var("SHIKISHA_BRIDGE_HEADERS")
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
        .unwrap_or_default();
    let system = std::env::var("SHIKISHA_BRIDGE_SYSTEM").ok();
    // Seconds, with 0 meaning "wait as long as it takes" -- the same words the
    // setting uses, so the child and the app cannot come to mean different things
    let timeout = match std::env::var("SHIKISHA_BRIDGE_TIMEOUT")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(crate::config::PROVIDER_TIMEOUT_DEFAULT_SEC)
    {
        0 => None,
        secs => Some(std::time::Duration::from_secs(secs)),
    };
    let api = crate::config::api_named(std::env::var("SHIKISHA_BRIDGE_API").ok().as_deref()).to_string();
    let mut prompt = String::new();
    std::io::stdin().read_to_string(&mut prompt)?;
    let conn = ModelConn {
        provider: String::new(),
        url,
        model,
        headers,
        timeout,
        speaks: crate::config::SPEAKS_CHAT.to_string(),
        api,
        max_choices: crate::config::DEFAULT_MAX_CHOICES,
        secret_headers: Vec::new(),
    };
    let mut messages = Vec::new();
    if let Some(s) = system.filter(|s| !s.trim().is_empty()) {
        messages.push(serde_json::json!({"role": "system", "content": s}));
    }
    messages.push(serde_json::json!({"role": "user", "content": prompt.trim()}));
    let out = talk(&conn, &messages, None)?;
    print!("{out}");
    Ok(())
}

/// Why the request never came back, in words a person can act on.
///
/// ureq's own account of running out of time is "timeout: global", which names
/// neither what was waited for nor for how long. The number is the point: it is
/// a setting, and the person reading this is the one who can change it — and
/// with a model on their own machine, the honest answer is often "it was still
/// thinking".
/// The body of an answer, as JSON -- or, when the far end refused the
/// request, the refusal in its own words: its status and what it said was
/// wrong (a `message` or `error` field where it gave one, else the start of
/// what it sent). "http status: 400" alone names no field and no limit, and
/// left nobody able to tell a key that expired from a page that was too long
fn answer_of(
    mut resp: ureq::http::Response<ureq::Body>,
    endpoint: &str,
) -> Result<serde_json::Value> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return resp
            .body_mut()
            .read_json()
            .with_context(|| crate::i18n::t("err.bridge.bad_response_json"));
    }
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    Err(anyhow!(crate::i18n::tp(
        "err.bridge.refused",
        &[("endpoint", endpoint), ("status", &status.to_string()), ("said", &refusal_said(&text))]
    )))
}

/// What a refusal says, short enough to read in one line: the message a
/// service put in its error, wherever it put it, or the start of the body
fn refusal_said(body: &str) -> String {
    let v: Option<serde_json::Value> = serde_json::from_str(body.trim()).ok();
    let said = v.as_ref().and_then(|v| {
        [
            "/error/message", "/message", "/detail", "/error", "/detail/0/msg", "/errors/0/message",
        ]
        .iter()
        .find_map(|p| v.pointer(p).and_then(|m| m.as_str()).map(str::to_string))
        .or_else(|| v.pointer("/detail").map(|d| d.to_string()))
    });
    let said = said.unwrap_or_else(|| body.trim().to_string());
    let one_line: String = said.split_whitespace().collect::<Vec<_>>().join(" ");
    match one_line.char_indices().nth(300) {
        Some((at, _)) => format!("{}…", &one_line[..at]),
        None => one_line,
    }
}

fn why_it_failed(e: &ureq::Error, endpoint: &str, timeout: Option<std::time::Duration>) -> String {
    match (e, timeout) {
        (ureq::Error::Timeout(_), Some(t)) => crate::i18n::tp(
            "err.bridge.timed_out",
            &[("endpoint", endpoint), ("secs", &t.as_secs().to_string())],
        ),
        _ => crate::i18n::tp(
            "err.bridge.connect_failed",
            &[("endpoint", endpoint), ("e", &e.to_string())],
        ),
    }
}

/// One turn of a conversation with the model a connection names, over the
/// API the connection speaks. `messages` is the whole conversation in Chat
/// Completions' shape -- `{"role": "system" | "user" | "assistant", "content":
/// text}`, system first -- whatever goes out on the wire: the bridge keeps no
/// state, so every turn replays it. `shape`, a JSON Schema, asks for an
/// answer of that shape. What comes back is the answer's text, without what
/// the model thought on the way to it
pub fn talk(conn: &ModelConn, messages: &[serde_json::Value], shape: Option<&serde_json::Value>) -> Result<String> {
    match crate::config::api_named(Some(&conn.api)) {
        crate::config::API_MESSAGES => messages_api(conn, messages, shape),
        crate::config::API_RESPONSES => responses_api(conn, messages, shape),
        _ => complete_shaped(&conn.url, &conn.model, &conn.headers, conn.timeout, messages, shape),
    }
}

/// Send `body` to `endpoint` with these headers, and read the answer: the
/// JSON it sent, or its refusal in its own words
fn post(
    conn: &ModelConn,
    endpoint: &str,
    headers: &HashMap<String, String>,
    body: &serde_json::Value,
) -> Result<serde_json::Value> {
    let agent = agent_for(conn.timeout, endpoint);
    let mut req = agent.post(endpoint);
    for (k, v) in headers {
        req = req.header(k.as_str(), v.as_str());
    }
    let resp = req.send_json(body).map_err(|e| anyhow!(why_it_failed(&e, endpoint, conn.timeout)))?;
    answer_of(resp, endpoint)
}

/// How long an answer over the Messages API may be, in tokens. The API
/// will not go on without a number; this one is room for a long report and
/// for the thinking a reasoning model does before it. A model that takes
/// less says so, and is asked again with [`MESSAGES_FALLBACK_TOKENS`]
const MESSAGES_MAX_TOKENS: u64 = 32_000;
const MESSAGES_FALLBACK_TOKENS: u64 = 8_192;

/// The version of the Messages API the requests are written to. Anthropic's
/// service refuses a request that does not name one
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// A turn over Anthropic's Messages API (`POST {base}/messages`)
fn messages_api(conn: &ModelConn, messages: &[serde_json::Value], shape: Option<&serde_json::Value>) -> Result<String> {
    use serde_json::{json, Value};
    let endpoint = api_endpoint(&conn.url, "/messages");
    let mut system: Vec<String> = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("system"))
        .filter_map(|m| m.get("content").and_then(Value::as_str).map(str::to_string))
        .collect();
    if let Some(schema) = shape {
        // The Messages API has no field for an answer's shape that every
        // service speaking it reads, so the shape is asked for in words and
        // the JSON is read out of the answer
        system.push(shaped_in_words(schema));
    }
    let turns: Vec<Value> = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) != Some("system"))
        .cloned()
        .collect();
    let mut headers = conn.headers.clone();
    if !headers.keys().any(|k| k.eq_ignore_ascii_case("anthropic-version")) {
        headers.insert("anthropic-version".into(), ANTHROPIC_VERSION.into());
    }
    let mut body = json!({ "model": conn.model, "max_tokens": MESSAGES_MAX_TOKENS, "messages": turns });
    if !system.is_empty() {
        body["system"] = json!(system.join("

"));
    }
    let v = match post(conn, &endpoint, &headers, &body) {
        Err(e) if e.to_string().contains("max_tokens") => {
            body["max_tokens"] = json!(MESSAGES_FALLBACK_TOKENS);
            post(conn, &endpoint, &headers, &body)?
        }
        other => other?,
    };
    let text: Vec<&str> = v
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    if text.is_empty() {
        return Err(anyhow!(crate::i18n::tp("err.bridge.no_content", &[("v", &v.to_string())])));
    }
    let said = strip_think(&text.concat()).trim().to_string();
    Ok(match shape {
        Some(_) => json_in(&said).unwrap_or(said),
        None => said,
    })
}

/// A turn over OpenAI's Responses API (`POST {base}/responses`). Nothing is
/// kept at the far end: the conversation is sent whole each turn, as it is
/// over the other two, and `store` is off
fn responses_api(conn: &ModelConn, messages: &[serde_json::Value], shape: Option<&serde_json::Value>) -> Result<String> {
    use serde_json::{json, Value};
    let endpoint = api_endpoint(&conn.url, "/responses");
    let system: Vec<&str> = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("system"))
        .filter_map(|m| m.get("content").and_then(Value::as_str))
        .collect();
    let input: Vec<Value> = messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) != Some("system"))
        .cloned()
        .collect();
    let mut body = json!({ "model": conn.model, "input": input, "store": false });
    if !system.is_empty() {
        body["instructions"] = json!(system.join("

"));
    }
    if let Some(schema) = shape {
        body["text"] = json!({ "format": { "type": "json_schema", "name": "answer", "strict": true, "schema": schema } });
    }
    let v = post(conn, &endpoint, &conn.headers, &body)?;
    let text: String = match v.get("output_text").and_then(Value::as_str) {
        Some(t) => t.to_string(),
        None => v
            .get("output")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|o| o.get("type").and_then(Value::as_str) == Some("message"))
            .filter_map(|o| o.get("content").and_then(Value::as_array))
            .flatten()
            .filter(|c| c.get("type").and_then(Value::as_str) == Some("output_text"))
            .filter_map(|c| c.get("text").and_then(Value::as_str))
            .collect(),
    };
    if text.trim().is_empty() {
        return Err(anyhow!(crate::i18n::tp("err.bridge.no_content", &[("v", &v.to_string())])));
    }
    Ok(strip_think(&text).trim().to_string())
}

/// A connection tried over each of the three APIs: one short question each,
/// asked at the same time, and -- from a service that names it when asked
/// for more than it holds -- how many tokens the model holds in one
/// conversation. `{"apis": {api: {"ok", "ms", "said" | "error"}}, "context":
/// n | null}`. What it finds is a proposal for the person's form; nothing
/// here is written anywhere
pub fn probe(spec: &crate::config::ProviderSpec, look: &dyn Fn(&str) -> Option<String>, model: &str) -> serde_json::Value {
    use serde_json::json;
    let conn_for = |api: &str| {
        let mut s = spec.clone();
        s.api = Some(api.to_string());
        s.speaks = None;
        crate::config::provider_conn(&s, look).map(|p| ModelConn {
            provider: String::new(),
            url: p.url,
            model: model.to_string(),
            headers: p.headers,
            timeout: Some(std::time::Duration::from_secs(PROBE_WAIT_SEC)),
            speaks: crate::config::SPEAKS_CHAT.to_string(),
            api: p.api,
            max_choices: p.max_choices,
            secret_headers: p.secret_headers,
        })
    };
    let ask = [json!({"role": "user", "content": "Reply with the single word OK."})];
    // Resolved before the questions go out: the key is looked up here, once
    let conns: Vec<Option<ModelConn>> = crate::config::APIS.iter().map(|api| conn_for(api)).collect();
    let usual = conns.first().cloned().flatten();
    let (apis, context) = std::thread::scope(|s| {
        let asked: Vec<_> = conns
            .into_iter()
            .map(|conn| {
                let ask = &ask;
                s.spawn(move || {
                    let started = std::time::Instant::now();
                    let said = match &conn {
                        Some(c) => talk(c, ask, None),
                        None => Err(anyhow!(crate::i18n::t("webui.err.empty_base_url"))),
                    };
                    let ms = started.elapsed().as_millis() as u64;
                    match said {
                        Ok(text) => json!({"ok": true, "ms": ms, "said": text.chars().take(80).collect::<String>()}),
                        Err(e) => json!({"ok": false, "ms": ms, "error": e.to_string()}),
                    }
                })
            })
            .collect();
        let context = s.spawn(move || usual.and_then(|c| context_said(&c)));
        let apis: serde_json::Map<String, serde_json::Value> = crate::config::APIS
            .iter()
            .zip(asked)
            .map(|(api, h)| (api.to_string(), h.join().unwrap_or_else(|_| json!({"ok": false}))))
            .collect();
        (apis, context.join().ok().flatten())
    });
    json!({ "apis": apis, "context": context })
}

/// How long each of a probe's questions may take, in seconds: a model that
/// is loaded answers "OK" in a few, and one that is not is still to be told
/// apart from one that never will
const PROBE_WAIT_SEC: u64 = 60;

/// How many tokens a model holds in one conversation, as the service says
/// when asked for an answer longer than that: vLLM, which many services run
/// on, names its `max_model_len`; others say "maximum context length is
/// N". `None` from a service that says neither -- the length is then the
/// person's to write
fn context_said(conn: &ModelConn) -> Option<u64> {
    let endpoint = chat_endpoint(&conn.url);
    let body = serde_json::json!({
        "model": conn.model,
        "messages": [{"role": "user", "content": "OK"}],
        "max_tokens": 4_000_000_000u64,
        "stream": false,
    });
    let said = match post(conn, &endpoint, &conn.headers, &body) {
        Ok(_) => return None,
        Err(e) => e.to_string(),
    };
    context_in(&said)
}

/// The length named in a refusal (see [`context_said`])
fn context_in(said: &str) -> Option<u64> {
    ["max_model_len=", "max_model_len is ", "maximum context length is "].iter().find_map(|mark| {
        let at = said.find(mark)? + mark.len();
        let digits: String = said[at..].chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|n| *n >= 1024)
    })
}

/// A shape asked for in words, for an API with no field for one
fn shaped_in_words(schema: &serde_json::Value) -> String {
    format!(
        "Answer with only one JSON value that matches this JSON Schema, with nothing before or after it and no code fence:
{schema}"
    )
}

/// The JSON in an answer that was asked for it in words: the whole answer
/// when it is JSON, else the first object or list in it that reads as one
/// (past a "Here it is:" or a code fence). `None` when there is none
fn json_in(said: &str) -> Option<String> {
    let t = said.trim();
    if serde_json::from_str::<serde_json::Value>(t).is_ok() {
        return Some(t.to_string());
    }
    t.char_indices().filter(|(_, c)| *c == '{' || *c == '[').find_map(|(at, _)| {
        let mut read = serde_json::Deserializer::from_str(&t[at..]).into_iter::<serde_json::Value>();
        match read.next() {
            Some(Ok(_)) => Some(t[at..at + read.byte_offset()].to_string()),
            _ => None,
        }
    })
}

/// The agents, kept alive between calls, one per wait-length.
///
/// A new agent per request is a new TCP connection and a new TLS handshake
/// per request. Measured from here that is roughly 280ms paid before the far
/// end has read a single byte -- nothing at all when a turn is a person
/// typing, and more than the whole answer when the loop is driving a page.
/// Agents pool their connections, so keeping them is keeping the handshake
static AGENTS: Mutex<Option<HashMap<(u64, String), ureq::Agent>>> = Mutex::new(None);

/// The pooled agent for this wait-length (0 = wait as long as it takes) and
/// the way to this address: direct, or through Windows' proxy
fn agent_for(timeout: Option<std::time::Duration>, url: &str) -> ureq::Agent {
    let key = (timeout.map(|t| t.as_secs().max(1)).unwrap_or(0), crate::netproxy::way_of(url));
    let mut g = AGENTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    map.entry(key)
        .or_insert_with(|| {
            // A refusal is read like an answer (see `answer_of`): what the far
            // end says is wrong with the request is the one thing that says
            // how to put it right, and treated as an error it was thrown away
            ureq::Agent::config_builder()
                .timeout_global(timeout)
                .outward(url)
                .http_status_as_error(false)
                .build()
                .new_agent()
        })
        .clone()
}

/// Like `complete`, but takes a full pre-built message list. Used for
/// multi-turn chat: the bridge is stateless, so the whole conversation is
/// replayed each call. `messages` is an OpenAI-style array of
/// `{"role":..., "content":...}` objects (system first, then the turns).
pub fn complete_messages(
    base_url: &str,
    model: &str,
    headers: &HashMap<String, String>,
    timeout: Option<std::time::Duration>,
    messages: &[serde_json::Value],
) -> Result<String> {
    complete_shaped(base_url, model, headers, timeout, messages, None)
}

/// As `complete_messages`, with the shape of the answer demanded up front.
///
/// `shape` is a JSON Schema. Asking for a shape beats asking in words and
/// hoping: told to answer with an object, a model that feels chatty writes
/// "Sure! Here it is:" first and the parse fails on text nobody needed
pub fn complete_shaped(
    base_url: &str,
    model: &str,
    headers: &HashMap<String, String>,
    timeout: Option<std::time::Duration>,
    messages: &[serde_json::Value],
    shape: Option<&serde_json::Value>,
) -> Result<String> {
    let endpoint = chat_endpoint(base_url);
    let mut body = serde_json::json!({ "model": model, "messages": messages, "stream": false });
    if let Some(schema) = shape
        && let Some(map) = body.as_object_mut() {
            map.insert(
                "response_format".into(),
                serde_json::json!({
                    "type": "json_schema",
                    "json_schema": { "name": "answer", "strict": true, "schema": schema },
                }),
            );
        }

    let agent = agent_for(timeout, &endpoint);
    let mut req = agent.post(&endpoint);
    for (k, v) in headers {
        req = req.header(k.as_str(), v.as_str());
    }
    let resp = req
        .send_json(&body)
        .map_err(|e| anyhow!(why_it_failed(&e, &endpoint, timeout)))?;
    let v = answer_of(resp, &endpoint)?;
    let content = v
        .pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .ok_or_else(|| {
            anyhow!(crate::i18n::tp(
                "err.bridge.no_content",
                &[("v", &v.to_string())]
            ))
        })?;
    Ok(strip_think(content).trim().to_string())
}

/// List the available models from an OpenAI-compatible `{base_url}/models`
/// endpoint. Returns the model ids. Works for DeepSeek, Ollama (/v1),
/// OpenRouter, etc. — the same providers `complete()` talks to.
///
/// Keeps its own short wait rather than the connection's. Asking what models
/// exist is a filing-cabinet question — no model loads, nothing thinks — so the
/// minutes a reply may be worth waiting for buy nothing here, and a dropdown
/// that hangs is a settings screen that looks broken.
pub fn list_models(base_url: &str, headers: &HashMap<String, String>) -> Result<Vec<String>> {
    let endpoint = models_endpoint(base_url);
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .outward(&endpoint)
        .build()
        .new_agent();
    let mut req = agent.get(&endpoint);
    for (k, v) in headers {
        req = req.header(k.as_str(), v.as_str());
    }
    // A key in `x-api-key` is one for the Messages API, whose listing too
    // wants the version named
    if headers.keys().any(|k| k.eq_ignore_ascii_case("x-api-key"))
        && !headers.keys().any(|k| k.eq_ignore_ascii_case("anthropic-version"))
    {
        req = req.header("anthropic-version", ANTHROPIC_VERSION);
    }
    let mut resp = req.call().map_err(|e| {
        anyhow!(crate::i18n::tp(
            "err.bridge.connect_failed",
            &[("endpoint", &endpoint), ("e", &e.to_string())]
        ))
    })?;
    let v: serde_json::Value = resp
        .body_mut()
        .read_json()
        .with_context(|| crate::i18n::t("err.bridge.bad_response_json"))?;
    // OpenAI-compatible response: { "data": [ { "id": "..." }, ... ] }
    let mut out = Vec::new();
    if let Some(arr) = v.pointer("/data").and_then(|d| d.as_array()) {
        for m in arr {
            if let Some(id) = m.get("id").and_then(|i| i.as_str()) {
                out.push(id.to_string());
            }
        }
    }
    Ok(out)
}

/// Append `/models` to base_url (or use as-is if it already points at models).
fn models_endpoint(base: &str) -> String {
    let b = base.trim();
    if b.ends_with("/models") {
        return b.to_string();
    }
    // Tolerate a base that includes the chat path (swap it for /models).
    if let Some(prefix) = b.strip_suffix("/chat/completions") {
        return format!("{}/models", prefix.trim_end_matches('/'));
    }
    format!("{}/models", b.trim_end_matches('/'))
}

/// Append `/chat/completions` to base_url if needed.
/// If it's already a full path (e.g. Azure) or has a query string, use it
/// as-is.
/// Ask for a decision: here is the state, here are the answers allowed, which
/// one -- and how sure are you.
///
/// Two very different services answer this. One is built for it: it is handed
/// the allowed answers and returns one of them with a probability for each,
/// in a fraction of the time a sentence would take to write. The other is an
/// ordinary conversational model, told the same thing in words and held to
/// the same shape. **The answer comes back identical either way**, because
/// everything above this line is written once and must not care which is
/// installed -- that is what lets the whole feature work for somebody who has
/// only an ordinary AI, slower and otherwise the same.
///
/// `ask` is `{"state": …, "questions": {name: {type, criteria, instructions}}}`.
/// The answer is `{name: {"choice": …, "confidence": …, "probabilities": …}}`,
/// where a `score` question answers with `score` and a `noul` with `noul`
///
/// An AI installed on this PC answers the way an ordinary model does, asked
/// through its own program rather than over the network
pub fn choose(who: &Answerer, ask: &serde_json::Value) -> Result<serde_json::Value> {
    let questions = ask
        .get("questions")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| anyhow!(crate::i18n::t("err.choose.no_questions")))?;
    if questions.is_empty() {
        return Err(anyhow!(crate::i18n::t("err.choose.no_questions")));
    }
    // More than any question should hold is refused before anything is sent
    for (name, q) in questions {
        let n = offered(q).len();
        if n > MOST_CHOICES {
            return Err(anyhow!(crate::i18n::tp(
                "err.choose.too_many",
                &[("name", name), ("n", &n.to_string()), ("most", &MOST_CHOICES.to_string())]
            )));
        }
    }
    let answers = match who {
        Answerer::Api(conn) if conn.speaks == crate::config::SPEAKS_CHOICE => {
            choose_in_rounds(questions, ask, conn.max_choices, &|a| choose_direct(conn, a))?
        }
        _ => choose_by_words(who, ask, questions)?,
    };
    validate_answers(&answers, questions)?;
    Ok(answers)
}

/// The most choices one question may have at all, whoever answers it and
/// however it is asked. Past it the question is refused rather than asked in
/// ever more pieces -- a page with a million links is not one to pick a link
/// from, and asking about it would be a million links' worth of calls. Sixteen
/// heats of the usual limit ([`crate::config::DEFAULT_MAX_CHOICES`])
pub const MOST_CHOICES: usize = 16 * 255;

/// Ask a decision service, in rounds when a question has more choices than
/// it takes (`limit`, the connection's `max_choices`).
///
/// Such a question is cut into pieces the service does take, and each piece
/// is asked on its own -- a heat -- while the questions small enough are asked
/// together as they are, all at the same time. Each heat's pick goes on to a
/// final, asked once for every such question together, and the final's pick
/// is the answer. Two round trips where one would not fit, and none of the
/// choices left out: an element at the foot of a long page is chosen on the
/// first move, where cut down to what fits it was reached only by scrolling
/// to it first.
///
/// The pieces are made of like with like: what is on the screen first, then
/// what just appeared, then the rest, each in order. A heat of elements the
/// person can see is judged against each other, not against a footer.
///
/// `ask_one` asks one question set of at most `limit` choices each
fn choose_in_rounds(
    questions: &serde_json::Map<String, serde_json::Value>,
    ask: &serde_json::Value,
    limit: usize,
    ask_one: &(dyn Fn(&serde_json::Value) -> Result<serde_json::Value> + Sync),
) -> Result<serde_json::Value> {
    use serde_json::{json, Map, Value};
    let limit = limit.max(2);
    let big: Vec<&String> = questions
        .iter()
        .filter(|(_, q)| offered(q).len() > limit)
        .map(|(n, _)| n)
        .collect();
    if big.is_empty() {
        return ask_one(ask);
    }
    let state = ask.get("state").cloned().unwrap_or(Value::Null);
    // The heats: what fits asked as it is, each big question in pieces
    let small: Map<String, Value> = questions
        .iter()
        .filter(|(n, _)| !big.contains(n))
        .map(|(n, q)| (n.clone(), q.clone()))
        .collect();
    let mut heats: Vec<(Option<&String>, Value)> = Vec::new();
    if !small.is_empty() {
        heats.push((None, json!({"state": state, "questions": small})));
    }
    for name in &big {
        let q = &questions[name.as_str()];
        let Some(Value::Object(criteria)) = q.get("criteria") else {
            // Levels answered by their position cannot be split without
            // changing what the positions mean
            return Err(anyhow!(crate::i18n::tp(
                "err.choose.too_many",
                &[("name", name), ("n", &offered(q).len().to_string()), ("most", &limit.to_string())]
            )));
        };
        for piece in in_heats(criteria, limit) {
            heats.push((Some(name), json!({"state": state, "questions": {name.as_str(): with_choices(q, &piece)}})));
        }
    }
    let said: Vec<Result<Value>> = std::thread::scope(|s| {
        let running: Vec<_> = heats.iter().map(|(_, a)| s.spawn(move || ask_one(a))).collect();
        running
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err(anyhow!(crate::i18n::t("err.choose.no_questions")))))
            .collect()
    });
    let mut answers = Map::new();
    let mut winners: Map<String, Value> = Map::new();
    for ((heat, _), said) in heats.iter().zip(said) {
        let said = said?;
        match heat {
            None => {
                if let Some(o) = said.as_object() {
                    answers.extend(o.iter().map(|(k, v)| (k.clone(), v.clone())));
                }
            }
            Some(name) => {
                let picked = said.get(name.as_str()).and_then(|a| a.get("choice")).and_then(Value::as_str);
                if let Some(p) = picked {
                    let list = winners.entry(name.to_string()).or_insert_with(|| json!([]));
                    if let Some(a) = list.as_array_mut() {
                        a.push(json!(p));
                    }
                }
            }
        }
    }
    // The final: each big question once more, over its heats' picks
    let mut finals = Map::new();
    for name in &big {
        let picked: Vec<String> = winners
            .get(name.as_str())
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        if picked.is_empty() {
            return Err(anyhow!(crate::i18n::tp("err.choose.missing", &[("name", name)])));
        }
        finals.insert(name.to_string(), with_choices(&questions[name.as_str()], &picked));
    }
    crate::append_hook_log(&format!(
        "choose: {} asked in {} heats and a final (at most {limit} choices a question)",
        big.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", "),
        heats.iter().filter(|(h, _)| h.is_some()).count()
    ));
    let said = ask_one(&json!({"state": state, "questions": finals}))?;
    if let Some(o) = said.as_object() {
        answers.extend(o.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    Ok(Value::Object(answers))
}

/// A question's choices cut into heats of at most `limit`, like with like:
/// on the screen, then just appeared, then the rest, each kept in its order
/// (by number, where the choices are numbered)
fn in_heats(criteria: &serde_json::Map<String, serde_json::Value>, limit: usize) -> Vec<Vec<String>> {
    let says = |c: &serde_json::Value, k: &str| c.get(k).and_then(|v| v.as_str()) == Some("yes");
    let mut keys: Vec<(u8, u64, String)> = criteria
        .iter()
        .map(|(k, c)| {
            let group = if says(c, "on_screen") { 0 } else if says(c, "is_new") { 1 } else { 2 };
            (group, k.parse::<u64>().unwrap_or(u64::MAX), k.clone())
        })
        .collect();
    keys.sort();
    let keys: Vec<String> = keys.into_iter().map(|(_, _, k)| k).collect();
    // Even pieces rather than full ones and a scrap: a heat of three beside
    // heats of 255 is a heat with a much easier race
    let heats = keys.len().div_ceil(limit.max(1));
    let each = keys.len().div_ceil(heats.max(1));
    keys.chunks(each.max(1)).map(|c| c.to_vec()).collect()
}

/// The question with only these of its choices
fn with_choices(q: &serde_json::Value, keep: &[String]) -> serde_json::Value {
    let mut q = q.clone();
    if let Some(serde_json::Value::Object(c)) = q.get_mut("criteria") {
        c.retain(|k, _| keep.contains(k));
    }
    q
}

/// Ask for words: `prompt` under `system`, held to `shape` (a JSON Schema)
/// when there is one. Whoever answers, what comes back is the answer's text
pub fn text(
    who: &Answerer,
    prompt: &str,
    system: Option<&str>,
    shape: Option<&serde_json::Value>,
) -> Result<String> {
    let system = system.filter(|s| !s.trim().is_empty());
    match who {
        Answerer::Api(conn) => {
            let mut messages = Vec::new();
            if let Some(s) = system {
                messages.push(serde_json::json!({ "role": "system", "content": s }));
            }
            messages.push(serde_json::json!({ "role": "user", "content": prompt }));
            talk(conn, &messages, shape)
        }
        Answerer::Installed { ai, model } => {
            let schema = shape.map(serde_json::Value::to_string);
            let said = crate::webui::ask_installed(ai, model.as_deref(), prompt, system, schema.as_deref())?;
            Ok(strip_think(&said).trim().to_string())
        }
    }
}

/// The service built for choosing: state and questions in, typed answers out
fn choose_direct(conn: &ModelConn, ask: &serde_json::Value) -> Result<serde_json::Value> {
    // The address is used exactly as it was typed. What lives at which path
    // is the far end's business, and writing a guess here would make this
    // work for one company and silently fail for the next
    let endpoint = conn.url.trim().to_string();
    let mut body = ask.clone();
    if let Some(map) = body.as_object_mut() {
        map.insert("model".into(), serde_json::Value::String(conn.model.clone()));
    }
    let agent = agent_for(conn.timeout, &endpoint);
    let mut req = agent.post(&endpoint);
    for (k, v) in &conn.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    let resp = req
        .send_json(&body)
        .map_err(|e| anyhow!(why_it_failed(&e, &endpoint, conn.timeout)))?;
    let v = answer_of(resp, &endpoint)?;
    v.get("answers")
        .cloned()
        .ok_or_else(|| anyhow!(crate::i18n::tp("err.choose.no_answers", &[("v", &v.to_string())])))
}

/// An ordinary model, told the same thing in words and held to the same shape
fn choose_by_words(
    who: &Answerer,
    ask: &serde_json::Value,
    questions: &serde_json::Map<String, serde_json::Value>,
) -> Result<serde_json::Value> {
    let mut props = serde_json::Map::new();
    for (name, q) in questions {
        let kind = q.get("type").and_then(serde_json::Value::as_str).unwrap_or("choice");
        let answer = match kind {
            "noul" => serde_json::json!({
                "type": "object",
                "properties": { "noul": { "type": "number", "minimum": 0, "maximum": 1 } },
                "required": ["noul"], "additionalProperties": false,
            }),
            // Both of the others pick one of a fixed set, so both are spelled
            // as an enum: a model that cannot name an answer outside the list
            // cannot invent one, which is the whole point of asking this way
            _ => {
                let field = if kind == "score" { "score" } else { "choice" };
                let mut fields = serde_json::Map::new();
                fields.insert(field.into(), serde_json::json!({ "enum": offered(q) }));
                fields.insert(
                    "confidence".into(),
                    serde_json::json!({ "type": "number", "minimum": 0, "maximum": 1 }),
                );
                serde_json::json!({
                    "type": "object",
                    "properties": fields,
                    "required": [field, "confidence"],
                    "additionalProperties": false,
                })
            }
        };
        props.insert(name.clone(), answer);
    }
    let required: Vec<String> = questions.keys().cloned().collect();
    let shape = serde_json::json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false,
    });
    let reply = text(who, &ask.to_string(), Some(crate::asking::CHOOSING), Some(&shape))?;
    // A model that ignored the shape still tends to put the object inside
    // something. Take the outermost object rather than refusing outright
    let body = reply
        .find('{')
        .and_then(|i| reply.rfind('}').map(|j| &reply[i..=j]))
        .unwrap_or(reply.as_str());
    serde_json::from_str(body)
        .with_context(|| crate::i18n::tp("err.choose.unreadable", &[("reply", &reply)]))
}

/// The answers a question allows, as plain strings
fn offered(q: &serde_json::Value) -> Vec<String> {
    match q.get("criteria") {
        // choice: a map of option -> what it means
        Some(serde_json::Value::Object(m)) => m.keys().cloned().collect(),
        // score: the levels, in order, answered by their position
        Some(serde_json::Value::Array(a)) => (1..=a.len()).map(|i| i.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// Refuse an answer that is not one of the ones offered.
///
/// Whoever answered, the caller is about to act on this. An option the
/// question never listed is not a decision, it is a typo with consequences
fn validate_answers(
    answers: &serde_json::Value,
    questions: &serde_json::Map<String, serde_json::Value>,
) -> Result<()> {
    for (name, q) in questions {
        let kind = q.get("type").and_then(serde_json::Value::as_str).unwrap_or("choice");
        let Some(a) = answers.get(name) else {
            return Err(anyhow!(crate::i18n::tp("err.choose.missing", &[("name", name)])));
        };
        if kind == "noul" {
            let ok = a
                .get("noul")
                .and_then(serde_json::Value::as_f64)
                .is_some_and(|n| (0.0..=1.0).contains(&n));
            if !ok {
                return Err(anyhow!(crate::i18n::tp("err.choose.missing", &[("name", name)])));
            }
            continue;
        }
        let field = if kind == "score" { "score" } else { "choice" };
        let picked = a.get(field).and_then(serde_json::Value::as_str).unwrap_or("");
        let allowed = offered(q);
        if allowed.is_empty() || !allowed.iter().any(|o| o == picked) {
            return Err(anyhow!(crate::i18n::tp(
                "err.choose.not_offered",
                &[("name", name), ("picked", picked), ("allowed", &allowed.join(", "))]
            )));
        }
    }
    Ok(())
}

/// Append an API's path (`/messages`, `/responses`) to a base URL, or use
/// the URL as it is when it already ends there or carries a query (a full
/// address, as Azure's are)
fn api_endpoint(base: &str, path: &str) -> String {
    let b = base.trim();
    if b.trim_end_matches('/').ends_with(path) || b.contains('?') {
        return b.trim_end_matches('/').to_string();
    }
    format!("{}{path}", b.trim_end_matches('/'))
}

fn chat_endpoint(base: &str) -> String {
    let b = base.trim();
    if b.contains("/chat/completions") || b.contains('?') {
        return b.to_string();
    }
    format!("{}/chat/completions", b.trim_end_matches('/'))
}

/// Strip the `<think>...</think>` block that reasoning models mix in (takes
/// everything after the last closing tag).
fn strip_think(s: &str) -> String {
    match s.rfind("</think>") {
        Some(i) => s[i + "</think>".len()..].to_string(),
        None => s.to_string(),
    }
}

/// The app's model connections, resolved (name -> address, headers, wait).
///
/// Swapped whole when the settings are read again. One list for every desk,
/// so a name here means the connection by that name wherever it is asked for
static PROVIDERS: Mutex<Option<HashMap<String, crate::config::ProviderConn>>> =
    Mutex::new(None);

/// Point it at the app's connections (see [`crate::config::app_providers`]).
pub fn use_connections(conns: HashMap<String, crate::config::ProviderConn>) {
    if let Ok(mut g) = PROVIDERS.lock() {
        *g = Some(conns);
    }
}

/// The connections registered, in name order
pub fn reaching() -> Vec<String> {
    let Ok(g) = PROVIDERS.lock() else {
        return Vec::new();
    };
    let mut names: Vec<String> = g.as_ref().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    names.sort();
    names
}

/// Whether this command line is a conversation with a model rather than a
/// program to run: `model <provider>/<model>`.
///
/// A tab of these runs nothing on this PC -- the turn is an exchange with a
/// server -- which is why it needs no working folder and starts no process
pub fn is_model_line(argv: &[String]) -> bool {
    argv.first().map(String::as_str) == Some("model")
}

/// Why a `model <provider>/<model>` line has no connection, in the words the
/// person reads. `None` when it is not such a line, or when it has one.
pub fn why_not(argv: &[String]) -> Option<String> {
    if !is_model_line(argv) {
        return None;
    }
    let line = argv.get(1).map(|s| s.trim()).unwrap_or_default();
    let Some((provider, _)) = line.split_once('/') else {
        return Some(crate::i18n::tp("err.model.bad_line", &[("line", line)]));
    };
    let known = PROVIDERS
        .lock()
        .ok()
        .is_some_and(|g| g.as_ref().is_some_and(|m| m.contains_key(provider)));
    (!known).then(|| crate::i18n::tp("err.model.unknown_provider", &[("name", provider)]))
}

/// The connection a `<connection>/<model>` name reaches, for the places that
/// hold such a name in a setting rather than on a tab's command line
pub fn conn_named(name: &str) -> Option<ModelConn> {
    let argv = vec!["model".to_string(), name.trim().to_string()];
    launch_for(&argv)
}

/// If this is `model <provider>/<model>`, the connection it names (None when
/// none is registered by that name). The model name may itself contain "/"
/// (Ollama tags), so split on the first "/" only.
pub fn launch_for(argv: &[String]) -> Option<ModelConn> {
    let g = PROVIDERS.lock().ok()?;
    conn_in(g.as_ref()?, argv)
}

/// The same, asked of a given list of connections -- what a tab is handed
/// again when the settings are read afresh
pub fn conn_in(
    conns: &HashMap<String, crate::config::ProviderConn>,
    argv: &[String],
) -> Option<ModelConn> {
    if !is_model_line(argv) {
        return None;
    }
    let (provider, model) = argv.get(1)?.trim().split_once('/')?;
    let conn = conns.get(provider)?.clone();
    Some(ModelConn {
        provider: provider.to_string(),
        url: conn.url,
        model: model.to_string(),
        headers: conn.headers,
        timeout: conn.timeout,
        speaks: conn.speaks,
        api: conn.api,
        max_choices: conn.max_choices,
        secret_headers: conn.secret_headers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn questions() -> serde_json::Map<String, serde_json::Value> {
        serde_json::json!({
            "operation": {
                "type": "choice",
                "criteria": { "CLICK": "press something", "DONE": "it is finished" },
            },
            "how_well": { "type": "score", "criteria": ["bad", "fine", "good"] },
            "is_signed_in": { "type": "noul" },
        })
        .as_object()
        .cloned()
        .unwrap()
    }

    /// Each AI installed on this PC answers a decision, and words, the way a
    /// conversational model does. Asks the real programs, on the account
    /// signed in here, so it is run by hand:
    ///     cargo test -p shikisha-core installed_ais_answer -- --ignored --nocapture
    #[test]
    #[ignore]
    fn installed_ais_answer() {
        let ask = serde_json::json!({
            "state": {"page": "A shop. The basket holds one book. There is a Checkout button."},
            "questions": {"operation": {"type": "choice", "criteria": {
                "CLICK_CHECKOUT": "press the Checkout button", "DONE": "the goal is met"},
                "instructions": "Goal: buy what is in the basket"}},
        });
        for name in ["@claude/haiku", "@codex", "@gemini"] {
            if crate::webui::assistant_ai(installed_named(name).map(|(a, _)| a).as_deref()).is_none() {
                continue;
            }
            let who = answerer_named(name).expect("an installed AI");
            let t = std::time::Instant::now();
            let answers = choose(&who, &ask).unwrap_or_else(|e| panic!("{name}: {e:#}"));
            println!("{name} chose {answers} in {:?}", t.elapsed());
            let t = std::time::Instant::now();
            let said = text(&who, "Write the word 'apple' and nothing else.", None, None)
                .unwrap_or_else(|e| panic!("{name}: {e:#}"));
            println!("{name} wrote {said:?} in {:?}", t.elapsed());
            assert!(said.to_lowercase().contains("apple"), "{name}: {said}");
        }
    }

    /// A question with more choices than a decision service takes is asked
    /// in heats and a final, and the answer is the one the whole question
    /// would have given. Here the stand-in service picks the highest number
    /// offered and refuses a question past the limit, the way Jev does
    #[test]
    fn a_question_too_big_for_the_service_is_asked_in_heats_and_a_final() {
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let service = |a: &serde_json::Value| -> Result<serde_json::Value> {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut out = serde_json::Map::new();
            for (name, q) in a["questions"].as_object().unwrap() {
                let keys = offered(q);
                assert!(keys.len() <= 255, "{name} was asked with {} choices", keys.len());
                let best = keys.iter().max_by_key(|k| k.parse::<u64>().unwrap_or(0)).unwrap().clone();
                out.insert(name.clone(), serde_json::json!({"choice": best, "confidence": 0.9}));
            }
            Ok(serde_json::Value::Object(out))
        };
        let many: serde_json::Map<String, serde_json::Value> = (1..=600)
            .map(|i| (i.to_string(), serde_json::json!({"element": format!("[{i}] link"), "on_screen": if i % 7 == 0 { "yes" } else { "no" }})))
            .collect();
        let ask = serde_json::json!({
            "state": {"page": "p"},
            "questions": {
                "operation": {"type": "choice", "criteria": {"CLICK": "click", "DONE": "done"}},
                "click_target": {"type": "choice", "criteria": many},
            },
        });
        let questions = ask["questions"].as_object().unwrap();
        let answers = choose_in_rounds(questions, &ask, 255, &service).expect("answered");
        assert_eq!(answers["click_target"]["choice"], "600", "the best of all 600, not of a piece of them");
        assert_eq!(answers["operation"]["choice"], "DONE");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1 + 3 + 1, "the small ones, three heats, one final");
        assert!(validate_answers(&answers, questions).is_ok());

        // What is on the screen races together
        let heats = in_heats(&many, 255);
        assert_eq!(heats.len(), 3);
        assert!(heats[0].iter().take(85).all(|k| k.parse::<u64>().unwrap() % 7 == 0), "{:?}", &heats[0][..5]);
        assert!(heats.iter().all(|h| h.len() <= 255));

        // A service whose limit was raised is asked in one go
        asked.store(0, std::sync::atomic::Ordering::SeqCst);
        let whole = |a: &serde_json::Value| -> Result<serde_json::Value> {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let q = &a["questions"]["click_target"];
            assert_eq!(offered(q).len(), 600, "asked in one piece");
            Ok(serde_json::json!({"click_target": {"choice": "600", "confidence": 1.0},
                                  "operation": {"choice": "DONE", "confidence": 1.0}}))
        };
        choose_in_rounds(questions, &ask, 1000, &whole).expect("answered");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);

        // Past the most any question may hold, nothing is asked at all
        let too_many: serde_json::Map<String, serde_json::Value> =
            (1..=MOST_CHOICES + 1).map(|i| (i.to_string(), serde_json::json!("x"))).collect();
        let who = Answerer::Installed { ai: "nobody".into(), model: None };
        let why = choose(&who, &serde_json::json!({"questions": {"t": {"type": "choice", "criteria": too_many}}}))
            .unwrap_err()
            .to_string();
        assert!(why.contains(&MOST_CHOICES.to_string()), "{why}");
    }

    /// A refusal is said in the far end's own words, wherever it put them
    #[test]
    fn a_refusal_says_what_the_far_end_said() {
        assert_eq!(refusal_said(r#"{"error": {"message": "state is too large"}}"#), "state is too large");
        assert_eq!(refusal_said(r#"{"detail": "model not found"}"#), "model not found");
        assert_eq!(refusal_said(r#"{"detail": [{"loc": ["body"], "msg": "field required"}]}"#), "field required");
        assert_eq!(refusal_said("Bad Request\n\n  nothing more"), "Bad Request nothing more");
        assert!(refusal_said(&"x".repeat(1000)).chars().count() <= 301);
    }

    /// An AI installed on this PC is named with the mark in front, and a
    /// connection never is: the two spellings cannot be taken for each other
    #[test]
    fn an_installed_ai_is_told_from_a_connection_by_its_mark() {
        assert_eq!(installed_named("@claude"), Some(("claude".into(), None)));
        assert_eq!(installed_named(" @codex/gpt-5-codex "), Some(("codex".into(), Some("gpt-5-codex".into()))));
        assert_eq!(installed_named("@gemini/"), Some(("gemini".into(), None)), "a slash with nothing after it names no model");
        assert_eq!(installed_named("claude/haiku"), None, "a connection called claude is a connection");
        assert_eq!(installed_named("@aider"), None, "an AI this program cannot ask is not an installed AI");
        assert!(answerer_named("@nobody").is_none(), "an unknown one is refused, not taken for a connection");
        assert!(matches!(
            answerer_named("@claude/haiku"),
            Some(Answerer::Installed { ref ai, model: Some(ref m) }) if ai == "claude" && m == "haiku"
        ));
        assert_eq!(shown_name("@claude/haiku"), "Claude Code / haiku");
        assert_eq!(shown_name("@codex"), "Codex CLI");
        assert_eq!(shown_name("deepseek/deepseek-chat"), "deepseek/deepseek-chat");
    }

    /// An answer is about to be acted on. One that names something the
    /// question never offered is not a decision -- it is a typo with
    /// consequences, and it is refused whoever produced it
    #[test]
    fn an_answer_outside_what_was_offered_is_refused() {
        let q = questions();
        let good = serde_json::json!({
            "operation": {"choice": "CLICK", "confidence": 0.9},
            "how_well": {"score": "2", "confidence": 0.5},
            "is_signed_in": {"noul": 0.8},
        });
        assert!(validate_answers(&good, &q).is_ok());

        let invented = serde_json::json!({
            "operation": {"choice": "LOG_IN", "confidence": 1.0},
            "how_well": {"score": "2", "confidence": 0.5},
            "is_signed_in": {"noul": 0.8},
        });
        let why = validate_answers(&invented, &q).unwrap_err().to_string();
        assert!(why.contains("LOG_IN"), "the refusal names what was answered: {why}");

        // A score is answered by which level, so a level that does not exist
        // is the same mistake wearing a number
        let past_the_end = serde_json::json!({
            "operation": {"choice": "DONE", "confidence": 1.0},
            "how_well": {"score": "4", "confidence": 0.5},
            "is_signed_in": {"noul": 0.8},
        });
        assert!(validate_answers(&past_the_end, &q).is_err());

        // Nothing at all for a question is not an answer either
        let short = serde_json::json!({ "operation": {"choice": "DONE", "confidence": 1.0} });
        assert!(validate_answers(&short, &q).is_err());

        // A yes/no outside 0..1 is not a probability
        let impossible = serde_json::json!({
            "operation": {"choice": "DONE", "confidence": 1.0},
            "how_well": {"score": "1", "confidence": 0.5},
            "is_signed_in": {"noul": 4.0},
        });
        assert!(validate_answers(&impossible, &q).is_err());
    }

    /// The decision, against a service that really answers it.
    ///
    /// Not run by default: it needs an endpoint, a key and a model, which are
    /// the person's own. What it proves is the part no offline test can --
    /// that what goes out is what the far end expects, and that what comes
    /// back fits through `validate_answers` without being coaxed.
    ///
    ///   SHIKISHA_PROBE_URL=... SHIKISHA_PROBE_KEY=... SHIKISHA_PROBE_MODEL=... \
    ///   SHIKISHA_PROBE_SPEAKS=choice \
    ///   cargo test -p shikisha-core choosing_for_real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn choosing_for_real() {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        let url = var("SHIKISHA_PROBE_URL");
        assert!(!url.is_empty(), "SHIKISHA_PROBE_URL is what this needs");
        let mut headers = HashMap::new();
        let key = var("SHIKISHA_PROBE_KEY");
        if !key.is_empty() {
            headers.insert("Authorization".to_string(), format!("Bearer {key}"));
        }
        let conn = ModelConn {
            provider: "probe".into(),
            url,
            model: var("SHIKISHA_PROBE_MODEL"),
            headers,
            timeout: Some(std::time::Duration::from_secs(30)),
            speaks: match var("SHIKISHA_PROBE_SPEAKS").as_str() {
                "choice" => crate::config::SPEAKS_CHOICE.to_string(),
                _ => crate::config::SPEAKS_CHAT.to_string(),
            },
            api: crate::config::api_named(Some(&var("SHIKISHA_PROBE_API"))).to_string(),
            max_choices: crate::config::DEFAULT_MAX_CHOICES,
            secret_headers: Vec::new(),
        };
        // A page with one empty box and one button, and a goal that can only
        // be met by typing first. Small enough to read, and the right answer
        // is not a matter of taste
        let ask = serde_json::json!({
            "state": {
                "page": { "text": "Search\nQuery\nSearch" },
                "elements": [
                    { "ref": 1, "role": "textbox", "name": "Query", "value": "", "can": ["fill", "click"] },
                    { "ref": 2, "role": "button", "name": "Search", "can": ["click"] },
                ],
                "done": [],
            },
            "questions": {
                "operation": {
                    "type": "choice",
                    "criteria": {
                        "CLICK": "Click an element.",
                        "TYPE": "Put text into a field.",
                        "DONE": "The goal is visibly satisfied.",
                    },
                    "instructions": { "goal": "Search for cats", "rules": "Advance the goal from the page as it is." },
                },
                "type_target": {
                    "type": "choice",
                    "criteria": { "1": { "element": "[1] textbox Query", "holds": "" } },
                    "instructions": { "goal": "Search for cats", "operation": "TYPE", "rules": "Pick the element." },
                },
            },
        });
        let began = std::time::Instant::now();
        // `choose` refuses an answer that was not one of the ones offered, so
        // getting here at all is the thing being proved: what went out was
        // what the far end expects, and what came back fits
        let answers = choose(&Answerer::Api(conn), &ask).expect("the decision came back unusable");
        let picked = answers["operation"]["choice"].as_str().unwrap_or_default();
        println!("{}ms -> {answers}", began.elapsed().as_millis());
        assert_eq!(answers["type_target"]["choice"].as_str(), Some("1"));
        // Whether it picked *well* is the model's business, not this code's --
        // a small model gets this wrong some of the time and is still being
        // driven correctly. Said out loud rather than asserted, so the probe
        // reports the quality of the model without failing over it
        match picked {
            "TYPE" => println!("picked the sensible move (the box is empty)"),
            other => println!("picked {other} — this model is not reliable for deciding"),
        }
    }

    /// What each kind of question allows, which is what an ordinary model is
    /// held to and what every answer is checked against. Both readings come
    /// from the same function, so the two can never drift apart
    #[test]
    fn the_answers_a_question_allows_are_read_the_same_way_everywhere() {
        let q = questions();
        assert_eq!(
            {
                let mut v = offered(&q["operation"]);
                v.sort();
                v
            },
            vec!["CLICK".to_string(), "DONE".to_string()]
        );
        // A score is answered by position, so the levels become 1..n
        assert_eq!(offered(&q["how_well"]), vec!["1", "2", "3"]);
        // A yes/no offers nothing to pick from; its answer is a number
        assert!(offered(&q["is_signed_in"]).is_empty());
    }

    /// A model line reaches the connection registered by that name and no
    /// other: the account behind a connection is billed for the work and
    /// handed the code, so a name nobody registered reaches nothing
    #[test]
    fn a_model_line_reaches_only_the_connection_of_its_name() {
        let line = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let conn = |url: &str| crate::config::ProviderConn {
            url: url.to_string(),
            api: crate::config::API_CHAT_COMPLETIONS.to_string(),
            headers: HashMap::new(),
            timeout: None,
            speaks: crate::config::SPEAKS_CHAT.to_string(),
            max_choices: crate::config::DEFAULT_MAX_CHOICES,
            secret_headers: Vec::new(),
        };
        let work: HashMap<_, _> = [("claude".to_string(), conn("https://work.example/v1"))].into();
        let mine: HashMap<_, _> = [("mine".to_string(), conn("http://localhost:11434/v1"))].into();
        let argv = line(&["model", "claude/sonnet"]);
        assert_eq!(conn_in(&work, &argv).map(|c| c.url), Some("https://work.example/v1".to_string()));
        assert!(conn_in(&mine, &argv).is_none(), "a destination of another name can be used");
        assert!(conn_in(&HashMap::new(), &argv).is_none(), "nothing registered, and it connects");
    }

    /// A model line with no connection is refused in its own words, never by
    /// going on to look for a program called "model".
    #[test]
    fn a_model_line_without_a_connection_says_why() {
        let line = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(why_not(&line(&["claude"])), None, "it meddles with lines other than model");
        assert!(why_not(&line(&["model", "no-slash"])).is_some(), "a line of the wrong shape passes silently");
        assert!(why_not(&line(&["model"])).is_some(), "an empty line passes silently");
    }

    #[test]
    fn endpoint_appends_or_keeps() {
        assert_eq!(
            chat_endpoint("https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/chat/completions"
        );
        assert_eq!(
            chat_endpoint("http://localhost:11434/v1/"),
            "http://localhost:11434/v1/chat/completions"
        );
        let full = "https://x.openai.azure.com/openai/deployments/g/chat/completions?api-version=2024";
        assert_eq!(chat_endpoint(full), full);
    }

    /// The same conversation over each of the three APIs, at a service that
    /// answers all three -- in words, with a shape, and as a second turn.
    /// Not run by default: it needs the person's own endpoint and key.
    ///
    ///   SHIKISHA_PROBE_URL=https://.../v1 SHIKISHA_PROBE_KEY=... SHIKISHA_PROBE_MODEL=... \
    ///   cargo test -p shikisha-core talking_for_real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn talking_for_real() {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        assert!(!var("SHIKISHA_PROBE_URL").is_empty(), "SHIKISHA_PROBE_URL is what this needs");
        for api in crate::config::APIS {
            let spec = crate::config::ProviderSpec {
                base_url: var("SHIKISHA_PROBE_URL"),
                api_key: Some(var("SHIKISHA_PROBE_KEY")),
                api: Some(api.to_string()),
                timeout_sec: Some(300),
                ..Default::default()
            };
            let p = crate::config::provider_conn(&spec, &|_| None).expect("a connection");
            let conn = ModelConn {
                provider: "probe".into(),
                url: p.url,
                model: var("SHIKISHA_PROBE_MODEL"),
                headers: p.headers,
                timeout: p.timeout,
                speaks: p.speaks,
                api: p.api,
                max_choices: p.max_choices,
                secret_headers: p.secret_headers,
            };
            let turn = |m: Vec<serde_json::Value>, shape: Option<&serde_json::Value>| {
                let t = std::time::Instant::now();
                let said = talk(&conn, &m, shape).unwrap_or_else(|e| panic!("{api}: {e:#}"));
                eprintln!("{api} ({:.1}s): {said}", t.elapsed().as_secs_f32());
                said
            };
            let said = turn(
                vec![
                    serde_json::json!({"role": "system", "content": "Answer in one word."}),
                    serde_json::json!({"role": "user", "content": "What colour is a clear daytime sky?"}),
                ],
                None,
            );
            assert!(said.to_lowercase().contains("blue"), "{api}: {said}");
            // A second turn: the conversation is replayed whole
            let said = turn(
                vec![
                    serde_json::json!({"role": "user", "content": "Remember the word kiwi."}),
                    serde_json::json!({"role": "assistant", "content": "I will remember kiwi."}),
                    serde_json::json!({"role": "user", "content": "Which word did I ask you to remember? One word."}),
                ],
                None,
            );
            assert!(said.to_lowercase().contains("kiwi"), "{api}: {said}");
            let shape = serde_json::json!({
                "type": "object",
                "properties": {"fruit": {"type": "string"}},
                "required": ["fruit"],
                "additionalProperties": false,
            });
            let said = turn(vec![serde_json::json!({"role": "user", "content": "Name one yellow fruit."})], Some(&shape));
            let v: serde_json::Value = serde_json::from_str(&said).unwrap_or_else(|e| panic!("{api}: {e} in {said}"));
            assert!(v.get("fruit").and_then(|f| f.as_str()).is_some_and(|f| !f.is_empty()), "{api}: {said}");
        }
    }

    /// Each API's path is put after the base URL once, and an address that
    /// already names it, or is whole with a query, is used as it is
    #[test]
    fn the_context_is_read_out_of_a_refusal() {
        let vllm = "max_tokens=4000000000 cannot be greater than max_model_len=1048576. Please request fewer output tokens.";
        assert_eq!(context_in(vllm), Some(1_048_576));
        assert_eq!(context_in("This model's maximum context length is 131072 tokens."), Some(131_072));
        assert_eq!(context_in("max_tokens must be at most 8192"), None);
    }

    #[test]
    fn each_api_is_reached_under_its_own_path() {
        assert_eq!(api_endpoint("https://api.example/v1", "/messages"), "https://api.example/v1/messages");
        assert_eq!(api_endpoint("https://api.example/v1/", "/responses"), "https://api.example/v1/responses");
        assert_eq!(api_endpoint("https://api.example/v1/messages/", "/messages"), "https://api.example/v1/messages");
        assert_eq!(api_endpoint("https://x.azure/openai/responses?api-version=1", "/responses"), "https://x.azure/openai/responses?api-version=1");
    }

    /// An answer asked for its shape in words is read for the JSON in it
    #[test]
    fn the_json_is_read_out_of_an_answer_asked_in_words() {
        assert_eq!(json_in(r#"{"a":1}"#).as_deref(), Some(r#"{"a":1}"#));
        assert_eq!(
            json_in("Sure! Here it is:\n```json\n{\"a\": [1, 2]}\n```").as_deref(),
            Some(r#"{"a": [1, 2]}"#)
        );
        assert_eq!(json_in(r#"[note] then {"a":1}"#).as_deref(), Some(r#"{"a":1}"#), "a bracket that is no JSON is passed");
        assert_eq!(json_in("no JSON here"), None);
    }

    /// The Messages API is handed its key in `x-api-key`; the other two as a
    /// bearer token. Headers written by hand are sent as written
    #[test]
    fn the_key_goes_where_each_api_reads_it() {
        let conn = |api: Option<&str>, headers: &[(&str, &str)]| {
            let spec = crate::config::ProviderSpec {
                base_url: "https://api.example/v1".into(),
                api_key: Some("k:s".into()),
                api: api.map(str::to_string),
                headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                ..Default::default()
            };
            crate::config::provider_conn(&spec, &|_| None).unwrap()
        };
        let m = conn(Some("messages"), &[]);
        assert_eq!((m.api.as_str(), m.headers.get("x-api-key").map(String::as_str)), ("messages", Some("k:s")));
        assert!(!m.headers.contains_key("Authorization"));
        for api in [None, Some("responses"), Some("chat_completions"), Some("something new")] {
            let c = conn(api, &[]);
            assert_eq!(c.headers.get("Authorization").map(String::as_str), Some("Bearer k:s"), "{api:?}");
        }
        assert_eq!(conn(Some("something new"), &[]).api, "chat_completions", "a name not known is the usual API");
        let own = conn(Some("messages"), &[("Authorization", "Bearer mine")]);
        assert_eq!((own.headers.len(), own.headers["Authorization"].as_str()), (1, "Bearer mine"));
    }

    #[test]
    fn models_endpoint_builds() {
        assert_eq!(
            models_endpoint("https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/models"
        );
        assert_eq!(
            models_endpoint("http://localhost:11434/v1/"),
            "http://localhost:11434/v1/models"
        );
        assert_eq!(models_endpoint("https://x/v1/models"), "https://x/v1/models");
        assert_eq!(
            models_endpoint("https://x/v1/chat/completions"),
            "https://x/v1/models"
        );
    }

    #[test]
    fn strip_think_keeps_answer() {
        assert_eq!(strip_think("<think>reasoning</think>Answer"), "Answer");
        assert_eq!(strip_think("no think here"), "no think here");
    }
}
