//! LLM integration for the "Highlight & Fix" loop.
//!
//! Given a [`tpt_nova_overlay::AiFixRequest`] (a viewport marquee plus the user's typed
//! instruction), an [`LlmClient`] produces an `AgentCommand` batch. The batch is applied
//! through the same bounded [`apply_commands`] path the control channel uses. Only
//! `AgentCommand`s are ever applied, so a model can move, spawn, or remove entities but
//! cannot touch engine internals or run code.
//!
//! Three clients are available:
//! - [`HeuristicLlm`]: offline, maps direction words to moves. The default.
//! - [`HttpLlm`] with [`Provider::Ollama`]: a local model served by Ollama.
//! - [`HttpLlm`] with [`Provider::OpenRouter`]: a hosted model through OpenRouter.
//!
//! The HTTP clients use the in-house [`crate::http`] module, with no external crates.
//! Choose one with environment variables; see
//! [`LlmSettings::from_env`].

use serde_json::{json, Value};

use crate::{apply_commands, AgentCommand, EntityRef, World};
use tpt_nova_overlay::AiFixRequest;

/// Default endpoint for a local Ollama server.
pub const DEFAULT_OLLAMA_ENDPOINT: &str = "http://localhost:11434";
/// Default endpoint for OpenRouter's chat completions API.
pub const DEFAULT_OPENROUTER_ENDPOINT: &str = "https://openrouter.ai/api/v1/chat/completions";

/// Errors from LLM configuration, completion, or command parsing.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("llm configuration error: {0}")]
    Config(String),
    #[error("llm client error: {0}")]
    Client(String),
    #[error("failed to parse agent commands from LLM output: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("fix request had no target entity")]
    NoEntity,
}

/// A pluggable completion client: text in, text out. How the model is reached is the
/// client's concern.
pub trait LlmClient: Send + Sync {
    /// Given a prompt, return the model's raw text response.
    fn complete(&self, prompt: &str) -> Result<String, LlmError>;

    /// Short name for status messages, such as `"ollama"`.
    fn name(&self) -> &'static str {
        "llm"
    }
}

/// Which service to call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// A local model served by Ollama.
    Ollama,
    /// A hosted model through OpenRouter. Needs an API key.
    OpenRouter,
}

impl Provider {
    /// Parse a provider name (`ollama` or `openrouter`, case-insensitive).
    pub fn parse(name: &str) -> Option<Provider> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ollama" => Some(Provider::Ollama),
            "openrouter" => Some(Provider::OpenRouter),
            _ => None,
        }
    }

    fn default_endpoint(self) -> &'static str {
        match self {
            Provider::Ollama => DEFAULT_OLLAMA_ENDPOINT,
            Provider::OpenRouter => DEFAULT_OPENROUTER_ENDPOINT,
        }
    }
}

/// Settings for an HTTP provider, read from the environment.
///
/// | Variable | Meaning |
/// |----------|---------|
/// | `NOVA_LLM_PROVIDER` | `ollama` or `openrouter`. Unset means no LLM (use the heuristic). |
/// | `NOVA_LLM_MODEL` | Required. For example `llama3.2`, or `openai/gpt-4o-mini` on OpenRouter. |
/// | `NOVA_LLM_ENDPOINT` | Optional override of the provider's default endpoint. |
/// | `NOVA_LLM_KEY` | Required for OpenRouter. Sent as a bearer token; never logged. |
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmSettings {
    pub provider: Provider,
    pub model: String,
    pub endpoint: String,
    pub api_key: Option<String>,
}

