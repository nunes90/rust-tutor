//! Rotas HTTP.
//!
//! | Rota | O que faz |
//! |---|---|
//! | `GET /api/health` | versões do rustc e do gdb |
//! | `GET /api/examples` | exemplos de `examples/`, com código e entrada |
//! | `POST /api/trace` | `{ code, stdin }` → trace (ver docs/formato-do-trace.md) |
//! | `POST /api/run` | `{ code, stdin }` → saída da execução, sem trace |
//!
//! Qualquer outro caminho serve os arquivos de `web/dist/` (o frontend, fase 4).

use std::sync::{Arc, Mutex};

use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tower_http::services::ServeDir;

use crate::cache::Cache;
use crate::pipeline::{Compiled, EDITION, Pipeline, PipelineError};

const CACHE_ENTRIES: usize = 64;

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

struct Inner {
    pipeline: Pipeline,
    /// Limita quantas compilações e execuções rodam ao mesmo tempo.
    jobs: Semaphore,
    cache: Mutex<Cache>,
}

impl AppState {
    pub fn new(pipeline: Pipeline) -> Self {
        let jobs = Semaphore::new(pipeline.config.limits.max_parallel_jobs.max(1));
        AppState(Arc::new(Inner {
            pipeline,
            jobs,
            cache: Mutex::new(Cache::new(CACHE_ENTRIES)),
        }))
    }

    pub fn pipeline(&self) -> &Pipeline {
        &self.0.pipeline
    }
}

pub fn router(state: AppState) -> Router {
    let limits = &state.pipeline().config.limits;
    let body_limit = limits.max_code_bytes + limits.max_stdin_bytes + 16 * 1024;
    let web = state.pipeline().config.web_dist();
    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/examples", get(examples))
        .route("/api/trace", post(trace))
        .route("/api/run", post(run))
        .layer(DefaultBodyLimit::max(body_limit))
        .with_state(state);
    if web.is_dir() {
        api.fallback_service(ServeDir::new(web))
    } else {
        api
    }
}

// ------------------------------------------------------------------ pedidos

#[derive(Deserialize)]
struct CodeRequest {
    code: String,
    #[serde(default)]
    stdin: String,
}

/// Erro de uma rota: status HTTP + `{ "error": "..." }`.
struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<PipelineError> for ApiError {
    fn from(e: PipelineError) -> Self {
        match e {
            PipelineError::Timeout(_) => ApiError(StatusCode::GATEWAY_TIMEOUT, e.to_string()),
            PipelineError::Internal(_) => {
                ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
            }
        }
    }
}

fn check_sizes(state: &AppState, req: &CodeRequest) -> Result<(), ApiError> {
    let limits = &state.pipeline().config.limits;
    if req.code.len() > limits.max_code_bytes {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("o código passa de {} KB", limits.max_code_bytes / 1024),
        ));
    }
    if req.stdin.len() > limits.max_stdin_bytes {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("a entrada passa de {} KB", limits.max_stdin_bytes / 1024),
        ));
    }
    Ok(())
}

/// Resposta JSON, com o cabeçalho `x-cache: hit|miss`.
fn cached_response(value: Value, hit: bool) -> Response {
    let mut response = Json(value).into_response();
    response.headers_mut().insert(
        HeaderName::from_static("x-cache"),
        HeaderValue::from_static(if hit { "hit" } else { "miss" }),
    );
    response
}

fn cache_get(state: &AppState, key: u64) -> Option<Value> {
    state.0.cache.lock().ok()?.get(key)
}

fn cache_put(state: &AppState, key: u64, value: &Value) {
    if let Ok(mut cache) = state.0.cache.lock() {
        cache.put(key, value.clone());
    }
}

// ------------------------------------------------------------------ rotas

async fn health(State(state): State<AppState>) -> Json<Value> {
    let p = state.pipeline();
    Json(json!({
        "rustc": p.rustc_version,
        "gdb": p.gdb_version,
        "edition": EDITION,
        "trace_version": 3,
    }))
}

#[derive(Serialize)]
struct Example {
    /// Nome do arquivo, sem `.rs`.
    name: String,
    /// Primeira linha de comentário do arquivo.
    title: String,
    code: String,
    stdin: String,
}

async fn examples(State(state): State<AppState>) -> Result<Json<Vec<Example>>, ApiError> {
    let dir = state.pipeline().config.examples_dir();
    let mut entries = tokio::fs::read_dir(&dir).await.map_err(|e| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("{}: {e}", dir.display()),
        )
    })?;
    let mut list = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let code = tokio::fs::read_to_string(&path).await.unwrap_or_default();
        let stdin = tokio::fs::read_to_string(path.with_extension("stdin"))
            .await
            .unwrap_or_default();
        let title = code
            .lines()
            .find_map(|l| l.trim().strip_prefix("//").map(|t| t.trim().to_string()))
            .unwrap_or_default();
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        list.push(Example {
            name,
            title,
            code,
            stdin,
        });
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(list))
}

async fn trace(
    State(state): State<AppState>,
    Json(req): Json<CodeRequest>,
) -> Result<Response, ApiError> {
    check_sizes(&state, &req)?;
    let pipeline = state.pipeline();
    let key = Cache::key("trace", &pipeline.rustc_version, &req.code, &req.stdin);
    if let Some(value) = cache_get(&state, key) {
        return Ok(cached_response(value, true));
    }

    let _permit = state.0.jobs.acquire().await.map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "servidor encerrando".into(),
        )
    })?;
    let value = match pipeline.compile(&req.code).await? {
        Compiled::Failed(errors) => pipeline.compile_error_trace(&errors),
        Compiled::Ok(job) => pipeline.trace(&job, &req.stdin).await?,
    };
    cache_put(&state, key, &value);
    Ok(cached_response(value, false))
}

async fn run(
    State(state): State<AppState>,
    Json(req): Json<CodeRequest>,
) -> Result<Response, ApiError> {
    check_sizes(&state, &req)?;
    let pipeline = state.pipeline();
    let key = Cache::key("run", &pipeline.rustc_version, &req.code, &req.stdin);
    if let Some(value) = cache_get(&state, key) {
        return Ok(cached_response(value, true));
    }

    let _permit = state.0.jobs.acquire().await.map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "servidor encerrando".into(),
        )
    })?;
    let value = match pipeline.compile(&req.code).await? {
        Compiled::Failed(errors) => {
            json!({ "compiled": false, "compile_errors": errors, "run": null })
        }
        Compiled::Ok(job) => {
            let output = pipeline.run(&job, &req.stdin).await?;
            json!({ "compiled": true, "compile_errors": [], "warnings": job.warnings, "run": output })
        }
    };
    // Execuções que estouraram o tempo não vão para o cache: podem ter sido azar de carga.
    let timed_out = value
        .pointer("/run/timed_out")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !timed_out {
        cache_put(&state, key, &value);
    }
    Ok(cached_response(value, false))
}
