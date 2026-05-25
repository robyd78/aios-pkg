use std::{
    fmt, fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::services::aisa_context::classify_diagnostic_kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisaProviderKind {
    Ollama,
}

impl AisaProviderKind {
    fn parse(value: &str) -> Result<Self, AisaProviderError> {
        match value.trim().to_lowercase().as_str() {
            "ollama" => Ok(Self::Ollama),
            other => Err(AisaProviderError::UnsupportedProvider(other.to_string())),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AisaProviderStatus {
    NotConfigured,
    Offline,
    Ready,
    Generating,
    Error(String),
}

impl AisaProviderStatus {
    pub fn label(&self) -> String {
        match self {
            Self::NotConfigured => "Not configured".to_string(),
            Self::Offline => "Offline".to_string(),
            Self::Ready => "Ready".to_string(),
            Self::Generating => "Generating".to_string(),
            Self::Error(reason) => format!("Error: {reason}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisaModelMode {
    Auto,
    Standard,
    DeepThink,
}

impl AisaModelMode {
    fn parse(value: &str) -> Result<Self, AisaProviderError> {
        match value
            .trim()
            .to_lowercase()
            .replace(['_', '-'], " ")
            .as_str()
        {
            "auto" => Ok(Self::Auto),
            "standard" => Ok(Self::Standard),
            "deep think" | "deepthink" | "deep" => Ok(Self::DeepThink),
            other => Err(AisaProviderError::InvalidConfig(format!(
                "unsupported default_mode `{other}`"
            ))),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Standard => "Standard",
            Self::DeepThink => "Deep Think",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Standard,
            Self::Standard => Self::DeepThink,
            Self::DeepThink => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisaModelProfile {
    Standard,
    DeepThink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisaProviderConfig {
    pub kind: AisaProviderKind,
    pub base_url: String,
    pub standard_model: String,
    pub deep_think_model: String,
    pub default_mode: AisaModelMode,
    pub timeout_seconds: u64,
}

impl AisaProviderConfig {
    pub fn config_path() -> Result<PathBuf, AisaProviderError> {
        let Some(config_dir) = dirs::config_dir() else {
            return Err(AisaProviderError::InvalidConfig(
                "Could not determine the user config directory.".to_string(),
            ));
        };
        Ok(config_dir.join("aios").join("aisa.toml"))
    }

    pub fn load() -> Result<Self, AisaProviderError> {
        Self::load_at_path(&Self::config_path()?)
    }

    pub fn load_at_path(path: &Path) -> Result<Self, AisaProviderError> {
        let data = fs::read_to_string(path).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                AisaProviderError::ConfigMissing { path: path.into() }
            } else {
                AisaProviderError::InvalidConfig(format!(
                    "Could not read {}: {err}",
                    path.display()
                ))
            }
        })?;
        RawAisaProviderConfig::from_toml(&data)
    }

    pub fn model_for_profile(&self, profile: AisaModelProfile) -> &str {
        match profile {
            AisaModelProfile::Standard => &self.standard_model,
            AisaModelProfile::DeepThink => &self.deep_think_model,
        }
    }

    pub fn select_profile(&self, mode: AisaModelMode, prompt: &str) -> AisaModelProfile {
        match mode {
            AisaModelMode::Auto => route_model_profile(prompt),
            AisaModelMode::Standard => AisaModelProfile::Standard,
            AisaModelMode::DeepThink => AisaModelProfile::DeepThink,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawAisaProviderConfig {
    provider: String,
    base_url: Option<String>,
    model: Option<String>,
    standard_model: Option<String>,
    deep_think_model: Option<String>,
    default_mode: Option<String>,
    timeout_seconds: Option<u64>,
}

impl RawAisaProviderConfig {
    fn from_toml(data: &str) -> Result<AisaProviderConfig, AisaProviderError> {
        let raw: Self = toml::from_str(data)
            .map_err(|err| AisaProviderError::InvalidConfig(err.to_string()))?;
        let kind = AisaProviderKind::parse(&raw.provider)?;
        let base_url = raw
            .base_url
            .map(|value| value.trim().trim_end_matches('/').to_string())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AisaProviderError::InvalidConfig("`base_url` is required.".to_string())
            })?;
        let legacy_model = raw.model.map(|value| value.trim().to_string());
        let standard_model = raw
            .standard_model
            .or(legacy_model)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AisaProviderError::InvalidConfig(
                    "`standard_model` is required, or provide legacy `model`.".to_string(),
                )
            })?;
        let deep_think_model = raw
            .deep_think_model
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| standard_model.clone());
        let default_mode = raw
            .default_mode
            .as_deref()
            .map(AisaModelMode::parse)
            .transpose()?
            .unwrap_or(AisaModelMode::Auto);
        let timeout_seconds = raw.timeout_seconds.unwrap_or(180).max(1);

        Ok(AisaProviderConfig {
            kind,
            base_url,
            standard_model,
            deep_think_model,
            default_mode,
            timeout_seconds,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisaProviderRequest {
    pub prompt: String,
    pub context_prompt: Option<String>,
    pub model: String,
    pub profile: AisaModelProfile,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisaProviderResponse {
    pub text: String,
    pub model: String,
    pub profile: AisaModelProfile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AisaStreamEvent {
    Started,
    Chunk(String),
    Finished,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AisaProviderError {
    ConfigMissing { path: PathBuf },
    InvalidConfig(String),
    UnsupportedProvider(String),
    Offline(String),
    Provider(String),
    Timeout(String),
    MalformedResponse(String),
}

impl AisaProviderError {
    pub fn status(&self) -> AisaProviderStatus {
        match self {
            Self::ConfigMissing { .. } => AisaProviderStatus::NotConfigured,
            Self::Offline(_) => AisaProviderStatus::Offline,
            Self::InvalidConfig(reason)
            | Self::UnsupportedProvider(reason)
            | Self::Provider(reason)
            | Self::Timeout(reason)
            | Self::MalformedResponse(reason) => AisaProviderStatus::Error(reason.clone()),
        }
    }

    pub fn user_message(&self) -> String {
        match self {
            Self::ConfigMissing { path } => format!(
                "Aisa provider is not configured yet.\nCreate {} with:\nprovider = \"ollama\"\nbase_url = \"http://127.0.0.1:11434\"\nstandard_model = \"qwen2.5-coder:7b\"\ndeep_think_model = \"gpt-oss:20b\"\ndefault_mode = \"auto\"\ntimeout_seconds = 180",
                path.display()
            ),
            Self::InvalidConfig(reason) => format!("Aisa provider config is invalid: {reason}"),
            Self::UnsupportedProvider(provider) => {
                format!("Aisa provider `{provider}` is not supported yet.")
            }
            Self::Offline(reason) => format!("Aisa local provider is offline: {reason}"),
            Self::Provider(reason) => format!("Aisa provider error: {reason}"),
            Self::Timeout(reason) => format!("Aisa provider timed out: {reason}"),
            Self::MalformedResponse(reason) => {
                format!("Aisa provider returned a malformed response: {reason}")
            }
        }
    }
}

impl fmt::Display for AisaProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.user_message())
    }
}

impl std::error::Error for AisaProviderError {}

pub trait AisaProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn check_health(&self) -> Result<(), AisaProviderError>;
    #[allow(dead_code)]
    fn send_prompt(
        &self,
        request: AisaProviderRequest,
    ) -> Result<AisaProviderResponse, AisaProviderError>;
    fn stream_prompt(
        &self,
        request: AisaProviderRequest,
        events: Sender<AisaStreamEvent>,
    ) -> Result<(), AisaProviderError>;
}

#[derive(Debug, Clone)]
pub struct OllamaProvider {
    config: AisaProviderConfig,
}

impl OllamaProvider {
    pub fn new(config: AisaProviderConfig) -> Self {
        Self { config }
    }

    fn agent(&self) -> ureq::Agent {
        let timeout = Duration::from_secs(self.config.timeout_seconds);
        ureq::AgentBuilder::new()
            .timeout_connect(timeout)
            .timeout_read(timeout)
            .timeout_write(timeout)
            .build()
    }

    fn generate_url(&self) -> String {
        format!("{}/api/generate", self.config.base_url)
    }
}

impl AisaProvider for OllamaProvider {
    fn name(&self) -> &'static str {
        "Ollama"
    }

    fn check_health(&self) -> Result<(), AisaProviderError> {
        let tags_url = format!("{}/api/tags", self.config.base_url);
        self.agent()
            .get(&tags_url)
            .call()
            .map(|_| ())
            .map_err(map_ureq_error)
    }

    fn send_prompt(
        &self,
        request: AisaProviderRequest,
    ) -> Result<AisaProviderResponse, AisaProviderError> {
        let body = OllamaGenerateRequest {
            model: request.model.clone(),
            prompt: provider_prompt(&request).to_string(),
            stream: false,
        };
        let response = self
            .agent()
            .post(&self.generate_url())
            .set("Content-Type", "application/json")
            .send_json(serde_json::to_value(body).map_err(|err| {
                AisaProviderError::InvalidConfig(format!("Could not encode request: {err}"))
            })?)
            .map_err(map_ureq_error)?;
        let text = response.into_string().map_err(|err| {
            AisaProviderError::MalformedResponse(format!("Could not read response body: {err}"))
        })?;
        parse_ollama_generate_response(&text).map(|response| AisaProviderResponse {
            text: response.text,
            model: request.model,
            profile: request.profile,
        })
    }

    fn stream_prompt(
        &self,
        request: AisaProviderRequest,
        events: Sender<AisaStreamEvent>,
    ) -> Result<(), AisaProviderError> {
        let body = OllamaGenerateRequest {
            model: request.model.clone(),
            prompt: provider_prompt(&request).to_string(),
            stream: true,
        };
        let response = self
            .agent()
            .post(&self.generate_url())
            .set("Content-Type", "application/json")
            .send_json(serde_json::to_value(body).map_err(|err| {
                AisaProviderError::InvalidConfig(format!("Could not encode request: {err}"))
            })?)
            .map_err(map_ureq_error)?;

        let reader = BufReader::new(response.into_reader());
        for line in reader.lines() {
            let line = line.map_err(|err| {
                AisaProviderError::MalformedResponse(format!("Could not read stream line: {err}"))
            })?;
            let Some(event) = parse_ollama_stream_line(&line)? else {
                continue;
            };
            let finished = matches!(event, AisaStreamEvent::Finished);
            if events.send(event).is_err() {
                return Ok(());
            }
            if finished {
                return Ok(());
            }
        }

        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct OllamaGenerateRequest {
    model: String,
    prompt: String,
    stream: bool,
}

#[derive(Debug, Deserialize)]
struct OllamaGenerateResponse {
    response: Option<String>,
    error: Option<String>,
    done: Option<bool>,
}

#[allow(dead_code)]
pub fn parse_ollama_generate_response(
    data: &str,
) -> Result<AisaProviderResponse, AisaProviderError> {
    let parsed: OllamaGenerateResponse = serde_json::from_str(data)
        .map_err(|err| AisaProviderError::MalformedResponse(err.to_string()))?;
    if let Some(error) = parsed.error.filter(|value| !value.trim().is_empty()) {
        return Err(AisaProviderError::Provider(error));
    }
    let text = parsed
        .response
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            AisaProviderError::MalformedResponse("missing `response` field".to_string())
        })?;
    Ok(AisaProviderResponse {
        text,
        model: String::new(),
        profile: AisaModelProfile::Standard,
    })
}

pub fn route_model_profile(prompt: &str) -> AisaModelProfile {
    if classify_diagnostic_kind(prompt).is_diagnostic() {
        return AisaModelProfile::DeepThink;
    }

    let prompt = prompt.to_lowercase();
    let deep_keywords = [
        "debug",
        "diagnose",
        "error",
        "stack trace",
        "panic",
        "rust",
        "code",
        "compile",
        "install failed",
        "driver",
        "nvidia",
        "wayfire glitch",
        "agent",
        "plan",
        "architecture",
    ];

    if deep_keywords.iter().any(|keyword| prompt.contains(keyword)) {
        AisaModelProfile::DeepThink
    } else {
        AisaModelProfile::Standard
    }
}

pub fn parse_ollama_stream_line(data: &str) -> Result<Option<AisaStreamEvent>, AisaProviderError> {
    let data = data.trim();
    if data.is_empty() {
        return Ok(None);
    }

    let parsed: OllamaGenerateResponse = serde_json::from_str(data)
        .map_err(|err| AisaProviderError::MalformedResponse(err.to_string()))?;
    if let Some(error) = parsed.error.filter(|value| !value.trim().is_empty()) {
        return Err(AisaProviderError::Provider(error));
    }
    if parsed.done.unwrap_or(false) {
        return Ok(Some(AisaStreamEvent::Finished));
    }
    if let Some(chunk) = parsed.response {
        return Ok(Some(AisaStreamEvent::Chunk(chunk)));
    }

    Err(AisaProviderError::MalformedResponse(
        "stream line missing `response` or `done`".to_string(),
    ))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct AisaProviderService;

impl AisaProviderService {
    pub fn load_config(&self) -> Result<AisaProviderConfig, AisaProviderError> {
        AisaProviderConfig::load()
    }

    pub fn provider_for_config(
        &self,
        config: AisaProviderConfig,
    ) -> Box<dyn AisaProvider + Send + Sync> {
        match config.kind {
            AisaProviderKind::Ollama => Box::new(OllamaProvider::new(config)),
        }
    }
}

#[allow(dead_code)]
pub fn spawn_provider_request_with_config(
    config: AisaProviderConfig,
    request: AisaProviderRequest,
) -> Receiver<Result<AisaProviderResponse, AisaProviderError>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let service = AisaProviderService;
        let provider = service.provider_for_config(config);
        let _provider_name = provider.name();
        let result = provider
            .check_health()
            .and_then(|_| provider.send_prompt(request));
        let _ = tx.send(result);
    });
    rx
}

pub fn spawn_provider_stream_with_config(
    config: AisaProviderConfig,
    request: AisaProviderRequest,
) -> Receiver<AisaStreamEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let service = AisaProviderService;
        let provider = service.provider_for_config(config);
        let _provider_name = provider.name();
        let result = provider.check_health().and_then(|_| {
            let _ = tx.send(AisaStreamEvent::Started);
            provider.stream_prompt(request, tx.clone())
        });
        if let Err(err) = result {
            let _ = tx.send(AisaStreamEvent::Error(err.user_message()));
        }
    });
    rx
}

fn provider_prompt(request: &AisaProviderRequest) -> &str {
    request.context_prompt.as_deref().unwrap_or(&request.prompt)
}

fn map_ureq_error(err: ureq::Error) -> AisaProviderError {
    match err {
        ureq::Error::Status(status, response) => {
            let body = response.into_string().unwrap_or_default();
            if body.trim().is_empty() {
                AisaProviderError::Provider(format!("HTTP {status}"))
            } else if let Ok(parsed) = serde_json::from_str::<OllamaGenerateResponse>(&body) {
                if let Some(error) = parsed.error {
                    AisaProviderError::Provider(error)
                } else {
                    AisaProviderError::Provider(format!("HTTP {status}: {body}"))
                }
            } else {
                AisaProviderError::Provider(format!("HTTP {status}: {body}"))
            }
        }
        ureq::Error::Transport(transport) => {
            let reason = transport.to_string();
            if reason.to_lowercase().contains("timed out") {
                AisaProviderError::Timeout(reason)
            } else {
                AisaProviderError::Offline(reason)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn parses_valid_ollama_config_with_model_profiles() {
        let file = NamedTempFile::new().unwrap();
        fs::write(
            file.path(),
            r#"
provider = "ollama"
base_url = "http://127.0.0.1:11434/"
standard_model = "qwen2.5-coder:7b"
deep_think_model = "gpt-oss:20b"
default_mode = "auto"
timeout_seconds = 180
"#,
        )
        .unwrap();

        let config = AisaProviderConfig::load_at_path(file.path()).unwrap();

        assert_eq!(config.kind, AisaProviderKind::Ollama);
        assert_eq!(config.base_url, "http://127.0.0.1:11434");
        assert_eq!(config.standard_model, "qwen2.5-coder:7b");
        assert_eq!(config.deep_think_model, "gpt-oss:20b");
        assert_eq!(config.default_mode, AisaModelMode::Auto);
        assert_eq!(config.timeout_seconds, 180);
    }

    #[test]
    fn legacy_model_config_falls_back_to_standard_model() {
        let config = RawAisaProviderConfig::from_toml(
            r#"
provider = "ollama"
base_url = "http://127.0.0.1:11434"
model = "llama3.2"
"#,
        )
        .unwrap();

        assert_eq!(config.standard_model, "llama3.2");
        assert_eq!(config.deep_think_model, "llama3.2");
        assert_eq!(config.default_mode, AisaModelMode::Auto);
        assert_eq!(config.timeout_seconds, 180);
    }

    #[test]
    fn reports_missing_config() {
        let path = PathBuf::from("/tmp/aios-aisa-provider-missing-test.toml");
        let err = AisaProviderConfig::load_at_path(&path).unwrap_err();
        assert!(matches!(err, AisaProviderError::ConfigMissing { .. }));
        assert_eq!(err.status(), AisaProviderStatus::NotConfigured);
    }

    #[test]
    fn rejects_unsupported_provider() {
        let err = RawAisaProviderConfig::from_toml(
            r#"
provider = "openai"
base_url = "http://127.0.0.1:11434"
model = "gpt"
"#,
        )
        .unwrap_err();

        assert_eq!(
            err,
            AisaProviderError::UnsupportedProvider("openai".to_string())
        );
    }

    #[test]
    fn parses_ollama_response_text() {
        let response = parse_ollama_generate_response(
            r#"{"model":"llama3.2","response":"Hello from Aisa.","done":true}"#,
        )
        .unwrap();

        assert_eq!(response.text, "Hello from Aisa.");
    }

    #[test]
    fn maps_ollama_error_response() {
        let err = parse_ollama_generate_response(
            r#"{"error":"model 'missing' not found, try pulling it first"}"#,
        )
        .unwrap_err();

        assert_eq!(
            err,
            AisaProviderError::Provider("model 'missing' not found, try pulling it first".into())
        );
    }

    #[test]
    fn rejects_malformed_ollama_response() {
        let err = parse_ollama_generate_response(r#"{"done":true}"#).unwrap_err();

        assert!(matches!(err, AisaProviderError::MalformedResponse(_)));
    }

    #[test]
    fn parses_ollama_stream_chunk() {
        let event =
            parse_ollama_stream_line(r#"{"model":"llama3.2","response":"Hello","done":false}"#)
                .unwrap();

        assert_eq!(event, Some(AisaStreamEvent::Chunk("Hello".to_string())));
    }

    #[test]
    fn parses_ollama_stream_finished() {
        let event =
            parse_ollama_stream_line(r#"{"model":"llama3.2","response":"","done":true}"#).unwrap();

        assert_eq!(event, Some(AisaStreamEvent::Finished));
    }

    #[test]
    fn maps_ollama_stream_error_response() {
        let err = parse_ollama_stream_line(r#"{"error":"model missing"}"#).unwrap_err();

        assert_eq!(
            err,
            AisaProviderError::Provider("model missing".to_string())
        );
    }

    #[test]
    fn rejects_malformed_ollama_stream_line() {
        let err = parse_ollama_stream_line(r#"{"model":"llama3.2"}"#).unwrap_err();

        assert!(matches!(err, AisaProviderError::MalformedResponse(_)));
    }

    #[test]
    fn provider_request_prefers_context_prompt() {
        let request = AisaProviderRequest {
            prompt: "plain user prompt".to_string(),
            context_prompt: Some("system\nruntime\nuser prompt".to_string()),
            model: "qwen2.5-coder:7b".to_string(),
            profile: AisaModelProfile::Standard,
        };

        assert_eq!(provider_prompt(&request), "system\nruntime\nuser prompt");
    }

    #[test]
    fn auto_routing_selects_deep_think_for_hard_prompts() {
        assert_eq!(
            route_model_profile("diagnose this Wayfire glitch and NVIDIA driver error"),
            AisaModelProfile::DeepThink
        );
        assert_eq!(
            route_model_profile("write a Rust architecture plan"),
            AisaModelProfile::DeepThink
        );
    }

    #[test]
    fn auto_routing_escalates_diagnostic_logs_to_deep_think() {
        assert_eq!(
            route_model_profile("WARN: compositor failed:\nthread 'main' panicked"),
            AisaModelProfile::DeepThink
        );
        assert_eq!(
            route_model_profile("error[E0308]: mismatched types\n --> src/main.rs:2"),
            AisaModelProfile::DeepThink
        );
    }

    #[test]
    fn auto_routing_selects_standard_for_casual_prompts() {
        assert_eq!(
            route_model_profile("What is AIOS Hub?"),
            AisaModelProfile::Standard
        );
    }

    #[test]
    fn config_selects_model_for_mode() {
        let config = RawAisaProviderConfig::from_toml(
            r#"
provider = "ollama"
base_url = "http://127.0.0.1:11434"
standard_model = "qwen2.5-coder:7b"
deep_think_model = "gpt-oss:20b"
"#,
        )
        .unwrap();

        let standard = config.select_profile(AisaModelMode::Standard, "diagnose an error");
        let deep = config.select_profile(AisaModelMode::DeepThink, "hello");
        let auto = config.select_profile(AisaModelMode::Auto, "compile error");

        assert_eq!(standard, AisaModelProfile::Standard);
        assert_eq!(config.model_for_profile(standard), "qwen2.5-coder:7b");
        assert_eq!(deep, AisaModelProfile::DeepThink);
        assert_eq!(config.model_for_profile(deep), "gpt-oss:20b");
        assert_eq!(auto, AisaModelProfile::DeepThink);
    }
}
