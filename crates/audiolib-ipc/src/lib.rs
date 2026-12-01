// crates/audiolib-ipc/src/lib.rs
//! Bounded, local-only named-pipe playback control. Never carries realtime PCM.
use audiolib_core::{Error, Result};
use serde_json::Value;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
// Only the Windows named-pipe implementation uses these; gating them keeps
// `clippy -D warnings` clean on other targets.
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
const MAX_MESSAGE: usize = 65_536;
type Handler = Arc<dyn Fn(Value) -> Value + Send + Sync>;

/// A server lifetime: dropping it requests background listener shutdown.
pub struct ServerGuard {
    shutdown: Arc<AtomicBool>,
}
impl Drop for ServerGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

fn legacy_pipe_name() -> String {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "local".into());
    let user: String = user
        .chars()
        .filter(|character| character.is_alphanumeric() || *character == '_')
        .collect();
    let name = format!(r"\\.\pipe\AudioLibExplorer.v1.{user}");
    // Unit tests must neither collide with nor send commands to a user's desktop.
    #[cfg(test)]
    let name = format!("{name}.test.{}", std::process::id());
    name
}

fn scoped_pipe_name(root: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let canonical = root
        .canonicalize()
        .or_else(|_| std::path::absolute(root))
        .unwrap_or_else(|_| root.to_path_buf());
    let identity = Sha256::digest(canonical.as_os_str().as_encoded_bytes());
    format!("{}.{identity:x}", legacy_pipe_name())
}

