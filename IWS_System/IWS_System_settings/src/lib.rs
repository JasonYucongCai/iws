use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use iws_llm::providers::{
    ApiType, LocalBackendSpec, ProviderKind, ReasoningEffort, ReasoningEffortFormat,
};
use iws_settings::{DeploymentSettings, LocalServerSettings, ResourceLimits, SettingsError};
use iws_utility::secret::SecretReference;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SystemEnvironment {
    #[serde(
        default,
        deserialize_with = "deserialize_key",
        serialize_with = "serialize_system_token"
    )]
    token: Option<Zeroizing<String>>,
    server: Option<LocalServerSettings>,
    limits: Option<ResourceLimits>,
    #[serde(default)]
    pub guardrails: GuardrailSettings,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct GuardrailSettings {
    //DeepSeek-V4-flash
    pub max_tool_calls: u32, //DeepSeek-V4-flash
    /// Model rounds (think/act iterations) allowed per chat turn. This is the //DeepSeek-V4-flash
    /// ceiling an operator actually sees as "Round n/N" in the UI; the agent //DeepSeek-V4-flash
    /// manifest's `max_steps` remains a separate structural bound. //DeepSeek-V4-flash
    pub max_rounds: u32, //DeepSeek-V4-flash
} //DeepSeek-V4-flash

impl Default for GuardrailSettings {
    //DeepSeek-V4-flash
    fn default() -> Self {
        //DeepSeek-V4-flash
        Self {
            //DeepSeek-V4-flash
            max_tool_calls: 16, //DeepSeek-V4-flash
            max_rounds: 50,     //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
} //DeepSeek-V4-flash

impl GuardrailSettings {
    //DeepSeek-V4-flash
    pub fn is_valid(self) -> bool {
        //DeepSeek-V4-flash
        (1..=128).contains(&self.max_tool_calls) && (1..=200).contains(&self.max_rounds) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
} //DeepSeek-V4-flash

fn serialize_system_token<S: serde::Serializer>(
    token: &Option<Zeroizing<String>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    token
        .as_ref()
        .map(|value| value.as_str())
        .serialize(serializer)
}

impl SystemEnvironment {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => {
                let settings: Self =
                    serde_json::from_slice(&Zeroizing::new(bytes)).map_err(|_| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "invalid system settings JSON",
                        )
                    })?;
                if settings.sign_in_token().is_some_and(|token| {
                    !(24..=256).contains(&token.len())
                        || !token
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                }) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "system token must contain 24-256 letters, digits, hyphens, or underscores",
                    ));
                }
                if !settings.guardrails.is_valid() {
                    //DeepSeek-V4-flash
                    return Err(std::io::Error::new(
                        //DeepSeek-V4-flash
                        std::io::ErrorKind::InvalidData, //DeepSeek-V4-flash
                        "max_tool_calls must be between 1 and 128 and max_rounds between 1 and 200", //DeepSeek-V4-flash
                    )); //DeepSeek-V4-flash
                } //DeepSeek-V4-flash
                Ok(settings)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn sign_in_token(&self) -> Option<&str> {
        self.token.as_ref().map(|token| token.as_str())
    }

    pub fn save_guardrails(path: &Path, guardrails: GuardrailSettings) -> std::io::Result<()> {
        if !guardrails.is_valid() {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let mut settings = Self::load(path)?;
        settings.guardrails = guardrails;
        let bytes = Zeroizing::new(serde_json::to_vec_pretty(&settings)?);
        let mut file =
            tempfile::NamedTempFile::new_in(path.parent().unwrap_or_else(|| Path::new(".")))?;
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }

    pub fn apply(&self, settings: &mut DeploymentSettings) -> Result<(), SettingsError> {
        if let Some(server) = &self.server {
            settings.server = server.clone();
        }
        if let Some(limits) = &self.limits {
            settings.limits = limits.clone();
        }
        settings.validate()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackendEdit {
    #[serde(default)]
    pub name: Option<String>,
    pub backend: LocalBackendSpec,
    #[serde(default, deserialize_with = "deserialize_key")]
    pub api_key: Option<Zeroizing<String>>,
    #[serde(default)]
    pub clear_api_key: bool,
}

fn deserialize_key<'de, Deserializer: serde::Deserializer<'de>>(
    deserializer: Deserializer,
) -> Result<Option<Zeroizing<String>>, Deserializer::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.map(Zeroizing::new))
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ManagedBackend {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub backend: LocalBackendSpec,
    #[serde(default)]
    pub credential_ref: Option<SecretReference>,
    #[serde(skip)]
    pub api_key: Option<CatalogKey>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(transparent)]
pub struct CatalogKey(
    #[serde(
        deserialize_with = "read_catalog_key",
        serialize_with = "write_catalog_key"
    )]
    Zeroizing<String>,
);

