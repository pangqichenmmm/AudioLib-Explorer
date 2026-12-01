// server/audiolib-server/src/migration.rs
//! Admin migration JSON and online read/write availability rules.
use crate::{ApiError, AppState, Service};
use audiolib_core::{DataProvider, SearchRequest, SearchScope};
use audiolib_db::migration9::{self, Action, Failure, Options, Report, State as MigrationState};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{sync::PoisonError, time::Duration};

pub(crate) const HEADER: &str = audiolib_core::server_upgrade::MIGRATION_HEADER;

const STEADY_REPORT_TTL: Duration = Duration::from_secs(5);
const ACTIVE_REPORT_TTL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SidecarStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

fn sidecar_stamp(db: &std::path::Path) -> Option<SidecarStamp> {
    let mut name = db.as_os_str().to_os_string();
    name.push(".migration9.json");
    let metadata = std::fs::metadata(std::path::PathBuf::from(name)).ok()?;
    Some(SidecarStamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
        #[cfg(unix)]
        dev: {
            use std::os::unix::fs::MetadataExt;
            metadata.dev()
        },
        #[cfg(unix)]
        ino: {
            use std::os::unix::fs::MetadataExt;
            metadata.ino()
        },
    })
}

/// Cached `migration9::Report` keyed by sidecar metadata and refresh time.
#[derive(Clone)]
pub(crate) struct CachedMigrationReport {
    report: Report,
    sidecar_stamp: Option<SidecarStamp>,
    refreshed_at: std::time::Instant,
}

impl CachedMigrationReport {
    pub(crate) fn load(db: &std::path::Path) -> audiolib_core::Result<Self> {
        // Sample before the read: a concurrent publication then invalidates the cache
        // on the next admission, even if it happens during the status query.
        let stamp = sidecar_stamp(db);
        Ok(Self {
            report: migration9::status(db)?,
            sidecar_stamp: stamp,
            refreshed_at: std::time::Instant::now(),
        })
    }

    pub(crate) fn report(&self) -> &Report {
        &self.report
    }

    pub(crate) fn is_fresh(&self, db: &std::path::Path) -> bool {
        let ttl = if matches!(
            self.report.state,
            MigrationState::Preflight
                | MigrationState::BackingUp
                | MigrationState::Running
                | MigrationState::Switching
        ) {
            ACTIVE_REPORT_TTL
        } else {
            STEADY_REPORT_TTL
        };
        self.refreshed_at.elapsed() < ttl && self.sidecar_stamp == sidecar_stamp(db)
    }
}

/// A single canonical main response, including its original query diagnostics.
pub(crate) struct CachedSearch {
    revision: u64,
    request: Vec<u8>,
    body: Bytes,
}

fn search_body(
    state: &AppState,
    request: &SearchRequest,
    cache: bool,
) -> audiolib_core::Result<Bytes> {
    let json_error = |error: serde_json::Error| audiolib_core::Error::Database(error.to_string());
    if !cache {
        state
            .migration_search_cache()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        return Ok(serde_json::to_vec(&state.provider().search(request)?)
            .map_err(json_error)?
            .into());
    }
    let key = serde_json::to_vec(request).map_err(json_error)?;
    let revision = state.provider().search_revision()?;
    {
        let saved = state
            .migration_search_cache()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(saved) = saved.as_ref()
            && Some(saved.revision) == revision
            && saved.request == key
        {
            return Ok(saved.body.clone());
        }
    }
    let page = state.provider().search(request)?;
    let body: Bytes = serde_json::to_vec(&page).map_err(json_error)?.into();
    // Never retain an oversized Metadata page or publish a response across a
    // commit. The dedicated provider observer covers own and external writes.
    if body.len() <= 4 * 1024 * 1024
        && let Some(revision) = revision
        && state.provider().search_revision()? == Some(revision)
    {
        *state
            .migration_search_cache()
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(CachedSearch {
            revision,
            request: key,
            body: body.clone(),
        });
    }
    Ok(body)
}

