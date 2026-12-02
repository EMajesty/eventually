use super::*;

#[test]
fn industry_private_models_preserve_blueprint_sentinels_and_job_status() {
    let b:models::CharacterBlueprint=serde_json::from_str(r#"{"item_id":1,"location_flag":"Hangar","location_id":2,"material_efficiency":10,"quantity":-2,"runs":7,"time_efficiency":20,"type_id":3}"#).unwrap();
    assert_eq!((b.quantity, b.runs), (-2, 7));
    let j:models::IndustryJob=serde_json::from_str(r#"{"job_id":1,"activity_id":1,"blueprint_id":2,"blueprint_location_id":3,"blueprint_type_id":4,"duration":60,"end_date":"2026-01-01T00:00:00Z","facility_id":5,"installer_id":6,"output_location_id":7,"runs":1,"start_date":"2025-01-01T00:00:00Z","station_id":8,"status":"active"}"#).unwrap();
    assert_eq!(j.status, "active");
}
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

async fn server(responses: Vec<&'static str>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&count);
    tokio::spawn(async move {
        for response in responses {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut b = [0; 4096];
            let _ = socket.read(&mut b).await;
            c.fetch_add(1, Ordering::SeqCst);
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    (format!("http://{addr}"), count)
}
fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nExpires: Wed, 21 Oct 2099 07:28:00 GMT\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
async fn client(base: String) -> EsiClient {
    let c = EsiConfig {
        base_url: base.clone(),
        sde_base_url: base,
        max_retries: 0,
        ..EsiConfig::default()
    };
    EsiClient::new(c, Storage::memory().await.unwrap()).unwrap()
}

#[tokio::test]
async fn status_deserializes_and_cache_hits() {
    let response =
        Box::leak(ok(r#"{"players":123,"server_version":"x","future":true}"#).into_boxed_str());
    let (base, count) = server(vec![response]).await;
    let c = client(base).await;
    let first = c.status(false).await.unwrap();
    assert_eq!(first.data.players, 123);
    assert_eq!(first.source, DataSource::Network);
    let second = c.status(false).await.unwrap();
    assert_eq!(second.source, DataSource::Cache);
    assert_eq!(count.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn malformed_response_is_recoverable() {
    let response = Box::leak(ok("{").into_boxed_str());
    let (base, _) = server(vec![response]).await;
    assert!(matches!(
        client(base).await.status(false).await,
        Err(EsiError::Malformed(_))
    ));
}
#[tokio::test]
async fn non_retryable_error() {
    let (base, _) = server(vec![
        "HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnope",
    ])
    .await;
    assert!(matches!(
        client(base).await.status(false).await,
        Err(EsiError::Http { status: 404, .. })
    ));
}
#[tokio::test]
async fn concurrent_identical_requests_are_deduplicated() {
    let response = Box::leak(ok(r#"{"players":1,"server_version":"x"}"#).into_boxed_str());
    let (base, count) = server(vec![response]).await;
    let c = client(base).await;
    let (a, b) = tokio::join!(c.status(false), c.status(false));
    a.unwrap();
    b.unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 1);
}
#[test]
fn models_allow_unknown_fields() {
    let x: models::SystemKill = serde_json::from_str(
        r#"{"system_id":1,"npc_kills":2,"pod_kills":3,"ship_kills":4,"new":5}"#,
    )
    .unwrap();
    assert_eq!(x.ship_kills, 4);
}

#[test]
fn current_sde_localized_system_shape_deserializes() {
    let value:models::SolarSystem=serde_json::from_str(r#"{"solarSystemID":30000142,"constellationID":20000020,"regionID":10000002,"securityStatus":0.945913,"name":{"de":"Jita","en":"Jita"},"future":true}"#).unwrap();
    assert_eq!(value.name, "Jita");
    assert_eq!(value.region_id, Some(10000002));
}

#[tokio::test]
async fn conditional_validation_uses_cached_payload() {
    let first = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: \"v1\"\r\nExpires: Thu, 01 Jan 1970 00:00:00 GMT\r\nContent-Length: 34\r\nConnection: close\r\n\r\n{\"players\":7,\"server_version\":\"x\"}";
    let(base,count)=server(vec![first,"HTTP/1.1 304 Not Modified\r\nExpires: Wed, 21 Oct 2099 07:28:00 GMT\r\nConnection: close\r\n\r\n"]).await;
    let c = client(base).await;
    c.status(false).await.unwrap();
    let value = c.status(false).await.unwrap();
    assert_eq!(value.source, DataSource::Validated);
    assert_eq!(value.data.players, 7);
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn outage_serves_stale_without_destroying_it() {
    let first = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nExpires: Thu, 01 Jan 1970 00:00:00 GMT\r\nContent-Length: 34\r\nConnection: close\r\n\r\n{\"players\":9,\"server_version\":\"x\"}";
    let (base, _) = server(vec![
        first,
        "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndown",
    ])
    .await;
    let c = client(base).await;
    c.status(false).await.unwrap();
    let value = c.status(false).await.unwrap();
    assert_eq!(value.source, DataSource::StaleCache);
    assert_eq!(value.data.players, 9);
}

#[tokio::test]
async fn retry_after_is_respected() {
    let second = Box::leak(ok(r#"{"players":11,"server_version":"x"}"#).into_boxed_str());
    let(base,count)=server(vec!["HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",second]).await;
    let config = EsiConfig {
        base_url: base.clone(),
        sde_base_url: base,
        max_retries: 1,
        ..EsiConfig::default()
    };
    let c = EsiClient::new(config, Storage::memory().await.unwrap()).unwrap();
    assert_eq!(c.status(false).await.unwrap().data.players, 11);
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn pagination_stops_on_empty_page() {
    let one=Box::leak(ok(r#"[{"order_id":1,"type_id":34,"location_id":1,"is_buy_order":false,"price":2.0,"volume_remain":3,"volume_total":3}]"#).into_boxed_str());
    let empty = Box::leak(ok("[]").into_boxed_str());
    let (base, count) = server(vec![one, empty]).await;
    let pages = client(base)
        .await
        .market_orders_pages(1, "all", 5, false)
        .await
        .unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn snapshot_uses_x_pages_and_detects_cache_generation_change() {
    let body = r#"[{"order_id":1,"type_id":34,"location_id":1,"is_buy_order":false,"price":2.0,"volume_remain":3,"volume_total":3}]"#;
    let response = |modified: &str| {
        Box::leak(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Pages: 2\r\nLast-Modified: {modified}\r\nExpires: Wed, 21 Oct 2099 07:28:00 GMT\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).into_boxed_str())
    };
    let (base, count) = server(vec![
        response("Wed, 01 Jan 2025 00:00:00 GMT"),
        response("Thu, 02 Jan 2025 00:00:00 GMT"),
    ])
    .await;
    let snapshot = client(base)
        .await
        .market_snapshot_pages(1, 10)
        .await
        .unwrap();
    assert_eq!(snapshot.expected_pages, 2);
    assert_eq!(snapshot.pages.len(), 2);
    assert!(!snapshot.consistent);
    assert!(!snapshot.bounded);
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn waypoint_write_uses_exact_parameters_and_is_not_retried() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut b = [0; 4096];
        let n = socket.read(&mut b).await.unwrap();
        let _ = tx.send(String::from_utf8_lossy(&b[..n]).into_owned());
        socket
            .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
    });
    let c = client(format!("http://{addr}")).await;
    assert_eq!(
        c.set_waypoint("secret", 30000142, WaypointMode::Append)
            .await
            .unwrap(),
        WaypointOutcome::Accepted
    );
    let request = rx.await.unwrap();
    assert!(request.starts_with("POST /ui/autopilot/waypoint?"));
    assert!(request.contains("add_to_beginning=false"));
    assert!(request.contains("clear_other_waypoints=false"));
    assert!(request.contains("destination_id=30000142"));
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer secret")
    );
}
