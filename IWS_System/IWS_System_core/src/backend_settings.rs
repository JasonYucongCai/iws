use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use iws_ipp::definition::NodeDefinition;
use iws_ipp_runtime::{ports::AuditStore, routing::RuntimeNode};
use iws_llm::providers::ProviderKind;
use iws_settings::{DeploymentSettings, ModelBindingSettings, ProviderSettings};
use iws_system_settings::{
    BACKEND_LIMIT, BackendEdit, BackendSettingsStore, CatalogKey, ManagedBackend,
};
use iws_system_utility::secrets::{OsSecretStore, SecretStoreError};
use iws_ui_connection::UiApplicationError;
use iws_utility::secret::{SecretFault, SecretReference, SecretResolver, SecretValue};
use serde_json::{Value, json};

use crate::capabilities::Capabilities;

struct Binding {
    profile: ManagedBackend,
    node: RuntimeNode,
}

impl Binding {
    fn key_configured(&self) -> bool {
        self.profile.api_key.is_some() || self.profile.credential_ref.is_some()
    }

    fn available(&self) -> bool {
        self.profile.backend.provider == ProviderKind::Offline || self.key_configured()
    }
}

struct CatalogSecret {
    reference: SecretReference,
    key: Option<CatalogKey>,
    legacy: bool,
}

/// Every model round re-sends the whole conversation, so the request body grows //DeepSeek-V4-flash
/// with accumulated tool output. A fixed 64 KiB cap silently ended long agentic //DeepSeek-V4-flash
/// turns with a generic `LLM_INVALID_REQUEST`. Derive the cap from the input the //DeepSeek-V4-flash
/// model actually accepts instead, using a conservative 4 bytes per token for //DeepSeek-V4-flash
/// mixed prose/JSON and clamping to the Agent loop's own 8 MiB context ceiling. //DeepSeek-V4-flash
fn model_input_byte_budget(backend: &iws_llm::providers::LocalBackendSpec) -> usize {
    //DeepSeek-V4-flash
    const MIN_BYTES: u64 = 64 * 1024; //DeepSeek-V4-flash
    const MAX_BYTES: u64 = 8 * 1024 * 1024; //DeepSeek-V4-flash
    let bytes = backend.max_input_tokens.saturating_mul(4); //DeepSeek-V4-flash
    usize::try_from(bytes.clamp(MIN_BYTES, MAX_BYTES)).unwrap_or(MAX_BYTES as usize) //DeepSeek-V4-flash
} //DeepSeek-V4-flash

#[async_trait::async_trait]
impl SecretResolver for CatalogSecret {
    async fn resolve(&self, reference: &SecretReference) -> Result<SecretValue, SecretFault> {
        if reference != &self.reference {
            return Err(SecretFault);
        }
        if self.legacy {
            return OsSecretStore.resolve(reference).await;
        }
        self.key
            .as_ref()
            .map(|key| SecretValue::new(key.as_str().as_bytes().to_vec()))
            .ok_or(SecretFault)
    }
}

pub(crate) struct BackendSettings {
    store: BackendSettingsStore,
    deployment: DeploymentSettings,
    directory: PathBuf,
    definition: NodeDefinition,
    audit: Arc<dyn AuditStore>,
    capabilities: Option<Arc<Capabilities>>,
    bindings: RwLock<BTreeMap<String, Binding>>,
    updates: tokio::sync::Mutex<()>,
}

impl BackendSettings {
    pub async fn open(
        store: BackendSettingsStore,
        deployment: DeploymentSettings,
        directory: PathBuf,
        definition: NodeDefinition,
        audit: Arc<dyn AuditStore>,
        capabilities: Option<Arc<Capabilities>>,
    ) -> Result<Self, UiApplicationError> {
        let profiles = store.load().map_err(|_| UiApplicationError::Unavailable)?;
        let settings = Self {
            store,
            deployment,
            directory,
            definition,
            audit,
            capabilities,
            bindings: RwLock::default(),
            updates: tokio::sync::Mutex::new(()),
        };
        for mut profile in profiles {
            let valid_id = profile.id.starts_with("local-")
                && profile.id.len() <= 128
                && profile
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
            let valid_credential = if profile.backend.provider == ProviderKind::Offline {
                profile.credential_ref.is_none() && profile.api_key.is_none()
            } else {
                profile.credential_ref.as_ref().is_none_or(|reference| {
                    reference
                        .as_str()
                        .strip_prefix("secret://local-backend/")
                        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
                })
            };
            if !valid_id || !valid_credential {
                return Err(UiApplicationError::Unavailable);
            }
            profile.backend = profile
                .backend
                .normalized()
                .map_err(|_| UiApplicationError::Unavailable)?;
            let node = settings.build(&profile).await?;
            let previous = settings
                .bindings
                .write()
                .map_err(|_| UiApplicationError::Unavailable)?
                .insert(profile.id.clone(), Binding { profile, node });
            if previous.is_some() {
                return Err(UiApplicationError::Unavailable);
            }
        }
        Ok(settings)
    }