impl LlmSettings {
    /// Build settings from a variable lookup. Returns `Ok(None)` when no provider is
    /// configured. Pure, so it can be tested without touching the process environment.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, LlmError> {
        let non_empty = |key: &str| get(key).filter(|v| !v.trim().is_empty());
        let Some(provider_name) = non_empty("NOVA_LLM_PROVIDER") else {
            if non_empty("NOVA_LLM_ENDPOINT").is_some() || non_empty("NOVA_LLM_MODEL").is_some() {
                return Err(LlmError::Config(
                    "NOVA_LLM_ENDPOINT and NOVA_LLM_MODEL need NOVA_LLM_PROVIDER (ollama or openrouter)"
                        .to_string(),
                ));
            }
            return Ok(None);
        };
        let provider = Provider::parse(&provider_name).ok_or_else(|| {
            LlmError::Config(format!(
                "unknown NOVA_LLM_PROVIDER `{provider_name}` (use ollama or openrouter)"
            ))
        })?;
        let model = non_empty("NOVA_LLM_MODEL").ok_or_else(|| {
            LlmError::Config("NOVA_LLM_MODEL is required, for example llama3.2".to_string())
        })?;
        let api_key = non_empty("NOVA_LLM_KEY");
        if provider == Provider::OpenRouter && api_key.is_none() {
            return Err(LlmError::Config(
                "openrouter needs NOVA_LLM_KEY to be set".to_string(),
            ));
        }
        let endpoint = non_empty("NOVA_LLM_ENDPOINT")
            .unwrap_or_else(|| provider.default_endpoint().to_string());
        Ok(Some(LlmSettings {
            provider,
            model: model.trim().to_string(),
            endpoint: endpoint.trim().to_string(),
            api_key: api_key.map(|k| k.trim().to_string()),
        }))
    }

    /// Build settings from the process environment.
    pub fn from_env() -> Result<Option<Self>, LlmError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }
}

/// Request body for Ollama's `/api/chat` endpoint (non-streaming).
pub fn ollama_body(model: &str, prompt: &str) -> Value {
    json!({
        "model": model,
        "messages": [{ "role": "user", "content": prompt }],
        "stream": false,
    })
}

/// Request body for OpenRouter's chat completions endpoint.
pub fn openrouter_body(model: &str, prompt: &str) -> Value {
    json!({
        "model": model,
        "messages": [{ "role": "user", "content": prompt }],
    })
}

/// Read the reply text from an Ollama `/api/chat` response.
pub fn ollama_reply(response: &Value) -> Result<String, LlmError> {
    response
        .pointer("/message/content")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| LlmError::Client("ollama reply has no message.content".to_string()))
}

/// Read the reply text from an OpenRouter chat completions response.
pub fn openrouter_reply(response: &Value) -> Result<String, LlmError> {
    response
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            LlmError::Client("openrouter reply has no choices[0].message.content".to_string())
        })
}

/// Reads the reply text out of a provider's JSON response.
type ReplyReader = fn(&Value) -> Result<String, LlmError>;

/// Shorten a response body for an error message, so a long error page does not flood the log.
fn snippet(text: &str) -> String {
    let trimmed: String = text.chars().take(200).collect();
    trimmed.replace('\n', " ")
}

/// An HTTP client for one provider, built on the in-house [`crate::http`] module.
pub struct HttpLlm {
    settings: LlmSettings,
    timeout: std::time::Duration,
}

impl HttpLlm {
    /// Build a client. Local models can be slow, so the timeout is generous for Ollama.
    pub fn new(settings: LlmSettings) -> Result<Self, LlmError> {
        let timeout = match settings.provider {
            Provider::Ollama => std::time::Duration::from_secs(120),
            Provider::OpenRouter => std::time::Duration::from_secs(60),
        };
        Ok(HttpLlm { settings, timeout })
    }

    fn url(&self) -> String {
        match self.settings.provider {
            Provider::Ollama => {
                format!("{}/api/chat", self.settings.endpoint.trim_end_matches('/'))
            }
            Provider::OpenRouter => self.settings.endpoint.clone(),
        }
    }
}

impl LlmClient for HttpLlm {
    fn complete(&self, prompt: &str) -> Result<String, LlmError> {
        let (body, read_reply): (Value, ReplyReader) = match self.settings.provider {
            Provider::Ollama => (ollama_body(&self.settings.model, prompt), ollama_reply),
            Provider::OpenRouter => (
                openrouter_body(&self.settings.model, prompt),
                openrouter_reply,
            ),
        };
        let name = self.name();
        let response = crate::http::post_json(&crate::http::PostJson {
            url: &self.url(),
            body: &body.to_string(),
            bearer: self.settings.api_key.as_deref(),
            timeout: self.timeout,
        })
        .map_err(|e| LlmError::Client(format!("{name} request failed: {e}")))?;
        if !(200..300).contains(&response.status) {
            return Err(LlmError::Client(format!(
                "{name} returned HTTP {}: {}",
                response.status,
                snippet(&response.body)
            )));
        }
        let value: Value = serde_json::from_str(&response.body)?;
        read_reply(&value)
    }

