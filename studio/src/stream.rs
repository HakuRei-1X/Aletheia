//! A tiny MJPEG server on 127.0.0.1 so the viewer can show pictures as an
//! `<img>` stream: the browser decodes and paints each frame as it arrives,
//! with no per-frame round trip through the page. A random token keeps other
//! local programs out.
use crate::frames::Frames;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

pub struct Stream { pub url: String }

pub fn start(frames: Arc<Frames>) -> Stream {
    let token: String = {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        format!("{:016x}", h.finish())
    };
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else { return Stream { url: String::new() } };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let expected = format!("GET /stream?t={token}");
    std::thread::Builder::new().name("studio-mjpeg".into()).spawn(move || {
        for client in listener.incoming().flatten() {
            let frames = Arc::clone(&frames);
            let expected = expected.clone();
            std::thread::spawn(move || { let _ = serve(client, &frames, &expected); });
        }
    }).ok();
    Stream { url: format!("http://127.0.0.1:{port}/stream?t={token}") }
}

fn serve(mut client: TcpStream, frames: &Frames, expected: &str) -> std::io::Result<()> {
    client.set_nodelay(true)?;
    let mut line = String::new();
    client.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut request = BufReader::new(client.try_clone()?);
    request.read_line(&mut line)?;
    // Only the exact stream path with the token; the rest of the request is ignored.
    let wanted = line.split(['&', ' ']).take(2).collect::<Vec<_>>().join(" ");
    if !wanted.starts_with(expected) {
        client.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }
    // Consume the headers so an idle connection can detect a closed viewer.
    loop {
        line.clear();
        if request.read_line(&mut line)? == 0 { return Ok(()); }
        if line == "\r\n" || line == "\n" { break; }
    }
    client.set_read_timeout(Some(Duration::from_millis(2)))?;
    client.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=slenvyframe\r\n\
Cache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n")?;
    client.write_all(b"--slenvyframe\r\n")?;
    let mut last = 0;
    loop {
        match frames.newer(last, Duration::from_secs(2)) {
            Some((id, jpeg)) => { last = id; part(&mut client, &jpeg)?; }
            None => match client.peek(&mut [0]) {
                Ok(0) => return Ok(()),
                Err(error) if !matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Err(error),
                _ => {}
            }
        }
    }
}

fn part(client: &mut impl Write, jpeg: &[u8]) -> std::io::Result<()> {
    write!(client, "Content-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n", jpeg.len())?;
    client.write_all(jpeg)?;
    // WebView2 waits for a boundary before displaying the preceding JPEG.
    // Send it immediately, even when the next picture is minutes away.
    client.write_all(b"\r\n--slenvyframe\r\n")?;
    client.flush()
}

#[test]
fn paused_frame_is_complete_before_another_request() {
    let mut bytes = Vec::new();
    part(&mut bytes, &[1,2,3]).unwrap();
    assert_eq!(bytes, b"Content-Type: image/jpeg\r\nContent-Length: 3\r\n\r\n\x01\x02\x03\r\n--slenvyframe\r\n");
}
