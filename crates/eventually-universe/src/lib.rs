//! Offline access to CCP's Static Data Export (SDE).
//! The importer builds a replacement SQLite database and only activates it
//! after validation, so an interrupted update cannot damage the live database.

mod models;
pub use models::*;

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool, sqlite::SqlitePoolOptions};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    pin::Pin,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    fs,
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
};
use tokio_util::sync::CancellationToken;
use url::Url;

const SCHEMA: &str = include_str!("schema.sql");
const TABLES: &[&str] = &[
    "categories",
    "groups",
    "marketGroups",
    "types",
    "dogmaAttributes",
    "dogmaEffects",
    "typeDogma",
    "mapRegions",
    "mapConstellations",
    "mapSolarSystems",
    "mapStargates",
    "npcStations",
    "npcCorporations",
    "factions",
    "npcCharacters",
    "blueprints",
    "typeMaterials",
    "typeBonus",
    "compressibleTypes",
];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("SDE network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("SDE I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("universe database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("invalid SDE data: {0}")]
    Invalid(String),
    #[error("SDE operation cancelled")]
    Cancelled,
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub release: String,
    pub build_number: i64,
    pub release_date: String,
    pub tables: BTreeMap<String, TableEntry>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct TableEntry {
    pub version: String,
    pub jsonl: JsonlEntry,
}
#[derive(Debug, Clone, Deserialize)]
pub struct JsonlEntry {
    pub url: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireManifest {
    build_number: i64,
    release_date: String,
    files: BTreeMap<String, WireFile>,
}
#[derive(Deserialize)]
struct WireFile {
    sha256: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    Discovering,
    Downloading {
        table: String,
        completed: usize,
        total: usize,
        bytes: u64,
    },
    Importing {
        table: String,
        completed: usize,
        total: usize,
    },
    Validating,
    Activating,
    Complete {
        release: String,
    },
}

#[derive(Clone)]
pub struct SdeManager {
    client: reqwest::Client,
    base_url: Url,
    database: PathBuf,
    max_line_bytes: usize,
}

impl SdeManager {
    pub fn new(base_url: Url, database: PathBuf, user_agent: &str) -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(user_agent)
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(300))
            .build()?;
        Ok(Self {
            client,
            base_url,
            database,
            max_line_bytes: 16 * 1024 * 1024,
        })
    }
    pub async fn discover(&self) -> Result<Manifest> {
        let response = self
            .client
            .get(
                self.base_url
                    .join("manifest.json")
                    .map_err(|e| Error::Invalid(e.to_string()))?,
            )
            .send()
            .await?
            .error_for_status()?;
        let final_url = response.url().clone();
        let release = final_url
            .path_segments()
            .and_then(|mut x| x.nth_back(1))
            .filter(|x| *x != "latest")
            .unwrap_or("unknown")
            .to_owned();
        let wire: WireManifest = response.json().await?;
        let root = final_url
            .join("./")
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let tables = TABLES
            .iter()
            .filter_map(|name| {
                let file = wire.files.get(&format!("{name}.fb"))?;
                let url = root.join(&format!("{name}.jsonl")).ok()?;
                Some((
                    (*name).to_owned(),
                    TableEntry {
                        version: file.sha256.clone(),
                        jsonl: JsonlEntry {
                            url: url.to_string(),
                        },
                    },
                ))
            })
            .collect();
        Ok(Manifest {
            release,
            build_number: wire.build_number,
            release_date: wire.release_date,
            tables,
        })
    }
    pub async fn installed(&self) -> Result<Option<DatasetInfo>> {
        if !fs::try_exists(&self.database).await? {
            return Ok(None);
        }
        Ok(Some(UniverseDb::open(&self.database).await?.info().await?))
    }
    pub async fn install<F>(
        &self,
        cancel: CancellationToken,
        mut progress: F,
    ) -> Result<DatasetInfo>
    where
        F: FnMut(Progress) + Send,
    {
        progress(Progress::Discovering);
        let manifest = self.discover().await?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let parent = self
            .database
            .parent()
            .ok_or_else(|| Error::Invalid("database path has no parent".into()))?;
        fs::create_dir_all(parent).await?;
        let work = tempfile::Builder::new()
            .prefix("eventually-sde-")
            .tempdir_in(parent)?;
        for (index, table) in TABLES.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let Some(entry) = manifest.tables.get(*table) else {
                continue;
            };
            let url = Url::parse(&entry.jsonl.url)
                .or_else(|_| self.base_url.join(&entry.jsonl.url))
                .map_err(|e| Error::Invalid(e.to_string()))?;
            let mut response = self.client.get(url).send().await?.error_for_status()?;
            let expected_hash = response
                .url()
                .path_segments()
                .and_then(Iterator::last)
                .and_then(|x| x.strip_suffix(".jsonl"))
                .filter(|x| x.len() == 64 && x.chars().all(|c| c.is_ascii_hexdigit()))
                .map(str::to_owned);
            let path = work.path().join(format!("{table}.jsonl"));
            let mut output = fs::File::create(path).await?;
            let mut bytes = 0;
            let mut digest = Sha256::new();
            while let Some(chunk) = response.chunk().await? {
                if cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                bytes += chunk.len() as u64;
                digest.update(&chunk);
                output.write_all(&chunk).await?;
                progress(Progress::Downloading {
                    table: (*table).into(),
                    completed: index + 1,
                    total: TABLES.len(),
                    bytes,
                });
            }
            if let Some(expected) = expected_hash {
                let actual = digest
                    .finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>();
                if actual != expected {
                    return Err(Error::Invalid(format!("{table} SHA-256 mismatch")));
                }
            }
        }
        let replacement = work.path().join("universe.sqlite3");
        import_directory(
            work.path(),
            &replacement,
            &manifest,
            self.max_line_bytes,
            &cancel,
            &mut progress,
        )
        .await?;
        progress(Progress::Activating);
        activate(&replacement, &self.database).await?;
        let info = UniverseDb::open(&self.database).await?.info().await?;
        progress(Progress::Complete {
            release: info.release.clone(),
        });
        Ok(info)
    }
}

