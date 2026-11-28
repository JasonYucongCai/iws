use async_trait::async_trait;
use iws_utility::secret::{SecretFault, SecretReference, SecretResolver, SecretValue};
use zeroize::Zeroizing;

const KEYRING_SERVICE: &str = "Information Welfare System";

pub struct BackendEnvironment {
    values: std::collections::BTreeMap<String, Zeroizing<String>>,
}

impl BackendEnvironment {
    pub fn load(path: Option<&std::path::Path>) -> Result<Self, EnvironmentError> {
        let mut values = std::collections::BTreeMap::new();
        if let Some(path) = path {
            use std::io::Read;
            let file = std::fs::File::open(path).map_err(|_| EnvironmentError::InvalidFile)?;
            if file
                .metadata()
                .map_err(|_| EnvironmentError::InvalidFile)?
                .len()
                > 65536
            {
                return Err(EnvironmentError::InvalidFile);
            }
            for entry in dotenvy::from_read_iter(file.take(65537)) {
                let (key, value) = entry.map_err(|_| EnvironmentError::InvalidFile)?;
                if values.len() >= 128 {
                    return Err(EnvironmentError::InvalidFile);
                }
                values.insert(key, Zeroizing::new(value));
            }
        }
        Ok(Self { values })
    }

    pub fn configuration(&self, name: &str) -> Option<String> {
        if !["IWS_LLM_PROVIDER", "IWS_LLM_MODEL", "IWS_LLM_ENDPOINT"].contains(&name) {
            return None;
        }
        self.value(name).map(|value| value.to_string())
    }

    pub fn contains_only_provider_credentials(&self) -> bool {
        const PROVIDER_CREDENTIALS: [&str; 5] = [
            "DEEPSEEK_API_KEY",
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "XAI_API_KEY",
            "CUSTOM_API_KEY",
        ];
        self.values
            .keys()
            .all(|name| PROVIDER_CREDENTIALS.contains(&name.as_str()))
    }

    fn value(&self, name: &str) -> Option<Zeroizing<String>> {
        std::env::var(name)
            .ok()
            .map(Zeroizing::new)
            .or_else(|| self.values.get(name).cloned())
            .filter(|value| !value.trim().is_empty())
    }
}

#[async_trait]
impl SecretResolver for BackendEnvironment {
    async fn resolve(&self, reference: &SecretReference) -> Result<SecretValue, SecretFault> {
        if let Some(name) = reference.as_str().strip_prefix("secret://env/") {
            if ![
                "DEEPSEEK_API_KEY",
                "OPENAI_API_KEY",
                "ANTHROPIC_API_KEY",
                "XAI_API_KEY",
                "CUSTOM_API_KEY",
            ]
            .contains(&name)
            {
                return Err(SecretFault);
            }
            let value = self.value(name).ok_or(SecretFault)?;
            return Ok(SecretValue::new(value.as_bytes().to_vec()));
        }
        OsSecretStore.resolve(reference).await
    }
}

#[derive(Clone, Copy, Debug, thiserror::Error)]
pub enum EnvironmentError {
    #[error("backend environment file is unavailable, oversized, or invalid; contents redacted")]
    InvalidFile,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct OsSecretStore;

impl OsSecretStore {
    pub async fn store(
        &self,
        reference: SecretReference,
        value: Zeroizing<Vec<u8>>,
    ) -> Result<(), SecretStoreError> {
        tokio::task::spawn_blocking(move || {
            let entry = keyring::v1::Entry::new(KEYRING_SERVICE, reference.as_str())
                .map_err(|_| SecretStoreError::Unavailable)?;
            entry
                .set_secret(&value)
                .map_err(|_| SecretStoreError::Unavailable)
        })
        .await
        .map_err(|_| SecretStoreError::Unavailable)?
    }

