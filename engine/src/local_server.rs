//! A local `llama-server.exe` kept loaded between Céline turns. Starting
//! `llama-completion.exe` for every call reloads the whole model each time;
//! one resident server answers repeat calls without that cost. It listens on
//! 127.0.0.1 only, behind a per-session key, and is killed with the editor.
use std::{path::{Path, PathBuf}, process::{Child, Stdio}, sync::Mutex, time::{Duration, Instant}};

struct Running { child: Child, port: u16, token: String, model: PathBuf, _job: Option<Job> }

static SERVER: Mutex<Option<Running>> = Mutex::new(None);

/// Closes with the editor, which makes Windows kill the server even if the
/// editor is force-quit.
#[cfg(windows)]
struct Job(std::os::windows::io::OwnedHandle);
#[cfg(not(windows))]
struct Job;

#[cfg(windows)]
fn contain(child: &Child) -> Option<Job> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::{core::PCWSTR, Win32::{Foundation::HANDLE, System::JobObjects::*}};
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
        let owned = OwnedHandle::from_raw_handle(job.0);
        SetInformationJobObject(job, JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(), std::mem::size_of_val(&limits) as u32).ok()?;
        AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).ok()?;
        let _ = owned.as_raw_handle();
        Some(Job(owned))
    }
}
#[cfg(not(windows))]
fn contain(_: &Child) -> Option<Job> { None }

/// Where a resident server may live: beside the bundled runtime, or in the
/// app's data folder. It needs its own DLLs, so it never shares the runtime's.
pub fn find_binary(dir: &Path) -> Option<PathBuf> {
    [dir.join("server").join("llama-server.exe"),
     crate::storage::data_dir().join("llama-server").join("llama-server.exe")]
        .into_iter().find(|p| p.is_file())
}

/// Stops the resident server, if any.
pub fn shutdown() {
    if let Ok(mut slot) = SERVER.lock() {
        if let Some(mut running) = slot.take() {
            let _ = running.child.kill();
            let _ = running.child.wait();
        }
    }
}

fn free_port() -> Result<u16, String> {
    let socket = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    socket.local_addr().map(|a| a.port()).map_err(|e| e.to_string())
}

fn session_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut text = String::new();
    for _ in 0..3 {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        hasher.write_u32(std::process::id());
        text.push_str(&format!("{:016x}", hasher.finish()));
    }
    text
}

fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(4).clamp(2, 8)
}

fn healthy(port: u16, token: &str) -> bool {
    request(port, token, "GET", "/health", "", Duration::from_secs(2))
        .map(|(status, body)| status == 200 && body.contains("\"ok\"")).unwrap_or(false)
}

/// The port and key of a server running `model`, starting one if needed.
/// Fails when no server binary is installed or it won't start, and the
/// caller then falls back to a one-shot process.
pub fn ensure(dir: &Path, model: &Path) -> Result<(u16, String), String> {
    let mut slot = SERVER.lock().map_err(|_| "The model server state is unavailable.".to_string())?;
    if let Some(running) = slot.as_mut() {
        if running.model == model && matches!(running.child.try_wait(), Ok(None)) {
            return Ok((running.port, running.token.clone()));
        }
        let _ = running.child.kill();
        let _ = running.child.wait();
        *slot = None;
    }
    let binary = find_binary(dir).ok_or("No resident model server is installed.")?;
    let (port, token) = (free_port()?, session_token());
    let mut child = crate::media::background_command(&binary)
        .current_dir(binary.parent().unwrap_or(Path::new(".")))
        .arg("-m").arg(model)
        .args(["-c", "4096", "-np", "1", "--no-webui", "--host", "127.0.0.1", "--port", &port.to_string(),
               "--api-key", &token, "-t", &threads().to_string()])
        .stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("The model server could not start: {e}"))?;
    let job = contain(&child);
    let started = Instant::now();
    loop {
        if let Err(stop) = crate::assistant::check_turn() {
            let _ = child.kill(); let _ = child.wait();
            return Err(stop);
        }
        if matches!(child.try_wait(), Ok(Some(_))) { return Err("The model server exited while loading.".into()); }
        if healthy(port, &token) { break; }
        if started.elapsed() > Duration::from_secs(180) {
            let _ = child.kill(); let _ = child.wait();
            return Err("The model server took too long to load.".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    *slot = Some(Running { child, port, token: token.clone(), model: model.to_path_buf(), _job: job });
    Ok((port, token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_differ_and_ports_are_loopback_free() {
        assert_ne!(session_token(), session_token());
        assert!(free_port().unwrap() > 0);
        assert!((2..=8).contains(&threads()));
    }

    #[test]
    fn no_binary_means_fallback() {
        let dir = tempfile::tempdir().unwrap();
        if find_binary(dir.path()).is_none() {
            assert!(ensure(dir.path(), &dir.path().join("model.gguf")).is_err());
        }
    }
}

/// A small HTTP/1.1 exchange with the server, without spawning a helper
/// process. Checks for Stop every 50 ms and drops the connection on it, which
/// makes the server abandon the generation.
pub fn request(port: u16, token: &str, method: &str, path: &str, body: &str, limit: Duration) -> Result<(u16, String), String> {
    use std::io::{ErrorKind, Read, Write};
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(5))
        .map_err(|e| format!("Could not reach the local model server: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_millis(50))).map_err(|e| e.to_string())?;
    let head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body.as_bytes())).map_err(|e| e.to_string())?;
    let (started, mut raw, mut chunk) = (Instant::now(), Vec::new(), [0u8; 16384]);
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                crate::assistant::check_turn()?;
                if started.elapsed() > limit { return Err("Generation timed out. Try a shorter request.".into()); }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> Result<(u16, String), String> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("The local model server sent an unreadable reply.")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_lowercase();
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or("The local model server sent an unreadable reply.")?;
    let body = &raw[split + 4..];
    let bytes = if head.contains("transfer-encoding: chunked") { dechunk(body)? } else { body.to_vec() };
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

fn dechunk(mut body: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "The local model server sent an unreadable reply.".to_string();
    let mut out = Vec::new();
    loop {
        let line_end = body.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
        let size = usize::from_str_radix(String::from_utf8_lossy(&body[..line_end]).split(';').next().unwrap_or("").trim(), 16).map_err(|_| bad())?;
        body = &body[line_end + 2..];
        if size == 0 { return Ok(out); }
        if body.len() < size + 2 { return Err(bad()); }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

#[cfg(test)]
mod http_tests {
    use super::*;

    #[test]
    fn plain_and_chunked_bodies_decode() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(parse_response(plain).unwrap(), (200, "{}".to_string()));
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{\"a\r\n4\r\n\":1}\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked).unwrap(), (200, "{\"a\":1}".to_string()));
        assert_eq!(parse_response(b"HTTP/1.1 401 Unauthorized\r\n\r\nno").unwrap().0, 401);
        assert!(parse_response(b"garbage").is_err());
        assert!(dechunk(b"zz\r\n").is_err());
    }
}