    pub fn node(&self, id: &str) -> Option<RuntimeNode> {
        self.bindings
            .read()
            .ok()?
            .get(id)
            .filter(|binding| binding.available())
            .map(|binding| binding.node.clone())
    }

    pub fn list(&self) -> Result<Vec<Value>, UiApplicationError> {
        Ok(self
            .bindings
            .read()
            .map_err(|_| UiApplicationError::Unavailable)?
            .values()
            .map(|binding| {
                let profile = &binding.profile;
                json!({
                    "id": profile.id,
                    "name": profile.name,
                    "provider": profile.backend.provider,
                    "model": profile.backend.model,
                    "key_configured": binding.key_configured(),
                    "backend": profile.backend
                })
            })
            .collect())
    }

    pub async fn save(
        &self,
        id: Option<String>,
        edit: BackendEdit,
    ) -> Result<Value, UiApplicationError> {
        let _update = self.updates.lock().await;
        let mut profiles = self.profiles()?;
        let old = id
            .as_ref()
            .map(|id| {
                profiles
                    .get(id)
                    .cloned()
                    .ok_or(UiApplicationError::NotFound)
            })
            .transpose()?;
        if old.is_none() && profiles.len() >= BACKEND_LIMIT {
            return Err(UiApplicationError::Conflict);
        }
        let backend = edit
            .backend
            .normalized()
            .map_err(|_| UiApplicationError::InvalidRequest)?;
        let key = edit
            .api_key
            .filter(|key| !key.is_empty())
            .map(CatalogKey::new)
            .transpose()
            .map_err(|_| UiApplicationError::InvalidRequest)?;
        if key
            .as_ref()
            .is_some_and(|key| key.as_str().starts_with("secret://"))
            || key.is_some() && (edit.clear_api_key || backend.provider == ProviderKind::Offline)
            || edit.clear_api_key && old.is_none()
        {
            return Err(UiApplicationError::InvalidRequest);
        }
        let reusable = old.as_ref().filter(|profile| {
            profile.backend.provider == backend.provider
                && profile.backend.endpoint == backend.endpoint
        });
        if backend.provider != ProviderKind::Offline
            && key.is_none()
            && !edit.clear_api_key
            && reusable.is_none()
        {
            return Err(UiApplicationError::InvalidRequest);
        }
        let keep_key =
            key.is_none() && !edit.clear_api_key && backend.provider != ProviderKind::Offline;
        let api_key = key.or_else(|| {
            reusable
                .filter(|_| keep_key)
                .and_then(|profile| profile.api_key.clone())
        });
        let credential_ref = reusable
            .filter(|_| keep_key)
            .and_then(|profile| profile.credential_ref.clone());
        let id = id.unwrap_or_else(|| format!("local-{}", uuid::Uuid::new_v4()));
        let name = edit
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .or_else(|| old.as_ref().map(|profile| profile.name.clone()))
            .unwrap_or_else(|| backend.provider.vendor().to_owned());
        let profile = ManagedBackend {
            id: id.clone(),
            name,
            backend,
            credential_ref,
            api_key,
        };
        let node = self.build(&profile).await?;
        profiles.insert(id.clone(), profile.clone());
        self.persist(&profiles)?;
        self.bindings
            .write()
            .map_err(|_| UiApplicationError::Unavailable)?
            .insert(id.clone(), Binding { profile, node });
        if let Some(old_reference) =
            old.and_then(|profile| profile.credential_ref)
                .filter(|reference| {
                    !profiles
                        .values()
                        .any(|profile| profile.credential_ref.as_ref() == Some(reference))
                })
        {
            let _ = OsSecretStore.delete(old_reference).await;
        }
        Ok(json!({"id": id}))
    }

