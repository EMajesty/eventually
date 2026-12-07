use eventually_fitting::Fitting;
use eventually_history::{
    ActivityKind, ActivitySession, CareerEvent, EventCategory, Observation, ObservationKind,
    SessionState,
};
use eventually_market::{Order, OrderRange, Side, SnapshotCoverage, SnapshotOrder};
use eventually_mining::{CubicMetres, Isk};
use eventually_planner::OperationPlan;
use eventually_progression::{
    Goal, GoalStatus, GoalTarget, MissionObjective, MissionRecord, MissionStatus, Provenance,
    SourceRef,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{
    Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use std::{
    path::Path,
    str::FromStr,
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
    #[error("invalid persisted JSON: {0}")]
    Json(#[from] serde_json::Error),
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiningLedgerRow {
    pub character_id: i64,
    pub date: String,
    pub system_id: i64,
    pub type_id: i64,
    pub quantity: i64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMiningSession {
    pub id: i64,
    pub character_id: i64,
    pub started_at: i64,
    pub stopped_at: Option<i64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityObservation {
    pub system_id: i64,
    pub source_timestamp: i64,
    pub fetched_at: i64,
    pub ship_kills: Option<i64>,
    pub pod_kills: Option<i64>,
    pub npc_kills: Option<i64>,
    pub jumps: Option<i64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSession {
    pub id: i64,
    pub name: String,
    pub codex_thread_id: Option<String>,
    pub character_id: Option<i64>,
    pub created_at: i64,
    pub last_activity_at: i64,
    pub capabilities_json: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub state: String,
    pub last_error: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiMessage {
    pub role: String,
    pub content: String,
    pub created_at: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptainLogEntry {
    pub id: i64,
    pub character_id: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub category: String,
    pub title: String,
    pub body: String,
    pub entity_kind: Option<String>,
    pub entity_id: Option<i64>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedOperationPlan {
    pub id: i64,
    pub character_id: i64,
    pub name: String,
    pub plan: OperationPlan,
    pub notes: String,
    pub created_at: i64,
    pub recalculated_at: Option<i64>,
    pub archived: bool,
    pub activity_session_id: Option<i64>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredFitting {
    pub id: i64,
    pub character_id: Option<i64>,
    pub source: String,
    pub eve_fitting_id: Option<i64>,
    pub fitting: Fitting,
    pub assumptions_json: String,
    pub created_at: i64,
    pub modified_at: i64,
    pub archived: bool,
}

impl Storage {
    pub async fn configure_market_region(
        &self,
        region_id: i64,
        name: &str,
        enabled: bool,
    ) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO market_regions(region_id,name,enabled,added_at) VALUES(?,?,?,?) ON CONFLICT(region_id) DO UPDATE SET name=excluded.name,enabled=excluded.enabled")
            .bind(region_id).bind(name).bind(enabled).bind(unix_now()).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn market_regions(&self) -> Result<Vec<(i64, String, bool)>, StorageError> {
        Ok(
            sqlx::query("SELECT region_id,name,enabled FROM market_regions ORDER BY name")
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .map(|r| (r.get(0), r.get(1), r.get(2)))
                .collect(),
        )
    }

    /// Imports and activates a complete generation in one transaction. A failed
    /// transaction leaves the previously active generation untouched.
    pub async fn activate_market_snapshot(
        &self,
        coverage: &SnapshotCoverage,
        orders: &[SnapshotOrder],
    ) -> Result<i64, StorageError> {
        self.store_market_snapshot(coverage, orders, true).await
    }

    /// Stores a generation and activates it only when requested *and* its
    /// coverage is complete and internally consistent.
    pub async fn store_market_snapshot(
        &self,
        coverage: &SnapshotCoverage,
        orders: &[SnapshotOrder],
        activate: bool,
    ) -> Result<i64, StorageError> {
        let mut tx = self.pool.begin().await?;
        let id = sqlx::query("INSERT INTO market_snapshot_generations(region_id,observed_at,expires_at,expected_pages,received_pages,failed_pages_json,order_count,complete,consistent,active,warning) VALUES(?,?,?,?,?,?,?,?,?,0,?)")
            .bind(coverage.region_id).bind(coverage.observed_at).bind(coverage.expires_at)
            .bind(i64::from(coverage.expected_pages)).bind(i64::from(coverage.received_pages))
            .bind(serde_json::to_string(&coverage.failed_pages)?).bind(orders.len() as i64)
            .bind(coverage.complete).bind(coverage.consistent).bind(&coverage.warning)
            .execute(&mut *tx).await?.last_insert_rowid();
        for item in orders {
            sqlx::query("INSERT INTO market_snapshot_orders(generation_id,region_id,type_id,order_id,side,location_id,system_id,unit_price,remaining,minimum_volume,order_range,accessible,unit_volume) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)")
                .bind(id).bind(item.region_id).bind(item.type_id).bind(item.order.id)
                .bind(side_text(item.order.side)).bind(item.order.location_id).bind(item.order.system_id)
                .bind(item.order.price.0.to_string()).bind(item.order.remaining as i64)
                .bind(item.order.minimum as i64).bind(range_text(item.order.range))
                .bind(item.order.accessible).bind(item.unit_volume.0.to_string())
                .execute(&mut *tx).await?;
        }
        if activate && coverage.complete && coverage.consistent {
            sqlx::query(
                "UPDATE market_snapshot_generations SET active=0 WHERE region_id=? AND active=1",
            )
            .bind(coverage.region_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE market_snapshot_generations SET active=1 WHERE id=?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    pub async fn market_coverage(&self) -> Result<Vec<SnapshotCoverage>, StorageError> {
        let rows=sqlx::query("SELECT id,region_id,observed_at,expires_at,expected_pages,received_pages,failed_pages_json,order_count,complete,consistent,warning FROM market_snapshot_generations WHERE active=1 ORDER BY region_id")
            .fetch_all(&self.pool).await?;
        rows.into_iter()
            .map(|r| {
                Ok(SnapshotCoverage {
                    generation: r.get(0),
                    region_id: r.get(1),
                    observed_at: r.get(2),
                    expires_at: r.get(3),
                    expected_pages: u32::try_from(r.get::<i64, _>(4)).unwrap_or_default(),
                    received_pages: u32::try_from(r.get::<i64, _>(5)).unwrap_or_default(),
                    failed_pages: serde_json::from_str(&r.get::<String, _>(6))?,
                    order_count: usize::try_from(r.get::<i64, _>(7)).unwrap_or_default(),
                    complete: r.get(8),
                    consistent: r.get(9),
                    warning: r.get(10),
                })
            })
            .collect()
    }

    pub async fn market_orders(
        &self,
        region_ids: &[i64],
        type_ids: &[i64],
        limit: usize,
    ) -> Result<Vec<SnapshotOrder>, StorageError> {
        // Bounds are applied before dynamic SQL construction; IDs are bound.
        let regions: Vec<_> = region_ids.iter().copied().take(32).collect();
        let types: Vec<_> = type_ids.iter().copied().take(2_000).collect();
        let mut sql = String::from(
            "SELECT o.region_id,o.type_id,o.order_id,o.side,o.location_id,o.system_id,o.unit_price,o.remaining,o.minimum_volume,o.order_range,o.accessible,o.unit_volume FROM market_snapshot_orders o JOIN market_snapshot_generations g ON g.id=o.generation_id AND g.active=1 WHERE 1=1",
        );
        if !regions.is_empty() {
            sql.push_str(&format!(
                " AND o.region_id IN ({})",
                vec!["?"; regions.len()].join(",")
            ));
        }
        if !types.is_empty() {
            sql.push_str(&format!(
                " AND o.type_id IN ({})",
                vec!["?"; types.len()].join(",")
            ));
        }
        sql.push_str(" ORDER BY o.type_id,o.side,o.unit_price LIMIT ?");
        let mut query = sqlx::query(&sql);
        for id in regions {
            query = query.bind(id)
        }
        for id in types {
            query = query.bind(id)
        }
        let rows = query
            .bind(limit.clamp(1, 1_000_000) as i64)
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(snapshot_order_from_row).collect()
    }

    pub async fn prune_market_snapshots(&self, retain: usize) -> Result<u64, StorageError> {
        let result=sqlx::query("DELETE FROM market_snapshot_generations WHERE active=0 AND id NOT IN (SELECT id FROM market_snapshot_generations WHERE active=0 ORDER BY observed_at DESC LIMIT ?)")
            .bind(retain.min(100) as i64).execute(&self.pool).await?;
        Ok(result.rows_affected())
    }
    pub async fn save_fitting(
        &self,
        character_id: Option<i64>,
        source: &str,
        eve_fitting_id: Option<i64>,
        fitting: &Fitting,
        assumptions_json: &str,
    ) -> Result<i64, StorageError> {
        let now = unix_now();
        let payload = serde_json::to_string(fitting)?;
        let mut tx = self.pool.begin().await?;
        let id=sqlx::query("INSERT INTO fitting_profiles(character_id,name,source,eve_fitting_id,fitting_json,assumptions_json,notes,created_at,modified_at,archived) VALUES(?,?,?,?,?,?,?,?,?,0)")
            .bind(character_id).bind(&fitting.name).bind(source).bind(eve_fitting_id).bind(&payload).bind(assumptions_json).bind(&fitting.notes).bind(now).bind(now).execute(&mut *tx).await?.last_insert_rowid();
        sqlx::query("INSERT INTO fitting_revisions(fitting_id,revision,fitting_json,created_at) VALUES(?,1,?,?)").bind(id).bind(payload).bind(now).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(id)
    }
    pub async fn update_fitting(
        &self,
        id: i64,
        character_id: Option<i64>,
        fitting: &Fitting,
    ) -> Result<bool, StorageError> {
        let payload = serde_json::to_string(fitting)?;
        let mut tx = self.pool.begin().await?;
        let owned=sqlx::query("SELECT COALESCE(MAX(revision),0)+1 FROM fitting_revisions WHERE fitting_id=? AND EXISTS(SELECT 1 FROM fitting_profiles WHERE id=? AND character_id IS ?)").bind(id).bind(id).bind(character_id).fetch_one(&mut *tx).await?.get::<i64,_>(0);
        if owned == 1
            && sqlx::query("SELECT 1 FROM fitting_profiles WHERE id=? AND character_id IS ?")
                .bind(id)
                .bind(character_id)
                .fetch_optional(&mut *tx)
                .await?
                .is_none()
        {
            return Ok(false);
        }
        sqlx::query("UPDATE fitting_profiles SET name=?,fitting_json=?,notes=?,modified_at=? WHERE id=? AND character_id IS ?").bind(&fitting.name).bind(&payload).bind(&fitting.notes).bind(unix_now()).bind(id).bind(character_id).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO fitting_revisions(fitting_id,revision,fitting_json,created_at) VALUES(?,?,?,?)").bind(id).bind(owned).bind(payload).bind(unix_now()).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(true)
    }
    pub async fn fittings(
        &self,
        character_id: Option<i64>,
        include_archived: bool,
    ) -> Result<Vec<StoredFitting>, StorageError> {
        let rows=sqlx::query("SELECT id,character_id,source,eve_fitting_id,fitting_json,assumptions_json,created_at,modified_at,archived FROM fitting_profiles WHERE character_id IS ? AND (? OR archived=0) ORDER BY modified_at DESC,id DESC").bind(character_id).bind(include_archived).fetch_all(&self.pool).await?;
        rows.into_iter()
            .map(|r| {
                Ok(StoredFitting {
                    id: r.get(0),
                    character_id: r.get(1),
                    source: r.get(2),
                    eve_fitting_id: r.get(3),
                    fitting: serde_json::from_str(&r.get::<String, _>(4))?,
                    assumptions_json: r.get(5),
                    created_at: r.get(6),
                    modified_at: r.get(7),
                    archived: r.get(8),
                })
            })
            .collect()
    }
    pub async fn archive_fitting(
        &self,
        id: i64,
        character_id: Option<i64>,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query(
            "UPDATE fitting_profiles SET archived=1,modified_at=? WHERE id=? AND character_id IS ?",
        )
        .bind(unix_now())
        .bind(id)
        .bind(character_id)
        .execute(&self.pool)
        .await?
        .rows_affected()
            != 0)
    }
    pub async fn delete_fitting(
        &self,
        id: i64,
        character_id: Option<i64>,
    ) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("DELETE FROM fitting_profiles WHERE id=? AND character_id IS ?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
    pub async fn record_observation(
        &self,
        observation: &Observation,
    ) -> Result<bool, StorageError> {
        let kind = observation_kind(observation.kind);
        let previous = sqlx::query("SELECT character_id,kind,entity_id,source_key,source_timestamp,retrieved_at,completeness,value FROM historical_observations WHERE character_id IS ? AND kind=? AND entity_id IS ? AND source_key=? ORDER BY source_timestamp DESC,id DESC LIMIT 1")
            .bind(observation.character_id).bind(kind).bind(observation.entity_id).bind(&observation.source_key).fetch_optional(&self.pool).await?
            .map(observation_from_row);
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT OR IGNORE INTO historical_observations(character_id,kind,entity_id,source_key,source_timestamp,retrieved_at,completeness,value) VALUES(?,?,?,?,?,?,?,?)")
            .bind(observation.character_id).bind(kind).bind(observation.entity_id).bind(&observation.source_key).bind(observation.source_timestamp).bind(observation.retrieved_at).bind(&observation.completeness).bind(&observation.value).execute(&mut *tx).await?.rows_affected()!=0;
        if inserted
            && let Some(previous) = previous
            && let Some(event) = eventually_history::derive_change(&previous, observation)
        {
            let key = format!(
                "observation:{kind}:{}:{}:{}",
                observation.character_id.unwrap_or_default(),
                observation.source_timestamp,
                observation.value
            );
            sqlx::query("INSERT OR IGNORE INTO career_events(character_id,dedupe_key,category,occurred_at,title,detail,entity_id,observed) VALUES(?,?,?,?,?,?,?,1)")
                .bind(observation.character_id).bind(key).bind(event_category(event.category)).bind(event.occurred_at).bind(event.title).bind(event.detail).bind(event.entity_id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(inserted)
    }
    pub async fn observations(
        &self,
        character_id: Option<i64>,
        kind: Option<ObservationKind>,
        since: i64,
        limit: usize,
    ) -> Result<Vec<Observation>, StorageError> {
        let rows=sqlx::query("SELECT character_id,kind,entity_id,source_key,source_timestamp,retrieved_at,completeness,value FROM historical_observations WHERE character_id IS ? AND (? IS NULL OR kind=?) AND source_timestamp>=? ORDER BY source_timestamp DESC,id DESC LIMIT ?")
            .bind(character_id).bind(kind.map(observation_kind)).bind(kind.map(observation_kind)).bind(since).bind(limit.min(1000) as i64).fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(observation_from_row).collect())
    }
    pub async fn career_events(
        &self,
        character_id: Option<i64>,
        since: i64,
        limit: usize,
    ) -> Result<Vec<CareerEvent>, StorageError> {
        Ok(sqlx::query("SELECT category,occurred_at,title,detail,entity_id,observed FROM career_events WHERE character_id IS ? AND occurred_at>=? ORDER BY occurred_at DESC,id DESC LIMIT ?").bind(character_id).bind(since).bind(limit.min(1000) as i64).fetch_all(&self.pool).await?.into_iter().map(|r|CareerEvent{category:parse_event_category(r.get::<String,_>(0).as_str()),occurred_at:r.get(1),title:r.get(2),detail:r.get(3),entity_id:r.get(4),observed:r.get(5)}).collect())
    }
    pub async fn add_career_event(
        &self,
        character_id: Option<i64>,
        dedupe_key: &str,
        event: &CareerEvent,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query("INSERT OR IGNORE INTO career_events(character_id,dedupe_key,category,occurred_at,title,detail,entity_id,observed) VALUES(?,?,?,?,?,?,?,?)").bind(character_id).bind(dedupe_key).bind(event_category(event.category)).bind(event.occurred_at).bind(&event.title).bind(&event.detail).bind(event.entity_id).bind(event.observed).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn add_log_entry(
        &self,
        character_id: i64,
        category: &str,
        title: &str,
        body: &str,
        entity_kind: Option<&str>,
        entity_id: Option<i64>,
    ) -> Result<i64, StorageError> {
        let now = unix_now();
        Ok(sqlx::query("INSERT INTO captain_log_entries(character_id,created_at,updated_at,category,title,body,entity_kind,entity_id) VALUES(?,?,?,?,?,?,?,?)").bind(character_id).bind(now).bind(now).bind(category).bind(title).bind(body).bind(entity_kind).bind(entity_id).execute(&self.pool).await?.last_insert_rowid())
    }
    pub async fn log_entries(
        &self,
        character_id: i64,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CaptainLogEntry>, StorageError> {
        let pattern = query.map(|q| format!("%{q}%"));
        Ok(sqlx::query("SELECT id,character_id,created_at,updated_at,category,title,body,entity_kind,entity_id FROM captain_log_entries WHERE character_id=? AND (? IS NULL OR title LIKE ? OR body LIKE ?) ORDER BY created_at DESC,id DESC LIMIT ?").bind(character_id).bind(&pattern).bind(&pattern).bind(&pattern).bind(limit.min(1000) as i64).fetch_all(&self.pool).await?.into_iter().map(log_from_row).collect())
    }
    pub async fn update_log_entry(
        &self,
        id: i64,
        character_id: i64,
        title: &str,
        body: &str,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query("UPDATE captain_log_entries SET title=?,body=?,updated_at=? WHERE id=? AND character_id=?").bind(title).bind(body).bind(unix_now()).bind(id).bind(character_id).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn delete_log_entry(&self, id: i64, character_id: i64) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("DELETE FROM captain_log_entries WHERE id=? AND character_id=?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
    pub async fn start_activity_session(
        &self,
        character_id: i64,
        kind: ActivityKind,
        label: &str,
        started_at: i64,
        start_system_id: Option<i64>,
        start_wallet: Option<Decimal>,
    ) -> Result<i64, StorageError> {
        Ok(sqlx::query("INSERT INTO activity_sessions(character_id,kind,label,started_at,state,start_system_id,start_wallet) VALUES(?,?,?,?,?,?,?)").bind(character_id).bind(activity_kind(kind)).bind(label).bind(started_at).bind("running").bind(start_system_id).bind(start_wallet.map(|x|x.to_string())).execute(&self.pool).await?.last_insert_rowid())
    }
    pub async fn pause_activity_session(
        &self,
        character_id: i64,
        at: i64,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query("UPDATE activity_sessions SET state='paused',paused_at=? WHERE character_id=? AND state='running'").bind(at).bind(character_id).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn resume_activity_session(
        &self,
        character_id: i64,
        at: i64,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query("UPDATE activity_sessions SET state='running',paused_seconds=paused_seconds+MAX(0,?-paused_at),paused_at=NULL WHERE character_id=? AND state='paused'").bind(at).bind(character_id).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn stop_activity_session(
        &self,
        character_id: i64,
        at: i64,
        end_system_id: Option<i64>,
        end_wallet: Option<Decimal>,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query("UPDATE activity_sessions SET state='completed',ended_at=?,paused_seconds=paused_seconds+CASE WHEN paused_at IS NULL THEN 0 ELSE MAX(0,?-paused_at) END,paused_at=NULL,end_system_id=?,end_wallet=? WHERE character_id=? AND state IN ('running','paused')").bind(at).bind(at).bind(end_system_id).bind(end_wallet.map(|x|x.to_string())).bind(character_id).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn activity_sessions(
        &self,
        character_id: i64,
        limit: usize,
    ) -> Result<Vec<ActivitySession>, StorageError> {
        Ok(sqlx::query("SELECT id,character_id,kind,label,started_at,ended_at,paused_at,paused_seconds,state,start_system_id,end_system_id,start_wallet,end_wallet,attributed_revenue,attributed_cost,notes FROM activity_sessions WHERE character_id=? ORDER BY started_at DESC,id DESC LIMIT ?").bind(character_id).bind(limit.min(1000) as i64).fetch_all(&self.pool).await?.into_iter().map(session_from_row).collect())
    }
    pub async fn prune_observations(&self, before: i64) -> Result<u64, StorageError> {
        Ok(
            sqlx::query("DELETE FROM historical_observations WHERE source_timestamp<?")
                .bind(before)
                .execute(&self.pool)
                .await?
                .rows_affected(),
        )
    }
    pub async fn create_ai_session(
        &self,
        name: &str,
        character_id: Option<i64>,
        capabilities_json: &str,
    ) -> Result<i64, StorageError> {
        let now = unix_now();
        Ok(sqlx::query("INSERT INTO ai_sessions(name,character_id,created_at,last_activity_at,capabilities_json) VALUES(?,?,?,?,?)").bind(name).bind(character_id).bind(now).bind(now).bind(capabilities_json).execute(&self.pool).await?.last_insert_rowid())
    }
    pub async fn ai_sessions(
        &self,
        character_id: Option<i64>,
        include_archived: bool,
    ) -> Result<Vec<AiSession>, StorageError> {
        let rows=sqlx::query("SELECT id,name,codex_thread_id,character_id,created_at,last_activity_at,capabilities_json,input_tokens,output_tokens,state,last_error FROM ai_sessions WHERE character_id IS ? AND (state!='archived' OR ?) ORDER BY last_activity_at DESC").bind(character_id).bind(include_archived).fetch_all(&self.pool).await?;
        Ok(rows
            .into_iter()
            .map(|r| AiSession {
                id: r.get(0),
                name: r.get(1),
                codex_thread_id: r.get(2),
                character_id: r.get(3),
                created_at: r.get(4),
                last_activity_at: r.get(5),
                capabilities_json: r.get(6),
                input_tokens: r.get(7),
                output_tokens: r.get(8),
                state: r.get(9),
                last_error: r.get(10),
            })
            .collect())
    }
    pub async fn append_ai_message(
        &self,
        session_id: i64,
        role: &str,
        content: &str,
    ) -> Result<(), StorageError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO ai_messages(session_id,role,content,created_at) VALUES(?,?,?,?)")
            .bind(session_id)
            .bind(role)
            .bind(content)
            .bind(unix_now())
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE ai_sessions SET last_activity_at=? WHERE id=?")
            .bind(unix_now())
            .bind(session_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn ai_messages(&self, session_id: i64) -> Result<Vec<AiMessage>, StorageError> {
        Ok(sqlx::query(
            "SELECT role,content,created_at FROM ai_messages WHERE session_id=? ORDER BY id",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| AiMessage {
            role: r.get(0),
            content: r.get(1),
            created_at: r.get(2),
        })
        .collect())
    }
    pub async fn update_ai_thread(
        &self,
        session_id: i64,
        thread_id: &str,
    ) -> Result<(), StorageError> {
        sqlx::query("UPDATE ai_sessions SET codex_thread_id=?,last_activity_at=? WHERE id=?")
            .bind(thread_id)
            .bind(unix_now())
            .bind(session_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    pub async fn update_ai_usage(
        &self,
        session_id: i64,
        input: u64,
        output: u64,
    ) -> Result<(), StorageError> {
        sqlx::query("UPDATE ai_sessions SET input_tokens=input_tokens+?,output_tokens=output_tokens+?,last_activity_at=? WHERE id=?").bind(input as i64).bind(output as i64).bind(unix_now()).bind(session_id).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn rename_ai_session(
        &self,
        id: i64,
        name: &str,
        character_id: Option<i64>,
    ) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("UPDATE ai_sessions SET name=? WHERE id=? AND character_id IS ?")
                .bind(name)
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
    pub async fn archive_ai_session(
        &self,
        id: i64,
        character_id: Option<i64>,
    ) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("UPDATE ai_sessions SET state='archived' WHERE id=? AND character_id IS ?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
    pub async fn delete_ai_session(
        &self,
        id: i64,
        character_id: Option<i64>,
    ) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("DELETE FROM ai_sessions WHERE id=? AND character_id IS ?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
    pub async fn update_ai_error(
        &self,
        session_id: i64,
        error: Option<&str>,
    ) -> Result<(), StorageError> {
        sqlx::query("UPDATE ai_sessions SET last_error=?,last_activity_at=? WHERE id=?")
            .bind(error)
            .bind(unix_now())
            .bind(session_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    pub async fn create_mission(&self, mission: &MissionRecord) -> Result<i64, StorageError> {
        let mut tx = self.pool.begin().await?;
        let id = sqlx::query("INSERT INTO missions(character_id,name,category,level,briefing,agent_id,origin_system_id,destination_system_id,rewards,notes,status,provenance,created_at,completed_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(mission.character_id).bind(&mission.name).bind(&mission.category).bind(mission.level.map(i64::from)).bind(&mission.briefing).bind(mission.agent_id).bind(mission.origin_system_id).bind(mission.destination_system_id).bind(&mission.rewards).bind(&mission.notes).bind(mission_status(mission.status)).bind(provenance(mission.provenance)).bind(mission.created_at).bind(mission.completed_at).execute(&mut *tx).await?.last_insert_rowid();
        for objective in &mission.objectives {
            sqlx::query("INSERT INTO mission_objectives(mission_id,description,completed,provenance) VALUES(?,?,?,?)").bind(id).bind(&objective.description).bind(objective.completed).bind(provenance(objective.provenance)).execute(&mut *tx).await?;
        }
        for source in &mission.sources {
            sqlx::query("INSERT INTO mission_sources(mission_id,url,title,retrieved_at,verified) VALUES(?,?,?,?,?)").bind(id).bind(&source.url).bind(&source.title).bind(source.retrieved_at).bind(source.verified).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    pub async fn missions(
        &self,
        character_id: i64,
        archived: bool,
    ) -> Result<Vec<MissionRecord>, StorageError> {
        let rows = sqlx::query("SELECT id,character_id,name,category,level,briefing,agent_id,origin_system_id,destination_system_id,rewards,notes,status,provenance,created_at,completed_at FROM missions WHERE character_id=? AND (status='archived')=? ORDER BY created_at DESC,id DESC").bind(character_id).bind(archived).fetch_all(&self.pool).await?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let id: i64 = row.get(0);
            let objectives = sqlx::query("SELECT id,description,completed,provenance FROM mission_objectives WHERE mission_id=? ORDER BY id").bind(id).fetch_all(&self.pool).await?.into_iter().map(|r| MissionObjective{id:r.get(0),description:r.get(1),completed:r.get(2),provenance:parse_provenance(r.get::<String,_>(3).as_str())}).collect();
            let sources = sqlx::query("SELECT url,title,retrieved_at,verified FROM mission_sources WHERE mission_id=? ORDER BY id").bind(id).fetch_all(&self.pool).await?.into_iter().map(|r| SourceRef{url:r.get(0),title:r.get(1),retrieved_at:r.get(2),verified:r.get(3)}).collect();
            result.push(MissionRecord {
                id,
                character_id: row.get(1),
                name: row.get(2),
                category: row.get(3),
                level: row.get::<Option<i64>, _>(4).map(|x| x as u8),
                briefing: row.get(5),
                agent_id: row.get(6),
                origin_system_id: row.get(7),
                destination_system_id: row.get(8),
                rewards: row.get(9),
                notes: row.get(10),
                status: parse_mission_status(row.get::<String, _>(11).as_str()),
                provenance: parse_provenance(row.get::<String, _>(12).as_str()),
                created_at: row.get(13),
                completed_at: row.get(14),
                objectives,
                sources,
            });
        }
        Ok(result)
    }

    pub async fn add_mission_objective(
        &self,
        mission_id: i64,
        character_id: i64,
        description: &str,
    ) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO mission_objectives(mission_id,description,completed,provenance) SELECT id,?,0,'manual' FROM missions WHERE id=? AND character_id=?").bind(description).bind(mission_id).bind(character_id).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn set_mission_objective(
        &self,
        mission_id: i64,
        character_id: i64,
        position: i64,
        done: bool,
    ) -> Result<bool, StorageError> {
        let id: Option<i64> = sqlx::query_scalar("SELECT o.id FROM mission_objectives o JOIN missions m ON m.id=o.mission_id WHERE o.mission_id=? AND m.character_id=? ORDER BY o.id LIMIT 1 OFFSET ?").bind(mission_id).bind(character_id).bind(position.saturating_sub(1)).fetch_optional(&self.pool).await?;
        let Some(id) = id else { return Ok(false) };
        sqlx::query("UPDATE mission_objectives SET completed=? WHERE id=?")
            .bind(done)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(true)
    }
    pub async fn set_mission_status(
        &self,
        id: i64,
        character_id: i64,
        status: MissionStatus,
    ) -> Result<bool, StorageError> {
        let completed =
            matches!(status, MissionStatus::Completed | MissionStatus::Archived).then(unix_now);
        Ok(sqlx::query("UPDATE missions SET status=?,completed_at=COALESCE(completed_at,?) WHERE id=? AND character_id=?").bind(mission_status(status)).bind(completed).bind(id).bind(character_id).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn delete_mission(&self, id: i64, character_id: i64) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("DELETE FROM missions WHERE id=? AND character_id=?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }

    pub async fn create_goal(&self, goal: &Goal) -> Result<i64, StorageError> {
        let target = serde_json::to_string(&goal.target)
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        Ok(sqlx::query("INSERT INTO personal_goals(character_id,title,description,priority,target_json,progress,status,notes,created_at) VALUES(?,?,?,?,?,?,?,?,?)").bind(goal.character_id).bind(&goal.title).bind(&goal.description).bind(i64::from(goal.priority)).bind(target).bind(goal.progress).bind(goal_status(goal.status)).bind(&goal.notes).bind(unix_now()).execute(&self.pool).await?.last_insert_rowid())
    }
    pub async fn goals(&self, character_id: i64) -> Result<Vec<Goal>, StorageError> {
        let rows=sqlx::query("SELECT id,character_id,title,description,priority,target_json,progress,status,notes FROM personal_goals WHERE character_id=? ORDER BY status,priority,id").bind(character_id).fetch_all(&self.pool).await?;
        rows.into_iter()
            .map(|r| {
                let raw: String = r.get(5);
                let target: GoalTarget = serde_json::from_str(&raw)
                    .map_err(|e| StorageError::Database(sqlx::Error::Protocol(e.to_string())))?;
                Ok(Goal {
                    id: r.get(0),
                    character_id: r.get(1),
                    title: r.get(2),
                    description: r.get(3),
                    priority: r.get::<i64, _>(4) as u8,
                    target,
                    progress: r.get(6),
                    status: parse_goal_status(r.get::<String, _>(7).as_str()),
                    notes: r.get(8),
                })
            })
            .collect()
    }
    pub async fn set_goal_status(
        &self,
        id: i64,
        character_id: i64,
        status: GoalStatus,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query("UPDATE personal_goals SET status=?,progress=CASE WHEN ?='completed' THEN 1 ELSE progress END WHERE id=? AND character_id=?").bind(goal_status(status)).bind(goal_status(status)).bind(id).bind(character_id).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn remove_goal(&self, id: i64, character_id: i64) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("DELETE FROM personal_goals WHERE id=? AND character_id=?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
    pub async fn bookmark_agent(
        &self,
        character_id: i64,
        agent_id: i64,
        name: &str,
    ) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO agent_bookmarks(character_id,agent_id,name,added_at) VALUES(?,?,?,?) ON CONFLICT(character_id,agent_id) DO UPDATE SET name=excluded.name").bind(character_id).bind(agent_id).bind(name).bind(unix_now()).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn record_activity(&self, row: &ActivityObservation) -> Result<bool, StorageError> {
        let changed=sqlx::query("INSERT OR IGNORE INTO system_activity_observations(system_id,source_timestamp,fetched_at,ship_kills,pod_kills,npc_kills,jumps) VALUES(?,?,?,?,?,?,?)")
            .bind(row.system_id).bind(row.source_timestamp).bind(row.fetched_at).bind(row.ship_kills).bind(row.pod_kills).bind(row.npc_kills).bind(row.jumps).execute(&self.pool).await?.rows_affected();
        Ok(changed != 0)
    }
    pub async fn activity_history(
        &self,
        system_id: i64,
        since: i64,
    ) -> Result<Vec<ActivityObservation>, StorageError> {
        Ok(sqlx::query("SELECT system_id,source_timestamp,fetched_at,ship_kills,pod_kills,npc_kills,jumps FROM system_activity_observations WHERE system_id=? AND source_timestamp>=? ORDER BY source_timestamp")
            .bind(system_id).bind(since).fetch_all(&self.pool).await?.into_iter().map(|r|ActivityObservation{system_id:r.get(0),source_timestamp:r.get(1),fetched_at:r.get(2),ship_kills:r.get(3),pod_kills:r.get(4),npc_kills:r.get(5),jumps:r.get(6)}).collect())
    }
    pub async fn prune_activity(&self, before: i64) -> Result<u64, StorageError> {
        Ok(
            sqlx::query("DELETE FROM system_activity_observations WHERE source_timestamp<?")
                .bind(before)
                .execute(&self.pool)
                .await?
                .rows_affected(),
        )
    }
    pub async fn latest_activity(
        &self,
        since: i64,
    ) -> Result<Vec<ActivityObservation>, StorageError> {
        Ok(sqlx::query("SELECT o.system_id,o.source_timestamp,o.fetched_at,o.ship_kills,o.pod_kills,o.npc_kills,o.jumps FROM system_activity_observations o JOIN (SELECT system_id,MAX(source_timestamp) ts FROM system_activity_observations WHERE source_timestamp>=? GROUP BY system_id) latest ON latest.system_id=o.system_id AND latest.ts=o.source_timestamp ORDER BY o.system_id")
            .bind(since).fetch_all(&self.pool).await?.into_iter().map(|r|ActivityObservation{system_id:r.get(0),source_timestamp:r.get(1),fetched_at:r.get(2),ship_kills:r.get(3),pod_kills:r.get(4),npc_kills:r.get(5),jumps:r.get(6)}).collect())
    }
    pub async fn add_navigation_bookmark(&self, id: i64, name: &str) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO navigation_bookmarks(system_id,name,added_at) VALUES(?,?,?) ON CONFLICT(system_id) DO UPDATE SET name=excluded.name").bind(id).bind(name).bind(unix_now()).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn remove_navigation_bookmark(&self, id: i64) -> Result<(), StorageError> {
        sqlx::query("DELETE FROM navigation_bookmarks WHERE system_id=?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    pub async fn navigation_bookmarks(&self) -> Result<Vec<(i64, String)>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT system_id,name FROM navigation_bookmarks ORDER BY name COLLATE NOCASE",
        )
        .fetch_all(&self.pool)
        .await?)
    }
    pub async fn record_waypoint_request(
        &self,
        character_id: i64,
        destination_id: i64,
        name: &str,
        mode: &str,
        status: &str,
        diagnostic: Option<&str>,
    ) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO waypoint_requests(character_id,destination_id,destination_name,mode,status,requested_at,diagnostic) VALUES(?,?,?,?,?,?,?)").bind(character_id).bind(destination_id).bind(name).bind(mode).bind(status).bind(unix_now()).bind(diagnostic).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn add_trade_watch(&self, type_id: i64, name: &str) -> Result<(), StorageError> {
        sqlx::query("INSERT INTO trade_watchlist(type_id,name,added_at) VALUES(?,?,?) ON CONFLICT(type_id) DO UPDATE SET name=excluded.name")
            .bind(type_id).bind(name).bind(unix_now()).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn remove_trade_watch(&self, type_id: i64) -> Result<(), StorageError> {
        sqlx::query("DELETE FROM trade_watchlist WHERE type_id=?")
            .bind(type_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    pub async fn trade_watchlist(&self) -> Result<Vec<(i64, String)>, StorageError> {
        Ok(sqlx::query_as::<_, (i64, String)>(
            "SELECT type_id,name FROM trade_watchlist ORDER BY name COLLATE NOCASE",
        )
        .fetch_all(&self.pool)
        .await?)
    }
    pub async fn save_operation_plan(
        &self,
        character_id: i64,
        name: &str,
        plan: &OperationPlan,
        notes: &str,
    ) -> Result<i64, StorageError> {
        let json = serde_json::to_string(plan)?;
        sqlx::query("INSERT INTO operation_plans(character_id,name,plan_json,notes,created_at) VALUES(?,?,?,?,?) ON CONFLICT(character_id,name) DO UPDATE SET plan_json=excluded.plan_json,notes=excluded.notes,recalculated_at=excluded.created_at,archived=0")
            .bind(character_id).bind(name).bind(json).bind(notes).bind(unix_now()).execute(&self.pool).await?;
        Ok(
            sqlx::query_scalar("SELECT id FROM operation_plans WHERE character_id=? AND name=?")
                .bind(character_id)
                .bind(name)
                .fetch_one(&self.pool)
                .await?,
        )
    }
    pub async fn operation_plans(
        &self,
        character_id: i64,
        include_archived: bool,
    ) -> Result<Vec<SavedOperationPlan>, StorageError> {
        let rows=sqlx::query("SELECT id,character_id,name,plan_json,notes,created_at,recalculated_at,archived,activity_session_id FROM operation_plans WHERE character_id=? AND (? OR archived=0) ORDER BY created_at DESC,id DESC").bind(character_id).bind(include_archived).fetch_all(&self.pool).await?;
        rows.into_iter()
            .map(|r| {
                Ok(SavedOperationPlan {
                    id: r.get(0),
                    character_id: r.get(1),
                    name: r.get(2),
                    plan: serde_json::from_str(&r.get::<String, _>(3))?,
                    notes: r.get(4),
                    created_at: r.get(5),
                    recalculated_at: r.get(6),
                    archived: r.get(7),
                    activity_session_id: r.get(8),
                })
            })
            .collect()
    }
    pub async fn archive_operation_plan(
        &self,
        id: i64,
        character_id: i64,
    ) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("UPDATE operation_plans SET archived=1 WHERE id=? AND character_id=?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
    pub async fn associate_operation_plan_session(
        &self,
        id: i64,
        character_id: i64,
        session_id: Option<i64>,
    ) -> Result<bool, StorageError> {
        Ok(sqlx::query("UPDATE operation_plans SET activity_session_id=? WHERE id=? AND character_id=? AND (? IS NULL OR EXISTS(SELECT 1 FROM activity_sessions WHERE id=? AND character_id=?))").bind(session_id).bind(id).bind(character_id).bind(session_id).bind(session_id).bind(character_id).execute(&self.pool).await?.rows_affected()!=0)
    }
    pub async fn delete_operation_plan(
        &self,
        id: i64,
        character_id: i64,
    ) -> Result<bool, StorageError> {
        Ok(
            sqlx::query("DELETE FROM operation_plans WHERE id=? AND character_id=?")
                .bind(id)
                .bind(character_id)
                .execute(&self.pool)
                .await?
                .rows_affected()
                != 0,
        )
    }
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
        let options = SqliteConnectOptions::from_str(url)?
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5))
            .journal_mode(if url == "sqlite::memory:" {
                SqliteJournalMode::Memory
            } else {
                SqliteJournalMode::Wal
            })
            .synchronous(SqliteSynchronous::Normal);
        let pool = SqlitePoolOptions::new()
            .max_connections(if url == "sqlite::memory:" { 1 } else { 5 })
            .connect_with(options)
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
    pub async fn sync_mining_ledger(&self, rows: &[MiningLedgerRow]) -> Result<u64, StorageError> {
        let mut tx = self.pool.begin().await?;
        let mut changed = 0;
        for row in rows {
            changed+=sqlx::query("INSERT INTO mining_ledger(character_id,date,system_id,type_id,quantity) VALUES(?,?,?,?,?) ON CONFLICT(character_id,date,system_id,type_id) DO UPDATE SET quantity=excluded.quantity WHERE quantity<>excluded.quantity").bind(row.character_id).bind(&row.date).bind(row.system_id).bind(row.type_id).bind(row.quantity).execute(&mut *tx).await?.rows_affected();
        }
        tx.commit().await?;
        Ok(changed)
    }
    pub async fn mining_ledger(
        &self,
        character_id: i64,
    ) -> Result<Vec<MiningLedgerRow>, StorageError> {
        Ok(sqlx::query("SELECT character_id,date,system_id,type_id,quantity FROM mining_ledger WHERE character_id=? ORDER BY date DESC,type_id").bind(character_id).fetch_all(&self.pool).await?.into_iter().map(|r|MiningLedgerRow{character_id:r.get(0),date:r.get(1),system_id:r.get(2),type_id:r.get(3),quantity:r.get(4)}).collect())
    }
    pub async fn start_mining_session(
        &self,
        character_id: i64,
        now: i64,
    ) -> Result<StoredMiningSession, StorageError> {
        let result =
            sqlx::query("INSERT INTO mining_sessions(character_id,started_at) VALUES(?,?)")
                .bind(character_id)
                .bind(now)
                .execute(&self.pool)
                .await?;
        Ok(StoredMiningSession {
            id: result.last_insert_rowid(),
            character_id,
            started_at: now,
            stopped_at: None,
        })
    }
    pub async fn stop_mining_session(
        &self,
        character_id: i64,
        now: i64,
    ) -> Result<Option<StoredMiningSession>, StorageError> {
        let row = sqlx::query(
            "SELECT id,started_at FROM mining_sessions WHERE character_id=? AND stopped_at IS NULL",
        )
        .bind(character_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let id: i64 = row.get(0);
        let started: i64 = row.get(1);
        sqlx::query("UPDATE mining_sessions SET stopped_at=? WHERE id=?")
            .bind(now)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(Some(StoredMiningSession {
            id,
            character_id,
            started_at: started,
            stopped_at: Some(now),
        }))
    }
    pub async fn active_mining_session(
        &self,
        character_id: i64,
    ) -> Result<Option<StoredMiningSession>, StorageError> {
        Ok(sqlx::query("SELECT id,started_at,stopped_at FROM mining_sessions WHERE character_id=? AND stopped_at IS NULL").bind(character_id).fetch_optional(&self.pool).await?.map(|r|StoredMiningSession{id:r.get(0),character_id,started_at:r.get(1),stopped_at:r.get(2)}))
    }
}

#[must_use]
fn observation_kind(kind: ObservationKind) -> &'static str {
    match kind {
        ObservationKind::WalletBalance => "wallet_balance",
        ObservationKind::Location => "location",
        ObservationKind::Ship => "ship",
        ObservationKind::Online => "online",
        ObservationKind::TotalSkillPoints => "total_skill_points",
        ObservationKind::SkillLevel => "skill_level",
        ObservationKind::SkillQueue => "skill_queue",
        ObservationKind::MiningLedger => "mining_ledger",
        ObservationKind::WalletJournal => "wallet_journal",
        ObservationKind::WalletTransaction => "wallet_transaction",
        ObservationKind::MarketOrder => "market_order",
        ObservationKind::MarketPrice => "market_price",
        ObservationKind::SystemActivity => "system_activity",
        ObservationKind::AssetValuation => "asset_valuation",
    }
}
fn parse_observation_kind(value: &str) -> ObservationKind {
    match value {
        "wallet_balance" => ObservationKind::WalletBalance,
        "location" => ObservationKind::Location,
        "ship" => ObservationKind::Ship,
        "online" => ObservationKind::Online,
        "total_skill_points" => ObservationKind::TotalSkillPoints,
        "skill_level" => ObservationKind::SkillLevel,
        "skill_queue" => ObservationKind::SkillQueue,
        "mining_ledger" => ObservationKind::MiningLedger,
        "wallet_journal" => ObservationKind::WalletJournal,
        "wallet_transaction" => ObservationKind::WalletTransaction,
        "market_order" => ObservationKind::MarketOrder,
        "market_price" => ObservationKind::MarketPrice,
        "system_activity" => ObservationKind::SystemActivity,
        _ => ObservationKind::AssetValuation,
    }
}
fn event_category(kind: EventCategory) -> &'static str {
    match kind {
        EventCategory::Financial => "financial",
        EventCategory::Skill => "skill",
        EventCategory::Ship => "ship",
        EventCategory::Location => "location",
        EventCategory::Mining => "mining",
        EventCategory::Trading => "trading",
        EventCategory::Mission => "mission",
        EventCategory::Goal => "goal",
        EventCategory::Session => "session",
        EventCategory::Note => "note",
    }
}
fn parse_event_category(value: &str) -> EventCategory {
    match value {
        "financial" => EventCategory::Financial,
        "skill" => EventCategory::Skill,
        "ship" => EventCategory::Ship,
        "location" => EventCategory::Location,
        "mining" => EventCategory::Mining,
        "trading" => EventCategory::Trading,
        "mission" => EventCategory::Mission,
        "goal" => EventCategory::Goal,
        "session" => EventCategory::Session,
        _ => EventCategory::Note,
    }
}
fn activity_kind(kind: ActivityKind) -> &'static str {
    match kind {
        ActivityKind::Mining => "mining",
        ActivityKind::Trading => "trading",
        ActivityKind::Exploration => "exploration",
        ActivityKind::Missions => "missions",
        ActivityKind::Industry => "industry",
        ActivityKind::Hauling => "hauling",
        ActivityKind::Other => "other",
    }
}
fn parse_activity_kind(value: &str) -> ActivityKind {
    match value {
        "mining" => ActivityKind::Mining,
        "trading" => ActivityKind::Trading,
        "exploration" => ActivityKind::Exploration,
        "missions" => ActivityKind::Missions,
        "industry" => ActivityKind::Industry,
        "hauling" => ActivityKind::Hauling,
        _ => ActivityKind::Other,
    }
}
fn observation_from_row(row: sqlx::sqlite::SqliteRow) -> Observation {
    Observation {
        character_id: row.get(0),
        kind: parse_observation_kind(row.get::<String, _>(1).as_str()),
        entity_id: row.get(2),
        source_key: row.get(3),
        source_timestamp: row.get(4),
        retrieved_at: row.get(5),
        completeness: row.get(6),
        value: row.get(7),
    }
}

fn side_text(side: Side) -> &'static str {
    match side {
        Side::Buy => "buy",
        Side::Sell => "sell",
    }
}
fn range_text(range: OrderRange) -> String {
    match range {
        OrderRange::Station => "station".into(),
        OrderRange::System => "system".into(),
        OrderRange::Jumps(n) => format!("jumps:{n}"),
        OrderRange::Region => "region".into(),
    }
}
fn parse_range(value: &str) -> OrderRange {
    match value {
        "station" => OrderRange::Station,
        "system" => OrderRange::System,
        "region" => OrderRange::Region,
        x if x.starts_with("jumps:") => OrderRange::Jumps(x[6..].parse().unwrap_or_default()),
        _ => OrderRange::Station,
    }
}
fn snapshot_order_from_row(row: sqlx::sqlite::SqliteRow) -> Result<SnapshotOrder, StorageError> {
    let parse_decimal = |value: String| {
        value.parse::<Decimal>().map_err(|error| {
            StorageError::Json(serde_json::Error::io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                error,
            )))
        })
    };
    Ok(SnapshotOrder {
        region_id: row.get(0),
        type_id: row.get(1),
        order: Order {
            id: row.get(2),
            side: if row.get::<String, _>(3) == "buy" {
                Side::Buy
            } else {
                Side::Sell
            },
            location_id: row.get(4),
            system_id: row.get(5),
            price: Isk(parse_decimal(row.get(6))?),
            remaining: u64::try_from(row.get::<i64, _>(7)).unwrap_or_default(),
            minimum: u64::try_from(row.get::<i64, _>(8)).unwrap_or_default(),
            range: parse_range(&row.get::<String, _>(9)),
            accessible: row.get(10),
        },
        unit_volume: CubicMetres(parse_decimal(row.get(11))?),
    })
}
fn log_from_row(row: sqlx::sqlite::SqliteRow) -> CaptainLogEntry {
    CaptainLogEntry {
        id: row.get(0),
        character_id: row.get(1),
        created_at: row.get(2),
        updated_at: row.get(3),
        category: row.get(4),
        title: row.get(5),
        body: row.get(6),
        entity_kind: row.get(7),
        entity_id: row.get(8),
    }
}
fn parse_decimal(value: Option<String>) -> Option<Decimal> {
    value.and_then(|x| x.parse().ok())
}
fn session_from_row(row: sqlx::sqlite::SqliteRow) -> ActivitySession {
    ActivitySession {
        id: row.get(0),
        character_id: row.get(1),
        kind: parse_activity_kind(row.get::<String, _>(2).as_str()),
        label: row.get(3),
        started_at: row.get(4),
        ended_at: row.get(5),
        paused_at: row.get(6),
        paused_seconds: row.get(7),
        state: match row.get::<String, _>(8).as_str() {
            "running" => SessionState::Running,
            "paused" => SessionState::Paused,
            _ => SessionState::Completed,
        },
        start_system_id: row.get(9),
        end_system_id: row.get(10),
        start_wallet: parse_decimal(row.get(11)),
        end_wallet: parse_decimal(row.get(12)),
        attributed_revenue: parse_decimal(row.get(13)),
        attributed_cost: parse_decimal(row.get(14)),
        notes: row.get(15),
    }
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs() as i64
}
fn provenance(x: Provenance) -> &'static str {
    match x {
        Provenance::Manual => "manual",
        Provenance::OfficialStatic => "official",
        Provenance::ObservedCharacter => "observed",
        Provenance::AiInterpretation => "ai",
    }
}
fn parse_provenance(x: &str) -> Provenance {
    match x {
        "official" => Provenance::OfficialStatic,
        "observed" => Provenance::ObservedCharacter,
        "ai" => Provenance::AiInterpretation,
        _ => Provenance::Manual,
    }
}
fn mission_status(x: MissionStatus) -> &'static str {
    match x {
        MissionStatus::Draft => "draft",
        MissionStatus::Active => "active",
        MissionStatus::Completed => "completed",
        MissionStatus::Archived => "archived",
    }
}
fn parse_mission_status(x: &str) -> MissionStatus {
    match x {
        "active" => MissionStatus::Active,
        "completed" => MissionStatus::Completed,
        "archived" => MissionStatus::Archived,
        _ => MissionStatus::Draft,
    }
}
fn goal_status(x: GoalStatus) -> &'static str {
    match x {
        GoalStatus::Active => "active",
        GoalStatus::Completed => "completed",
        GoalStatus::Archived => "archived",
    }
}
fn parse_goal_status(x: &str) -> GoalStatus {
    match x {
        "completed" => GoalStatus::Completed,
        "archived" => GoalStatus::Archived,
        _ => GoalStatus::Active,
    }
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
    #[tokio::test]
    async fn ai_sessions_persist_and_are_character_isolated() {
        let db = Storage::memory().await.unwrap();
        let id = db
            .create_ai_session("Mining", Some(7), "[\"private_mining\"]")
            .await
            .unwrap();
        db.append_ai_message(id, "user", "Compare Veldspar")
            .await
            .unwrap();
        db.append_ai_message(id, "assistant", "Use the deterministic ranking")
            .await
            .unwrap();
        db.update_ai_thread(id, "thread-verified").await.unwrap();
        db.update_ai_usage(id, 10, 4).await.unwrap();
        let sessions = db.ai_sessions(Some(7), false).await.unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(
            sessions[0].codex_thread_id.as_deref(),
            Some("thread-verified")
        );
        assert_eq!(sessions[0].input_tokens, 10);
        assert!(db.ai_sessions(Some(8), false).await.unwrap().is_empty());
        assert_eq!(db.ai_messages(id).await.unwrap().len(), 2);
        assert!(!db.rename_ai_session(id, "leak", Some(8)).await.unwrap());
        assert!(db.archive_ai_session(id, Some(7)).await.unwrap());
        assert!(db.ai_sessions(Some(7), false).await.unwrap().is_empty());
    }
    #[tokio::test]
    async fn ai_session_transcript_survives_restart_without_cross_character_access() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("advisor.db");
        let id = {
            let db = Storage::open(&path).await.unwrap();
            let id = db
                .create_ai_session("resume me", Some(7), "[\"private_wallet\"]")
                .await
                .unwrap();
            db.append_ai_message(id, "user", "remember this")
                .await
                .unwrap();
            db.update_ai_thread(id, "codex-thread-7").await.unwrap();
            id
        };
        let db = Storage::open(&path).await.unwrap();
        let sessions = db.ai_sessions(Some(7), false).await.unwrap();
        assert_eq!(sessions[0].id, id);
        assert_eq!(
            db.ai_messages(id).await.unwrap()[0].content,
            "remember this"
        );
        assert!(db.ai_sessions(Some(8), false).await.unwrap().is_empty());
    }
    #[tokio::test]
    async fn history_deduplicates_derives_and_isolates() {
        let db = Storage::memory().await.unwrap();
        let mut observation = Observation {
            character_id: Some(7),
            kind: ObservationKind::WalletBalance,
            entity_id: None,
            source_key: "wallet".into(),
            source_timestamp: 100,
            retrieved_at: 101,
            completeness: "complete".into(),
            value: "1000.00".into(),
        };
        assert!(db.record_observation(&observation).await.unwrap());
        assert!(!db.record_observation(&observation).await.unwrap());
        observation.source_timestamp = 200;
        observation.value = "1250.00".into();
        assert!(db.record_observation(&observation).await.unwrap());
        assert_eq!(
            db.observations(Some(7), Some(ObservationKind::WalletBalance), 0, 10)
                .await
                .unwrap()
                .len(),
            2
        );
        assert_eq!(db.career_events(Some(7), 0, 10).await.unwrap().len(), 1);
        assert!(
            db.observations(Some(8), None, 0, 10)
                .await
                .unwrap()
                .is_empty()
        );
    }
    #[tokio::test]
    async fn captain_log_and_activity_session_round_trip() {
        let db = Storage::memory().await.unwrap();
        let id = db
            .add_log_entry(
                7,
                "operation",
                "First haul",
                "Manual note",
                Some("system"),
                Some(30000142),
            )
            .await
            .unwrap();
        assert_eq!(db.log_entries(7, Some("haul"), 10).await.unwrap()[0].id, id);
        assert!(
            db.update_log_entry(id, 7, "Updated haul", "Still manual")
                .await
                .unwrap()
        );
        let session = db
            .start_activity_session(
                7,
                ActivityKind::Mining,
                "Veldspar",
                100,
                Some(1),
                Some(Decimal::from(1000)),
            )
            .await
            .unwrap();
        assert!(session > 0);
        assert!(db.pause_activity_session(7, 130).await.unwrap());
        assert!(db.resume_activity_session(7, 160).await.unwrap());
        assert!(
            db.stop_activity_session(7, 220, Some(2), Some(Decimal::from(1200)))
                .await
                .unwrap()
        );
        let saved = &db.activity_sessions(7, 10).await.unwrap()[0];
        assert_eq!(saved.recorded_seconds(999), 90);
        assert_eq!(saved.end_system_id, Some(2));
        assert!(db.delete_log_entry(id, 7).await.unwrap());
    }
    #[test]
    fn failed_refresh_preserves_payload() {
        let mut e = entry();
        e.last_error = Some("down".into());
        assert_eq!(e.payload, b"{}");
    }
    #[tokio::test]
    async fn mining_ledger_is_idempotent_and_sessions_persist() {
        let db = Storage::memory().await.unwrap();
        let row = MiningLedgerRow {
            character_id: 7,
            date: "2026-12-01".into(),
            system_id: 30000142,
            type_id: 1230,
            quantity: 100,
        };
        assert_eq!(
            db.sync_mining_ledger(std::slice::from_ref(&row))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            db.sync_mining_ledger(std::slice::from_ref(&row))
                .await
                .unwrap(),
            0
        );
        assert_eq!(db.mining_ledger(7).await.unwrap(), vec![row]);
        db.start_mining_session(7, 100).await.unwrap();
        assert!(db.start_mining_session(7, 101).await.is_err());
        assert!(db.active_mining_session(7).await.unwrap().is_some());
        assert_eq!(
            db.stop_mining_session(7, 200)
                .await
                .unwrap()
                .unwrap()
                .stopped_at,
            Some(200)
        );
    }
    #[tokio::test]
    async fn trading_watchlist_persists_without_duplicates() {
        let db = Storage::memory().await.unwrap();
        db.add_trade_watch(34, "Tritanium").await.unwrap();
        db.add_trade_watch(34, "Tritanium").await.unwrap();
        assert_eq!(
            db.trade_watchlist().await.unwrap(),
            vec![(34, "Tritanium".into())]
        );
        db.remove_trade_watch(34).await.unwrap();
        assert!(db.trade_watchlist().await.unwrap().is_empty());
    }
    #[tokio::test]
    async fn market_snapshots_activate_atomically_and_query_by_index() {
        use eventually_market::{Order, OrderRange, Side, SnapshotCoverage, SnapshotOrder};
        use eventually_mining::{CubicMetres, Isk};
        let db = Storage::memory().await.unwrap();
        db.configure_market_region(10, "Alpha", true).await.unwrap();
        let coverage = SnapshotCoverage {
            generation: 0,
            region_id: 10,
            observed_at: 100,
            expires_at: Some(200),
            expected_pages: 1,
            received_pages: 1,
            failed_pages: vec![],
            order_count: 1,
            complete: true,
            consistent: true,
            warning: None,
        };
        let first = SnapshotOrder {
            region_id: 10,
            type_id: 34,
            unit_volume: CubicMetres(Decimal::ONE),
            order: Order {
                id: 1,
                side: Side::Sell,
                price: Isk(Decimal::TEN),
                remaining: 5,
                minimum: 1,
                location_id: 600,
                system_id: Some(300),
                range: OrderRange::Station,
                accessible: true,
            },
        };
        let old_id = db
            .activate_market_snapshot(&coverage, std::slice::from_ref(&first))
            .await
            .unwrap();
        let mut next = coverage.clone();
        next.observed_at = 150;
        let mut second = first;
        second.order.id = 2;
        second.order.price = Isk(Decimal::from(12));
        let new_id = db
            .activate_market_snapshot(&next, std::slice::from_ref(&second))
            .await
            .unwrap();
        assert_ne!(old_id, new_id);
        let rows = db.market_orders(&[10], &[34], 10).await.unwrap();
        assert_eq!(rows, vec![second.clone()]);
        assert_eq!(db.market_coverage().await.unwrap()[0].generation, new_id);
        assert_eq!(
            db.market_regions().await.unwrap(),
            vec![(10, "Alpha".into(), true)]
        );
        let mut failed = next;
        failed.observed_at = 200;
        failed.complete = false;
        failed.failed_pages = vec![2];
        db.store_market_snapshot(&failed, &[], true).await.unwrap();
        assert_eq!(db.market_coverage().await.unwrap()[0].generation, new_id);
        assert_eq!(
            db.market_orders(&[10], &[34], 10).await.unwrap(),
            vec![second]
        );
    }
    async fn run_market_benchmark(order_count: i64) {
        use eventually_market::{Order, OrderRange, Side, SnapshotCoverage, SnapshotOrder};
        use eventually_mining::{CubicMetres, Isk};
        let db = Storage::memory().await.unwrap();
        let rows = (0..order_count)
            .map(|id| SnapshotOrder {
                region_id: 10,
                type_id: 34 + (id % 100),
                unit_volume: CubicMetres(Decimal::ONE),
                order: Order {
                    id,
                    side: if id % 2 == 0 { Side::Buy } else { Side::Sell },
                    price: Isk(Decimal::from(100 + id % 50)),
                    remaining: 100,
                    minimum: 1,
                    location_id: 600 + (id % 10),
                    system_id: Some(300 + (id % 10)),
                    range: OrderRange::Station,
                    accessible: true,
                },
            })
            .collect::<Vec<_>>();
        let coverage = SnapshotCoverage {
            generation: 0,
            region_id: 10,
            observed_at: 1,
            expires_at: Some(2),
            expected_pages: 1,
            received_pages: 1,
            failed_pages: vec![],
            order_count: rows.len(),
            complete: true,
            consistent: true,
            warning: None,
        };
        let start = std::time::Instant::now();
        db.activate_market_snapshot(&coverage, &rows).await.unwrap();
        let import = start.elapsed();
        let start = std::time::Instant::now();
        let found = db.market_orders(&[10], &[34], 1000).await.unwrap();
        let query = start.elapsed();
        println!(
            "market-benchmark orders={} import_ms={} query_us={} matches={}",
            order_count,
            import.as_millis(),
            query.as_micros(),
            found.len()
        );
    }
    #[tokio::test]
    #[ignore = "diagnostic benchmark; run explicitly"]
    async fn benchmark_market_snapshot_10k() {
        run_market_benchmark(10_000).await;
    }
    #[tokio::test]
    #[ignore = "diagnostic benchmark; run explicitly"]
    async fn benchmark_market_snapshot_100k() {
        run_market_benchmark(100_000).await;
    }
    #[test]
    fn release_fixture_is_synthetic_and_covers_degraded_data() {
        let raw = include_str!("../../../fixtures/release/alpha.json");
        let fixture: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert!(
            fixture["provenance"]
                .as_str()
                .unwrap()
                .contains("Synthetic")
        );
        assert_eq!(fixture["market"]["coverage"], "partial");
        assert_eq!(fixture["market"]["stale"], true);
        assert!(
            !fixture["character"]["skills"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(!fixture["fittings"].as_array().unwrap().is_empty());
        assert!(!fixture["blueprints"].as_array().unwrap().is_empty());
        assert!(!fixture["missions"].as_array().unwrap().is_empty());
        assert!(!fixture["history"].as_array().unwrap().is_empty());
    }
    #[tokio::test]
    async fn activity_is_deduplicated_and_retained() {
        let db = Storage::memory().await.unwrap();
        let row = ActivityObservation {
            system_id: 1,
            source_timestamp: 100,
            fetched_at: 101,
            ship_kills: Some(2),
            pod_kills: Some(1),
            npc_kills: Some(3),
            jumps: Some(10),
        };
        assert!(db.record_activity(&row).await.unwrap());
        assert!(!db.record_activity(&row).await.unwrap());
        assert_eq!(db.activity_history(1, 0).await.unwrap(), vec![row]);
        assert_eq!(db.prune_activity(101).await.unwrap(), 1);
    }
    #[tokio::test]
    async fn navigation_bookmarks_persist() {
        let db = Storage::memory().await.unwrap();
        db.add_navigation_bookmark(30000142, "Jita").await.unwrap();
        db.add_navigation_bookmark(30000142, "Jita").await.unwrap();
        assert_eq!(
            db.navigation_bookmarks().await.unwrap(),
            vec![(30000142, "Jita".into())]
        );
    }
    #[tokio::test]
    async fn missions_and_goals_are_character_isolated_and_transactional() {
        let db = Storage::memory().await.unwrap();
        let mission = MissionRecord {
            id: 0,
            character_id: 7,
            name: "A Demonstration".into(),
            category: Some("career".into()),
            level: Some(1),
            briefing: "Line one\nLine two β".into(),
            agent_id: Some(99),
            origin_system_id: Some(1),
            destination_system_id: Some(2),
            rewards: None,
            notes: "manual".into(),
            status: MissionStatus::Active,
            provenance: Provenance::Manual,
            created_at: 10,
            completed_at: None,
            objectives: vec![MissionObjective {
                id: 0,
                description: "Acquire 10 units".into(),
                completed: false,
                provenance: Provenance::Manual,
            }],
            sources: vec![SourceRef {
                url: "https://developers.eveonline.com/".into(),
                title: "Official".into(),
                retrieved_at: 10,
                verified: true,
            }],
        };
        let id = db.create_mission(&mission).await.unwrap();
        assert_eq!(
            db.missions(7, false).await.unwrap()[0].briefing,
            mission.briefing
        );
        assert!(db.missions(8, false).await.unwrap().is_empty());
        assert!(db.set_mission_objective(id, 7, 1, true).await.unwrap());
        assert!(db.missions(7, false).await.unwrap()[0].objectives[0].completed);
        let goal = Goal {
            id: 0,
            character_id: 7,
            title: "Fly a Venture".into(),
            description: String::new(),
            priority: 1,
            target: GoalTarget::SkillLevel {
                skill_id: 3386,
                level: 3,
            },
            progress: 0.,
            status: GoalStatus::Active,
            notes: String::new(),
        };
        db.create_goal(&goal).await.unwrap();
        assert_eq!(db.goals(7).await.unwrap().len(), 1);
        assert!(db.goals(8).await.unwrap().is_empty());
    }
    #[tokio::test]
    async fn operation_plans_persist_and_are_character_isolated() {
        use eventually_planner::{ActivityCategory, PreferenceProfile, SecurityCategory, Weights};
        use std::collections::BTreeSet;
        let db = Storage::memory().await.unwrap();
        let request = eventually_planner::PlanningRequest {
            duration_seconds: 3600,
            capital_isk: Decimal::from(1000),
            capital_reserve_isk: Decimal::ZERO,
            maximum_expenditure_isk: Decimal::from(1000),
            cargo_m3: Decimal::from(10),
            mining_hold_m3: Decimal::from(100),
            character_location: Some(1),
            planning_origin: None,
            maximum_jumps: 5,
            allowed_security: BTreeSet::from([SecurityCategory::High]),
            avoided_systems: BTreeSet::new(),
            avoided_regions: BTreeSet::new(),
            return_system: None,
            allowed_activities: BTreeSet::from([ActivityCategory::Exploration]),
            preference_profile: PreferenceProfile::Balanced,
            weights: Weights::profile(PreferenceProfile::Balanced),
        };
        let plan = eventually_planner::plan(
            request,
            vec![eventually_planner::candidate(
                "explore:1",
                ActivityCategory::Exploration,
                "Explore nearby",
                600,
                None,
            )],
            3,
        )
        .unwrap();
        let id = db
            .save_operation_plan(7, "Evening", &plan, "manual proposal")
            .await
            .unwrap();
        assert_eq!(db.operation_plans(7, false).await.unwrap()[0].plan, plan);
        assert!(db.operation_plans(8, false).await.unwrap().is_empty());
        assert!(db.archive_operation_plan(id, 7).await.unwrap());
        assert!(db.operation_plans(7, false).await.unwrap().is_empty());
        assert!(db.delete_operation_plan(id, 7).await.unwrap());
    }
    #[tokio::test]
    async fn fittings_are_revisioned_and_character_isolated() {
        let db = Storage::memory().await.unwrap();
        let mut fit = eventually_fitting::Fitting {
            id: None,
            character_id: Some(7),
            name: "Venture Alpha".into(),
            ship_type_id: Some(32880),
            ship_name: "Venture".into(),
            items: Vec::new(),
            notes: "manual".into(),
        };
        let id = db
            .save_fitting(Some(7), "eft", None, &fit, "{}")
            .await
            .unwrap();
        assert_eq!(db.fittings(Some(7), false).await.unwrap().len(), 1);
        assert!(db.fittings(Some(8), false).await.unwrap().is_empty());
        fit.name = "Venture Beta".into();
        assert!(db.update_fitting(id, Some(7), &fit).await.unwrap());
        assert_eq!(
            db.fittings(Some(7), false).await.unwrap()[0].fitting.name,
            "Venture Beta"
        );
        assert!(db.archive_fitting(id, Some(7)).await.unwrap());
        assert!(db.fittings(Some(7), false).await.unwrap().is_empty());
        assert!(db.delete_fitting(id, Some(7)).await.unwrap());
    }
}
