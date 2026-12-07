#![expect(clippy::unwrap_used, reason = "tests")]

mod common;

use std::io::{Read, Write};
use std::net::TcpListener;

use common::{TempDir, fixture, run_env, stdout};
use forge_tools::crate_check::{HttpClient, HttpResponse, Verdict, check, days_from_date};

struct Recorded(Result<(u16, String), String>);

impl HttpClient for Recorded {
    fn get(&self, url: &str) -> Result<HttpResponse, String> {
        assert!(url.starts_with("https://crates.io/api/v1/crates/"));
        self.0
            .clone()
            .map(|(status, body)| HttpResponse { status, body })
    }
}

fn today() -> i64 {
    days_from_date("2026-11-04").unwrap_or(0)
}

#[test]
fn ok_for_recent_release() {
    let r = check(
        "serde",
        &Recorded(Ok((200, fixture("crates-io/serde.json")))),
        today(),
    );
    assert_eq!(r.verdict, Verdict::Ok);
    assert_eq!(r.verdict.exit_code(), 0);
    assert!(r.text.starts_with("verdict: OK\n"));
    assert!(r.text.contains("newest stable: 1.0.228\n"));
    assert!(r.text.contains("last update: 2026-09-27\n"));
    assert!(r.text.contains("recent downloads: 65000000\n"));
    assert!(
        r.text
            .contains("repository: https://github.com/serde-rs/serde\n")
    );
}

#[test]
fn stale_for_old_release() {
    let r = check(
        "old-crate",
        &Recorded(Ok((200, fixture("crates-io/stale.json")))),
        today(),
    );
    assert_eq!(r.verdict, Verdict::Stale);
    assert_eq!(r.verdict.exit_code(), 0);
    assert!(r.text.starts_with("verdict: STALE\n"));
}

#[test]
fn not_found_on_404() {
    let r = check(
        "no-such-crate-xyz",
        &Recorded(Ok((404, fixture("crates-io/not-found.json")))),
        today(),
    );
    assert_eq!(r.verdict, Verdict::NotFound);
    assert_eq!(r.verdict.exit_code(), 1);
}

#[test]
fn unknown_on_transport_error() {
    let r = check("serde", &Recorded(Err("dns failure".to_owned())), today());
    assert_eq!(r.verdict, Verdict::Unknown);
    assert_eq!(r.verdict.exit_code(), 3);
    assert!(r.text.starts_with("verdict: UNKNOWN\n"));
}

#[test]
fn date_math() {
    assert_eq!(days_from_date("1970-01-01"), Some(0));
    assert_eq!(days_from_date("2000-03-01"), Some(11_017));
}

#[test]
fn user_agent_names_tool_and_repo() {
    let ua = forge_tools::crate_check::USER_AGENT;
    assert!(ua.starts_with("forge-tools/"));
    assert!(ua.contains("github.com/"));
    assert!(!ua.contains('@'));
}

/// Serve recorded crates.io responses on a local port, one `(crate, status, body)` per route; returns the base URL.
fn serve(routes: Vec<(&'static str, u16, String)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => request.extend_from_slice(&buf[..n]),
                }
            }
            let request = String::from_utf8_lossy(&request);
            let path = request.split(' ').nth(1).unwrap_or_default();
            let (status, body) = routes
                .iter()
                .find(|(name, ..)| path == format!("/api/v1/crates/{name}"))
                .map_or((500, ""), |(_, status, body)| (*status, body.as_str()));
            let _ = write!(
                stream,
                "HTTP/1.1 {status} recorded\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    base
}

/// 00-core-tools §3.3 through the binary: OK and STALE exit 0, NOT_FOUND exits 1, UNKNOWN exits 3.
/// `FORGE_CRATES_IO_URL` points the binary at the recorded responses.
#[test]
fn binary_exit_code_follows_verdict() {
    let base = serve(vec![
        ("serde", 200, fixture("crates-io/serde.json")),
        ("old-crate", 200, fixture("crates-io/stale.json")),
        (
            "no-such-crate-xyz",
            404,
            fixture("crates-io/not-found.json"),
        ),
    ]);
    let dir = TempDir::new("crate-check-bin");
    let check = |base: &str, name: &str| {
        let env = [("FORGE_CRATES_IO_URL", base), ("FORGE_JOURNAL", "0")];
        let out = run_env(&["crate-check", name], dir.path(), "", &env);
        (out.status.code(), stdout(&out))
    };

    // The recorded serde release is recent today and STALE 18 months later: exit 0 either way.
    let (code, text) = check(&base, "serde");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("newest stable: 1.0.228\n"), "{text}");
    for (name, want, verdict) in [
        ("old-crate", 0, "STALE"),
        ("no-such-crate-xyz", 1, "NOT_FOUND"),
        // No route: the server answers HTTP 500.
        ("server-error", 3, "UNKNOWN"),
    ] {
        let (code, text) = check(&base, name);
        assert_eq!(code, Some(want), "{name}: {text}");
        assert!(
            text.starts_with(&format!("verdict: {verdict}\n")),
            "{name}: {text}"
        );
    }

    // Transport failure: nothing listens on the port.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let (code, text) = check(&dead, "serde");
    assert_eq!(code, Some(3), "{text}");
    assert!(text.starts_with("verdict: UNKNOWN\n"), "{text}");
}
