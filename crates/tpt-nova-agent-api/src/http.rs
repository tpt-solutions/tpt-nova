//! A small in-house HTTP client for LLM calls. It has no crate dependencies, so it adds
//! nothing to the license tree (see `deny.toml`).
//!
//! - `http://` URLs use a plain HTTP/1.1 client over `std::net::TcpStream`. This covers
//!   local servers such as Ollama. It supports `Content-Length` and chunked responses.
//! - `https://` URLs are sent by the system `curl` binary. TLS is not implemented here,
//!   because a hand-written TLS stack would be unsafe. `curl` ships with Windows 10+,
//!   macOS, and most Linux distributions. The API key is passed on curl's stdin config,
//!   never on its command line, so it does not show up in the process list.
//!
//! Responses are capped at [`MAX_RESPONSE_BYTES`]. Error messages never include the key.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Largest response body accepted. A model reply is far smaller; this bounds memory on a
/// hostile or broken server.
pub const MAX_RESPONSE_BYTES: usize = 16 << 20;

/// One JSON POST.
#[derive(Debug, Clone)]
pub struct PostJson<'a> {
    pub url: &'a str,
    pub body: &'a str,
    /// Sent as `Authorization: Bearer <key>` when set.
    pub bearer: Option<&'a str>,
    pub timeout: Duration,
}

/// A completed HTTP exchange. A non-2xx status is still a response, so the caller decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Parsed `http://` or `https://` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub https: bool,
    pub host: String,
    pub port: u16,
    /// Path and query, starting with `/`.
    pub path: String,
}

/// Parse an `http://` or `https://` URL. Userinfo, fragments and other schemes are rejected.
pub fn parse_url(url: &str) -> Result<Url, String> {
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!(
            "unsupported URL scheme in {url:?}; use http:// or https://"
        ));
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() || authority.contains('@') || path.contains('#') {
        return Err(format!("unsupported URL {url:?}"));
    }
    let default_port = if https { 443 } else { 80 };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && !h.contains(']') => (
            h,
            p.parse::<u16>()
                .map_err(|_| format!("bad port in {url:?}"))?,
        ),
        _ => (authority, default_port),
    };
    Ok(Url {
        https,
        host: host.to_string(),
        port,
        path,
    })
}

/// Send one JSON POST and read the full response.
pub fn post_json(req: &PostJson) -> Result<HttpResponse, String> {
    let url = parse_url(req.url)?;
    if let Some(key) = req.bearer {
        if key.chars().any(|c| c.is_control()) {
            return Err("API key contains control characters".to_string());
        }
    }
    if url.https {
        post_via_curl(&url, req)
    } else {
        post_plain(&url, req)
    }
}

fn post_plain(url: &Url, req: &PostJson) -> Result<HttpResponse, String> {
    let addr = (url.host.as_str(), url.port)
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve {}: {e}", url.host))?
        .next()
        .ok_or_else(|| format!("no address for {}", url.host))?;
    let mut stream = TcpStream::connect_timeout(&addr, req.timeout)
        .map_err(|e| format!("cannot connect to {addr}: {e}"))?;
    stream
        .set_read_timeout(Some(req.timeout))
        .and_then(|_| stream.set_write_timeout(Some(req.timeout)))
        .map_err(|e| format!("socket setup failed: {e}"))?;

    let host_header = if url.port == 80 {
        url.host.clone()
    } else {
        format!("{}:{}", url.host, url.port)
    };
    let mut head = format!(
        "POST {} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        url.path,
        req.body.len()
    );
    if let Some(key) = req.bearer {
        head.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(req.body.as_bytes()))
        .map_err(|e| format!("request write failed: {e}"))?;

    let mut raw = Vec::new();
    stream
        .take(MAX_RESPONSE_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("response read failed: {e}"))?;
    if raw.len() > MAX_RESPONSE_BYTES {
        return Err("response exceeds the size limit".to_string());
    }
    parse_response(&raw)
}

/// Parse a raw HTTP/1.1 response: status line, headers, then a body that is either
/// chunked or runs to the declared `Content-Length` (or to the end of the data).
pub fn parse_response(raw: &[u8]) -> Result<HttpResponse, String> {
    let head_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("malformed response: no end of headers")?;
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut lines = head.lines();
    let status_line = lines.next().ok_or("malformed response: empty")?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("malformed status line: {status_line:?}"))?;

    let mut chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            if name.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            } else if name.eq_ignore_ascii_case("content-length") {
                content_length = value.parse().ok();
            }
        }
    }

    let body_bytes = &raw[head_end + 4..];
    let body: Vec<u8> = if chunked {
        decode_chunked(body_bytes)?
    } else if let Some(len) = content_length {
        body_bytes[..len.min(body_bytes.len())].to_vec()
    } else {
        body_bytes.to_vec()
    };
    Ok(HttpResponse {
        status,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// Decode a `Transfer-Encoding: chunked` body.
pub fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = data
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or("malformed chunk: no size line")?;
        let size_text = String::from_utf8_lossy(&data[..line_end]);
        let size_hex = size_text.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| format!("malformed chunk size {size_hex:?}"))?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if data.len() < size + 2 {
            return Err("malformed chunk: truncated body".to_string());
        }
        out.extend_from_slice(&data[..size]);
        if out.len() > MAX_RESPONSE_BYTES {
            return Err("response exceeds the size limit".to_string());
        }
        data = &data[size + 2..];
    }
}