    fn name(&self) -> &'static str {
        match self.settings.provider {
            Provider::Ollama => "ollama",
            Provider::OpenRouter => "openrouter",
        }
    }
}

/// Build the client named by the environment. `Ok(None)` means no provider is set, so
/// callers should use [`HeuristicLlm`].
pub fn client_from_env() -> Result<Option<Box<dyn LlmClient>>, LlmError> {
    match LlmSettings::from_env()? {
        None => Ok(None),
        Some(settings) => client_from_settings(settings),
    }
}

fn client_from_settings(settings: LlmSettings) -> Result<Option<Box<dyn LlmClient>>, LlmError> {
    Ok(Some(Box::new(HttpLlm::new(settings)?)))
}

/// Translate a direction word in `instruction` into a world-space translation delta
/// (1 unit per matched axis). Returns `None` when no direction is present.
fn direction_delta(instruction: &str) -> Option<(f32, f32, f32)> {
    let up = instruction.contains("up");
    let down = instruction.contains("down");
    let left = instruction.contains("left");
    let right = instruction.contains("right");
    if !up && !down && !left && !right {
        return None;
    }
    let mut d = (0.0f32, 0.0f32, 0.0f32);
    if up {
        d.1 += 1.0;
    }
    if down {
        d.1 -= 1.0;
    }
    if right {
        d.0 += 1.0;
    }
    if left {
        d.0 -= 1.0;
    }
    Some(d)
}

/// Find the first telemetry entity id (`e<index>#<generation>`) in `text`.
fn extract_first_entity_id(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'e' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == b'#' {
                let mut k = j + 1;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > j + 1 {
                    return Some(text[i..k].to_string());
                }
            }
        }
        i += 1;
    }
    None
}

/// Map a fix request's typed instruction to an `AgentCommand` batch offline. This is the
/// testable core of the heuristic path, and [`apply_fix_heuristic`] uses it directly.
pub fn fix_request_to_commands(req: &AiFixRequest) -> Result<Vec<AgentCommand>, LlmError> {
    let id = req.entity_ids.first().ok_or(LlmError::NoEntity)?.clone();
    match direction_delta(&req.instruction) {
        Some((dx, dy, dz)) => Ok(vec![AgentCommand::SetTransform {
            target: EntityRef::Id(id),
            translation: Some([dx, dy, dz]),
            rotation_euler_xyz: None,
            scale: None,
        }]),
        None => Ok(vec![]),
    }
}

/// An offline stand-in for a real model. It reads the entity and direction out of the
/// prompt and returns the `AgentCommand` JSON a real client would. The full fix loop runs
/// with zero network.
pub struct HeuristicLlm;

impl LlmClient for HeuristicLlm {
    fn complete(&self, prompt: &str) -> Result<String, LlmError> {
        let id = extract_first_entity_id(prompt).ok_or(LlmError::NoEntity)?;
        match direction_delta(prompt) {
            Some((dx, dy, dz)) => {
                let cmd = AgentCommand::SetTransform {
                    target: EntityRef::Id(id),
                    translation: Some([dx, dy, dz]),
                    rotation_euler_xyz: None,
                    scale: None,
                };
                Ok(serde_json::to_string(&[cmd])?)
            }
            None => Ok("[]".to_string()),
        }
    }

    fn name(&self) -> &'static str {
        "heuristic"
    }
}

