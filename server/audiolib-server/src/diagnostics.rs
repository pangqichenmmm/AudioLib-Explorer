// server/audiolib-server/src/diagnostics.rs
//! Opt-in server diagnostics. Only the sampler writes routine records, independently
//! of Tokio, SQLite, tracing filters and the application's locks.
use audiolib_server::{Readiness, Service};
use axum::{
    Router,
    extract::{MatchedPath, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::Response,
};
use std::{
    collections::BTreeMap,
    fmt,
    fs::{File, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const PERIOD: Duration = Duration::from_secs(60);
const PULSE: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Window {
    completed: u64,
    failed: u64,
    abandoned: u64,
    slowest: Option<(Duration, Option<MatchedPath>)>,
}

struct Activity {
    phase: &'static str,
    readiness: &'static str,
    tick: Instant,
    next: u64,
    active: BTreeMap<u64, (Instant, Option<MatchedPath>)>,
    window: Window,
}

type Shared = Arc<Mutex<Activity>>;

fn activity(state: &Shared) -> MutexGuard<'_, Activity> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn route(path: &Option<MatchedPath>) -> &str {
    path.as_ref().map_or("-", MatchedPath::as_str)
}

struct RequestGuard {
    state: Shared,
    id: u64,
    status: Option<StatusCode>,
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        let mut state = activity(&self.state);
        if let Some((start, path)) = state.active.remove(&self.id) {
            let elapsed = start.elapsed();
            let window = &mut state.window;
            if let Some(status) = self.status {
                window.completed += 1;
                if status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT {
                    window.failed += 1;
                }
            } else {
                window.abandoned += 1;
            }
            if window
                .slowest
                .as_ref()
                .is_none_or(|(old, _)| elapsed > *old)
            {
                window.slowest = Some((elapsed, path));
            }
        }
    }
}

async fn observe_request(State(state): State<Shared>, request: Request, next: Next) -> Response {
    // MatchedPath is the registered route template. Never fall back to the raw URI.
    let id = {
        let mut state = activity(&state);
        let id = state.next;
        state.next += 1;
        state.active.insert(
            id,
            (
                Instant::now(),
                request.extensions().get::<MatchedPath>().cloned(),
            ),
        );
        id
    };
    let mut guard = RequestGuard {
        state,
        id,
        status: None,
    };
    let response = next.run(request).await;
    guard.status = Some(response.status());
    response
}

fn record(mut file: &File, event: fmt::Arguments<'_>) -> io::Result<()> {
    let unix_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let line = format!("unix_s={unix_s} pid={} {event}\n", std::process::id());
    file.write_all(line.as_bytes())
}

fn summary(file: &File, shared: &Shared, event: &str) -> io::Result<()> {
    let (phase, ready, tick_age, active, oldest, window) = {
        let mut state = activity(shared);
        (
            state.phase,
            state.readiness,
            state.tick.elapsed(),
            state.active.len(),
            state.active.first_key_value().map(|(_, v)| v.clone()),
            std::mem::take(&mut state.window),
        )
    };
    let (age, path) = oldest
        .map(|(start, path)| (start.elapsed(), path))
        .unwrap_or_default();
    let (slowest, slow_path) = window.slowest.unwrap_or_default();
    record(
        file,
        format_args!(
            "event={event} phase={phase} library={ready} runtime_tick_age_s={} active={active} oldest_route={} oldest_s={} completed={} failed={} abandoned={} slowest_route={} slowest_ms={}",
            tick_age.as_secs(),
            route(&path),
            age.as_secs(),
            window.completed,
            window.failed,
            window.abandoned,
            route(&slow_path),
            slowest.as_millis()
        ),
    )
}

pub(super) struct Diagnostics {
    state: Shared,
    stop: mpsc::Sender<(&'static str, mpsc::Sender<()>)>,
}

impl Diagnostics {
    /// Open the log adjacent to the supplied configuration and start the independent sampler.
    pub(super) fn start(config: &Path) -> io::Result<Self> {
        let mut path = config.as_os_str().to_owned();
        path.push(".debug.log");
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let panic_file = file.try_clone()?;
        record(
            &file,
            format_args!(
                "event=start phase=loading_config version={} commit={}",
                audiolib_server::VERSION,
                audiolib_server::COMMIT
            ),
        )?;
        let state = Arc::new(Mutex::new(Activity {
            phase: "loading_config",
            readiness: "unknown",
            tick: Instant::now(),
            next: 0,
            active: BTreeMap::new(),
            window: Window::default(),
        }));
        let shared = state.clone();
        let (stop, receiver) = mpsc::channel::<(&'static str, mpsc::Sender<()>)>();
        thread::Builder::new()
            .name("server-debug-log".into())
            .spawn(move || {
                loop {
                    match receiver.recv_timeout(PERIOD) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Err(error) = summary(&file, &shared, "sample") {
                                eprintln!("Server debug log stopped: {error}");
                                break;
                            }
                        }
                        Ok((event, done)) => {
                            let _ = summary(&file, &shared, event);
                            let _ = done.send(());
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        let previous = std::panic::take_hook();
        let reported = AtomicBool::new(false);
        std::panic::set_hook(Box::new(move |info| {
            if !reported.swap(true, Ordering::Relaxed) {
                // The first panic can be terminal. Write directly to the pre-opened
                // file without taking application locks or including the panic payload.
                let location = info.location();
                let source = location
                    .and_then(|loc| Path::new(loc.file()).file_name())
                    .and_then(|name| name.to_str())
                    .unwrap_or("unknown");
                let _ = record(
                    &panic_file,
                    format_args!(
                        "event=panic source={source} line={} thread={:?}",
                        location.map_or(0, |loc| loc.line()),
                        thread::current().id()
                    ),
                );
            }
            previous(info);
        }));
        Ok(Self { state, stop })
    }

    pub(super) fn phase(&self, phase: &'static str) {
        activity(&self.state).phase = phase;
    }

    pub(super) fn observe(&self, app: Router, service: Service) -> Router {
        let shared = self.state.clone();
        tokio::spawn(async move {
            loop {
                let ready = match service.readiness() {
                    Readiness::Starting => "starting",
                    Readiness::Ready(_) => "ready",
                    Readiness::Failed(_) => "error",
                };
                {
                    let mut state = activity(&shared);
                    state.tick = Instant::now();
                    state.readiness = ready;
                }
                tokio::time::sleep(PULSE).await;
            }
        });
        app.layer(middleware::from_fn_with_state(
            self.state.clone(),
            observe_request,
        ))
    }

    pub(super) fn finish(self, success: bool) {
        let (done, ack) = mpsc::channel();
        if self
            .stop
            .send((if success { "exit_ok" } else { "exit_error" }, done))
            .is_ok()
        {
            // A failed logging volume must not hold shutdown indefinitely.
            let _ = ack.recv_timeout(Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, routing::get};
    use tower::ServiceExt;

    const FIXTURE_DIR: &str = "AUDIOLIB_TEST_SERVER_DEBUG_DIR";

    #[test]
    fn requests_are_aggregated_and_only_the_first_panic_is_persisted() {
        let dir = tempfile::tempdir().unwrap();
        // Isolate the process-wide panic hook from other tests.
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "diagnostics::tests::debug_log_fixture",
                "--ignored",
            ])
            .env(FIXTURE_DIR, dir.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        let log = std::fs::read_to_string(dir.path().join("config.toml.debug.log")).unwrap();
        assert_eq!(log.lines().count(), 3, "{log}");
        assert!(log.contains("event=start") && log.contains("event=exit_ok"));
        assert!(log.contains("event=panic source=diagnostics.rs"));
        assert!(log.contains("slowest_route=/test/{id}") && log.contains("completed=50 failed=50"));
        assert!(!log.contains("private-value"));
    }

    #[tokio::test]
    #[ignore = "isolated child with its own panic hook"]
    async fn debug_log_fixture() {
        let Some(dir) = std::env::var_os(FIXTURE_DIR) else {
            return;
        };
        let log = Diagnostics::start(&Path::new(&dir).join("config.toml")).unwrap();
        let app = log.observe(
            Router::new().route(
                "/test/{id}",
                get(|| async { StatusCode::SERVICE_UNAVAILABLE }),
            ),
            Service::starting(None),
        );
        for _ in 0..50 {
            let req = Request::get("/test/private-value?q=private-value")
                .header("authorization", "private-value")
                .body(Body::empty())
                .unwrap();
            app.clone().oneshot(req).await.unwrap();
        }
        for _ in 0..2 {
            let _ = std::panic::catch_unwind(|| panic!("private-value"));
        }
        log.finish(true);
    }
}