/// Per-user local playback pipe for this installation's active data directory.
pub fn pipe_name() -> String {
    let root = audiolib_core::config::AppConfig::default_root().unwrap_or_else(|_| ".".into());
    scoped_pipe_name(&root)
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
    use tokio::sync::Semaphore;

    const MAX_CONCURRENT_CONNECTIONS: usize = 8;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: u32 = 1;
    const SDDL_REVISION_1: u32 = 1;

    #[repr(C)]
    struct SidAndAttributes {
        sid: *mut c_void,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenUser {
        user: SidAndAttributes,
    }

    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        security_descriptor: *mut c_void,
        inherit_handle: i32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(
            process_handle: *mut c_void,
            desired_access: u32,
            token_handle: *mut *mut c_void,
        ) -> i32;
        fn GetTokenInformation(
            token_handle: *mut c_void,
            token_information_class: u32,
            token_information: *mut c_void,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
        fn ConvertSidToStringSidW(sid: *mut c_void, string_sid: *mut *mut u16) -> i32;
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            string_security_descriptor: *const u16,
            string_sd_revision: u32,
            security_descriptor: *mut *mut c_void,
            security_descriptor_size: *mut u32,
        ) -> i32;
    }

    struct OwnedHandle(*mut c_void);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is an owned Win32 kernel handle opened by `OpenProcessToken`
                // and is closed exactly once on drop.
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    struct LocalMemoryGuard(*mut c_void);
    impl Drop for LocalMemoryGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was allocated via Win32 `LocalAlloc` by `ConvertSidToStringSidW`
                // and is released exactly once on drop.
                unsafe {
                    LocalFree(self.0);
                }
            }
        }
    }

    /// RAII wrapper for a self-relative Win32 `SECURITY_DESCRIPTOR` granting access only to
    /// the current user's SID.
    struct OwnerSecurityDescriptor {
        raw: *mut c_void,
    }

    // SAFETY: The self-relative SECURITY_DESCRIPTOR is immutable after construction,
    // uniquely owned by this wrapper, and freed via process-global `LocalFree` on drop.
    unsafe impl Send for OwnerSecurityDescriptor {}

    impl Drop for OwnerSecurityDescriptor {
        fn drop(&mut self) {
            if !self.raw.is_null() {
                // SAFETY: `self.raw` was allocated by
                // `ConvertStringSecurityDescriptorToSecurityDescriptorW` and is freed once here.
                unsafe {
                    LocalFree(self.raw);
                }
            }
        }
    }

    fn current_user_sid() -> std::io::Result<String> {
        let mut token = std::ptr::null_mut();
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle that requires no closing;
        // `token` receives an owned token handle wrapped immediately in `OwnedHandle`.
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if ok == 0 || token.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let token = OwnedHandle(token);

        let mut needed: u32 = 0;
        // SAFETY: Querying required buffer size with a null buffer and length 0 is documented
        // by Win32 `GetTokenInformation` and writes the required byte count to `needed`.
        unsafe {
            GetTokenInformation(
                token.0,
                TOKEN_USER_CLASS,
                std::ptr::null_mut(),
                0,
                &mut needed,
            );
        }
        if (needed as usize) < std::mem::size_of::<TokenUser>() {
            return Err(std::io::Error::last_os_error());
        }

        // `Vec<usize>` guarantees pointer alignment for reading `TokenUser` from the prefix.
        let words = (needed as usize).div_ceil(std::mem::size_of::<usize>());
        let mut buffer = vec![0usize; words];
        // SAFETY: `buffer` is aligned for `TokenUser` and at least `needed` bytes long.
        // `token.0` is a valid `TOKEN_QUERY` handle for the duration of the call.
        let ok = unsafe {
            GetTokenInformation(
                token.0,
                TOKEN_USER_CLASS,
                buffer.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `GetTokenInformation(TokenUser)` populated a valid `TokenUser` at the start
        // of `buffer`, and `buffer` outlives the SID pointer read below.
        let token_user = unsafe { &*buffer.as_ptr().cast::<TokenUser>() };
        if token_user.user.sid.is_null() {
            return Err(std::io::Error::other("Process token user SID is null"));
        }

        let mut string_sid: *mut u16 = std::ptr::null_mut();
        // SAFETY: `token_user.user.sid` points inside `buffer` which remains alive; on success
        // `string_sid` is a NUL-terminated UTF-16 string allocated via `LocalAlloc` and guarded
        // immediately by `LocalMemoryGuard`.
        let ok = unsafe { ConvertSidToStringSidW(token_user.user.sid, &mut string_sid) };
        if ok == 0 || string_sid.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let _sid_guard = LocalMemoryGuard(string_sid.cast());

        // SAFETY: `ConvertSidToStringSidW` guarantees a NUL-terminated UTF-16 string.
        let slice = unsafe {
            let mut len = 0usize;
            while *string_sid.add(len) != 0 {
                len += 1;
            }
            std::slice::from_raw_parts(string_sid, len)
        };
        String::from_utf16(slice)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    impl OwnerSecurityDescriptor {
        fn current_user() -> std::io::Result<Self> {
            let user_sid = current_user_sid()?;
            // Protected DACL granting Generic All exclusively to the current user's SID.
            let sddl: Vec<u16> = format!("D:P(A;;GA;;;{user_sid})\0")
                .encode_utf16()
                .collect();
            let mut raw = std::ptr::null_mut();
            // SAFETY: `sddl` is NUL-terminated UTF-16 and lives for the synchronous call.
            // On success, Windows allocates a self-relative SECURITY_DESCRIPTOR with LocalAlloc
            // which `OwnerSecurityDescriptor::drop` frees once with `LocalFree`.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut raw,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || raw.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self { raw })
        }
    }

    fn create_pipe_server(
        name: &str,
        first_instance: bool,
        security: &OwnerSecurityDescriptor,
    ) -> std::io::Result<NamedPipeServer> {
        let mut options = ServerOptions::new();
        options
            .first_pipe_instance(first_instance)
            .reject_remote_clients(true);
        let mut attributes = SecurityAttributes {
            length: std::mem::size_of::<SecurityAttributes>() as u32,
            security_descriptor: security.raw,
            inherit_handle: 0,
        };
        // SAFETY: `attributes` matches Win32 `SECURITY_ATTRIBUTES` layout with `length` set
        // to its exact byte size, and both `attributes` and `security.raw` remain valid for
        // the synchronous `CreateNamedPipeW` call inside Tokio.
        unsafe { options.create_with_security_attributes_raw(name, (&raw mut attributes).cast()) }
    }

    async fn read_message<T: tokio::io::AsyncRead + Unpin>(stream: &mut T) -> Result<Value> {
        let length = stream.read_u32_le().await? as usize;
        if length == 0 || length > MAX_MESSAGE {
            return Err(Error::Validation("IPC message is too large".into()));
        }
        let mut bytes = vec![0; length];
        stream.read_exact(&mut bytes).await?;
        serde_json::from_slice(&bytes)
            .map_err(|error| Error::Validation(format!("IPC JSON: {error}")))
    }
    async fn write_message<T: tokio::io::AsyncWrite + Unpin>(
        stream: &mut T,
        value: &Value,
    ) -> Result<()> {
        let bytes =
            serde_json::to_vec(value).map_err(|error| Error::Validation(error.to_string()))?;
        if bytes.len() > MAX_MESSAGE {
            return Err(Error::Validation("IPC response is too large".into()));
        }
        stream.write_u32_le(bytes.len() as u32).await?;
        stream.write_all(&bytes).await?;
        stream.flush().await?;
        Ok(())
    }

    pub fn start_server(handler: Handler) -> Result<ServerGuard> {
        let name = pipe_name();
        let security = OwnerSecurityDescriptor::current_user()?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let server = {
            let _context = runtime.enter();
            create_pipe_server(&name, true, &security)?
        };
        let shutdown = Arc::new(AtomicBool::new(false));
        let signal = shutdown.clone();
        std::thread::Builder::new()
            .name("audiolib-local-control".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_CONNECTIONS));
                    let mut listener = server;
                    while !signal.load(Ordering::Acquire) {
                        match tokio::time::timeout(Duration::from_millis(200), listener.connect())
                            .await
                        {
                            Err(_) => continue,
                            Ok(Err(error)) => {
                                tracing::warn!(%error, "Local control connection failed");
                                break;
                            }
                            Ok(Ok(())) => {}
                        }
                        let next = match create_pipe_server(&name, false, &security) {
                            Ok(next) => next,
                            Err(error) => {
                                tracing::warn!(%error, "Local control listener failed");
                                break;
                            }
                        };
                        let mut connection = std::mem::replace(&mut listener, next);
                        let Ok(permit) = semaphore.clone().try_acquire_owned() else {
                            tracing::warn!(
                                "Local control concurrency limit reached; dropping connection"
                            );
                            drop(connection);
                            continue;
                        };
                        let handler = handler.clone();
                        tokio::spawn(async move {
                            let transaction = async {
                                let request = read_message(&mut connection).await?;
                                // A timed-out connection can leave its blocking handler running.
                                let (reply, _permit) = spawn_handler(handler, request, permit)
                                    .await
                                    .map_err(|error| {
                                        Error::Validation(format!("IPC handler failed: {error}"))
                                    })?;
                                write_message(&mut connection, &reply).await
                            };
                            let _ = tokio::time::timeout(Duration::from_secs(5), transaction).await;
                        });
                    }
                });
            })?;
        Ok(ServerGuard { shutdown })
    }

    fn spawn_handler(
        handler: Handler,
        request: Value,
        permit: tokio::sync::OwnedSemaphorePermit,
    ) -> tokio::task::JoinHandle<(Value, tokio::sync::OwnedSemaphorePermit)> {
        tokio::task::spawn_blocking(move || (handler(request), permit))
    }

    /// Read the status of an older, unscoped desktop before changing its preferences.
    pub fn legacy_status() -> Result<Value> {
        request_on(legacy_pipe_name(), serde_json::json!({"command": "status"}))
    }

    pub fn request(value: Value) -> Result<Value> {
        request_on(pipe_name(), value)
    }

    fn request_on(name: String, value: Value) -> Result<Value> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            let mut stream = ClientOptions::new().open(name).map_err(|error| {
                Error::NotFound(format!(
                    "AudioLib Explorer is not running or local control is unavailable: {error}"
                ))
            })?;
            tokio::time::timeout(Duration::from_secs(5), async {
                write_message(&mut stream, &value).await?;
                read_message(&mut stream).await
            })
            .await
            .map_err(|_| Error::Validation("Local playback control timed out".into()))?
        })
    }
    #[cfg(test)]
    mod handler_tests {
        use super::*;

        #[tokio::test]
        async fn timed_out_waiter_remains_bounded_until_handler_exits() {
            let slots = Arc::new(Semaphore::new(1));
            let (started, ready) = tokio::sync::oneshot::channel();
            let (release, wait) = std::sync::mpsc::channel();
            let gates = std::sync::Mutex::new(Some((started, wait)));
            let handler = Arc::new(move |request| {
                let (started, wait) = gates.lock().unwrap().take().unwrap();
                started.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(5)).unwrap();
                request
            });
            let job = spawn_handler(
                handler,
                Value::Null,
                slots.clone().try_acquire_owned().unwrap(),
            );
            ready.await.unwrap();
            drop(job); // The connection timeout drops the outstanding await.
            assert!(slots.clone().try_acquire_owned().is_err());
            release.send(()).unwrap();
            let _permit = tokio::time::timeout(Duration::from_secs(5), slots.acquire())
                .await
                .unwrap()
                .unwrap();
        }
    }
}
#[cfg(windows)]
pub use platform::{legacy_status, request, start_server};

#[cfg(not(windows))]
/// Windows legacy IPC is unavailable on other platforms.
pub fn legacy_status() -> Result<Value> {
    request(Value::Null)
}

#[cfg(not(windows))]
pub fn start_server(_: Handler) -> Result<ServerGuard> {
    Err(Error::Validation("Windows named pipes are required".into()))
}
#[cfg(not(windows))]
pub fn request(_: Value) -> Result<Value> {
    Err(Error::Validation("Windows named pipes are required".into()))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn distinct_data_directories_select_distinct_pipes() {
        let root = std::env::temp_dir();
        assert_eq!(scoped_pipe_name(&root), scoped_pipe_name(&root.join(".")));
        assert_ne!(
            scoped_pipe_name(&root.join("v1")),
            scoped_pipe_name(&root.join("beta"))
        );
    }
    #[test]
    fn bounded_local_control_roundtrip() {
        let guard = start_server(Arc::new(audiolib_core::success)).unwrap();
        let value = request(serde_json::json!({"command":"status"})).unwrap();
        assert_eq!(value["data"]["command"], "status");
        assert!(request(serde_json::json!({"large":"x".repeat(MAX_MESSAGE)})).is_err());
        drop(guard);
    }
}