/// Explicitly unauthenticated, native migration clients on a loopback listener.
/// Default authentication, forwarded traffic and browser requests keep the admin guard.
pub(crate) fn local_admin(request: &Request, security: &crate::Security) -> bool {
    let headers = request.headers();
    request.uri().path().starts_with("/admin/api/migration/")
        && security.auth_mode() == crate::auth::AuthMode::Off
        && request
            .extensions()
            .get::<crate::ConnectionInfo>()
            .is_some_and(|info| {
                info.peer.ip().to_canonical().is_loopback()
                    && info
                        .local
                        .is_some_and(|local| local.ip().to_canonical().is_loopback())
            })
        && !crate::auth::has_forwarding_headers(headers)
        && !headers.contains_key("origin")
        && !headers.contains_key("sec-fetch-site")
        && (matches!(*request.method(), Method::GET | Method::HEAD)
            || headers
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.split(';').next() == Some("application/json")))
}

pub(crate) async fn status(
    State(service): State<Service>,
    headers: HeaderMap,
    extensions: axum::http::Extensions,
) -> Result<Response, ApiError> {
    service
        .security()
        .authorize_manage(&headers, extensions.get::<crate::ConnectionInfo>())?;
    let state = service.app_state()?;
    let cancel = service.migration_cancellation();
    let report = tokio::task::spawn_blocking(move || {
        state.refresh_migration_report().unwrap_or_else(|_| {
            // Preserve the migration API's structured failure report on an unreadable library.
            migration9::execute(
                state.provider().database_path(),
                Action::Status,
                &Options::default(),
                &cancel,
            )
        })
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(report_response(StatusCode::OK, report))
}

pub(crate) async fn action(
    State(service): State<Service>,
    Path(action): Path<String>,
    headers: HeaderMap,
    extensions: axum::http::Extensions,
) -> Result<Response, ApiError> {
    // The admin router admits LAN clients or native loopback clients with auth off.
    // Both paths still require the configured management permission.
    let connection = extensions.get::<crate::ConnectionInfo>();
    service.security().authorize_manage(&headers, connection)?;
    let action: Action = action.parse()?;
    if matches!(action, Action::Startup | Action::Status) {
        return Err(ApiError::validation("Unsupported admin action"));
    }
    let state = service.app_state()?;
    let work_path = state.provider().database_path().to_path_buf();
    let cancel = service.migration_cancellation();
    let worker_state = state.clone();
    let mut worker = tokio::task::spawn_blocking(move || {
        let result = migration9::execute(&work_path, action, &Options::default(), &cancel);
        // A rejected command describes that command, not the durable migration state.
        let _ = worker_state.refresh_migration_report();
        result
    });
    let report = if matches!(action, Action::Start | Action::Resume) {
        match tokio::time::timeout(Duration::from_millis(100), &mut worker).await {
            Ok(result) => result.map_err(|e| ApiError::internal(e.to_string()))?,
            Err(_) => {
                let tracked = tokio::spawn(async move {
                    let _ = worker.await;
                });
                service.track_migration_worker(tracked);
                let status_state = state.clone();
                tokio::task::spawn_blocking(move || status_state.refresh_migration_report())
                    .await
                    .map_err(|e| ApiError::internal(e.to_string()))??
            }
        }
    } else {
        worker
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?
    };
    let code = match report.error_code {
        Some(Failure::AlreadyRunning | Failure::Locked | Failure::NotMigrated) => {
            StatusCode::CONFLICT
        }
        Some(_) => StatusCode::UNPROCESSABLE_ENTITY,
        None => StatusCode::OK,
    };
    Ok(report_response(code, report))
}

fn report_response(code: StatusCode, report: Report) -> Response {
    let state = report.state;
    let mut response = (code, Json(report)).into_response();
    response.extensions_mut().insert(state);
    response
}

/// Attach in-memory migration status to responses, including errors.
pub(crate) async fn headers(
    State(service): State<Service>,
    mut request: Request,
    next: Next,
) -> Response {
    // AI is independent of the served library. Even a status read can wait on a
    // sleeping volume or the report publication lease, before route auth/timeouts.
    // Keep this exception exact so library and administrative routes retain their
    // migration admission and canonical status headers.
    if matches!(
        request.uri().path(),
        "/api/v1/ai/models" | "/api/v1/ai/generate"
    ) {
        return next.run(request).await;
    }
    let state = service.app_state().ok();
    if let Some(state) = &state {
        request
            .extensions_mut()
            .insert(MigrationAdmission(state.clone()));
    }
    // Uninstalled vendor write routes still reserve the switching response. Let
    // normal routes enforce origin and authentication once, before their handler.
    let vendor = request.uri().path() == "/api/vendor-import"
        || request.uri().path().starts_with("/api/vendor-import/");
    let reserved = (vendor && is_write(&request)).then(|| {
        (
            request.headers().clone(),
            request.extensions().get::<crate::ConnectionInfo>().copied(),
        )
    });
    let mut response = next.run(request).await;
    if matches!(
        response.status(),
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
    ) && let Some((headers, connection)) = reserved
        && let Some(state) = &state
    {
        match crate::routes::authorize_managed(service.security().clone(), headers, connection)
            .await
        {
            Err(error) => response = error.into_response(),
            Ok(()) => {
                if let Some(blocked) = switching_response(state.clone()).await {
                    response = blocked;
                }
            }
        }
    }
    if let Some(state) = response
        .extensions()
        .get::<MigrationState>()
        .copied()
        .or_else(|| state.and_then(|s| s.cached_migration_state()))
        && !matches!(state, MigrationState::Idle | MigrationState::Done)
    {
        response
            .headers_mut()
            .insert(HEADER, HeaderValue::from_static(state.as_str()));
    }
    response
}
#[derive(Clone)]
struct MigrationAdmission(AppState);

fn is_write(request: &Request) -> bool {
    let path = request.uri().path();
    !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) && !path.ends_with("/search")
        && !path.ends_with("/waveforms")
}

pub(crate) async fn switching_write(request: &mut Request) -> Option<Response> {
    if !is_write(request) {
        return None;
    }
    let state = request.extensions().get::<MigrationAdmission>()?.0.clone();
    switching_response(state).await
}

async fn switching_response(state: AppState) -> Option<Response> {
    match tokio::task::spawn_blocking(move || state.cached_or_refresh_migration_report()).await {
        Ok(Ok(report)) if report.state == MigrationState::Switching => {
            let mut response = unavailable("migration_switching", "30");
            response.extensions_mut().insert(report.state);
            Some(response)
        }
        Ok(Ok(_)) => None,
        Ok(Err(error)) => Some(ApiError::from(error).into_response()),
        Err(error) => Some(ApiError::internal(error.to_string()).into_response()),
    }
}
fn unavailable(code: &'static str, retry: &'static str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [("retry-after", retry)],
        Json(serde_json::json!({"error_code": code})),
    )
        .into_response()
}
pub(crate) async fn search(
    state: AppState,
    mut request: SearchRequest,
) -> Result<Response, ApiError> {
    let (migration, fallback, page) =
        tokio::task::spawn_blocking(move || -> audiolib_core::Result<_> {
            let report = state.cached_or_refresh_migration_report()?;
            let unavailable = report.switch.as_ref().is_none_or(|s| s.user_version != 9);
            if unavailable && request.scope == SearchScope::Path {
                return Ok((report.state, true, None));
            }
            let fallback = unavailable && request.scope == SearchScope::All;
            if fallback {
                request.scope = SearchScope::Main;
            }
            let cache = unavailable
                && matches!(
                    report.state,
                    MigrationState::Preflight
                        | MigrationState::BackingUp
                        | MigrationState::Running
                        | MigrationState::Paused
                        | MigrationState::Switching
                );
            Ok((
                report.state,
                fallback,
                Some(search_body(&state, &request, cache)?),
            ))
        })
        .await
        .map_err(|e| ApiError::internal(e.to_string()))??;
    let Some(page) = page else {
        let mut response = unavailable("migration_in_progress", "30");
        response.extensions_mut().insert(migration);
        return Ok(response);
    };
    let mut response = ([("content-type", "application/json")], page).into_response();
    response.extensions_mut().insert(migration);
    if fallback {
        response.headers_mut().insert(
            "x-audiolib-path-search",
            HeaderValue::from_static("unavailable"),
        );
    }
    Ok(response)
}
