pub mod models;

use eventually_storage::{CacheEntry, CacheState, Storage, unix_now};
use reqwest::{Method, StatusCode, header};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::Arc, time::Duration};
use thiserror::Error;
use tokio::sync::{Mutex, Semaphore};

pub const COMPATIBILITY_DATE: &str = "2026-11-19";

#[derive(Debug, Clone)]
pub struct EsiConfig {
    pub base_url: String,
    pub sde_base_url: String,
    pub compatibility_date: String,
    pub user_agent: String,
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub max_concurrency: usize,
    pub max_retries: u8,
    pub default_ttl: Duration,
}
impl Default for EsiConfig {
    fn default() -> Self {
        Self {
            base_url: "https://esi.evetech.net".into(),
            sde_base_url: "https://sde.evetech.net/tranquility/latest".into(),
            compatibility_date: COMPATIBILITY_DATE.into(),
            user_agent: format!(
                "EVENTUALLY/{} (public ESI client)",
                env!("CARGO_PKG_VERSION")
            ),
            connect_timeout: Duration::from_secs(5),
            request_timeout: Duration::from_secs(20),
            max_concurrency: 4,
            max_retries: 3,
            default_ttl: Duration::from_secs(300),
        }
    }
}

#[derive(Debug, Error)]
pub enum EsiError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("transport error: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("storage error: {0}")]
    Storage(#[from] eventually_storage::StorageError),
    #[error("ESI returned HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("malformed response: {0}")]
    Malformed(String),
    #[error("request cancelled")]
    Cancelled,
    #[error("retry budget exhausted: {0}")]
    RetryExhausted(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSource {
    Network,
    Cache,
    StaleCache,
    Validated,
}
#[derive(Debug, Clone)]
pub struct Cached<T> {
    pub data: T,
    pub source: DataSource,
    pub fetched_at: i64,
    pub expires_at: i64,
    pub etag: Option<String>,
    /// Pagination metadata is present on network responses. Cached pages may
    /// omit it, so snapshot acquisition must start with a forced page one.
    pub total_pages: Option<u32>,
    pub last_modified: Option<String>,
}
#[derive(Debug, Clone)]
pub struct MarketPages {
    pub expected_pages: u32,
    pub requested_pages: u32,
    pub pages: Vec<Cached<Vec<models::MarketOrder>>>,
    pub failed_pages: Vec<u32>,
    pub consistent: bool,
    pub bounded: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaypointMode {
    Replace,
    Append,
    Prepend,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaypointOutcome {
    Accepted,
    Rejected { status: u16, message: String },
    Uncertain(String),
}

#[derive(Clone)]
pub struct EsiClient {
    config: EsiConfig,
    http: reqwest::Client,
    storage: Storage,
    permits: Arc<Semaphore>,
    keys: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl EsiClient {
    /// Performs one non-retried ESI UI write. Transport errors are uncertain:
    /// the server may have accepted the request before the connection failed.
    pub async fn set_waypoint(
        &self,
        access_token: &str,
        destination_id: i64,
        mode: WaypointMode,
    ) -> Result<WaypointOutcome, EsiError> {
        let base = reqwest::Url::parse(&self.config.base_url)
            .map_err(|e| EsiError::Config(e.to_string()))?;
        let mut url = base
            .join("ui/autopilot/waypoint")
            .map_err(|e| EsiError::Config(e.to_string()))?;
        if url.origin() != base.origin() {
            return Err(EsiError::Config(
                "refusing to send bearer token outside configured ESI origin".into(),
            ));
        }
        let (begin, clear) = match mode {
            WaypointMode::Replace => (false, true),
            WaypointMode::Append => (false, false),
            WaypointMode::Prepend => (true, false),
        };
        url.query_pairs_mut()
            .append_pair("add_to_beginning", if begin { "true" } else { "false" })
            .append_pair(
                "clear_other_waypoints",
                if clear { "true" } else { "false" },
            )
            .append_pair("destination_id", &destination_id.to_string());
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| EsiError::Cancelled)?;
        let response = match self
            .http
            .post(url)
            .bearer_auth(access_token)
            .header("X-Compatibility-Date", &self.config.compatibility_date)
            .send()
            .await
        {
            Ok(x) => x,
            Err(e) => return Ok(WaypointOutcome::Uncertain(truncate(&e.to_string(), 256))),
        };
        if response.status().is_success() {
            return Ok(WaypointOutcome::Accepted);
        }
        let status = response.status().as_u16();
        let message = truncate(&response.text().await.unwrap_or_default(), 256);
        Ok(WaypointOutcome::Rejected { status, message })
    }
    pub fn new(config: EsiConfig, storage: Storage) -> Result<Self, EsiError> {
        if config.max_concurrency == 0 {
            return Err(EsiError::Config("max_concurrency must be positive".into()));
        }
        let http = reqwest::Client::builder()
            .connect_timeout(config.connect_timeout)
            .timeout(config.request_timeout)
            .user_agent(&config.user_agent)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let max = config.max_concurrency;
        Ok(Self {
            config,
            http,
            storage,
            permits: Arc::new(Semaphore::new(max)),
            keys: Arc::new(Mutex::new(HashMap::new())),
        })
    }
    #[must_use]
    pub fn compatibility_date(&self) -> &str {
        &self.config.compatibility_date
    }
    pub async fn cache_count(&self) -> Result<i64, EsiError> {
        Ok(self.storage.count().await?)
    }
    pub async fn clear_cache(&self) -> Result<u64, EsiError> {
        Ok(self.storage.clear().await?)
    }
    pub async fn selected_system(&self) -> Result<Option<(i64, String)>, EsiError> {
        let Some(value) = self.storage.setting("selected_system").await? else {
            return Ok(None);
        };
        serde_json::from_str(&value)
            .map(Some)
            .map_err(|e| EsiError::Malformed(e.to_string()))
    }
    pub async fn set_selected_system(&self, id: i64, name: &str) -> Result<(), EsiError> {
        let value =
            serde_json::to_string(&(id, name)).map_err(|e| EsiError::Malformed(e.to_string()))?;
        Ok(self.storage.set_setting("selected_system", &value).await?)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        force: bool,
    ) -> Result<Cached<T>, EsiError> {
        self.request(Method::GET, path, None::<&()>, force, false)
            .await
    }
    async fn sde<T: DeserializeOwned>(
        &self,
        path: &str,
        force: bool,
    ) -> Result<Cached<T>, EsiError> {
        self.request(Method::GET, path, None::<&()>, force, true)
            .await
    }
    async fn post<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<Cached<T>, EsiError> {
        self.request(Method::POST, path, Some(body), true, false)
            .await
    }

    async fn request<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
        force: bool,
        sde: bool,
    ) -> Result<Cached<T>, EsiError> {
        let body_bytes = body
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|e| EsiError::Malformed(e.to_string()))?;
        let key = request_key(&method, path, body_bytes.as_deref(), sde);
        let lock = {
            let mut keys = self.keys.lock().await;
            Arc::clone(
                keys.entry(key.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(()))),
            )
        };
        let _key_guard = lock.lock().await;
        let now = unix_now();
        let cached = self
            .storage
            .get(&key)
            .await?
            .filter(|entry| entry.compatibility_date == self.config.compatibility_date);
        if !force {
            if let Some(entry) = &cached {
                if entry.compatibility_date == self.config.compatibility_date
                    && entry.state_at(now) == CacheState::Fresh
                {
                    return decode(entry, DataSource::Cache);
                }
            }
        }
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| EsiError::Cancelled)?;
        let base = if sde {
            &self.config.sde_base_url
        } else {
            &self.config.base_url
        };
        let url = format!("{}{}", base.trim_end_matches('/'), path);
        let mut last = String::new();
        for attempt in 0..=self.config.max_retries {
            let mut req = self
                .http
                .request(method.clone(), &url)
                .header("X-Compatibility-Date", &self.config.compatibility_date);
            if let Some(entry) = &cached {
                if let Some(etag) = &entry.etag {
                    req = req.header(header::IF_NONE_MATCH, etag);
                }
            }
            if let Some(bytes) = &body_bytes {
                req = req
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(bytes.clone());
            }
            match req.send().await {
                Ok(response) if response.status() == StatusCode::NOT_MODIFIED => {
                    let expiry =
                        expiry_from_headers(response.headers(), now, self.config.default_ttl);
                    self.storage.validated(&key, expiry, now).await?;
                    let mut entry = cached
                        .clone()
                        .ok_or_else(|| EsiError::Malformed("304 without cached response".into()))?;
                    entry.expires_at = expiry;
                    entry.validated_at = now;
                    return decode(&entry, DataSource::Validated);
                }
                Ok(response) if response.status().is_success() => {
                    let expiry =
                        expiry_from_headers(response.headers(), now, self.config.default_ttl);
                    let total_pages = response
                        .headers()
                        .get("x-pages")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse().ok());
                    let last_modified = response
                        .headers()
                        .get(header::LAST_MODIFIED)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    let etag = response
                        .headers()
                        .get(header::ETAG)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    let bytes = response.bytes().await?.to_vec();
                    let entry = CacheEntry {
                        request_key: key.clone(),
                        payload: bytes,
                        fetched_at: now,
                        expires_at: expiry,
                        validated_at: now,
                        etag,
                        compatibility_date: self.config.compatibility_date.clone(),
                        last_error: None,
                    };
                    let mut value = match decode(&entry, DataSource::Network) {
                        Ok(value) => value,
                        Err(error) => {
                            if let Some(previous) = &cached {
                                self.storage.mark_failed(&key, &error.to_string()).await?;
                                return decode(previous, DataSource::StaleCache);
                            }
                            return Err(error);
                        }
                    };
                    value.total_pages = total_pages;
                    value.last_modified = last_modified;
                    self.storage.put(&entry).await?;
                    return Ok(value);
                }
                Ok(response) => {
                    let status = response.status();
                    let retry_after = retry_after(response.headers());
                    let text = response.text().await.unwrap_or_default();
                    last = format!("HTTP {}: {}", status.as_u16(), truncate(&text, 256));
                    if retryable(status) && attempt < self.config.max_retries {
                        tokio::time::sleep(retry_after.unwrap_or_else(|| backoff(attempt))).await;
                        continue;
                    }
                    if !retryable(status) {
                        return Err(EsiError::Http {
                            status: status.as_u16(),
                            message: truncate(&text, 256),
                        });
                    }
                }
                Err(error) => {
                    last = error.to_string();
                    if attempt < self.config.max_retries {
                        tokio::time::sleep(backoff(attempt)).await;
                        continue;
                    }
                }
            }
        }
        if let Some(entry) = cached {
            self.storage.mark_failed(&key, &last).await?;
            let mut value = decode(&entry, DataSource::StaleCache)?;
            value.source = DataSource::StaleCache;
            return Ok(value);
        }
        Err(EsiError::RetryExhausted(last))
    }

    pub async fn status(&self, force: bool) -> Result<Cached<models::ServerStatus>, EsiError> {
        self.get("/status", force).await
    }
    pub async fn system_jumps(
        &self,
        force: bool,
    ) -> Result<Cached<Vec<models::SystemJump>>, EsiError> {
        self.get("/universe/system_jumps", force).await
    }
    pub async fn system_kills(
        &self,
        force: bool,
    ) -> Result<Cached<Vec<models::SystemKill>>, EsiError> {
        self.get("/universe/system_kills", force).await
    }
    pub async fn market_prices(
        &self,
        force: bool,
    ) -> Result<Cached<Vec<models::MarketPrice>>, EsiError> {
        self.get("/markets/prices", force).await
    }
    pub async fn market_orders(
        &self,
        region: i64,
        order_type: &str,
        page: u32,
        force: bool,
    ) -> Result<Cached<Vec<models::MarketOrder>>, EsiError> {
        self.get(
            &format!("/markets/{region}/orders?order_type={order_type}&page={page}"),
            force,
        )
        .await
    }
    /// Fetches regional order pages lazily up to `max_pages`. An empty page
    /// terminates the scan; callers choose the bound and can label partial data.
    pub async fn market_orders_pages(
        &self,
        region: i64,
        order_type: &str,
        max_pages: u32,
        force: bool,
    ) -> Result<Vec<Cached<Vec<models::MarketOrder>>>, EsiError> {
        let mut pages = Vec::new();
        for page in 1..=max_pages.max(1) {
            let value = self.market_orders(region, order_type, page, force).await?;
            let done = value.data.is_empty();
            pages.push(value);
            if done {
                break;
            }
        }
        Ok(pages)
    }
    /// Retrieves a bounded X-Pages generation. Page one is forced so its
    /// authoritative page count and cache generation are observable.
    pub async fn market_snapshot_pages(
        &self,
        region: i64,
        max_pages: u32,
    ) -> Result<MarketPages, EsiError> {
        let first = self.market_orders(region, "all", 1, true).await?;
        let expected = first.total_pages.unwrap_or(1).max(1);
        let bound = expected.min(max_pages.max(1));
        let generation = first.last_modified.clone();
        let mut pages = vec![first];
        let mut failed = Vec::new();
        let mut consistent = true;
        for page in 2..=bound {
            match self.market_orders(region, "all", page, true).await {
                Ok(value) => {
                    if generation.is_some() && value.last_modified != generation {
                        consistent = false;
                    }
                    pages.push(value);
                }
                Err(_) => failed.push(page),
            }
        }
        Ok(MarketPages {
            expected_pages: expected,
            requested_pages: bound,
            pages,
            failed_pages: failed,
            consistent,
            bounded: bound < expected,
        })
    }
    pub async fn market_orders_for_type(
        &self,
        region: i64,
        type_id: i64,
        max_pages: u32,
        force: bool,
    ) -> Result<Vec<Cached<Vec<models::MarketOrder>>>, EsiError> {
        let mut pages = Vec::new();
        for page in 1..=max_pages.max(1) {
            let value: Cached<Vec<models::MarketOrder>> = self
                .get(
                    &format!(
                        "/markets/{region}/orders?order_type=all&page={page}&type_id={type_id}"
                    ),
                    force,
                )
                .await?;
            let done = value.data.is_empty();
            pages.push(value);
            if done {
                break;
            }
        }
        Ok(pages)
    }
    pub async fn market_orders_for_type_all(
        &self,
        region: i64,
        type_id: i64,
        force: bool,
    ) -> Result<Cached<Vec<models::MarketOrder>>, EsiError> {
        self.get(
            &format!("/markets/{region}/orders?order_type=all&page=1&type_id={type_id}"),
            force,
        )
        .await
    }
    pub async fn market_history(
        &self,
        region: i64,
        item: i64,
        force: bool,
    ) -> Result<Cached<Vec<models::MarketHistory>>, EsiError> {
        self.get(&format!("/markets/{region}/history?type_id={item}"), force)
            .await
    }
    pub async fn resolve_names(
        &self,
        ids: &[i64],
    ) -> Result<Cached<Vec<models::ResolvedName>>, EsiError> {
        self.post("/universe/names", ids).await
    }
    pub async fn resolve_ids(
        &self,
        names: &[String],
    ) -> Result<Cached<models::ResolvedIds>, EsiError> {
        self.post("/universe/ids", names).await
    }
    pub async fn route(
        &self,
        request: &models::RouteRequest,
    ) -> Result<Cached<Vec<i64>>, EsiError> {
        self.post("/route", request).await
    }
    pub async fn system(
        &self,
        id: i64,
        force: bool,
    ) -> Result<Cached<models::SolarSystem>, EsiError> {
        self.sde(&format!("/mapSolarSystems/{id}.json"), force)
            .await
    }
    pub async fn region(&self, id: i64, force: bool) -> Result<Cached<models::Region>, EsiError> {
        self.sde(&format!("/mapRegions/{id}.json"), force).await
    }
    pub async fn constellation(
        &self,
        id: i64,
        force: bool,
    ) -> Result<Cached<models::Constellation>, EsiError> {
        self.sde(&format!("/mapConstellations/{id}.json"), force)
            .await
    }
    pub async fn item_type(
        &self,
        id: i64,
        force: bool,
    ) -> Result<Cached<models::ItemType>, EsiError> {
        self.sde(&format!("/types/{id}.json"), force).await
    }

    /// Fetches private character data into a character-partitioned cache. The
    /// bearer credential is only attached to the configured ESI origin and is
    /// never part of the cache key or diagnostics.
    pub async fn authenticated_get<T: DeserializeOwned>(
        &self,
        character_id: i64,
        authorization_context: &str,
        access_token: &str,
        path: &str,
        force: bool,
    ) -> Result<Cached<T>, EsiError> {
        let base = reqwest::Url::parse(&self.config.base_url)
            .map_err(|e| EsiError::Config(e.to_string()))?;
        let url = base
            .join(path.trim_start_matches('/'))
            .map_err(|e| EsiError::Config(e.to_string()))?;
        if url.origin() != base.origin() {
            return Err(EsiError::Config(
                "refusing to send bearer token outside configured ESI origin".into(),
            ));
        }
        let key = private_request_key(character_id, authorization_context, path);
        let lock = {
            let mut keys = self.keys.lock().await;
            Arc::clone(
                keys.entry(key.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(()))),
            )
        };
        let _guard = lock.lock().await;
        let now = unix_now();
        let cached = self
            .storage
            .get(&key)
            .await?
            .filter(|x| x.compatibility_date == self.config.compatibility_date);
        if !force {
            if let Some(entry) = &cached {
                if entry.state_at(now) == CacheState::Fresh {
                    return decode(entry, DataSource::Cache);
                }
            }
        }
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| EsiError::Cancelled)?;
        let response = self
            .http
            .get(url)
            .bearer_auth(access_token)
            .header("X-Compatibility-Date", &self.config.compatibility_date)
            .send()
            .await?;
        if !response.status().is_success() {
            let status = response.status();
            let message = truncate(&response.text().await.unwrap_or_default(), 256);
            if let Some(entry) = cached {
                self.storage.mark_failed(&key, &message).await?;
                return decode(&entry, DataSource::StaleCache);
            }
            return Err(EsiError::Http {
                status: status.as_u16(),
                message,
            });
        }
        let expires_at = expiry_from_headers(response.headers(), now, self.config.default_ttl);
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|x| x.to_str().ok())
            .map(str::to_owned);
        let entry = CacheEntry {
            request_key: key,
            payload: response.bytes().await?.to_vec(),
            fetched_at: now,
            expires_at,
            validated_at: now,
            etag,
            compatibility_date: self.config.compatibility_date.clone(),
            last_error: None,
        };
        let value = decode(&entry, DataSource::Network)?;
        self.storage.put(&entry).await?;
        Ok(value)
    }

    pub async fn character_location(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<models::CharacterLocation>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/location"),
            force,
        )
        .await
    }
    pub async fn character_ship(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<models::CharacterShip>, EsiError> {
        self.authenticated_get(id, context, token, &format!("/characters/{id}/ship"), force)
            .await
    }
    pub async fn character_online(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<models::CharacterOnline>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/online"),
            force,
        )
        .await
    }
    pub async fn character_wallet(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<f64>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/wallet"),
            force,
        )
        .await
    }
    pub async fn character_skills(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<models::CharacterSkills>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/skills"),
            force,
        )
        .await
    }
    pub async fn character_skillqueue(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<Vec<models::SkillQueueEntry>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/skillqueue"),
            force,
        )
        .await
    }
    pub async fn character_mining(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<Vec<models::MiningEntry>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/mining"),
            force,
        )
        .await
    }
    pub async fn character_assets(
        &self,
        id: i64,
        context: &str,
        token: &str,
        page: u32,
        force: bool,
    ) -> Result<Cached<Vec<models::Asset>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/assets?page={page}"),
            force,
        )
        .await
    }
    pub async fn character_orders(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<Vec<models::CharacterOrder>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/orders"),
            force,
        )
        .await
    }
    /// Reads character-saved fittings. This is not the active ship fitting and
    /// requires the explicit `esi-fittings.read_fittings.v1` grant.
    pub async fn character_fittings(
        &self,
        id: i64,
        context: &str,
        token: &str,
        force: bool,
    ) -> Result<Cached<Vec<models::SavedFitting>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/fittings"),
            force,
        )
        .await
    }
    /// Character blueprint inventory. Requires `esi-characters.read_blueprints.v1`.
    pub async fn character_blueprints(
        &self,
        id: i64,
        context: &str,
        token: &str,
        page: u32,
        force: bool,
    ) -> Result<Cached<Vec<models::CharacterBlueprint>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/blueprints?page={page}"),
            force,
        )
        .await
    }
    /// Character jobs. Requires `esi-industry.read_character_jobs.v1`.
    pub async fn character_industry_jobs(
        &self,
        id: i64,
        context: &str,
        token: &str,
        include_completed: bool,
        force: bool,
    ) -> Result<Cached<Vec<models::IndustryJob>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/industry/jobs?include_completed={include_completed}"),
            force,
        )
        .await
    }
    /// Public activity cost indices used as one explicit installation-cost input.
    pub async fn industry_systems(
        &self,
        force: bool,
    ) -> Result<Cached<Vec<models::IndustrySystem>>, EsiError> {
        self.request(Method::GET, "/industry/systems", None::<&()>, force, false)
            .await
    }
    pub async fn wallet_journal(
        &self,
        id: i64,
        context: &str,
        token: &str,
        page: u32,
        force: bool,
    ) -> Result<Cached<Vec<models::WalletJournalEntry>>, EsiError> {
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/wallet/journal?page={page}"),
            force,
        )
        .await
    }
    pub async fn wallet_transactions(
        &self,
        id: i64,
        context: &str,
        token: &str,
        from_id: Option<i64>,
        force: bool,
    ) -> Result<Cached<Vec<models::WalletTransaction>>, EsiError> {
        let suffix = from_id.map_or_else(String::new, |x| format!("?from_id={x}"));
        self.authenticated_get(
            id,
            context,
            token,
            &format!("/characters/{id}/wallet/transactions{suffix}"),
            force,
        )
        .await
    }
}