async fn pool(path: &Path) -> Result<SqlitePool> {
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true);
    Ok(SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?)
}

pub async fn import_directory<F>(
    source: &Path,
    target: &Path,
    manifest: &Manifest,
    max_line_bytes: usize,
    cancel: &CancellationToken,
    progress: &mut F,
) -> Result<()>
where
    F: FnMut(Progress) + Send,
{
    if fs::try_exists(target).await? {
        fs::remove_file(target).await?;
    }
    let db = pool(target).await?;
    for statement in SCHEMA.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        sqlx::query(statement).execute(&db).await?;
    }
    let mut tx = db.begin().await?;
    for (index, table) in TABLES.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let path = source.join(format!("{table}.jsonl"));
        if !fs::try_exists(&path).await? {
            continue;
        }
        progress(Progress::Importing {
            table: (*table).into(),
            completed: index + 1,
            total: TABLES.len(),
        });
        let mut input = BufReader::new(fs::File::open(path).await?);
        let gzip = input.fill_buf().await?.starts_with(&[0x1f, 0x8b]);
        let reader: Pin<Box<dyn tokio::io::AsyncBufRead + Send>> = if gzip {
            Box::pin(BufReader::new(
                async_compression::tokio::bufread::GzipDecoder::new(input),
            ))
        } else {
            Box::pin(input)
        };
        let mut lines = reader.lines();
        while let Some(line) = lines.next_line().await? {
            if line.len() > max_line_bytes {
                return Err(Error::Invalid(format!("{table} record exceeds line limit")));
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let value: Value =
                serde_json::from_str(&line).map_err(|e| Error::Invalid(format!("{table}: {e}")))?;
            insert(table, &value, &mut tx).await?;
        }
    }
    derive_skill_requirements(&mut tx).await?;
    sqlx::query(
        "INSERT INTO types_fts(rowid,name,description) SELECT id,name,description FROM types",
    )
    .execute(&mut *tx)
    .await?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string();
    for (key, value) in [
        ("release", manifest.release.clone()),
        ("build_number", manifest.build_number.to_string()),
        ("release_date", manifest.release_date.clone()),
        ("installed_at", now),
    ] {
        sqlx::query("INSERT INTO metadata(key,value) VALUES(?,?)")
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await?;
    }
    for (name, entry) in &manifest.tables {
        sqlx::query("INSERT INTO metadata(key,value) VALUES(?,?)")
            .bind(format!("table:{name}"))
            .bind(&entry.version)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    progress(Progress::Validating);
    let check: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&db)
        .await?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM types")
        .fetch_one(&db)
        .await?;
    db.close().await;
    if check != "ok" || count == 0 {
        return Err(Error::Invalid(format!(
            "validation failed: {check}; {count} item types"
        )));
    }
    Ok(())
}

async fn activate(replacement: &Path, live: &Path) -> Result<()> {
    let backup = live.with_extension("sqlite3.previous");
    if fs::try_exists(&backup).await? {
        fs::remove_file(&backup).await?;
    }
    let had_live = fs::try_exists(live).await?;
    if had_live {
        fs::rename(live, &backup).await?;
    }
    if let Err(error) = fs::rename(replacement, live).await {
        if had_live {
            let _ = fs::rename(&backup, live).await;
        }
        return Err(error.into());
    }
    if had_live {
        fs::remove_file(backup).await?;
    }
    Ok(())
}

