//! Rotas HTTP.
//!
//! | Rota | O que faz |
//! |---|---|
//! | `GET /api/health` | versões do rustc e do gdb |
//! | `GET /api/examples` | exemplos de `examples/`, com código, entrada e capítulo do livro |
//! | `POST /api/trace` | `{ code, stdin }` → trace (ver docs/formato-do-trace.md) |
//! | `POST /api/run` | `{ code, stdin }` → saída da execução, sem trace |
//! | `POST /api/regex` | `{ pattern, text, flags, replacement }` → correspondências, grupos, explicação |
//! | `POST /api/complexity` | `{ code }` → tempo e espaço estimados de cada função, com as linhas |
//! | `POST /api/project/open` | `{ path }` → binários e arquivos de um projeto Cargo |
//! | `POST /api/project/trace` | `{ path, bin, stdin }` → trace do binário |
//! | `POST /api/project/run` | `{ path, bin, stdin }` → saída da execução |
//!
//! Projetos não passam pelo cache: os arquivos mudam fora do servidor.
//!
//! Qualquer outro caminho serve os arquivos de `web/dist/` (o frontend, fase 4).

use std::path::{Path, PathBuf};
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
use crate::pipeline::{Compiled, EDITION, Pipeline, PipelineError, ReprC};
use crate::project;

const CACHE_ENTRIES: usize = 64;

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

struct Inner {
    pipeline: Pipeline,
    /// Limita quantas compilações e execuções rodam ao mesmo tempo.
    jobs: Semaphore,
    cache: Mutex<Cache>,
    /// Projeto passado em `serve --project`; a interface abre ele de início.
    initial_project: Option<PathBuf>,
}

impl AppState {
    pub fn new(pipeline: Pipeline) -> Self {
        Self::with_project(pipeline, None)
    }

    pub fn with_project(pipeline: Pipeline, initial_project: Option<PathBuf>) -> Self {
        let jobs = Semaphore::new(pipeline.config.limits.max_parallel_jobs.max(1));
        AppState(Arc::new(Inner {
            pipeline,
            jobs,
            cache: Mutex::new(Cache::new(CACHE_ENTRIES)),
            initial_project,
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
        .route("/api/regex", post(regex))
        .route("/api/complexity", post(complexity))
        .route("/api/project/open", post(project_open))
        .route("/api/fs/dirs", post(fs_dirs))
        .route("/api/layout/repr-c", post(layout_repr_c))
        .route("/api/project/trace", post(project_trace))
        .route("/api/project/run", post(project_run))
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
            PipelineError::BadRequest(_) => ApiError(StatusCode::BAD_REQUEST, e.to_string()),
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
        "trace_version": 5,
        "project": state.0.initial_project.as_ref().map(|p| p.to_string_lossy()),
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
    /// Nome curto para o seletor (de `examples/galeria.json`; senão, o do arquivo).
    label: String,
    /// Capítulo do livro, se o exemplo é de um capítulo.
    chapter: Option<u32>,
    /// Seção da galeria ("Ownership", "Algoritmos", "Outros").
    section: String,
}

/// `examples/galeria.json`: seções em ordem, cada uma com [arquivo, nome curto].
#[derive(Deserialize)]
struct Gallery {
    secoes: Vec<GallerySection>,
}

#[derive(Deserialize)]
struct GallerySection {
    capitulo: Option<u32>,
    titulo: String,
    exemplos: Vec<(String, String)>,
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
        let label = name
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .trim_start_matches('_')
            .replace('_', " ");
        list.push(Example {
            name,
            title,
            code,
            stdin,
            label,
            chapter: None,
            section: "Outros".into(),
        });
    }
    // Ordem da galeria; o que não está nela vai para "Outros", no fim, por nome.
    let gallery: Option<Gallery> = tokio::fs::read_to_string(dir.join("galeria.json"))
        .await
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let mut rank = std::collections::HashMap::new();
    for (si, section) in gallery.iter().flat_map(|g| g.secoes.iter()).enumerate() {
        for (ei, (file, label)) in section.exemplos.iter().enumerate() {
            rank.insert(file.clone(), (si, ei, section, label.clone()));
        }
    }
    for example in &mut list {
        if let Some((_, _, section, label)) = rank.get(&example.name) {
            example.chapter = section.capitulo;
            example.section = section.titulo.clone();
            example.label = label.clone();
        }
    }
    list.sort_by_key(|e| {
        let (si, ei) = rank
            .get(&e.name)
            .map(|(si, ei, _, _)| (*si, *ei))
            .unwrap_or((usize::MAX, 0));
        (si, ei, e.name.clone())
    });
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
        Compiled::Failed(errors) => pipeline.compile_error_trace(&errors, None),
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

// ------------------------------------------------------------------ projetos

#[derive(Deserialize)]
struct OpenRequest {
    path: String,
}

#[derive(Deserialize)]
struct ProjectRequest {
    /// Raiz do projeto, como `/api/project/open` devolveu.
    path: String,
    bin: String,
    #[serde(default)]
    stdin: String,
}

async fn project_open(
    State(state): State<AppState>,
    Json(req): Json<OpenRequest>,
) -> Result<Json<project::ProjectInfo>, ApiError> {
    let path = project::expand_path(&req.path)?;
    Ok(Json(project::open(&state.pipeline().config, &path).await?))
}

#[derive(Deserialize)]
struct ReprCRequest {
    /// O código (um arquivo), ou...
    #[serde(default)]
    code: Option<String>,
    /// ...a raiz do projeto Cargo e o binário.
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    bin: Option<String>,
}

/// O layout dos tipos com `#[repr(C)]` em cada struct e enum, para comparar.
async fn layout_repr_c(
    State(state): State<AppState>,
    Json(req): Json<ReprCRequest>,
) -> Result<Json<Value>, ApiError> {
    let pipeline = state.pipeline();
    let _permit = state.0.jobs.acquire().await.map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "servidor encerrando".into(),
        )
    })?;
    let result = match (req.code, req.path) {
        (Some(code), _) => {
            if code.len() > pipeline.config.limits.max_code_bytes {
                return Err(ApiError(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "o código passou do limite".into(),
                ));
            }
            pipeline.repr_c_types(&code).await?
        }
        (None, Some(path)) => {
            let request = ProjectRequest {
                path,
                bin: req.bin.unwrap_or_default(),
                stdin: String::new(),
            };
            let root = project_root(&state, &request)?;
            pipeline.repr_c_types_project(&root, &request.bin).await?
        }
        (None, None) => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "mande o código ou o caminho do projeto".into(),
            ));
        }
    };
    Ok(Json(match result {
        ReprC::Types(types) => json!({ "ok": true, "types": types }),
        ReprC::Failed(reason) => json!({ "ok": false, "reason": reason }),
    }))
}

