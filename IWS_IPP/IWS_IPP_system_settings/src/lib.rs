#![forbid(unsafe_code)]

pub mod authority_management;

use std::path::PathBuf;

use iws_llm::providers::{ApiType, ProviderKind, ReasoningEffort, ReasoningEffortFormat};
use iws_utility::secret::SecretReference;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeploymentSettings {
    pub settings_version: u32,
    pub profile_id: String,
    pub ipp_definition_path: PathBuf,
    pub agent_manifest_path: PathBuf,
    pub data_directory: PathBuf,
    pub server: LocalServerSettings,
    pub limits: ResourceLimits,
    pub model: ModelBindingSettings,
    #[serde(default)]
    pub env_file: Option<PathBuf>,
    #[serde(default)]
    pub agents: Vec<AgentBindingSettings>,
    #[serde(default)]
    pub entry_channel: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentBindingSettings {
    pub kind: String,
    pub mode: String,
    pub manifest_path: PathBuf,
    pub workspace_root: PathBuf,
    #[serde(default)]
    pub allow_write: bool,
    #[serde(default)]
    pub allow_shell: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderSettings {
    pub provider: ProviderKind,
    pub model_id: String,
    #[serde(default)]
    pub api_type: ApiType,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub credential_ref: Option<SecretReference>,
    pub timeout_ms: u64,
    pub max_response_bytes: usize,
    pub max_input_bytes: usize,
    pub max_output_tokens: u32,
    #[serde(default = "default_true")]
    pub tool_calling: bool,
    #[serde(default)]
    pub vision: bool,
    #[serde(default)]
    pub thinking: bool,
    #[serde(default)]
    pub supports_reasoning_effort: Vec<ReasoningEffort>,
    #[serde(default)]
    pub reasoning_effort_format: Option<ReasoningEffortFormat>,
    #[serde(default)]
    pub default_reasoning_effort: Option<ReasoningEffort>,
    pub input_cost_per_1k_tokens_usd: f64,
    pub output_cost_per_1k_tokens_usd: f64,
    #[serde(default = "default_true")]
    pub pricing_known: bool,
    pub pricing_ref: String,
    #[serde(default)]
    pub structured_output: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LocalServerSettings {
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLimits {
    pub max_request_bytes: usize,
    pub max_pending_requests: usize,
    pub max_concurrent_tasks: usize,
    pub default_timeout_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelBindingSettings {
    Deterministic,
    Provider(ProviderSettings),
    OpenAiCompatible {
        endpoint: String,
        model_id: String,
        credential_ref: SecretReference,
        timeout_ms: u64,
        max_response_bytes: usize,
        max_input_bytes: usize,
        max_output_tokens: u32,
        input_cost_per_1k_tokens_usd: f64,
        output_cost_per_1k_tokens_usd: f64,
        pricing_ref: String,
        structured_output: bool,
    },
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum SettingsError {
    #[error("agent bindings require a known family/mode and nonempty manifest/workspace paths")]
    InvalidAgentBinding,
    #[error("unsupported settings_version {0}; expected 1")]
    UnsupportedVersion(u32),
    #[error("{0} must not be empty")]
    EmptyField(&'static str),
    #[error("server host must be a loopback IP address or localhost")]
    NonLoopbackHost,
    #[error("{0} must be greater than zero")]
    ZeroLimit(&'static str),
    #[error("model endpoint must be an absolute HTTP(S) URL without user info, query, or fragment")]
    InvalidModelEndpoint,
    #[error("remote model endpoints must use HTTPS")]
    InsecureRemoteModelEndpoint,
    #[error("model binding values must not be empty")]
    EmptyModelBinding,
    #[error("deployment settings must be a TOML table")]
    RootMustBeTable,
    #[error("unknown field {field:?} in {section}")]
    UnknownField { section: String, field: String },
}

impl DeploymentSettings {
    pub fn parse_toml(source: &str) -> Result<Self, SettingsParseError> {
        let document: toml::Value = toml::from_str(source)?;
        validate_configuration_keys(&document)?;
        let settings: Self = toml::from_str(source)?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.settings_version != 1 {
            return Err(SettingsError::UnsupportedVersion(self.settings_version));
        }
        if self.profile_id.trim().is_empty() {
            return Err(SettingsError::EmptyField("profile_id"));
        }
        if self.ipp_definition_path.as_os_str().is_empty() {
            return Err(SettingsError::EmptyField("ipp_definition_path"));
        }
        if self.agent_manifest_path.as_os_str().is_empty() {
            return Err(SettingsError::EmptyField("agent_manifest_path"));
        }
        if self.data_directory.as_os_str().is_empty() {
            return Err(SettingsError::EmptyField("data_directory"));
        }
        if !is_loopback_host(&self.server.host) {
            return Err(SettingsError::NonLoopbackHost);
        }
        for (name, value) in [
            ("max_request_bytes", self.limits.max_request_bytes),
            ("max_pending_requests", self.limits.max_pending_requests),
            ("max_concurrent_tasks", self.limits.max_concurrent_tasks),
            (
                "default_timeout_ms",
                self.limits.default_timeout_ms as usize,
            ),
        ] {
            if value == 0 {
                return Err(SettingsError::ZeroLimit(name));
            }
        }
        if self.server.port == 0 {
            return Err(SettingsError::ZeroLimit("server.port"));
        }

        for agent in &self.agents {
            if !["claude", "codex", "copilot", "grok"].contains(&agent.kind.as_str())
                || !["ask", "edit", "agent", "plan"].contains(&agent.mode.as_str())
                || agent.manifest_path.as_os_str().is_empty()
                || agent.workspace_root.as_os_str().is_empty()
            {
                return Err(SettingsError::InvalidAgentBinding);
            }
        }
        if let ModelBindingSettings::Provider(binding) = &self.model {
            if binding.model_id.trim().is_empty()
                || binding.timeout_ms == 0
                || binding.max_input_bytes == 0
                || binding.max_response_bytes == 0
                || binding.max_output_tokens == 0
                || binding.pricing_ref.trim().is_empty()
                || !binding.input_cost_per_1k_tokens_usd.is_finite()
                || binding.input_cost_per_1k_tokens_usd < 0.0
                || !binding.output_cost_per_1k_tokens_usd.is_finite()
                || binding.output_cost_per_1k_tokens_usd < 0.0
            {
                return Err(SettingsError::EmptyModelBinding);
            }
            validate_model_endpoint(
                binding
                    .endpoint
                    .as_deref()
                    .or_else(|| binding.provider.default_endpoint())
                    .ok_or(SettingsError::InvalidModelEndpoint)?,
            )?;
        }

        if let ModelBindingSettings::OpenAiCompatible {
            endpoint,
            model_id,
            timeout_ms,
            max_response_bytes,
            max_input_bytes,
            max_output_tokens,
            input_cost_per_1k_tokens_usd,
            output_cost_per_1k_tokens_usd,
            pricing_ref,
            ..
        } = &self.model
        {
            if model_id.trim().is_empty()
                || *timeout_ms == 0
                || *max_response_bytes == 0
                || *max_input_bytes == 0
                || *max_output_tokens == 0
                || pricing_ref.trim().is_empty()
                || !input_cost_per_1k_tokens_usd.is_finite()
                || *input_cost_per_1k_tokens_usd < 0.0
                || !output_cost_per_1k_tokens_usd.is_finite()
                || *output_cost_per_1k_tokens_usd < 0.0
            {
                return Err(SettingsError::EmptyModelBinding);
            }
            validate_model_endpoint(endpoint)?;
        }
        Ok(())
    }
}

fn validate_model_endpoint(endpoint: &str) -> Result<(), SettingsError> {
    let parsed = Url::parse(endpoint).map_err(|_| SettingsError::InvalidModelEndpoint)?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none_or(str::is_empty)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(SettingsError::InvalidModelEndpoint);
    }
    if parsed.scheme() != "https"
        && !is_localhost(&parsed)
        && !parsed.host_str().is_some_and(is_loopback_host)
    {
        return Err(SettingsError::InsecureRemoteModelEndpoint);
    }
    Ok(())
}

fn is_loopback_host(host: &str) -> bool {
    is_localhost_host(host)
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn is_localhost(parsed: &Url) -> bool {
    parsed.host_str().is_some_and(is_localhost_host)
}

fn is_localhost_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost")
}

#[derive(Debug, Error)]
pub enum SettingsParseError {
    #[error("deployment TOML is invalid: {0}")]
    Toml(#[from] toml::de::Error),
    #[error(transparent)]
    Validation(#[from] SettingsError),
}

fn validate_configuration_keys(document: &toml::Value) -> Result<(), SettingsParseError> {
    let root = document.as_table().ok_or(SettingsError::RootMustBeTable)?;
    ensure_known_keys(
        root,
        "deployment",
        &[
            "settings_version",
            "profile_id",
            "ipp_definition_path",
            "agent_manifest_path",
            "data_directory",
            "server",
            "limits",
            "model",
            "env_file",
            "agents",
            "entry_channel",
        ],
    )?;

    if let Some(server) = root.get("server").and_then(toml::Value::as_table) {
        ensure_known_keys(server, "server", &["host", "port"])?;
    }
    if let Some(limits) = root.get("limits").and_then(toml::Value::as_table) {
        ensure_known_keys(
            limits,
            "limits",
            &[
                "max_request_bytes",
                "max_pending_requests",
                "max_concurrent_tasks",
                "default_timeout_ms",
            ],
        )?;
    }
    if let Some(model) = root.get("model").and_then(toml::Value::as_table) {
        let allowed = match model.get("kind").and_then(toml::Value::as_str) {
            Some("deterministic") => &["kind"][..],
            Some("open_ai_compatible") => &[
                "kind",
                "endpoint",
                "model_id",
                "credential_ref",
                "timeout_ms",
                "max_response_bytes",
                "max_input_bytes",
                "max_output_tokens",
                "input_cost_per_1k_tokens_usd",
                "output_cost_per_1k_tokens_usd",
                "pricing_ref",
                "structured_output",
            ][..],
            Some("provider") => &[
                "kind",
                "provider",
                "api_type",
                "endpoint",
                "model_id",
                "credential_ref",
                "timeout_ms",
                "max_response_bytes",
                "max_input_bytes",
                "max_output_tokens",
                "tool_calling",
                "vision",
                "thinking",
                "supports_reasoning_effort",
                "reasoning_effort_format",
                "default_reasoning_effort",
                "input_cost_per_1k_tokens_usd",
                "output_cost_per_1k_tokens_usd",
                "pricing_known",
                "pricing_ref",
                "structured_output",
            ][..],
            _ => return Ok(()),
        };
        ensure_known_keys(model, "model", allowed)?;
    }
    Ok(())
}

fn ensure_known_keys(
    table: &toml::Table,
    section: &str,
    allowed: &[&str],
) -> Result<(), SettingsParseError> {
    if let Some(field) = table
        .keys()
        .find(|field| !allowed.contains(&field.as_str()))
    {
        return Err(SettingsError::UnknownField {
            section: section.to_owned(),
            field: field.clone(),
        }
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{DeploymentSettings, SettingsError};

    const VALID_SETTINGS: &str = r#"
settings_version = 1
profile_id = "offline"
ipp_definition_path = "../examples/ipp.offline.json"
agent_manifest_path = "../examples/agent.offline.json"
data_directory = "./data"

[server]
host = "127.0.0.1"
port = 8787

[limits]
max_request_bytes = 1048576
max_pending_requests = 64
max_concurrent_tasks = 4
default_timeout_ms = 30000

[model]
kind = "deterministic"
"#;

    #[test]
    fn accepts_versioned_loopback_offline_settings() {
        let settings = DeploymentSettings::parse_toml(VALID_SETTINGS).expect("settings are valid");
        assert_eq!(settings.profile_id, "offline");
    }

    #[test]
    fn named_providers_and_custom_endpoints_are_strictly_configurable() {
        for provider in ["deepseek", "openai", "anthropic", "grok", "custom"] {
            let model = format!(
                "kind = \"provider\"\nprovider = \"{provider}\"\napi_type = \"chat-completions\"\nmodel_id = \"model\"\nendpoint = \"https://provider.example/v1\"\ntimeout_ms = 1000\nmax_response_bytes = 1024\nmax_input_bytes = 8192\nmax_output_tokens = 512\ntool_calling = true\nvision = false\nthinking = true\nsupports_reasoning_effort = [\"high\", \"max\"]\nreasoning_effort_format = \"chat-completions\"\ndefault_reasoning_effort = \"high\"\ninput_cost_per_1k_tokens_usd = 0.1\noutput_cost_per_1k_tokens_usd = 0.2\npricing_known = true\npricing_ref = \"deployment://pricing\""
            );
            let source = VALID_SETTINGS.replace("kind = \"deterministic\"", &model);
            assert!(
                DeploymentSettings::parse_toml(&source).is_ok(),
                "{provider}"
            );
            assert!(
                DeploymentSettings::parse_toml(
                    &source.replace("https://provider.example", "http://provider.example")
                )
                .is_err()
            );
            assert!(
                DeploymentSettings::parse_toml(&format!("{source}\napi_key = \"forbidden\"\n"))
                    .is_err()
            );
        }
    }

    #[test]
    fn rejects_public_listener_and_unknown_configuration_keys() {
        let public_listener = VALID_SETTINGS.replace("127.0.0.1", "0.0.0.0");
        assert_eq!(
            DeploymentSettings::parse_toml(&public_listener)
                .expect_err("public listener is forbidden")
                .to_string(),
            SettingsError::NonLoopbackHost.to_string()
        );
        let unknown_root_key = VALID_SETTINGS.replace(
            "agent_manifest_path = \"../examples/agent.offline.json\"\n",
            "agent_manifest_path = \"../examples/agent.offline.json\"\nallow_shell = true\n",
        );
        assert!(DeploymentSettings::parse_toml(&unknown_root_key).is_err());

        let unknown_model_key = VALID_SETTINGS.replace(
            "kind = \"deterministic\"",
            "kind = \"deterministic\"\nextra = true",
        );
        assert!(DeploymentSettings::parse_toml(&unknown_model_key).is_err());
    }

    #[test]
    fn rejects_remote_plain_http_model_endpoint() {
        let source = VALID_SETTINGS.replace(
            "kind = \"deterministic\"",
            "kind = \"open_ai_compatible\"\nendpoint = \"http://provider.example/v1\"\nmodel_id = \"model\"\ncredential_ref = \"secret://model\"\ntimeout_ms = 1000\nmax_response_bytes = 1024\nmax_input_bytes = 8192\nmax_output_tokens = 512\ninput_cost_per_1k_tokens_usd = 0.1\noutput_cost_per_1k_tokens_usd = 0.2\npricing_ref = \"deployment://pricing/mock\"\nstructured_output = false",
        );
        assert!(matches!(
            DeploymentSettings::parse_toml(&source),
            Err(super::SettingsParseError::Validation(
                SettingsError::InsecureRemoteModelEndpoint
            ))
        ));
    }
}