/// The curl config fed on stdin. It carries the bearer header, so the key never appears in
/// curl's argument list.
pub fn curl_config(bearer: Option<&str>) -> String {
    match bearer {
        None => String::new(),
        Some(key) => {
            let escaped = key.replace('\\', "\\\\").replace('"', "\\\"");
            format!("header = \"Authorization: Bearer {escaped}\"\n")
        }
    }
}

/// Arguments for the curl call. The body is read from `body_file`. The key is not here.
pub fn curl_args(url: &str, body_file: &str, timeout: Duration) -> Vec<String> {
    vec![
        "--silent".into(),
        "--show-error".into(),
        "--max-time".into(),
        timeout.as_secs().max(1).to_string(),
        "--request".into(),
        "POST".into(),
        "--header".into(),
        "Content-Type: application/json".into(),
        "--header".into(),
        "Accept: application/json".into(),
        "--data-binary".into(),
        format!("@{body_file}"),
        // Writes the status code after the body, on its own line.
        "--write-out".into(),
        "\n%{http_code}".into(),
        "--config".into(),
        "-".into(),
        url.into(),
    ]
}

fn post_via_curl(url: &Url, req: &PostJson) -> Result<HttpResponse, String> {
    let full_url = format!(
        "https://{}{}{}",
        url.host,
        if url.port == 443 {
            String::new()
        } else {
            format!(":{}", url.port)
        },
        url.path
    );
    // The body goes in a temp file, so a long prompt is not limited by the command-line length.
    let body_path = std::env::temp_dir().join(format!(
        "nova-llm-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&body_path, req.body).map_err(|e| format!("cannot stage request body: {e}"))?;
    let result = run_curl(&full_url, &body_path, req);
    let _ = std::fs::remove_file(&body_path);
    result
}

fn run_curl(
    full_url: &str,
    body_path: &std::path::Path,
    req: &PostJson,
) -> Result<HttpResponse, String> {
    let mut child = Command::new("curl")
        .args(curl_args(
            full_url,
            &body_path.to_string_lossy(),
            req.timeout,
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("https needs the curl program on PATH: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(curl_config(req.bearer).as_bytes())
            .map_err(|e| format!("cannot pass the request config to curl: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("curl did not finish: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("curl failed: {}", stderr.trim()));
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let (body, status_text) = text
        .rsplit_once('\n')
        .ok_or("curl returned no status code")?;
    let status = status_text
        .trim()
        .parse::<u16>()
        .map_err(|_| format!("curl returned a bad status code {status_text:?}"))?;
    if body.len() > MAX_RESPONSE_BYTES {
        return Err("response exceeds the size limit".to_string());
    }
    Ok(HttpResponse {
        status,
        body: body.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_and_https_urls_with_default_ports() {
        let u = parse_url("http://localhost:11434/api/chat").unwrap();
        assert_eq!(
            u,
            Url {
                https: false,
                host: "localhost".into(),
                port: 11434,
                path: "/api/chat".into()
            }
        );
        let u = parse_url("https://openrouter.ai/api/v1/chat/completions").unwrap();
        assert_eq!(u.port, 443);
        assert!(u.https);
        assert_eq!(parse_url("http://127.0.0.1").unwrap().path, "/");
    }

    #[test]
    fn rejects_other_schemes_and_userinfo() {
        assert!(parse_url("ftp://x/y").is_err());
        assert!(parse_url("https://user:pw@host/x").is_err());
        assert!(parse_url("http://host:notaport/").is_err());
    }

    #[test]
    fn decodes_content_length_and_chunked_bodies() {
        let r = parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhiEXTRA").unwrap();
        assert_eq!(
            r,
            HttpResponse {
                status: 200,
                body: "hi".into()
            }
        );
        let raw = b"HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5;ext=1\r\npedia\r\n0\r\n\r\n";
        let r = parse_response(raw).unwrap();
        assert_eq!(r.status, 201);
        assert_eq!(r.body, "Wikipedia");
    }

    #[test]
    fn malformed_responses_are_errors() {
        assert!(parse_response(b"HTTP/1.1 200 OK\r\n").is_err());
        assert!(parse_response(b"garbage\r\n\r\n").is_err());
        assert!(decode_chunked(b"zz\r\nab\r\n").is_err());
        assert!(decode_chunked(b"5\r\nab\r\n0\r\n\r\n").is_err());
    }

    #[test]
    fn curl_config_carries_the_key_and_escapes_it() {
        assert_eq!(curl_config(None), "");
        assert_eq!(
            curl_config(Some("a\"b\\c")),
            "header = \"Authorization: Bearer a\\\"b\\\\c\"\n"
        );
    }

    #[test]
    fn curl_arguments_never_contain_the_key() {
        let args = curl_args(
            "https://x.example/v1",
            "/tmp/body.json",
            Duration::from_secs(60),
        );
        assert!(args.iter().all(|a| !a.contains("Bearer")));
        assert!(args.contains(&"--config".to_string()));
        assert_eq!(args.last().unwrap(), "https://x.example/v1");
    }

    #[test]
    fn rejects_keys_with_control_characters_before_sending() {
        let err = post_json(&PostJson {
            url: "http://127.0.0.1:9/",
            body: "{}",
            bearer: Some("bad\nkey"),
            timeout: Duration::from_secs(1),
        })
        .unwrap_err();
        assert!(err.contains("control characters"));
    }
}