    pub async fn delete(&self, id: String) -> Result<(), UiApplicationError> {
        let _update = self.updates.lock().await;
        let mut profiles = self.profiles()?;
        let removed = profiles.remove(&id).ok_or(UiApplicationError::NotFound)?;
        self.persist(&profiles)?;
        if let Some(reference) = removed.credential_ref {
            let still_used = profiles
                .values()
                .any(|profile| profile.credential_ref.as_ref() == Some(&reference));
            if !still_used
                && let Err(SecretStoreError::Unavailable) = OsSecretStore.delete(reference).await
            {
                self.persist(&self.profiles()?)?;
                return Err(UiApplicationError::Unavailable);
            }
        }
        self.bindings
            .write()
            .map_err(|_| UiApplicationError::Unavailable)?
            .remove(&id);
        Ok(())
    }

    fn profiles(&self) -> Result<BTreeMap<String, ManagedBackend>, UiApplicationError> {
        Ok(self
            .bindings
            .read()
            .map_err(|_| UiApplicationError::Unavailable)?
            .iter()
            .map(|(id, binding)| (id.clone(), binding.profile.clone()))
            .collect())
    }

    fn persist(
        &self,
        profiles: &BTreeMap<String, ManagedBackend>,
    ) -> Result<(), UiApplicationError> {
        self.store
            .save(&profiles.values().cloned().collect::<Vec<_>>())
            .map_err(|_| UiApplicationError::Unavailable)
    }