/// As subpastas de uma pasta, para escolher o projeto na interface.
async fn fs_dirs(Json(req): Json<OpenRequest>) -> Result<Json<project::DirListing>, ApiError> {
    let listing = tokio::task::spawn_blocking(move || project::list_dirs(&req.path))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(listing))
}

/// Confere o pedido e devolve a raiz canônica do projeto.
fn project_root(state: &AppState, req: &ProjectRequest) -> Result<PathBuf, ApiError> {
    if req.stdin.len() > state.pipeline().config.limits.max_stdin_bytes {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "a entrada passou do limite".into(),
        ));
    }
    let path = project::expand_path(&req.path)?;
    let root = std::fs::canonicalize(&path)
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, format!("{}: {e}", path.display())))?;
    if !Path::new(&root).join("Cargo.toml").is_file() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("{}: não tem Cargo.toml", root.display()),
        ));
    }
    if req.bin.is_empty() || req.bin.starts_with('-') {
        return Err(ApiError(StatusCode::BAD_REQUEST, "binário inválido".into()));
    }
    Ok(root)
}

async fn project_trace(
    State(state): State<AppState>,
    Json(req): Json<ProjectRequest>,
) -> Result<Json<Value>, ApiError> {
    let root = project_root(&state, &req)?;
    let pipeline = state.pipeline();
    let _permit = state.0.jobs.acquire().await.map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "servidor encerrando".into(),
        )
    })?;
    let mut value = match pipeline.compile_project(&root, &req.bin).await? {
        Compiled::Failed(errors) => pipeline.compile_error_trace(&errors, Some(&req.bin)),
        Compiled::Ok(job) => pipeline.trace(&job, &req.stdin).await?,
    };
    if let Some(project) = value.get_mut("project").and_then(Value::as_object_mut) {
        project.insert(
            "root".into(),
            Value::String(root.to_string_lossy().into_owned()),
        );
    }
    Ok(Json(value))
}

async fn project_run(
    State(state): State<AppState>,
    Json(req): Json<ProjectRequest>,
) -> Result<Json<Value>, ApiError> {
    let root = project_root(&state, &req)?;
    let pipeline = state.pipeline();
    let _permit = state.0.jobs.acquire().await.map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "servidor encerrando".into(),
        )
    })?;
    let value = match pipeline.compile_project(&root, &req.bin).await? {
        Compiled::Failed(errors) => {
            json!({ "compiled": false, "compile_errors": errors, "run": null })
        }
        Compiled::Ok(job) => {
            let output = pipeline.run(&job, &req.stdin).await?;
            json!({ "compiled": true, "compile_errors": [], "warnings": job.warnings, "run": output })
        }
    };
    Ok(Json(value))
}

// ------------------------------------------------------------------ regex

/// Tamanho máximo do padrão (o texto usa o limite do código).
const MAX_PATTERN_BYTES: usize = 4 * 1024;

async fn regex(
    State(state): State<AppState>,
    Json(req): Json<crate::regex_tool::RegexRequest>,
) -> Result<Json<crate::regex_tool::RegexResponse>, ApiError> {
    if req.pattern.len() > MAX_PATTERN_BYTES
        || req.text.len() > state.pipeline().config.limits.max_code_bytes
    {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "o padrão ou o texto passou do limite".into(),
        ));
    }
    let response = tokio::task::spawn_blocking(move || crate::regex_tool::run(&req))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(response))
}

// ------------------------------------------------------------------ complexidade

#[derive(Deserialize)]
struct ComplexityRequest {
    code: String,
}

async fn complexity(
    State(state): State<AppState>,
    Json(req): Json<ComplexityRequest>,
) -> Result<Json<crate::complexity::ComplexityResponse>, ApiError> {
    if req.code.len() > state.pipeline().config.limits.max_code_bytes {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "o código passou do limite".into(),
        ));
    }
    let response = tokio::task::spawn_blocking(move || crate::complexity::analyze(&req.code))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(response))
}
