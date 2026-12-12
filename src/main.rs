use axum::{
    extract::{DefaultBodyLimit, Multipart, Path},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Json},
    routing::{get, post},
    Router,
};
use profiler_core::{profile_auto, DatasetProfile};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use tower_http::cors::CorsLayer;

const INDEX_HTML: &str = include_str!("../web/index.html");

const SAMPLE_MESSY_CSV: &str = "\
customer_id,signup_date,plan,monthly_spend,country,is_active,contact_email
1001,2026-01-04,pro,49.00,US,true,alice@acme.dev
1002,2026-01-05,free,0.00,DE,false,bob@nordic.io
1003,,pro,49.00,US,true,carol@startup.co
1004,2026-01-07,enterprise,499.00,UK,true,ops@enterprise.com
1005,2026-01-08,free,N/A,CA,false,dan@example.org
1006,2026-01-09,pro,49.00,US,true,erin@acme.dev
1006,2026-01-09,pro,49.00,US,true,erin@acme.dev
1007,2026-01-10,enterprise,12500.00,,true,finance@megacorp.com
1008,2026-01-11,free,0.00,FR,false,luc@paris.fr
1009,invalid-date,pro,49.00,US,maybe,sam@dev.io
1010,2026-01-13,pro,49.00,JP,true,kenji@tokyo.jp
1011,2026-01-14,free,0.00,null,false,nina@cloud.net
";

const SAMPLE_MESSY_JSON: &str = r#"[
  {"event_id": "evt_01", "timestamp": "2026-02-01", "latency_ms": 42, "status": 200, "region": "us-east"},
  {"event_id": "evt_02", "timestamp": "2026-02-01", "latency_ms": 55, "status": 200, "region": "eu-west"},
  {"event_id": "evt_03", "timestamp": "2026-02-02", "latency_ms": 38, "status": 200, "region": "us-east"},
  {"event_id": "evt_04", "timestamp": "2026-02-02", "latency_ms": 1840, "status": 500, "region": "ap-south"},
  {"event_id": "evt_05", "timestamp": null, "latency_ms": 47, "status": 200, "region": "us-east"},
  {"event_id": "evt_05", "timestamp": null, "latency_ms": 47, "status": 200, "region": "us-east"},
  {"event_id": "evt_06", "timestamp": "2026-02-03", "latency_ms": "timeout", "status": 504, "region": null},
  {"event_id": "evt_07", "timestamp": "2026-02-04", "latency_ms": 51, "status": 200, "region": "eu-west"}
]"#;

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

#[derive(Deserialize)]
struct TextProfileRequest {
    content: String,
    filename: Option<String>,
}

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "engine": "rust-axum" }))
}

async fn get_sample(Path(kind): Path<String>) -> impl IntoResponse {
    match kind.as_str() {
        "csv" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/csv; charset=utf-8")],
            SAMPLE_MESSY_CSV,
        )
            .into_response(),
        "json" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
            SAMPLE_MESSY_JSON,
        )
            .into_response(),
        _ => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: "Unknown sample type. Use 'csv' or 'json'.".to_string(),
            }),
        )
            .into_response(),
    }
}

async fn profile_multipart(mut multipart: Multipart) -> impl IntoResponse {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut filename: Option<String> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() == Some("file") {
            filename = field.file_name().map(|s| s.to_string());
            if let Ok(bytes) = field.bytes().await {
                file_bytes = Some(bytes.to_vec());
            }
            break;
        }
    }

    let Some(bytes) = file_bytes else {
        return (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "No 'file' field found in multipart upload.".to_string(),
            }),
        )
            .into_response();
    };

    let content = String::from_utf8_lossy(&bytes).to_string();
    match profile_auto(&content, filename.as_deref()) {
        Ok(profile) => (StatusCode::OK, Json(profile)).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: err })).into_response(),
    }
}

async fn profile_text(Json(payload): Json<TextProfileRequest>) -> impl IntoResponse {
    let result: Result<DatasetProfile, String> =
        profile_auto(&payload.content, payload.filename.as_deref());
    match result {
        Ok(profile) => (StatusCode::OK, Json(profile)).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: err })).into_response(),
    }
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/sample/:kind", get(get_sample))
        .route("/api/profile", post(profile_multipart))
        .route("/api/profile/text", post(profile_text))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024)) // 25 MB limit
        .layer(CorsLayer::permissive());

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    println!("Data Quality Profiler listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
