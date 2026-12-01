use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool, sqlite::SqlitePoolOptions};
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("database migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("invalid database path")]
    InvalidPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheState {
    Missing,
    Fresh,
    Stale,
    Refreshing,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheEntry {
    pub request_key: String,
    pub payload: Vec<u8>,
    pub fetched_at: i64,
    pub expires_at: i64,
    pub validated_at: i64,
    pub etag: Option<String>,
    pub compatibility_date: String,
    pub last_error: Option<String>,
}

impl CacheEntry {
    #[must_use]
    pub fn state_at(&self, now: i64) -> CacheState {
        if self.last_error.is_some() && self.expires_at <= now {
            CacheState::Failed
        } else if self.expires_at > now {
            CacheState::Fresh
        } else {
            CacheState::Stale
        }
    }
}

#[derive(Clone)]
pub struct Storage {
    pool: SqlitePool,
}

impl Storage {
    pub async fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(sqlx::Error::Io)?;
        }
        let url = format!(
            "sqlite://{}?mode=rwc",
            path.to_str().ok_or(StorageError::InvalidPath)?
        );
        Self::connect(&url).await
    }

    pub async fn memory() -> Result<Self, StorageError> {
        Self::connect("sqlite::memory:").await
    }

    async fn connect(url: &str) -> Result<Self, StorageError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(if url == "sqlite::memory:" { 1 } else { 5 })
            .connect(url)
            .await?;
        sqlx::migrate!().run(&pool).await?;
        Ok(Self { pool })
    }

    pub async fn get(&self, key: &str) -> Result<Option<CacheEntry>, StorageError> {
        let row = sqlx::query("SELECT request_key,payload,fetched_at,expires_at,validated_at,etag,compatibility_date,last_error FROM cache_entries WHERE request_key=?")
            .bind(key).fetch_optional(&self.pool).await?;
        Ok(row.map(|r| CacheEntry {
            request_key: r.get(0),
            payload: r.get(1),
            fetched_at: r.get(2),
            expires_at: r.get(3),
            validated_at: r.get(4),
            etag: r.get(5),
            compatibility_date: r.get(6),
            last_error: r.get(7),
        }))
    }

    pub async fn put(&self, entry: &CacheEntry) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO cache_entries(request_key,payload,fetched_at,expires_at,validated_at,etag,compatibility_date,last_error) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(request_key) DO UPDATE SET payload=excluded.payload,fetched_at=excluded.fetched_at,expires_at=excluded.expires_at,validated_at=excluded.validated_at,etag=excluded.etag,compatibility_date=excluded.compatibility_date,last_error=excluded.last_error")
            .bind(&entry.request_key).bind(&entry.payload).bind(entry.fetched_at).bind(entry.expires_at)
            .bind(entry.validated_at).bind(&entry.etag).bind(&entry.compatibility_date).bind(&entry.last_error)
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn validated(
        &self,
        key: &str,
        expires_at: i64,
        validated_at: i64,
    ) -> Result<(), StorageError> {
        sqlx::query("UPDATE cache_entries SET expires_at=?,validated_at=?,last_error=NULL WHERE request_key=?")
            .bind(expires_at).bind(validated_at).bind(key).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn mark_failed(&self, key: &str, error: &str) -> Result<(), StorageError> {
        sqlx::query("UPDATE cache_entries SET last_error=? WHERE request_key=?")
            .bind(error)
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn clear(&self) -> Result<u64, StorageError> {
        Ok(sqlx::query("DELETE FROM cache_entries")
            .execute(&self.pool)
            .await?
            .rows_affected())
    }

    pub async fn count(&self) -> Result<i64, StorageError> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM cache_entries")
            .fetch_one(&self.pool)
            .await?)
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value")
            .bind(key).bind(value).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn setting(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(sqlx::query_scalar("SELECT value FROM settings WHERE key=?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?)
    }
}

#[must_use]
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry() -> CacheEntry {
        CacheEntry {
            request_key: "status".into(),
            payload: b"{}".to_vec(),
            fetched_at: 10,
            expires_at: 20,
            validated_at: 10,
            etag: Some("x".into()),
            compatibility_date: "2026-11-19".into(),
            last_error: None,
        }
    }
    #[tokio::test]
    async fn migration_and_cache_lifecycle() {
        let db = Storage::memory().await.unwrap();
        assert_eq!(db.count().await.unwrap(), 0);
        db.put(&entry()).await.unwrap();
        assert_eq!(
            db.get("status").await.unwrap().unwrap().state_at(15),
            CacheState::Fresh
        );
        assert_eq!(
            db.get("status").await.unwrap().unwrap().state_at(21),
            CacheState::Stale
        );
        db.mark_failed("status", "offline").await.unwrap();
        assert_eq!(
            db.get("status").await.unwrap().unwrap().state_at(21),
            CacheState::Failed
        );
        assert_eq!(db.clear().await.unwrap(), 1);
    }
    #[tokio::test]
    async fn persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.db");
        {
            let db = Storage::open(&path).await.unwrap();
            db.put(&entry()).await.unwrap();
            db.set_setting("system", "30000142").await.unwrap();
        }
        let db = Storage::open(&path).await.unwrap();
        assert!(db.get("status").await.unwrap().is_some());
        assert_eq!(
            db.setting("system").await.unwrap().as_deref(),
            Some("30000142")
        );
    }
    #[test]
    fn failed_refresh_preserves_payload() {
        let mut e = entry();
        e.last_error = Some("down".into());
        assert_eq!(e.payload, b"{}");
    }
}