fn decode<T: DeserializeOwned>(
    entry: &CacheEntry,
    source: DataSource,
) -> Result<Cached<T>, EsiError> {
    let data =
        serde_json::from_slice(&entry.payload).map_err(|e| EsiError::Malformed(e.to_string()))?;
    Ok(Cached {
        data,
        source,
        fetched_at: entry.fetched_at,
        expires_at: entry.expires_at,
        etag: entry.etag.clone(),
        total_pages: None,
        last_modified: None,
    })
}
fn request_key(method: &Method, path: &str, body: Option<&[u8]>, sde: bool) -> String {
    let mut h = Sha256::new();
    h.update(method.as_str());
    h.update(if sde { b"sde" } else { b"esi" });
    h.update(path.as_bytes());
    if let Some(b) = body {
        h.update(b);
    }
    format!("{:x}", h.finalize())
}
fn private_request_key(character_id: i64, context: &str, path: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"private");
    h.update(character_id.to_le_bytes());
    h.update(context.as_bytes());
    h.update(path.as_bytes());
    format!("private:{character_id}:{:x}", h.finalize())
}
fn expiry_from_headers(headers: &header::HeaderMap, now: i64, fallback: Duration) -> i64 {
    headers
        .get(header::EXPIRES)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| httpdate::parse_http_date(s).ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(now + fallback.as_secs() as i64, |d| d.as_secs() as i64)
}
fn retry_after(h: &header::HeaderMap) -> Option<Duration> {
    h.get(header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
}
fn retryable(s: StatusCode) -> bool {
    s == StatusCode::TOO_MANY_REQUESTS
        || s == StatusCode::from_u16(420).unwrap_or(StatusCode::TOO_MANY_REQUESTS)
        || s.is_server_error()
}
fn backoff(attempt: u8) -> Duration {
    let base = 100u64.saturating_mul(1u64 << attempt.min(6));
    Duration::from_millis(base + rand::random_range(0..=base / 2))
}
fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[cfg(test)]
mod tests;