/// Extract the first JSON array from `text`. Models often wrap the payload in prose or
/// markdown fences, so the array is found by its brackets.
pub fn parse_commands(text: &str) -> Result<Vec<AgentCommand>, LlmError> {
    let start = text
        .find('[')
        .ok_or_else(|| LlmError::Client("no JSON array found in LLM output".to_string()))?;
    let end = text
        .rfind(']')
        .ok_or_else(|| LlmError::Client("no JSON array found in LLM output".to_string()))?;
    if end < start {
        return Err(LlmError::Client(
            "no JSON array found in LLM output".to_string(),
        ));
    }
    Ok(serde_json::from_str(&text[start..=end])?)
}

/// Ask `client` for a command batch for `req`, without applying anything. The caller
/// decides whether to show it for review or apply it.
pub fn propose_fix(
    client: &dyn LlmClient,
    req: &AiFixRequest,
    context: &str,
) -> Result<Vec<AgentCommand>, LlmError> {
    let prompt = format!(
        "{}\n\nRelevant context:\n{}\n\nRespond with only a JSON array of AgentCommands. \
         Allowed ops: set_transform, set_rotation, spawn, despawn. Target entities by the \
         ids listed in the request.",
        req.prompt,
        context.trim()
    );
    let text = client.complete(&prompt)?;
    parse_commands(&text)
}

/// Apply a fix request by asking `client` for a batch and applying it through the bounded
/// [`apply_commands`] path. Returns the number of commands applied.
pub fn apply_fix_with_llm(
    world: &mut World,
    req: &AiFixRequest,
    client: &dyn LlmClient,
    context: &str,
) -> Result<usize, LlmError> {
    let commands = propose_fix(client, req, context)?;
    let n = commands.len();
    apply_commands(world, &commands).map_err(|e| LlmError::Client(e.to_string()))?;
    Ok(n)
}