impl CatalogKey {
    pub fn new(value: Zeroizing<String>) -> std::io::Result<Self> {
        if value.is_empty()
            || value.len() > 2048
            || !value.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl std::fmt::Debug for CatalogKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CatalogKey([redacted])")
    }
}

fn read_catalog_key<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Zeroizing<String>, D::Error> {
    Ok(Zeroizing::new(String::deserialize(deserializer)?))
}

fn write_catalog_key<S: serde::Serializer>(
    value: &Zeroizing<String>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(value.as_str())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentCatalog {
    pub providers: Vec<EnvironmentProvider>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentProvider {
    pub name: String,
    pub vendor: String,
    #[serde(default)]
    pub api_key: Option<CatalogKey>,
    #[serde(default)]
    pub api_type: ApiType,
    pub models: Vec<EnvironmentModel>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentModel {
    #[serde(default)]
    pub profile_id: Option<String>,
    pub id: String,
    pub name: String,
    pub url: Option<String>,
    #[serde(default = "default_true")]
    pub tool_calling: bool,
    #[serde(default)]
    pub vision: bool,
    #[serde(default = "default_max_input_tokens")]
    pub max_input_tokens: u64,
    #[serde(default = "default_max_output_tokens")]
    pub max_output_tokens: u32,
    #[serde(default)]
    pub thinking: bool,
    #[serde(default)]
    pub supports_reasoning_effort: Vec<ReasoningEffort>,
    #[serde(default)]
    pub reasoning_effort_format: Option<ReasoningEffortFormat>,
    #[serde(default)]
    pub default_reasoning_effort: Option<ReasoningEffort>,
    #[serde(default)]
    pub input_cost_per_1k: Option<f64>,
    #[serde(default)]
    pub output_cost_per_1k: Option<f64>,
}

fn default_true() -> bool {
    true
}

fn default_max_input_tokens() -> u64 {
    131072
}

fn default_max_output_tokens() -> u32 {
    4096
}

pub struct BackendSettingsStore(PathBuf);

const BYTE_LIMIT: u64 = 64 * 1024;
pub const BACKEND_LIMIT: usize = 16;

impl BackendSettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn load(&self) -> std::io::Result<Vec<ManagedBackend>> {
        let file = match std::fs::File::open(&self.0) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut bytes = Zeroizing::new(Vec::new());
        file.take(BYTE_LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > BYTE_LIMIT {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut profiles = if bytes
            .iter()
            .copied()
            .find(|byte| !byte.is_ascii_whitespace())
            == Some(b'[')
        {
            serde_json::from_slice::<Vec<ManagedBackend>>(&bytes)?
        } else {
            let catalog: EnvironmentCatalog = serde_json::from_slice(&bytes)?;
            catalog.into_profiles()?
        };
        for profile in &mut profiles {
            if profile.name.trim().is_empty() {
                profile.name = profile.backend.provider.vendor().to_owned();
            }
        }
        if profiles.len() > BACKEND_LIMIT {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(profiles)
    }

    pub fn initialize_if_missing(&self, legacy_path: &Path) -> std::io::Result<()> {
        if self.0.exists() {
            return Ok(());
        }
        let profiles = Self::new(legacy_path.to_path_buf()).load()?;
        self.write_catalog(&profiles, false)
    }

    pub fn save(&self, profiles: &[ManagedBackend]) -> std::io::Result<()> {
        self.write_catalog(profiles, true)
    }

    fn write_catalog(&self, profiles: &[ManagedBackend], replace: bool) -> std::io::Result<()> {
        let catalog = EnvironmentCatalog::from_profiles(profiles);
        let bytes = Zeroizing::new(serde_json::to_vec_pretty(&catalog)?);
        if profiles.len() > BACKEND_LIMIT || bytes.len() as u64 > BYTE_LIMIT {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let parent = self.0.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        if replace {
            file.persist(&self.0)?;
        } else if let Err(error) = file.persist_noclobber(&self.0)
            && error.error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(error.into());
        }
        Ok(())
    }
}

impl EnvironmentCatalog {
    fn into_profiles(self) -> std::io::Result<Vec<ManagedBackend>> {
        let mut profiles = Vec::new();
        for (provider_index, provider) in self.providers.into_iter().enumerate() {
            let kind = ProviderKind::from_vendor(&provider.vendor)
                .ok_or(std::io::ErrorKind::InvalidData)?;
            let (api_key, credential_ref) = match provider.api_key {
                Some(key) if key.as_str().starts_with("secret://") => (
                    None,
                    Some(
                        SecretReference::parse(key.as_str().to_owned())
                            .map_err(|_| std::io::ErrorKind::InvalidData)?,
                    ),
                ),
                Some(key) if !key.as_str().is_empty() => (Some(CatalogKey::new(key.0)?), None),
                _ => (None, None),
            };
            for (model_index, model) in provider.models.into_iter().enumerate() {
                let id = model
                    .profile_id
                    .unwrap_or_else(|| format!("local-catalog-{provider_index}-{model_index}"));
                let backend = LocalBackendSpec {
                    provider: kind,
                    model: model.id,
                    endpoint: model.url,
                    model_name: model.name,
                    api_type: provider.api_type,
                    input_cost_per_1k: model.input_cost_per_1k,
                    output_cost_per_1k: model.output_cost_per_1k,
                    tool_calling: model.tool_calling,
                    vision: model.vision,
                    max_input_tokens: model.max_input_tokens,
                    max_output_tokens: model.max_output_tokens,
                    thinking: model.thinking,
                    supports_reasoning_effort: model.supports_reasoning_effort,
                    reasoning_effort_format: model.reasoning_effort_format,
                    default_reasoning_effort: model.default_reasoning_effort,
                }
                .normalized()
                .map_err(|_| std::io::ErrorKind::InvalidData)?;
                profiles.push(ManagedBackend {
                    id,
                    name: provider.name.clone(),
                    backend,
                    credential_ref: credential_ref.clone(),
                    api_key: api_key.clone(),
                });
            }
        }
        if profiles.len() > BACKEND_LIMIT {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(profiles)
    }

    fn from_profiles(profiles: &[ManagedBackend]) -> Self {
        let mut providers: Vec<EnvironmentProvider> = Vec::new();
        for profile in profiles {
            let vendor = profile.backend.provider.vendor().to_owned();
            let key = profile.api_key.clone().or_else(|| {
                profile
                    .credential_ref
                    .as_ref()
                    .map(|reference| CatalogKey(Zeroizing::new(reference.as_str().to_owned())))
            });
            let provider = providers.iter_mut().find(|provider| {
                provider.name == profile.name
                    && provider.vendor == vendor
                    && provider.api_type == profile.backend.api_type
                    && provider.api_key.as_ref().map(CatalogKey::as_str)
                        == key.as_ref().map(CatalogKey::as_str)
                    && provider
                        .models
                        .first()
                        .is_some_and(|model| model.url == profile.backend.endpoint)
            });
            let model = EnvironmentModel {
                profile_id: Some(profile.id.clone()),
                id: profile.backend.model.clone(),
                name: profile.backend.model_name.clone(),
                url: profile.backend.endpoint.clone(),
                tool_calling: profile.backend.tool_calling,
                vision: profile.backend.vision,
                max_input_tokens: profile.backend.max_input_tokens,
                max_output_tokens: profile.backend.max_output_tokens,
                thinking: profile.backend.thinking,
                supports_reasoning_effort: profile.backend.supports_reasoning_effort.clone(),
                reasoning_effort_format: profile.backend.reasoning_effort_format,
                default_reasoning_effort: profile.backend.default_reasoning_effort,
                input_cost_per_1k: profile.backend.input_cost_per_1k,
                output_cost_per_1k: profile.backend.output_cost_per_1k,
            };
            if let Some(provider) = provider {
                provider.models.push(model);
            } else {
                providers.push(EnvironmentProvider {
                    name: profile.name.clone(),
                    vendor,
                    api_key: key,
                    api_type: profile.backend.api_type,
                    models: vec![model],
                });
            }
        }
        Self { providers }
    }
}

#[cfg(test)]
mod tests {
    use super::{BackendSettingsStore, EnvironmentCatalog, ManagedBackend, SystemEnvironment};

    #[test]
    fn saving_guardrails_preserves_other_system_settings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("system.env.json");
        std::fs::write(&path, r#"{"token":"test_configured_sign_in_token","server":{"host":"127.0.0.1","port":8976}}"#).unwrap();
        SystemEnvironment::save_guardrails(
            //DeepSeek-V4-flash
            &path, //DeepSeek-V4-flash
            super::GuardrailSettings {
                //DeepSeek-V4-flash
                max_tool_calls: 24, //DeepSeek-V4-flash
                max_rounds: 60,     //DeepSeek-V4-flash
            }, //DeepSeek-V4-flash
        ) //DeepSeek-V4-flash
        .unwrap(); //DeepSeek-V4-flash
        assert!(
            //DeepSeek-V4-flash
            SystemEnvironment::save_guardrails(
                //DeepSeek-V4-flash
                &path, //DeepSeek-V4-flash
                super::GuardrailSettings {
                    //DeepSeek-V4-flash
                    max_tool_calls: 129, //DeepSeek-V4-flash
                    max_rounds: 60       //DeepSeek-V4-flash
                }  //DeepSeek-V4-flash
            ) //DeepSeek-V4-flash
            .is_err() //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
        assert!(
            //DeepSeek-V4-flash
            SystemEnvironment::save_guardrails(
                //DeepSeek-V4-flash
                &path, //DeepSeek-V4-flash
                super::GuardrailSettings {
                    //DeepSeek-V4-flash
                    max_tool_calls: 24, //DeepSeek-V4-flash
                    max_rounds: 201     //DeepSeek-V4-flash
                }  //DeepSeek-V4-flash
            ) //DeepSeek-V4-flash
            .is_err(), //DeepSeek-V4-flash
            "a round ceiling above 200 is rejected" //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
        let settings = SystemEnvironment::load(&path).unwrap(); //DeepSeek-V4-flash
        assert_eq!(settings.guardrails.max_tool_calls, 24); //DeepSeek-V4-flash
        assert_eq!(settings.guardrails.max_rounds, 60); //DeepSeek-V4-flash
        assert_eq!(
            settings.sign_in_token(),
            Some("test_configured_sign_in_token")
        );
        assert_eq!(settings.server.unwrap().port, 8976);
    }
    const EXAMPLE: &str = include_str!("../../../IWS_IPP/IWS_IPP_LLM_backend/.env.example.json");

    #[test]
    fn optional_system_token_is_validated_without_disclosing_it() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("system.env.json");
        for json in [r#"{}"#, r#"{"token":null}"#] {
            std::fs::write(&path, json).unwrap();
            assert!(
                SystemEnvironment::load(&path)
                    .unwrap()
                    .sign_in_token()
                    .is_none()
            );
        }
        std::fs::write(&path, r#"{"token":"test_configured_sign_in_token"}"#).unwrap();
        let settings = SystemEnvironment::load(&path).unwrap();
        assert_eq!(
            settings.sign_in_token(),
            Some("test_configured_sign_in_token")
        );
        std::fs::write(&path, r#"{"token":"weak-token"}"#).unwrap();
        let error = SystemEnvironment::load(&path).err().unwrap();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(!error.to_string().contains("weak-token"));
    }
    use iws_llm::providers::{
        ApiType, LocalBackendSpec, ProviderKind, ReasoningEffort, ReasoningEffortFormat,
    };
    use iws_utility::secret::SecretReference;

    #[test]
    fn example_catalog_preserves_model_api_and_effort_metadata() {
        let catalog: EnvironmentCatalog = serde_json::from_str(EXAMPLE).unwrap();
        let profiles = catalog.into_profiles().unwrap();
        let pro = profiles
            .iter()
            .find(|profile| profile.backend.model == "deepseek-v4-pro")
            .unwrap();
        let flash = profiles
            .iter()
            .find(|profile| profile.backend.model == "deepseek-flash")
            .unwrap();

        assert_eq!(pro.backend.api_type, ApiType::Responses);
        assert_eq!(
            pro.backend.reasoning_effort_format,
            Some(ReasoningEffortFormat::Responses)
        );
        assert_eq!(
            pro.backend.default_reasoning_effort,
            Some(ReasoningEffort::High)
        );
        assert_eq!(flash.backend.max_input_tokens, 1_000_000);
        assert!(flash.backend.vision);
        assert_eq!(flash.backend.input_cost_per_1k, None);
    }

    #[test]
    fn first_run_migrates_legacy_without_adding_sample_models() {
        let root = tempfile::tempdir().unwrap();
        let catalog_path = root.path().join("env.json");
        let legacy_path = root.path().join("managed-backends.json");
        let credential_ref =
            SecretReference::parse("secret://local-backend/00000000-0000-0000-0000-000000000001")
                .unwrap();
        let legacy = ManagedBackend {
            id: "local-00000000-0000-0000-0000-000000000002".to_owned(),
            name: "old-name".to_owned(),
            backend: LocalBackendSpec {
                provider: ProviderKind::Deepseek,
                model: "deepseek-flash".to_owned(),
                input_cost_per_1k: Some(0.0003),
                output_cost_per_1k: Some(0.00132),
                ..LocalBackendSpec::default()
            },
            credential_ref: Some(credential_ref.clone()),
            api_key: None,
        };
        std::fs::write(&legacy_path, serde_json::to_vec(&[legacy]).unwrap()).unwrap();

        let store = BackendSettingsStore::new(catalog_path.clone());
        store.initialize_if_missing(&legacy_path).unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&catalog_path).unwrap()).unwrap();
        assert!(saved["providers"].is_array());
        assert!(saved["providers"][0]["models"].is_array());
        assert_eq!(saved["providers"][0]["apiKey"], credential_ref.as_str());
        assert!(!saved.to_string().contains("api_key_value"));

        let profiles = store.load().unwrap();
        assert!(profiles.iter().any(|profile| {
            profile.backend.model == "deepseek-flash"
                && profile.credential_ref.as_ref() == Some(&credential_ref)
                && profile.backend.input_cost_per_1k == Some(0.0003)
                && profile.backend.output_cost_per_1k == Some(0.00132)
        }));
        assert_eq!(profiles.len(), 1);
    }

    #[test]
    fn live_catalog_round_trips_direct_keys_and_is_never_reseeded() {
        let root = tempfile::tempdir().unwrap();
        let live = root.path().join(".env.json");
        let legacy = root.path().join("unused.json");
        let store = BackendSettingsStore::new(live.clone());
        store.initialize_if_missing(&legacy).unwrap();
        assert!(store.load().unwrap().is_empty());
        let mut profiles = serde_json::from_str::<EnvironmentCatalog>(EXAMPLE)
            .unwrap()
            .into_profiles()
            .unwrap();
        profiles.truncate(2);
        profiles[1].api_key =
            Some(super::CatalogKey::new("fixture-direct-key".to_owned().into()).unwrap());
        store.save(&profiles).unwrap();
        std::fs::write(&legacy, b"invalid unused file").unwrap();
        store.initialize_if_missing(&legacy).unwrap();
        let mut loaded = store.load().unwrap();
        assert_eq!(
            loaded[1].api_key.as_ref().unwrap().as_str(),
            "fixture-direct-key"
        );
        assert!(loaded[1].credential_ref.is_none());
        assert!(
            !serde_json::to_string(&loaded[1])
                .unwrap()
                .contains("fixture-direct-key")
        );
        loaded[1].api_key = None;
        store.save(&loaded).unwrap();
        assert!(store.load().unwrap()[1].api_key.is_none());
        assert!(
            !std::fs::read_to_string(live)
                .unwrap()
                .contains("fixture-direct-key")
        );
    }
}
