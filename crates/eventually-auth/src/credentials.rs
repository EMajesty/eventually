use crate::{AuthError, CharacterCredential};
use async_trait::async_trait;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::RwLock;

#[async_trait]
pub trait CredentialStore: Send + Sync {
    async fn save(&self, credential: &CharacterCredential) -> Result<(), AuthError>;
    async fn load(&self, character_id: i64) -> Result<Option<CharacterCredential>, AuthError>;
    async fn list(&self) -> Result<Vec<CharacterCredential>, AuthError>;
    async fn remove(&self, character_id: i64) -> Result<(), AuthError>;
    async fn set_active(&self, character_id: Option<i64>) -> Result<(), AuthError>;
    async fn active(&self) -> Result<Option<i64>, AuthError>;
}

#[derive(Default, Clone)]
pub struct MemoryCredentialStore {
    values: Arc<RwLock<HashMap<i64, CharacterCredential>>>,
    active: Arc<RwLock<Option<i64>>>,
}

#[async_trait]
impl CredentialStore for MemoryCredentialStore {
    async fn save(&self, value: &CharacterCredential) -> Result<(), AuthError> {
        self.values
            .write()
            .await
            .insert(value.character_id, value.clone());
        Ok(())
    }
    async fn load(&self, id: i64) -> Result<Option<CharacterCredential>, AuthError> {
        Ok(self.values.read().await.get(&id).cloned())
    }
    async fn list(&self) -> Result<Vec<CharacterCredential>, AuthError> {
        Ok(self.values.read().await.values().cloned().collect())
    }
    async fn remove(&self, id: i64) -> Result<(), AuthError> {
        self.values.write().await.remove(&id);
        Ok(())
    }
    async fn set_active(&self, id: Option<i64>) -> Result<(), AuthError> {
        *self.active.write().await = id;
        Ok(())
    }
    async fn active(&self) -> Result<Option<i64>, AuthError> {
        Ok(*self.active.read().await)
    }
}

#[derive(Clone)]
pub struct FileCredentialStore {
    directory: PathBuf,
}

impl FileCredentialStore {
    pub async fn new(directory: impl AsRef<Path>) -> Result<Self, AuthError> {
        let directory = directory.as_ref().to_owned();
        tokio::fs::create_dir_all(&directory)
            .await
            .map_err(storage)?;
        set_mode(&directory, 0o700).await?;
        Ok(Self { directory })
    }
    fn path(&self, id: i64) -> PathBuf {
        self.directory.join(format!("character-{id}.json"))
    }
}

#[async_trait]
impl CredentialStore for FileCredentialStore {
    async fn save(&self, value: &CharacterCredential) -> Result<(), AuthError> {
        let path = self.path(value.character_id);
        let temporary = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec(value).map_err(|e| AuthError::Storage(e.to_string()))?;
        tokio::fs::write(&temporary, bytes).await.map_err(storage)?;
        set_mode(&temporary, 0o600).await?;
        tokio::fs::rename(&temporary, &path)
            .await
            .map_err(storage)?;
        set_mode(&path, 0o600).await
    }
    async fn load(&self, id: i64) -> Result<Option<CharacterCredential>, AuthError> {
        match tokio::fs::read(self.path(id)).await {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|e| AuthError::Storage(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(storage(e)),
        }
    }
    async fn list(&self) -> Result<Vec<CharacterCredential>, AuthError> {
        let mut entries = tokio::fs::read_dir(&self.directory)
            .await
            .map_err(storage)?;
        let mut out = vec![];
        while let Some(entry) = entries.next_entry().await.map_err(storage)? {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("character-")
            {
                let bytes = tokio::fs::read(entry.path()).await.map_err(storage)?;
                let value = serde_json::from_slice(&bytes).map_err(|error| {
                    AuthError::Storage(format!(
                        "invalid credential record {}: {error}",
                        entry.file_name().to_string_lossy()
                    ))
                })?;
                out.push(value);
            }
        }
        out.sort_by_key(|x: &CharacterCredential| x.character_id);
        Ok(out)
    }
    async fn remove(&self, id: i64) -> Result<(), AuthError> {
        match tokio::fs::remove_file(self.path(id)).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(storage(e)),
        }
    }
    async fn set_active(&self, id: Option<i64>) -> Result<(), AuthError> {
        let path = self.directory.join("active-character");
        if let Some(id) = id {
            let temporary = path.with_extension("tmp");
            tokio::fs::write(&temporary, id.to_string())
                .await
                .map_err(storage)?;
            set_mode(&temporary, 0o600).await?;
            tokio::fs::rename(temporary, path).await.map_err(storage)
        } else {
            match tokio::fs::remove_file(path).await {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(storage(e)),
            }
        }
    }
    async fn active(&self) -> Result<Option<i64>, AuthError> {
        match tokio::fs::read_to_string(self.directory.join("active-character")).await {
            Ok(value) => value
                .trim()
                .parse()
                .map(Some)
                .map_err(|e| AuthError::Storage(format!("invalid active character: {e}"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(storage(e)),
        }
    }
}

fn storage(error: std::io::Error) -> AuthError {
    AuthError::Storage(error.to_string())
}

#[cfg(unix)]
async fn set_mode(path: &Path, mode: u32) -> Result<(), AuthError> {
    use std::os::unix::fs::PermissionsExt;
    tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .await
        .map_err(storage)
}
#[cfg(not(unix))]
async fn set_mode(_path: &Path, _mode: u32) -> Result<(), AuthError> {
    Err(AuthError::Storage(
        "secure file credentials are only supported on Unix".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;
    fn credential() -> CharacterCredential {
        CharacterCredential {
            character_id: 7,
            character_name: "Seven".into(),
            access_token: "a".into(),
            refresh_token: "r".into(),
            token_type: "Bearer".into(),
            expires_at: SystemTime::now(),
            scopes: vec!["scope".into()],
        }
    }
    #[tokio::test]
    async fn file_round_trip_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileCredentialStore::new(dir.path()).await.unwrap();
        store.save(&credential()).await.unwrap();
        assert_eq!(
            store.load(7).await.unwrap().unwrap().character_name,
            "Seven"
        );
        assert_eq!(store.list().await.unwrap().len(), 1);
        store.remove(7).await.unwrap();
        assert!(store.load(7).await.unwrap().is_none());
    }
    #[tokio::test]
    async fn memory_store_isolates_characters() {
        let store = MemoryCredentialStore::default();
        let mut second = credential();
        second.character_id = 8;
        second.character_name = "Eight".into();
        store.save(&credential()).await.unwrap();
        store.save(&second).await.unwrap();
        assert_eq!(
            store.load(7).await.unwrap().unwrap().character_name,
            "Seven"
        );
        assert_eq!(
            store.load(8).await.unwrap().unwrap().character_name,
            "Eight"
        );
        store.remove(7).await.unwrap();
        assert!(store.load(8).await.unwrap().is_some());
    }
    #[tokio::test]
    async fn corrupt_credential_is_reported_instead_of_silently_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileCredentialStore::new(dir.path()).await.unwrap();
        tokio::fs::write(dir.path().join("character-7.json"), b"not json")
            .await
            .unwrap();
        let error = store.list().await.unwrap_err().to_string();
        assert!(error.contains("invalid credential record character-7.json"));
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn credential_paths_retain_restrictive_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let store = FileCredentialStore::new(dir.path()).await.unwrap();
        store.save(&credential()).await.unwrap();
        assert_eq!(
            tokio::fs::metadata(dir.path())
                .await
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            tokio::fs::metadata(dir.path().join("character-7.json"))
                .await
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}