/// Apply a fix request offline using the built-in heuristic (no network).
pub fn apply_fix_heuristic(world: &mut World, req: &AiFixRequest) -> Result<usize, LlmError> {
    let commands = fix_request_to_commands(req)?;
    let n = commands.len();
    apply_commands(world, &commands).map_err(|e| LlmError::Client(e.to_string()))?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tpt_nova_ecs::transform::{GlobalTransform, Transform};
    use tpt_nova_ecs::Vec3;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn no_provider_means_no_client() {
        assert!(matches!(LlmSettings::from_lookup(lookup(&[])), Ok(None)));
    }

    #[test]
    fn ollama_needs_only_a_model_and_uses_the_local_default() {
        let s = LlmSettings::from_lookup(lookup(&[
            ("NOVA_LLM_PROVIDER", "Ollama"),
            ("NOVA_LLM_MODEL", "llama3.2"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(s.provider, Provider::Ollama);
        assert_eq!(s.endpoint, DEFAULT_OLLAMA_ENDPOINT);
        assert_eq!(s.api_key, None);
    }

    #[test]
    fn openrouter_needs_a_key_and_uses_its_default_endpoint() {
        let missing_key = LlmSettings::from_lookup(lookup(&[
            ("NOVA_LLM_PROVIDER", "openrouter"),
            ("NOVA_LLM_MODEL", "openai/gpt-4o-mini"),
        ]));
        assert!(matches!(missing_key, Err(LlmError::Config(_))));

        let s = LlmSettings::from_lookup(lookup(&[
            ("NOVA_LLM_PROVIDER", "openrouter"),
            ("NOVA_LLM_MODEL", "openai/gpt-4o-mini"),
            ("NOVA_LLM_KEY", "test-key"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(s.endpoint, DEFAULT_OPENROUTER_ENDPOINT);
        assert_eq!(s.api_key.as_deref(), Some("test-key"));
    }

    #[test]
    fn model_is_required_and_unknown_providers_are_rejected() {
        assert!(matches!(
            LlmSettings::from_lookup(lookup(&[("NOVA_LLM_PROVIDER", "ollama")])),
            Err(LlmError::Config(_))
        ));
        assert!(matches!(
            LlmSettings::from_lookup(lookup(&[
                ("NOVA_LLM_PROVIDER", "gemini"),
                ("NOVA_LLM_MODEL", "x"),
            ])),
            Err(LlmError::Config(_))
        ));
    }

    #[test]
    fn endpoint_without_a_provider_is_an_error_not_a_silent_default() {
        assert!(matches!(
            LlmSettings::from_lookup(lookup(&[("NOVA_LLM_ENDPOINT", "http://x")])),
            Err(LlmError::Config(_))
        ));
    }

    #[test]
    fn request_bodies_have_the_expected_shape() {
        let o = ollama_body("llama3.2", "hi");
        assert_eq!(o["model"], "llama3.2");
        assert_eq!(o["stream"], false);
        assert_eq!(o["messages"][0]["content"], "hi");

        let r = openrouter_body("openai/gpt-4o-mini", "hi");
        assert_eq!(r["model"], "openai/gpt-4o-mini");
        assert_eq!(r["messages"][0]["role"], "user");
    }

    #[test]
    fn reply_extraction_reads_each_providers_shape() {
        let ollama = json!({"message": {"role": "assistant", "content": "[]"}});
        assert_eq!(ollama_reply(&ollama).unwrap(), "[]");
        assert!(ollama_reply(&json!({"error": "model not found"})).is_err());

        let openrouter = json!({"choices": [{"message": {"content": "[1]"}}]});
        assert_eq!(openrouter_reply(&openrouter).unwrap(), "[1]");
        assert!(openrouter_reply(&json!({"choices": []})).is_err());
    }

    #[test]
    fn parse_commands_finds_the_array_inside_prose() {
        let text = "Sure:\n```json\n[{\"op\":\"despawn\",\"target\":{\"Id\":\"e0#0\"}}]\n```";
        let cmds = parse_commands(text).unwrap();
        assert_eq!(cmds.len(), 1);
        assert!(parse_commands("no array here").is_err());
    }

    #[test]
    fn heuristic_maps_direction_to_translation() {
        let req = AiFixRequest {
            region: [0.4, 0.4, 0.1, 0.1],
            entity_ids: vec!["e0#0".to_string()],
            instruction: "move the highlighted cube up".to_string(),
            prompt: "FIX REQUEST\nEntities in region: e0#0\nInstruction: move up".to_string(),
        };
        let cmds = fix_request_to_commands(&req).unwrap();
        assert_eq!(cmds.len(), 1);
        match &cmds[0] {
            AgentCommand::SetTransform {
                target,
                translation,
                ..
            } => {
                assert_eq!(target, &EntityRef::Id("e0#0".to_string()));
                assert_eq!(translation, &Some([0.0, 1.0, 0.0]));
            }
            _ => panic!("expected SetTransform"),
        }
    }

    #[test]
    fn heuristic_client_completes_from_prompt() {
        let client = HeuristicLlm;
        let text = client
            .complete(
                "FIX REQUEST\nEntities in region: e2#0\nInstruction: move the cube left and down",
            )
            .unwrap();
        let cmds: Vec<AgentCommand> = serde_json::from_str(&text).unwrap();
        match &cmds[0] {
            AgentCommand::SetTransform { translation, .. } => {
                assert_eq!(translation, &Some([-1.0, -1.0, 0.0]));
            }
            _ => panic!("expected SetTransform"),
        }
    }

    #[test]
    fn empty_instruction_yields_no_commands() {
        let req = AiFixRequest {
            region: [0.0, 0.0, 0.1, 0.1],
            entity_ids: vec!["e0#0".to_string()],
            instruction: "make it prettier".to_string(),
            prompt: "FIX REQUEST\nEntities in region: e0#0".to_string(),
        };
        assert_eq!(fix_request_to_commands(&req).unwrap().len(), 0);
    }

    #[test]
    fn no_entity_yields_error() {
        let req = AiFixRequest {
            region: [0.0, 0.0, 0.1, 0.1],
            entity_ids: vec![],
            instruction: "up".to_string(),
            prompt: String::new(),
        };
        assert!(fix_request_to_commands(&req).is_err());
    }

    #[test]
    fn apply_fix_heuristic_moves_entity() {
        let mut world = World::new();
        let e = world.spawn();
        world.add_component(e, Transform::from_translation(Vec3::ZERO));
        world.add_component(e, GlobalTransform::identity());

        let req = AiFixRequest {
            region: [0.4, 0.4, 0.1, 0.1],
            entity_ids: vec![format!("{e}")],
            instruction: "move up".to_string(),
            prompt: format!("Entities in region: {e}"),
        };
        let n = apply_fix_heuristic(&mut world, &req).unwrap();
        assert_eq!(n, 1);
        let t = world.get_component::<Transform>(e).unwrap();
        assert!((t.translation.y - 1.0).abs() < 1e-4);
    }

    #[test]
    fn apply_fix_with_llm_parses_markdown_wrapped_array() {
        let mut world = World::new();
        let e = world.spawn();
        world.add_component(e, Transform::from_translation(Vec3::ZERO));
        world.add_component(e, GlobalTransform::identity());

        struct EchoClient {
            entity_id: String,
        }
        impl LlmClient for EchoClient {
            fn complete(&self, _prompt: &str) -> Result<String, LlmError> {
                let id = &self.entity_id;
                Ok(format!(
                    "Sure, here are the commands:\n```json\n[{{\"op\":\"set_transform\",\"target\":{{\"Id\":\"{id}\"}},\"translation\":[0.0,2.0,0.0],\"rotation_euler_xyz\":null,\"scale\":null}}]\n```"
                ))
            }
        }
        let client = EchoClient {
            entity_id: format!("{e}"),
        };
        let req = AiFixRequest {
            region: [0.0, 0.0, 0.1, 0.1],
            entity_ids: vec![format!("{e}")],
            instruction: String::new(),
            prompt: String::new(),
        };
        let n = apply_fix_with_llm(&mut world, &req, &client, "").unwrap();
        assert_eq!(n, 1);
        let t = world.get_component::<Transform>(e).unwrap();
        assert!((t.translation.y - 2.0).abs() < 1e-4);
    }
}

/// Network tests against a local mock server. They need no real model or key.
#[cfg(test)]
mod http_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serve one HTTP request with `status` and `body`. Returns the endpoint URL and a
    /// handle that yields the raw request text.
    fn serve_once(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status.to_string();
        let body = body.to_string();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if let Some(head_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&raw[..head_end]).to_lowercase();
                    let len = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if raw.len() >= head_end + 4 + len {
                        break;
                    }
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&raw).into_owned()
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn ollama_client_posts_to_api_chat_and_reads_the_reply() {
        let reply = json!({"message": {"role": "assistant", "content": "[]"}}).to_string();
        let (base, server) = serve_once("200 OK", &reply);
        let client = HttpLlm::new(LlmSettings {
            provider: Provider::Ollama,
            model: "llama3.2".into(),
            endpoint: base,
            api_key: None,
        })
        .unwrap();
        assert_eq!(client.complete("hello").unwrap(), "[]");
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /api/chat "), "got: {request}");
        assert!(request.contains("\"model\":\"llama3.2\""));
    }

    #[test]
    fn openrouter_client_sends_the_bearer_key_and_reads_choices() {
        let reply = json!({"choices": [{"message": {"content": "[]"}}]}).to_string();
        let (base, server) = serve_once("200 OK", &reply);
        let client = HttpLlm::new(LlmSettings {
            provider: Provider::OpenRouter,
            model: "openai/gpt-4o-mini".into(),
            endpoint: format!("{base}/api/v1/chat/completions"),
            api_key: Some("test-key".into()),
        })
        .unwrap();
        assert_eq!(client.complete("hello").unwrap(), "[]");
        let request = server.join().unwrap().to_lowercase();
        assert!(request.contains("authorization: bearer test-key"));
    }

    #[test]
    fn http_errors_are_reported_without_the_key() {
        let (base, server) = serve_once("401 Unauthorized", "{\"error\":\"bad key\"}");
        let client = HttpLlm::new(LlmSettings {
            provider: Provider::OpenRouter,
            model: "m".into(),
            endpoint: base,
            api_key: Some("super-secret".into()),
        })
        .unwrap();
        let err = client.complete("hello").unwrap_err().to_string();
        let _ = server.join();
        assert!(err.contains("HTTP 401"), "got: {err}");
        assert!(
            !err.contains("super-secret"),
            "the key must never appear in errors"
        );
    }
}