    pub async fn delete(&self, reference: SecretReference) -> Result<(), SecretStoreError> {
        tokio::task::spawn_blocking(move || {
            let entry = keyring::v1::Entry::new(KEYRING_SERVICE, reference.as_str())
                .map_err(|_| SecretStoreError::Unavailable)?;
            entry.delete_credential().map_err(|error| match error {
                keyring::v1::Error::NoEntry => SecretStoreError::NotFound,
                _ => SecretStoreError::Unavailable,
            })
        })
        .await
        .map_err(|_| SecretStoreError::Unavailable)?
    }

    pub async fn contains(&self, reference: SecretReference) -> Result<bool, SecretStoreError> {
        tokio::task::spawn_blocking(move || {
            let entry = keyring::v1::Entry::new(KEYRING_SERVICE, reference.as_str())
                .map_err(|_| SecretStoreError::Unavailable)?;
            match entry.get_secret() {
                Ok(mut value) => {
                    use zeroize::Zeroize;
                    value.zeroize();
                    Ok(true)
                }
                Err(keyring::v1::Error::NoEntry) => Ok(false),
                Err(_) => Err(SecretStoreError::Unavailable),
            }
        })
        .await
        .map_err(|_| SecretStoreError::Unavailable)?
    }
}

#[async_trait]
impl SecretResolver for OsSecretStore {
    async fn resolve(&self, reference: &SecretReference) -> Result<SecretValue, SecretFault> {
        let reference = reference.clone();
        tokio::task::spawn_blocking(move || {
            let entry = keyring::v1::Entry::new(KEYRING_SERVICE, reference.as_str())
                .map_err(|_| SecretFault)?;
            let value = entry.get_secret().map_err(|_| SecretFault)?;
            Ok(SecretValue::new(value))
        })
        .await
        .map_err(|_| SecretFault)?
    }
}

#[derive(Clone, Copy, Debug, thiserror::Error, Eq, PartialEq)]
pub enum SecretStoreError {
    #[error("OS credential store is unavailable")]
    Unavailable,
    #[error("credential reference was not found")]
    NotFound,
}

#[cfg(test)]
mod environment_tests {
    use super::*;

    #[test]
    fn legacy_env_removal_guard_rejects_unrecognized_variables() {
        let root = tempfile::tempdir().unwrap();
        let recognized = root.path().join("recognized.env");
        std::fs::write(&recognized, "DEEPSEEK_API_KEY=fixture\nOPENAI_API_KEY=\n").unwrap();
        assert!(
            BackendEnvironment::load(Some(&recognized))
                .unwrap()
                .contains_only_provider_credentials()
        );

        let unrecognized = root.path().join("unrecognized.env");
        std::fs::write(
            &unrecognized,
            "DEEPSEEK_API_KEY=fixture\nCUSTOM_SETTING=keep-me\n",
        )
        .unwrap();
        assert!(
            !BackendEnvironment::load(Some(&unrecognized))
                .unwrap()
                .contains_only_provider_credentials()
        );
    }

    #[tokio::test]
    async fn loads_legacy_env_credentials_without_exposing_values() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("legacy.env");
        std::fs::write(
            &source,
            "DEEPSEEK_API_KEY=fixture-key\nUNRELATED_SECRET=must-not-copy\n",
        )
        .unwrap();
        let environment = BackendEnvironment::load(Some(&source)).unwrap();
        assert!(environment.configuration("DEEPSEEK_API_KEY").is_none());
        assert!(!environment.contains_only_provider_credentials());
        let secret = environment
            .resolve(&SecretReference::parse("secret://env/DEEPSEEK_API_KEY").unwrap())
            .await
            .unwrap();
        assert_eq!(format!("{secret:?}"), "SecretValue([REDACTED])");
        secret.expose(|value| assert!(!value.is_empty()));
        assert!(
            environment
                .resolve(&SecretReference::parse("secret://env/UNRELATED_SECRET").unwrap())
                .await
                .is_err()
        );
    }
}
