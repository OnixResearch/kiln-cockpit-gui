//! Integration unit test suite for the HTTP + SSE cockpit client shell.

mod cases;
mod transport;

use std::io::Read;
use std::io::Write;

const MAX_TEST_REQUEST_BYTES: usize = 16_384;
const TEST_READ_CHUNK_BYTES: usize = 1_024;
const TEST_SOCKET_TIMEOUT_SECS: u64 = 2;

pub(super) fn spawn_one_shot_http(
    status_line: &'static str,
    extra_headers: &'static str,
    body: &'static str,
) -> Result<(String, std::thread::JoinHandle<String>), String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind: {e}"))?;
    let addr = listener.local_addr().map_err(|e| format!("addr: {e}"))?;
    let handle = std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return String::new();
        };
        let _timeout_ok = stream
            .set_read_timeout(Some(std::time::Duration::from_secs(
                TEST_SOCKET_TIMEOUT_SECS,
            )))
            .is_ok();
        let req = read_http_request(&mut stream);
        let resp = format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n{body}",
            body.len()
        );
        let _wrote = stream.write_all(resp.as_bytes()).is_ok();
        let _flushed = stream.flush().is_ok();
        req
    });
    Ok((format!("http://{addr}"), handle))
}

fn read_http_request(stream: &mut std::net::TcpStream) -> String {
    let mut raw = Vec::with_capacity(MAX_TEST_REQUEST_BYTES);
    let mut chunk = [0u8; TEST_READ_CHUNK_BYTES];
    let mut expected_total: Option<usize> = None;
    while raw.len() < MAX_TEST_REQUEST_BYTES {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let remaining = MAX_TEST_REQUEST_BYTES.saturating_sub(raw.len());
                let take = n.min(remaining);
                if let Some(slice) = chunk.get(..take) {
                    raw.extend_from_slice(slice);
                }
                if expected_total.is_none() {
                    expected_total = parse_expected_total(&raw);
                }
                if let Some(total) = expected_total
                    && raw.len() >= total
                {
                    break;
                }
            }
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

fn parse_expected_total(raw: &[u8]) -> Option<usize> {
    let pos = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let header_end = pos.saturating_add(4);
    let headers = raw
        .get(..header_end)
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
    let content_len = headers
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.eq_ignore_ascii_case("content-length") {
                v.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    Some(header_end.saturating_add(content_len))
}