fn id(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or_default()
}
fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}
fn text(v: &Value, key: &str) -> String {
    localized(v.get(key)).unwrap_or_default()
}
fn localized(v: Option<&Value>) -> Option<String> {
    let v = v?;
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.get("en").and_then(Value::as_str).map(str::to_owned))
}
fn boolean(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

async fn insert(
    table: &str,
    v: &Value,
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
) -> Result<()> {
    macro_rules! q { ($sql:literal $(,$arg:expr)*) => {{ sqlx::query($sql)$(.bind($arg))*.execute(&mut **tx).await?; }}; }
    match table {
        "categories" => q!(
            "INSERT OR REPLACE INTO categories VALUES(?,?,?)",
            id(v, "categoryID"),
            text(v, "name"),
            boolean(v, "published", true)
        ),
        "groups" => q!(
            "INSERT OR REPLACE INTO groups VALUES(?,?,?,?)",
            id(v, "groupID"),
            id(v, "categoryID"),
            text(v, "name"),
            boolean(v, "published", true)
        ),
        "marketGroups" => q!(
            "INSERT OR REPLACE INTO market_groups VALUES(?,?,?,?)",
            id(v, "marketGroupID"),
            v.get("parentGroupID").and_then(Value::as_i64),
            text(v, "name"),
            text(v, "description")
        ),
        "types" => q!(
            "INSERT OR REPLACE INTO types VALUES(?,?,?,?,?,?,?,?,?,?)",
            id(v, "typeID"),
            id(v, "groupID"),
            v.get("marketGroupID").and_then(Value::as_i64),
            text(v, "name"),
            text(v, "description"),
            num(v, "volume"),
            num(v, "packagedVolume"),
            num(v, "mass"),
            id(v, "portionSize").max(1),
            boolean(v, "published", true)
        ),
        "dogmaAttributes" => q!(
            "INSERT OR REPLACE INTO dogma_attributes VALUES(?,?,?,?,?)",
            id(v, "attributeID"),
            v.get("name").and_then(Value::as_str).unwrap_or(""),
            text(v, "displayName"),
            v.get("unitID").and_then(Value::as_i64),
            boolean(v, "published", true)
        ),
        "dogmaEffects" => q!(
            "INSERT OR REPLACE INTO dogma_effects VALUES(?,?,?,?)",
            id(v, "effectID"),
            v.get("name").and_then(Value::as_str).unwrap_or(""),
            text(v, "displayName"),
            text(v, "description")
        ),
        "typeDogma" => {
            let tid = id(v, "typeID");
            for a in v
                .get("dogmaAttributes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                q!(
                    "INSERT OR REPLACE INTO type_attributes VALUES(?,?,?)",
                    tid,
                    id(a, "attributeID"),
                    num(a, "value").unwrap_or_default()
                );
            }
            for e in v
                .get("dogmaEffects")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                q!(
                    "INSERT OR REPLACE INTO type_effects VALUES(?,?,?)",
                    tid,
                    id(e, "effectID"),
                    boolean(e, "isDefault", false)
                );
            }
        }
        "mapRegions" => q!(
            "INSERT OR REPLACE INTO regions VALUES(?,?)",
            id(v, "regionID"),
            text(v, "name")
        ),
        "mapConstellations" => q!(
            "INSERT OR REPLACE INTO constellations VALUES(?,?,?)",
            id(v, "constellationID"),
            id(v, "regionID"),
            text(v, "name")
        ),
        "mapSolarSystems" => q!(
            "INSERT OR REPLACE INTO solar_systems VALUES(?,?,?,?,?)",
            id(v, "solarSystemID"),
            id(v, "constellationID"),
            id(v, "regionID"),
            text(v, "name"),
            num(v, "securityStatus").unwrap_or_default()
        ),
        "mapStargates" => q!(
            "INSERT OR REPLACE INTO stargates VALUES(?,?,?,?)",
            id(v, "stargateID"),
            id(v, "solarSystemID"),
            v.pointer("/destination/solarSystemID")
                .and_then(Value::as_i64)
                .unwrap_or_default(),
            v.pointer("/destination/stargateID")
                .and_then(Value::as_i64)
                .unwrap_or_default()
        ),
        "npcStations" => q!(
            "INSERT OR REPLACE INTO stations(id,system_id,type_id,owner_id,name) VALUES(?,?,?,?,?)",
            id(v, "stationID"),
            id(v, "solarSystemID"),
            id(v, "typeID"),
            id(v, "ownerID"),
            text(v, "name")
        ),
        "factions" => q!(
            "INSERT OR REPLACE INTO factions VALUES(?,?)",
            id(v, "factionID"),
            text(v, "name")
        ),
        "npcCorporations" => q!(
            "INSERT OR REPLACE INTO npc_corporations VALUES(?,?,?)",
            id(v, "corporationID"),
            text(v, "name"),
            v.get("factionID").and_then(Value::as_i64)
        ),
        "npcCharacters" if v.get("agent").is_some() => {
            q!(
                "INSERT OR REPLACE INTO agents VALUES(?,?,?,?,?,?,?)",
                id(v, "characterID"),
                text(v, "name"),
                id(v, "corporationID"),
                v.get("locationID").and_then(Value::as_i64),
                v.get("solarSystemID").and_then(Value::as_i64),
                v.pointer("/agent/level").and_then(Value::as_i64),
                v.pointer("/agent/agentTypeID").and_then(Value::as_i64)
            );
        }
        "npcCharacters" => {}
        "typeMaterials" => {
            let source = id(v, "typeID");
            for m in v
                .get("materials")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                q!(
                    "INSERT OR REPLACE INTO type_materials VALUES(?,?,?)",
                    source,
                    id(m, "materialTypeID"),
                    id(m, "quantity")
                );
            }
        }
        "typeBonus" => {
            let tid = id(v, "typeID");
            for collection in ["roleBonuses", "types", "miscBonuses"] {
                for b in v
                    .get(collection)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    q!(
                        "INSERT OR REPLACE INTO type_bonuses VALUES(?,?,?,?,?)",
                        tid,
                        num(b, "bonus"),
                        b.get("unitID").and_then(Value::as_i64),
                        id(b, "importance"),
                        text(b, "bonusText")
                    );
                }
            }
        }
        "compressibleTypes" => q!(
            "INSERT OR REPLACE INTO compressed_types VALUES(?,?)",
            id(v, "typeID"),
            id(v, "compressedTypeID")
        ),
        "blueprints" => {
            let bid = id(v, "blueprintTypeID");
            if let Some(activity) = v.pointer("/activities/manufacturing") {
                let time = id(activity, "time");
                for product in activity
                    .get("products")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    for material in activity
                        .get("materials")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        q!(
                            "INSERT OR REPLACE INTO blueprints VALUES(?,?,?,?,?,?)",
                            bid,
                            id(product, "typeID"),
                            id(product, "quantity"),
                            id(material, "typeID"),
                            id(material, "quantity"),
                            time
                        );
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

async fn derive_skill_requirements(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> Result<()> {
    for (skill_attr, level_attr) in [
        (182, 277),
        (183, 278),
        (184, 279),
        (1285, 1286),
        (1289, 1287),
        (1290, 1288),
    ] {
        sqlx::query("INSERT OR REPLACE INTO skill_requirements SELECT s.type_id,CAST(s.value AS INTEGER),CAST(COALESCE(l.value,1) AS INTEGER) FROM type_attributes s LEFT JOIN type_attributes l ON l.type_id=s.type_id AND l.attribute_id=? WHERE s.attribute_id=? AND s.value>0").bind(level_attr).bind(skill_attr).execute(&mut **tx).await?;
    }
    Ok(())
}

#[derive(Clone)]
pub struct UniverseDb {
    pool: SqlitePool,
    path: PathBuf,
}
impl UniverseDb {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        if !fs::try_exists(path.as_ref()).await? {
            return Err(Error::Invalid(
                "static universe database is not installed".into(),
            ));
        }
        Ok(Self {
            pool: pool(path.as_ref()).await?,
            path: path.as_ref().to_owned(),
        })
    }
    pub async fn info(&self) -> Result<DatasetInfo> {
        let get = |key: &'static str| async move {
            sqlx::query_scalar::<_, String>("SELECT value FROM metadata WHERE key=?")
                .bind(key)
                .fetch_one(&self.pool)
                .await
        };
        Ok(DatasetInfo {
            release: get("release").await?,
            build_number: get("build_number").await?.parse().unwrap_or_default(),
            release_date: get("release_date").await?,
            installed_at: get("installed_at").await?.parse().unwrap_or_default(),
            table_count: sqlx::query_scalar(
                "SELECT count(*) FROM metadata WHERE key LIKE 'table:%'",
            )
            .fetch_one(&self.pool)
            .await?,
            database_size_bytes: fs::metadata(&self.path).await?.len(),
        })
    }
    pub async fn item(&self, item_id: i64) -> Result<Option<Item>> {
        let row=sqlx::query("SELECT t.*,g.name group_name,g.category_id,c.name category_name FROM types t LEFT JOIN groups g ON g.id=t.group_id LEFT JOIN categories c ON c.id=g.category_id WHERE t.id=?").bind(item_id).fetch_optional(&self.pool).await?;
        Ok(row.map(|r| Item {
            id: r.get("id"),
            name: r.get("name"),
            description: r.get("description"),
            group_id: r.get("group_id"),
            group_name: r.try_get("group_name").ok(),
            category_id: r.try_get("category_id").ok(),
            category_name: r.try_get("category_name").ok(),
            market_group_id: r.try_get("market_group_id").ok(),
            volume: r.try_get("volume").ok(),
            packaged_volume: r.try_get("packaged_volume").ok(),
            mass: r.try_get("mass").ok(),
            portion_size: r.get("portion_size"),
            published: r.get("published"),
        }))
    }
    pub async fn station_system(&self, station_id: i64) -> Result<Option<i64>> {
        Ok(
            sqlx::query_scalar("SELECT system_id FROM stations WHERE id=?")
                .bind(station_id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn item_volumes(
        &self,
        type_ids: &[i64],
    ) -> Result<std::collections::HashMap<i64, f64>> {
        let ids: Vec<_> = type_ids.iter().copied().take(5_000).collect();
        if ids.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let sql = format!(
            "SELECT id,COALESCE(volume,0) FROM types WHERE id IN ({})",
            vec!["?"; ids.len()].join(",")
        );
        let mut query = sqlx::query(&sql);
        for id in ids {
            query = query.bind(id)
        }
        Ok(query
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|r| (r.get(0), r.get(1)))
            .collect())
    }
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchResult>> {
        let pattern = format!("%{}%", query.replace('%', "\\%").replace('_', "\\_"));
        let first = query
            .chars()
            .next()
            .map_or_else(|| "%".into(), |x| format!("{x}%"));
        let min_len = query.chars().count().saturating_sub(3) as i64;
        let max_len = query.chars().count().saturating_add(3) as i64;
        let rows=sqlx::query("SELECT t.id,t.name,COALESCE(g.category_id,0) category_id FROM types t LEFT JOIN groups g ON g.id=t.group_id WHERE t.name LIKE ? ESCAPE '\\' OR (t.name LIKE ? AND length(t.name) BETWEEN ? AND ?) UNION ALL SELECT id,name,-1 FROM solar_systems WHERE name LIKE ? ESCAPE '\\' UNION ALL SELECT id,name,-2 FROM regions WHERE name LIKE ? ESCAPE '\\' UNION ALL SELECT id,name,-3 FROM stations WHERE name<>'' AND name LIKE ? ESCAPE '\\' UNION ALL SELECT id,name,-4 FROM agents WHERE name<>'' AND name LIKE ? ESCAPE '\\' LIMIT 2000").bind(&pattern).bind(first).bind(min_len).bind(max_len).bind(&pattern).bind(&pattern).bind(&pattern).bind(&pattern).fetch_all(&self.pool).await?;
        let needle = query.to_lowercase();
        let mut out: Vec<_> = rows
            .into_iter()
            .map(|r| {
                let name: String = r.get("name");
                let category: i64 = r.get("category_id");
                let lower = name.to_lowercase();
                let score = if lower == needle {
                    0
                } else if lower.starts_with(&needle) {
                    10 + (lower.len() - needle.len()) as i64
                } else {
                    100 + strsim::levenshtein(&lower, &needle) as i64
                };
                SearchResult {
                    id: r.get("id"),
                    name,
                    kind: match category {
                        -1 => EntityKind::System,
                        -2 => EntityKind::Region,
                        -3 => EntityKind::Station,
                        -4 => EntityKind::Agent,
                        6 => EntityKind::Ship,
                        16 => EntityKind::Skill,
                        _ => EntityKind::Item,
                    },
                    score,
                }
            })
            .collect();
        out.sort_by_key(|r| (r.score, r.name.to_lowercase()));
        out.truncate(limit);
        Ok(out)
    }
    pub async fn attributes(&self, type_id: i64) -> Result<Vec<Attribute>> {
        Ok(sqlx::query("SELECT a.id,a.name,a.display_name,a.unit_id,t.value FROM type_attributes t JOIN dogma_attributes a ON a.id=t.attribute_id WHERE t.type_id=? AND a.display_name<>'' ORDER BY a.display_name").bind(type_id).fetch_all(&self.pool).await?.into_iter().map(|r|Attribute{id:r.get(0),name:r.get(1),display_name:r.get(2),unit_id:r.get(3),value:r.get(4)}).collect())
    }
    pub async fn requirements(&self, type_id: i64) -> Result<Vec<SkillRequirement>> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut queue = VecDeque::from([type_id]);
        while let Some(id) = queue.pop_front() {
            for r in sqlx::query("SELECT s.skill_id,t.name,s.level FROM skill_requirements s JOIN types t ON t.id=s.skill_id WHERE s.type_id=?").bind(id).fetch_all(&self.pool).await? { let sid:r#i64=r.get(0); if seen.insert(sid){out.push(SkillRequirement{skill_id:sid,skill_name:r.get(1),level:r.get::<i64,_>(2) as i32});queue.push_back(sid);} }
        }
        Ok(out)
    }
    /// Training-time multiplier (dogma attribute 275). Unknown ranks stay unknown.
    pub async fn skill_rank(&self, skill_id: i64) -> Result<Option<u32>> {
        Ok(sqlx::query_scalar::<_, f64>(
            "SELECT value FROM type_attributes WHERE type_id=? AND attribute_id=275",
        )
        .bind(skill_id)
        .fetch_optional(&self.pool)
        .await?
        .map(|x| x.round() as u32)
        .filter(|x| *x > 0))
    }
    pub async fn agent(&self, agent_id: i64) -> Result<Option<Agent>> {
        let row=sqlx::query("SELECT a.id,a.name,a.corporation_id,c.name,f.name,a.station_id,n.name,COALESCE(a.system_id,n.system_id),s.name,a.level,a.agent_type_id FROM agents a LEFT JOIN npc_corporations c ON c.id=a.corporation_id LEFT JOIN factions f ON f.id=c.faction_id LEFT JOIN stations n ON n.id=a.station_id LEFT JOIN solar_systems s ON s.id=COALESCE(a.system_id,n.system_id) WHERE a.id=?").bind(agent_id).fetch_optional(&self.pool).await?;
        Ok(row.map(|r| Agent {
            id: r.get(0),
            name: r.get(1),
            corporation_id: r.get(2),
            corporation_name: r.get(3),
            faction_name: r.get(4),
            station_id: r.get(5),
            station_name: r.get(6),
            system_id: r.get(7),
            system_name: r.get(8),
            level: r.get::<Option<i64>, _>(9).map(|x| x as u8),
            agent_type_id: r.get(10),
        }))
    }
    pub async fn evaluate_requirements(
        &self,
        type_id: i64,
        trained: &HashMap<i64, i32>,
    ) -> Result<Vec<RequirementStatus>> {
        Ok(self
            .requirements(type_id)
            .await?
            .into_iter()
            .map(|r| {
                let level = *trained.get(&r.skill_id).unwrap_or(&0);
                RequirementStatus {
                    skill_id: r.skill_id,
                    skill_name: r.skill_name,
                    required_level: r.level,
                    trained_level: level,
                    satisfied: level >= r.level,
                }
            })
            .collect())
    }
    pub async fn system(&self, id: i64) -> Result<Option<SolarSystem>> {
        Ok(sqlx::query("SELECT id,name,constellation_id,region_id,security_status FROM solar_systems WHERE id=?").bind(id).fetch_optional(&self.pool).await?.map(|r|SolarSystem{id:r.get(0),name:r.get(1),constellation_id:r.get(2),region_id:r.get(3),security_status:r.get(4)}))
    }
    pub async fn adjacent(&self, id: i64) -> Result<Vec<SolarSystem>> {
        Ok(sqlx::query("SELECT DISTINCT s.id,s.name,s.constellation_id,s.region_id,s.security_status FROM stargates g JOIN solar_systems s ON s.id=g.destination_system_id WHERE g.system_id=? ORDER BY s.name").bind(id).fetch_all(&self.pool).await?.into_iter().map(|r|SolarSystem{id:r.get(0),name:r.get(1),constellation_id:r.get(2),region_id:r.get(3),security_status:r.get(4)}).collect())
    }
    /// Loads the static systems needed to construct an offline navigation graph.
    pub async fn navigation_systems(&self) -> Result<Vec<(SolarSystem, u32)>> {
        Ok(sqlx::query("SELECT s.id,s.name,s.constellation_id,s.region_id,s.security_status,COUNT(n.id) FROM solar_systems s LEFT JOIN stations n ON n.system_id=s.id GROUP BY s.id ORDER BY s.id")
            .fetch_all(&self.pool).await?.into_iter().map(|r|(SolarSystem{id:r.get(0),name:r.get(1),constellation_id:r.get(2),region_id:r.get(3),security_status:r.get(4)},r.get::<i64,_>(5) as u32)).collect())
    }
    pub async fn stargate_connections(&self) -> Result<Vec<StargateConnection>> {
        Ok(sqlx::query("SELECT DISTINCT system_id,destination_system_id FROM stargates WHERE system_id<>destination_system_id ORDER BY system_id,destination_system_id")
            .fetch_all(&self.pool).await?.into_iter().map(|r|StargateConnection{from_system_id:r.get(0),to_system_id:r.get(1)}).collect())
    }
    pub async fn within_jumps(
        &self,
        start: i64,
        jumps: usize,
    ) -> Result<Vec<(SolarSystem, usize)>> {
        let mut out = Vec::new();
        let mut seen = HashSet::from([start]);
        let mut q = VecDeque::from([(start, 0)]);
        while let Some((id, d)) = q.pop_front() {
            if d == jumps {
                continue;
            }
            for s in self.adjacent(id).await? {
                if seen.insert(s.id) {
                    out.push((s.clone(), d + 1));
                    q.push_back((s.id, d + 1));
                }
            }
        }
        Ok(out)
    }
    pub async fn blueprint_materials(&self, id: i64) -> Result<Vec<BlueprintMaterial>> {
        Ok(
            sqlx::query("SELECT * FROM blueprints WHERE blueprint_type_id=?")
                .bind(id)
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .map(|r| BlueprintMaterial {
                    blueprint_type_id: r.get(0),
                    product_type_id: r.get(1),
                    product_quantity: r.get(2),
                    material_type_id: r.get(3),
                    material_quantity: r.get(4),
                    time_seconds: r.get(5),
                })
                .collect(),
        )
    }
    /// Resolves every ordinary manufacturing recipe that produces `product_type_id`.
    pub async fn blueprints_for_product(
        &self,
        product_type_id: i64,
    ) -> Result<Vec<BlueprintMaterial>> {
        Ok(sqlx::query("SELECT * FROM blueprints WHERE product_type_id=? ORDER BY blueprint_type_id,material_type_id")
            .bind(product_type_id).fetch_all(&self.pool).await?.into_iter().map(|r| BlueprintMaterial {
                blueprint_type_id:r.get(0), product_type_id:r.get(1), product_quantity:r.get(2),
                material_type_id:r.get(3), material_quantity:r.get(4), time_seconds:r.get(5),
            }).collect())
    }
    pub async fn search_blueprints(&self, query: &str, limit: u32) -> Result<Vec<SearchResult>> {
        let pattern = format!("%{}%", query.replace('%', "\\%").replace('_', "\\_"));
        Ok(sqlx::query("SELECT DISTINCT b.blueprint_type_id,t.name FROM blueprints b JOIN types t ON t.id=b.blueprint_type_id WHERE t.name LIKE ? ESCAPE '\\' COLLATE NOCASE ORDER BY CASE WHEN lower(t.name)=lower(?) THEN 0 WHEN lower(t.name) LIKE lower(?) THEN 1 ELSE 2 END,t.name LIMIT ?")
            .bind(&pattern).bind(query).bind(format!("{query}%")).bind(i64::from(limit.min(100))).fetch_all(&self.pool).await?.into_iter().map(|r|SearchResult{id:r.get(0),name:r.get(1),kind:EntityKind::Item,score:100}).collect())
    }
    pub async fn reprocessing_outputs(&self, id: i64) -> Result<Vec<MaterialOutput>> {
        Ok(sqlx::query("SELECT m.source_type_id,m.material_type_id,m.quantity,t.portion_size FROM type_materials m JOIN types t ON t.id=m.source_type_id WHERE m.source_type_id=?").bind(id).fetch_all(&self.pool).await?.into_iter().map(|r|MaterialOutput{source_type_id:r.get(0),material_type_id:r.get(1),quantity:r.get(2),portion_size:r.get(3)}).collect())
    }
    pub async fn ores(&self) -> Result<Vec<OreRecord>> {
        let ids=sqlx::query_scalar::<_,i64>("SELECT t.id FROM types t JOIN groups g ON g.id=t.group_id WHERE g.category_id=25 AND t.published=1 AND NOT EXISTS(SELECT 1 FROM compressed_types c WHERE c.compressed_type_id=t.id) ORDER BY t.name").fetch_all(&self.pool).await?;
        let mut ores = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(item) = self.item(id).await? {
                let compressed_type_id = sqlx::query_scalar::<_, i64>(
                    "SELECT compressed_type_id FROM compressed_types WHERE type_id=?",
                )
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
                let compressed_volume = if let Some(cid) = compressed_type_id {
                    sqlx::query_scalar::<_, Option<f64>>("SELECT volume FROM types WHERE id=?")
                        .bind(cid)
                        .fetch_optional(&self.pool)
                        .await?
                        .flatten()
                } else {
                    None
                };
                ores.push(OreRecord {
                    item,
                    compressed_type_id,
                    compressed_volume,
                    materials: self.reprocessing_outputs(id).await?,
                });
            }
        }
        Ok(ores)
    }
    pub async fn dogma_value(&self, type_id: i64, attribute_id: i64) -> Result<Option<f64>> {
        Ok(sqlx::query_scalar(
            "SELECT value FROM type_attributes WHERE type_id=? AND attribute_id=?",
        )
        .bind(type_id)
        .bind(attribute_id)
        .fetch_optional(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fixture() -> (tempfile::TempDir, Manifest) {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            (
                "categories",
                r#"{"categoryID":6,"name":{"en":"Ship"},"published":true}
{"categoryID":16,"name":{"en":"Skill"},"published":true}
{"categoryID":25,"name":{"en":"Asteroid"},"published":true}"#,
            ),
            (
                "groups",
                r#"{"groupID":25,"categoryID":6,"name":{"en":"Frigate"},"published":true}
{"groupID":257,"categoryID":16,"name":{"en":"Spaceship Command"},"published":true}
{"groupID":450,"categoryID":25,"name":{"en":"Veldspar"},"published":true}"#,
            ),
            (
                "types",
                r#"{"typeID":587,"groupID":25,"name":{"en":"Rifter"},"description":{"en":"Fast frigate"},"volume":27289,"packagedVolume":2500,"mass":1067000,"portionSize":1,"published":true}
{"typeID":3300,"groupID":257,"name":{"en":"Gunnery"},"description":{"en":"Turret skill"},"volume":0.01,"portionSize":1,"published":true}
{"typeID":3301,"groupID":257,"name":{"en":"Small Projectile Turret"},"description":{"en":"Weapon skill"},"volume":0.01,"portionSize":1,"published":true}
{"typeID":681,"groupID":25,"name":{"en":"Rifter Blueprint"},"description":{"en":"Blueprint"},"portionSize":1,"published":true}
{"typeID":34,"groupID":25,"name":{"en":"Tritanium"},"description":{"en":"Mineral"},"portionSize":1,"published":true}
{"typeID":1230,"groupID":450,"name":{"en":"Veldspar"},"description":{"en":"Ore"},"volume":0.1,"portionSize":100,"published":true}
{"typeID":62516,"groupID":450,"name":{"en":"Compressed Veldspar"},"description":{"en":"Compressed ore"},"volume":0.01,"portionSize":1,"published":true}"#,
            ),
            (
                "dogmaAttributes",
                r#"{"attributeID":182,"name":"requiredSkill1","displayName":{"en":"Required skill"},"published":true}
{"attributeID":277,"name":"requiredSkill1Level","displayName":{"en":"Required level"},"published":true}"#,
            ),
            (
                "typeDogma",
                r#"{"typeID":587,"dogmaAttributes":[{"attributeID":182,"value":3301},{"attributeID":277,"value":3}],"dogmaEffects":[]}
{"typeID":3301,"dogmaAttributes":[{"attributeID":182,"value":3300},{"attributeID":277,"value":2}],"dogmaEffects":[]}"#,
            ),
            (
                "mapRegions",
                r#"{"regionID":10000002,"name":{"en":"The Forge"}}"#,
            ),
            (
                "mapConstellations",
                r#"{"constellationID":20000020,"regionID":10000002,"name":{"en":"Kimotoro"}}"#,
            ),
            (
                "mapSolarSystems",
                r#"{"solarSystemID":30000142,"constellationID":20000020,"regionID":10000002,"name":{"en":"Jita"},"securityStatus":0.945}
{"solarSystemID":30000144,"constellationID":20000020,"regionID":10000002,"name":{"en":"Perimeter"},"securityStatus":0.9}"#,
            ),
            (
                "mapStargates",
                r#"{"stargateID":5001,"solarSystemID":30000142,"destination":{"solarSystemID":30000144,"stargateID":5002}}
{"stargateID":5002,"solarSystemID":30000144,"destination":{"solarSystemID":30000142,"stargateID":5001}}"#,
            ),
            (
                "blueprints",
                r#"{"blueprintTypeID":681,"activities":{"manufacturing":{"time":100,"materials":[{"typeID":34,"quantity":10}],"products":[{"typeID":587,"quantity":1}]}}}"#,
            ),
            (
                "typeMaterials",
                r#"{"typeID":587,"materials":[{"materialTypeID":34,"quantity":123}]}
{"typeID":1230,"materials":[{"materialTypeID":34,"quantity":400}]}"#,
            ),
            (
                "compressibleTypes",
                r#"{"typeID":1230,"compressedTypeID":62516}"#,
            ),
        ];
        for (name, data) in files {
            fs::write(dir.path().join(format!("{name}.jsonl")), data)
                .await
                .unwrap();
        }
        let tables = files
            .iter()
            .map(|(name, _)| {
                (
                    (*name).into(),
                    TableEntry {
                        version: "fixture-v1".into(),
                        jsonl: JsonlEntry {
                            url: format!("{name}.jsonl"),
                        },
                    },
                )
            })
            .collect();
        (
            dir,
            Manifest {
                release: "fixture-2026".into(),
                build_number: 1,
                release_date: "2026-01-01T00:00:00Z".into(),
                tables,
            },
        )
    }

    async fn imported() -> (tempfile::TempDir, UniverseDb) {
        let (source, manifest) = fixture().await;
        let output = source.path().join("db.sqlite3");
        import_directory(
            source.path(),
            &output,
            &manifest,
            1024 * 1024,
            &CancellationToken::new(),
            &mut |_| {},
        )
        .await
        .unwrap();
        let db = UniverseDb::open(output).await.unwrap();
        (source, db)
    }

    #[tokio::test]
    async fn imports_and_reopens_offline() {
        let (_dir, db) = imported().await;
        assert_eq!(db.info().await.unwrap().release, "fixture-2026");
        assert_eq!(db.item(587).await.unwrap().unwrap().name, "Rifter");
    }
    #[tokio::test]
    async fn ranks_exact_before_partial() {
        let (_dir, db) = imported().await;
        let found = db.search("Rifter", 10).await.unwrap();
        assert_eq!(found[0].name, "Rifter");
        assert_eq!(found[0].kind, EntityKind::Ship);
        assert_eq!(db.search("Riftr", 10).await.unwrap()[0].name, "Rifter");
    }
    #[tokio::test]
    async fn traverses_recursive_requirements() {
        let (_dir, db) = imported().await;
        let req = db.requirements(587).await.unwrap();
        assert_eq!(req.len(), 2);
        let status = db
            .evaluate_requirements(587, &HashMap::from([(3301, 3), (3300, 1)]))
            .await
            .unwrap();
        assert_eq!(status.iter().filter(|x| x.satisfied).count(), 1);
    }
    #[tokio::test]
    async fn traverses_graph_without_network() {
        let (_dir, db) = imported().await;
        let adjacent = db.adjacent(30000142).await.unwrap();
        assert_eq!(adjacent[0].name, "Perimeter");
        assert_eq!(db.within_jumps(30000142, 1).await.unwrap().len(), 1);
    }
    #[tokio::test]
    async fn preserves_industry_quantities() {
        let (_dir, db) = imported().await;
        let blueprint = db.blueprint_materials(681).await.unwrap();
        assert_eq!(
            (
                blueprint[0].material_quantity,
                blueprint[0].product_quantity,
                blueprint[0].time_seconds
            ),
            (10, 1, 100)
        );
        let output = db.reprocessing_outputs(587).await.unwrap();
        assert_eq!((output[0].quantity, output[0].portion_size), (123, 1));
        let ores = db.ores().await.unwrap();
        assert_eq!(ores.len(), 1);
        let raw = ores.iter().find(|x| x.item.id == 1230).unwrap();
        assert_eq!(raw.compressed_type_id, Some(62516));
        assert_eq!(raw.materials[0].quantity, 400);
    }
    #[tokio::test]
    async fn rejects_malformed_and_cancelled_imports() {
        let (source, manifest) = fixture().await;
        fs::write(source.path().join("types.jsonl"), "not-json")
            .await
            .unwrap();
        let out = source.path().join("bad.sqlite3");
        assert!(
            import_directory(
                source.path(),
                &out,
                &manifest,
                1024,
                &CancellationToken::new(),
                &mut |_| {}
            )
            .await
            .is_err()
        );
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(matches!(
            import_directory(source.path(), &out, &manifest, 1024, &cancel, &mut |_| {}).await,
            Err(Error::Cancelled)
        ));
    }
    #[tokio::test]
    async fn streams_gzip_jsonl() {
        let (source, manifest) = fixture().await;
        let path = source.path().join("types.jsonl");
        let plain = fs::read(&path).await.unwrap();
        let mut encoder = async_compression::tokio::write::GzipEncoder::new(Vec::new());
        encoder.write_all(&plain).await.unwrap();
        encoder.shutdown().await.unwrap();
        fs::write(&path, encoder.into_inner()).await.unwrap();
        let out = source.path().join("gzip.sqlite3");
        import_directory(
            source.path(),
            &out,
            &manifest,
            1024 * 1024,
            &CancellationToken::new(),
            &mut |_| {},
        )
        .await
        .unwrap();
        assert_eq!(
            UniverseDb::open(out)
                .await
                .unwrap()
                .item(587)
                .await
                .unwrap()
                .unwrap()
                .name,
            "Rifter"
        );
    }
}