    async fn build(&self, profile: &ManagedBackend) -> Result<RuntimeNode, UiApplicationError> {
        let mut settings = self.deployment.clone();
        settings.profile_id = profile.id.clone();
        settings.env_file = None;
        let backend = &profile.backend;
        let reference = profile.credential_ref.clone().unwrap_or(
            SecretReference::parse(format!("secret://catalog/{}", profile.id))
                .map_err(|_| UiApplicationError::InvalidRequest)?,
        );
        settings.model = if backend.provider == ProviderKind::Offline {
            ModelBindingSettings::Deterministic
        } else {
            ModelBindingSettings::Provider(ProviderSettings {
                provider: backend.provider,
                model_id: backend.model.clone(),
                api_type: backend.api_type,
                endpoint: backend.endpoint.clone(),
                credential_ref: Some(reference.clone()),
                timeout_ms: settings.limits.default_timeout_ms,
                max_response_bytes: 1024 * 1024,
                max_input_bytes: model_input_byte_budget(backend), //DeepSeek-V4-flash
                max_output_tokens: backend.max_output_tokens,
                tool_calling: backend.tool_calling,
                vision: backend.vision,
                thinking: backend.thinking,
                supports_reasoning_effort: backend.supports_reasoning_effort.clone(),
                reasoning_effort_format: backend.reasoning_effort_format,
                default_reasoning_effort: backend.default_reasoning_effort,
                input_cost_per_1k_tokens_usd: backend.input_cost_per_1k.unwrap_or(0.0),
                output_cost_per_1k_tokens_usd: backend.output_cost_per_1k.unwrap_or(0.0),
                pricing_known: backend.input_cost_per_1k.is_some()
                    && backend.output_cost_per_1k.is_some(),
                pricing_ref: "local-profile://pricing".into(),
                structured_output: false,
            })
        };
        crate::facilitation::construct_node(
            &settings,
            &self.directory,
            &self.definition,
            self.audit.clone(),
            self.capabilities.clone(),
            Some(Arc::new(CatalogSecret {
                reference,
                key: profile.api_key.clone(),
                legacy: profile.credential_ref.is_some(),
            })),
        )
        .await
        .map(|(node, _)| node)
        .map_err(|error| match error {
            crate::composition::SystemError::ProviderBinding(_) => {
                UiApplicationError::InvalidRequest
            }
            _ => UiApplicationError::Unavailable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iws_llm::providers::LocalBackendSpec;
    use iws_system_utility::audit::SqliteAuditStore;

    #[test] //DeepSeek-V4-flash
    fn model_request_budget_scales_with_the_declared_input_window() {
        //DeepSeek-V4-flash
        // The previous fixed 64 KiB cap silently ended long agentic turns because //DeepSeek-V4-flash
        // every round re-sends prior tool output. The cap must follow the model. //DeepSeek-V4-flash
        let small = LocalBackendSpec {
            //DeepSeek-V4-flash
            max_input_tokens: 8_192,       //DeepSeek-V4-flash
            ..LocalBackendSpec::default()  //DeepSeek-V4-flash
        }; //DeepSeek-V4-flash
        assert_eq!(model_input_byte_budget(&small), 64 * 1024, "floor"); //DeepSeek-V4-flash

        let deepseek = LocalBackendSpec {
            //DeepSeek-V4-flash
            provider: ProviderKind::Deepseek, //DeepSeek-V4-flash
            model: "deepseek-flash".into(),   //DeepSeek-V4-flash
            max_input_tokens: 1_000_000,      //DeepSeek-V4-flash
            ..LocalBackendSpec::default()     //DeepSeek-V4-flash
        }; //DeepSeek-V4-flash
        assert_eq!(
            //DeepSeek-V4-flash
            model_input_byte_budget(&deepseek), //DeepSeek-V4-flash
            4_000_000,                          //DeepSeek-V4-flash
            "a 1M-token model must not be limited to 64 KiB"  //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash

        let huge = LocalBackendSpec {
            //DeepSeek-V4-flash
            max_input_tokens: u64::MAX,    //DeepSeek-V4-flash
            ..LocalBackendSpec::default()  //DeepSeek-V4-flash
        }; //DeepSeek-V4-flash
        assert_eq!(
            //DeepSeek-V4-flash
            model_input_byte_budget(&huge), //DeepSeek-V4-flash
            8 * 1024 * 1024,                //DeepSeek-V4-flash
            "the ceiling mirrors the Agent loop's own context bound"  //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    #[tokio::test]
    async fn managed_keys_are_saved_cleared_restored_and_deleted_in_live_catalog() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(".env.json");
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let profiles = directory.path().join("profiles");
        crate::facilitation::initialize_profiles(&profiles, &workspace).unwrap();
        let deployment = DeploymentSettings::parse_toml(
            &std::fs::read_to_string(profiles.join("deployment.offline.toml")).unwrap(),
        )
        .unwrap();
        let definition = iws_ipp::validation::validate_json(
            &std::fs::read(profiles.join(&deployment.ipp_definition_path)).unwrap(),
        )
        .unwrap()
        .definition;
        let audit = Arc::new(
            SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
                .await
                .unwrap(),
        );
        let settings = BackendSettings::open(
            BackendSettingsStore::new(path.clone()),
            deployment,
            profiles,
            definition,
            audit,
            None,
        )
        .await
        .unwrap();
        let edit = |key: Option<&str>, clear_api_key| BackendEdit {
            name: None,
            backend: LocalBackendSpec {
                provider: ProviderKind::Deepseek,
                model: "deepseek-flash".into(),
                input_cost_per_1k: Some(0.0005), // iws-system give the managed-key fixture known input pricing 2026-12-04-02-08
                output_cost_per_1k: Some(0.002), // iws-system give the managed-key fixture known output pricing 2026-12-04-02-08
                ..Default::default()
            },
            api_key: key.map(|key| key.to_owned().into()),
            clear_api_key,
        };
        let saved = settings
            .save(None, edit(Some("fixture-original"), false))
            .await
            .unwrap();
        let id = saved["id"].as_str().unwrap().to_owned();
        let store = BackendSettingsStore::new(path);
        let loaded = store.load().unwrap();
        assert_eq!(
            loaded[0].api_key.as_ref().unwrap().as_str(),
            "fixture-original"
        );
        assert!(loaded[0].credential_ref.is_none());
        let listed = settings.list().unwrap();
        assert_eq!(listed[0]["key_configured"], true);
        assert!(!listed[0].to_string().contains("fixture-original"));
        assert!(settings.node(&id).is_some());
        settings
            .save(Some(id.clone()), edit(None, true))
            .await
            .unwrap();
        assert!(store.load().unwrap()[0].api_key.is_none());
        assert_eq!(settings.list().unwrap()[0]["key_configured"], false);
        assert!(settings.node(&id).is_none());
        settings
            .save(Some(id.clone()), edit(Some("fixture-restored"), false))
            .await
            .unwrap();
        assert_eq!(
            store.load().unwrap()[0].api_key.as_ref().unwrap().as_str(),
            "fixture-restored"
        );
        settings.delete(id).await.unwrap();
        assert!(store.load().unwrap().is_empty());
    }
}
